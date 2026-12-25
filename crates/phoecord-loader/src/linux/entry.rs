//! The Linux loader's entry (task 3.4.3): an `.init_array` constructor and the worker thread.
//!
//! The dynamic linker runs every preloaded object's constructors before the program's `main`,
//! with the process single-threaded: the same moment as `DllMain` in a launcher-injected Phoenix.
//! The constructor ([`init`]) decides whether this process is the client ([`super::start`]),
//! places the early hooks ([`super::early`]) and starts the worker; it does not log. The worker
//! identifies the build, has the structural locators run (or reads their cached result), logs what
//! they found, reports to the proxy over the socket (`crate::pipe`) and leaves the client alone.
//!
//! Every step runs under `catch_unwind`; a failure is a log line and the client goes on as if the
//! loader were not there.

use super::{locate, running::Running, start};
use crate::{
    choice::{Launched, Mode},
    ipc::{self, Msg},
    log::Logger,
    pipe, version,
};
use std::time::{Duration, Instant};

/// The constructor, in the shared object's `.init_array`.
#[used]
#[unsafe(link_section = ".init_array")]
static INIT: extern "C" fn() = init;

/// When the constructor ran, for the worker's first line.
static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// The process's arguments, from `/proc/self/cmdline` (glibc hands a constructor `argv` too, but
/// not every libc does).
fn args() -> Vec<String> {
    std::fs::read("/proc/self/cmdline")
        .map(|b| {
            b.split(|&c| c == 0)
                .filter(|a| !a.is_empty())
                .map(|a| String::from_utf8_lossy(a).into_owned())
                .collect()
        })
        .unwrap_or_default()
}

extern "C" fn init() {
    // A panic must never unwind into the dynamic linker.
    let _ = std::panic::catch_unwind(constructor);
}

fn constructor() {
    // Safe mode: before anything reads the config.
    crate::safe_mode::enter_from_env();
    let exe = std::fs::read_link("/proc/self/exe").ok();
    let name = exe
        .as_deref()
        .and_then(std::path::Path::file_name)
        .and_then(|n| n.to_str());
    let (gate_only, launched) = match start::decide(name, &args(), |k| std::env::var(k).ok()) {
        start::Start::Run {
            gate_only,
            launched,
        } => (gate_only, launched),
        start::Start::CefHost => return cef_host(),
        start::Start::StayOut(_) => return,
    };
    let _ = STARTED.set(Instant::now());
    // Linux Phoenix has no access screen: gate-only does not apply, the start is a full one.
    super::early::install(crate::log::data_dir_from_env());
    let _ = std::thread::Builder::new()
        .name("phoecord-loader".into())
        .spawn(move || {
            let _ = std::panic::catch_unwind(|| worker(gate_only, launched));
        });
}

/// Phoenix's web view host: the plugins' frame scripts in CEF's browsers, nothing else. In the
/// constructor, before the host loads CEF.
fn cef_host() {
    use crate::hooks::{cef_scripts, frame_scripts};
    let Some((ready, refused)) = frame_scripts::configured() else {
        return;
    };
    if ready.is_empty() {
        return;
    }
    let log = Logger::from_env();
    log.log(&format!(
        "phoecord-loader {} in the web view host: frame scripts of {}",
        env!("CARGO_PKG_VERSION"),
        ready
            .iter()
            .map(|r| r.plugin.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    ));
    for why in refused {
        log.log(&format!("frame scripts: refused ({why})"));
    }
    cef_scripts::install(&ready, move |line| log.log(line));
}

/// What the worker tells the proxy.
struct Report {
    version: version::ClientVersion,
    detect_ms: u64,
    ui: bool,
    reason: Option<String>,
}

fn worker(gate_only: bool, launched: Option<Launched>) {
    let log = Logger::from_env();
    log.begin_session();
    let exe = std::env::current_exe().unwrap_or_default();
    log.log(&format!(
        "phoecord-loader {} started in {} (Linux, LD_PRELOAD; constructor {} ms ago)",
        env!("CARGO_PKG_VERSION"),
        exe.display(),
        STARTED.get().map_or(0, |t| t.elapsed().as_millis())
    ));
    for line in super::early::status() {
        log.log(line);
    }
    match &launched {
        Some(l) => log.log(&format!("launched with transport {}", l.mode.name())),
        None => log.log("no transport from phoecord launch: LD_PRELOAD was set by hand"),
    }
    if gate_only {
        log.log(
            "gate-only asked, ignored: the access gate here rides on the same structural scan \
             as everything else, not a separate early hook; a full start",
        );
    }
    crate::ui::safe_mode::start(&log);
    crate::voice_flow::start(&log, false);
    if let Some(r) = analyze(&log, launched.as_ref()) {
        report_to_proxy(&log, &r);
    }
}

/// Identifies the build, locates the targets and logs them; `None` when the build cannot be read.
fn analyze(log: &Logger, launched: Option<&Launched>) -> Option<Report> {
    let running = match Running::read() {
        Ok(r) => r,
        Err(e) => {
            log.log(&format!("cannot read the client's image: {e}"));
            return None;
        }
    };
    log.log(&format!(
        "image: {} loaded at {:#x}",
        running.exe.display(),
        running.bias
    ));
    let started = Instant::now();
    let data = crate::log::data_dir_from_env();
    let cache = data.as_deref().map(locate::cache_path);
    let (v, targets, cached) = match locate::cached_or_located(cache.as_deref(), &running.exe) {
        Ok(found) => found,
        Err(e) => {
            log.log(&format!("cannot identify the client build: {e}"));
            return None;
        }
    };
    let detect_ms = started.elapsed().as_millis() as u64;
    let build = v.file_version.clone().unwrap_or_else(|| "unknown".into());
    log.log(&format!(
        "client build: version {build} code sha256 {} (structural locators {} in {detect_ms} ms, \
         source {})",
        v.text_hash,
        if cached { "read from the cache" } else { "ran" },
        phoecord_sigs::SOURCE
    ));
    if let Some(line) =
        crate::supported::mismatch_line(Some(&build), &crate::supported::Manifest::builtin())
    {
        log.log(&line);
    }
    let s = crate::structural::Structural { targets };
    for line in s.report() {
        log.log(&line);
    }
    let access = s.targets.clone();
    crate::structural::set_current(s, &build);
    patch_access(log, running.bias, &access);
    message_alerts(log, running.bias, &access);
    middle_paste(log, running.bias, &access);
    let (text_rva, text) = match running.code() {
        Ok(c) => c,
        Err(e) => {
            log.log(&format!("cannot read the client's code: {e}"));
            return Some(Report {
                version: v,
                detect_ms,
                ui: false,
                reason: Some("Linux: the client's code is not readable".into()),
            });
        }
    };
    let scan = crate::found::Scan {
        sigs: &[],
        text,
        text_rva,
        image_len: running.image_len(),
        structural: crate::structural::current(),
        build: &build,
    };
    let found = report_network(log, &scan);
    match launched.map(|l| l.mode) {
        Some(Mode::InProcess) => log.log(
            "in-process: not on Linux yet (the network detours read Win64 registers; their \
             System V entries are task 3.4.4): this launch's traffic does not pass PhoeCord; \
             start with --transport proxy",
        ),
        mode => {
            if mode == Some(Mode::Proxy) {
                log.log("network: the proxy runs the plugin chain for this launch");
            }
            // The proxy keeps the wire; the loader still learns from the dispatches (2.4.28).
            match &found {
                Some(_) if crate::hooks::skip::skipped("observer") => {
                    log.log("gateway observer: off (skipped)")
                }
                Some(found) => crate::worker::install_gateway_observer(log, found, running.bias),
                None => log.log("gateway observer: off (the code was not readable)"),
            }
        }
    }
    if let Some(range) = running.image_range() {
        crate::hooks::set_image(range.clone());
        // The element ID recorder waits for `phoecord theme elements record on`.
        let len = range.len();
        if !crate::hooks::skip::skipped("tweaks") {
            crate::worker::install_linux_tweaks(log, running.bias, range);
        }
        crate::hooks::element_ids::start(log, running.bias, len, v.file_version.clone());
        crate::hooks::element_rules::start(log, running.bias, len);
        crate::hooks::icon_pack::start(log, running.bias);
    }
    // AlwaysTrust's checks, each located on its own.
    if !crate::hooks::skip::skipped("behaviour") {
        crate::worker::install_behaviour_patches(log, &scan, running.bias);
    }
    let ui = install_ui(log, &scan, running.bias);
    Some(Report {
        version: v,
        detect_ms,
        ui,
        reason: (!ui).then(|| "Linux: no on-screen hook went in".to_string()),
    })
}

/// Whether `[phoenix] access_gate` is on (the default when there is no readable config).
fn access_gate_enabled() -> bool {
    use phoecord_transport::config::{Config, Paths};
    let paths = Paths::resolve();
    if !paths.config.is_file() {
        return true;
    }
    Config::load(&paths.config).map_or(true, |c| c.phoenix.access_gate)
}

/// Carries Linux Phoenix's sign-in path past the access screen, the same screen craciu25yt hit on
/// Arch (#906; this crate assumed until now that Linux had none, which that report showed wrong).
/// As on macOS (P.89), not Windows: there is no early hook from the constructor here, so both
/// reads are patched once the structural scan has their RVAs:
///
/// - `ClientAccessGate`'s read to [`phoecord_sigs::locate::X86_NO_GATE`] (`mov al, 2; ret`), so the
///   path always sees "no gate";
/// - `client_access::enforced` to [`phoecord_sigs::locate::X86_RETURN_FALSE`] (`xor eax, eax;
///   ret`), so what asks it takes a gated account past the screen for one with access. The
///   message alerts' hold has that read inlined and is [`message_alerts`]'s.
///
/// Both are whole-function overwrites, not detours: each reads no argument and its result is all
/// its caller sees, so a self-contained constant is a complete stand-in. The sign-in path re-reads
/// the gate on every render, so a patch landing after the first render still flips the screen.
/// `[phoenix] access_gate = false` leaves both as they are.
fn patch_access(log: &Logger, base: usize, targets: &phoecord_sigs::targets::Targets) {
    use phoecord_sigs::locate::{X86_NO_GATE, X86_RETURN_FALSE};
    if !access_gate_enabled() {
        return log.log("access_gate: left as it is ([phoenix] access_gate = false)");
    }
    patch_const(
        log,
        "access_gate",
        "no gate",
        base,
        &targets.access_gate,
        &X86_NO_GATE,
    );
    patch_const(
        log,
        "access_enforced",
        "not enforced",
        base,
        &targets.access_enforced,
        &X86_RETURN_FALSE,
    );
}

/// Lets message alerts through on an account the client holds them back for
/// (`hooks::message_alerts`, #1096), as on Windows. `[phoenix] access_gate = false` leaves the
/// client's answer; so does a build where the hold is not found.
#[cfg(target_arch = "x86_64")]
fn message_alerts(log: &Logger, base: usize, targets: &phoecord_sigs::targets::Targets) {
    use crate::hooks::message_alerts;
    if !access_gate_enabled() || crate::hooks::skip::skipped("message_alerts") {
        return log.log("message_alerts: left as they are (access_gate = false or PHOECORD_SKIP)");
    }
    let rva = match &targets.alert_hold {
        Ok(rva) => *rva,
        Err(e) => return log.log(&format!("message_alerts: off (not found: {e})")),
    };
    let installed = match crate::hook::global().lock() {
        // SAFETY: `base + rva` is the unique match of the structural locator in this image: the
        // access module's function in the client's table of "are alerts held?" functions.
        Ok(mut set) => set.install_new(|set| unsafe { message_alerts::prepare(set, base + rva) }),
        Err(_) => return log.log("message_alerts: off (hook set poisoned)"),
    };
    log.log(&match installed {
        Ok(()) => format!("message_alerts: hook in at rva {rva:#x}, held alerts are let through"),
        Err(e) => format!("message_alerts: off (rva {rva:#x}: {e})"),
    });
}

/// NoMiddleClickPaste (P.38), when the user switched it on: with `pasteScope = "always"`
/// `App::read_from_primary` is overwritten with a `None` (a whole-function stand-in like the
/// access gate's: it reads no argument but its return slot), so no middle click pastes; with
/// `"focus"` the rich-text press is detoured ([`crate::hooks::middle_paste`]). Read once, here.
fn middle_paste(log: &Logger, base: usize, targets: &phoecord_sigs::targets::Targets) {
    use crate::hooks::middle_paste::{self, ID, Plan};
    use phoecord_sigs::locate::middle_paste::X86_NO_PRIMARY;
    use phoecord_transport::config::{Config, Paths};
    let paths = Paths::resolve();
    if !paths.config.is_file() {
        return;
    }
    let config = match Config::load(&paths.config) {
        Ok(c) => c,
        Err(e) => {
            return log.log(&format!(
                "{ID}: off ({} not readable: {e:#})",
                paths.config.display()
            ));
        }
    };
    match middle_paste::plan_of(&config) {
        Plan::Off => {}
        Plan::Never => patch_const(
            log,
            &format!("{ID}: App::read_from_primary"),
            "None",
            base,
            &targets.read_from_primary,
            &X86_NO_PRIMARY,
        ),
        Plan::Unfocused => {
            let layout = match &targets.middle_press {
                Ok(p) => *p,
                Err(e) => return log.log(&format!("{ID}: off (the rich-text middle press: {e})")),
            };
            let Ok(mut set) = crate::hook::global().lock() else {
                return log.log(&format!("{ID}: off (hook set poisoned)"));
            };
            let before = set.len();
            let hook_log: crate::hooks::guard::LogFn =
                std::sync::Arc::new(|line: &str| Logger::from_env().log(line));
            // SAFETY: `layout` is what the structural locator found in this running image and
            // `base` is its load bias.
            let added = unsafe { middle_paste::prepare(&mut set, base, layout, hook_log) }
                .and_then(|()| set.install_all());
            match added {
                Ok(()) => log.log(&format!(
                    "{ID}: a middle click pastes only into a field that already had the focus \
                     (press hooked at rva {:#x}; focus +{:#x}, field +{:#x}, flag +{:#x})",
                    layout.press, layout.window_focus, layout.focus_handle, layout.armed
                )),
                Err(e) => {
                    let _ = set.roll_back(before);
                    log.log(&format!("{ID}: off (the press hook did not go in: {e})"));
                }
            }
        }
    }
}

/// Overwrites the function at `base + rva` with `bytes` (a self-contained small x86-64 function)
/// and reads it back so the log shows the patch landed, not only that the write returned `Ok` — a
/// mismatch (the page not writable after all) is the one silent failure.
fn patch_const(
    log: &Logger,
    name: &str,
    answer: &str,
    base: usize,
    rva: &Result<usize, String>,
    bytes: &[u8],
) {
    let rva = match rva {
        Ok(rva) => *rva,
        Err(e) => return log.log(&format!("{name}: off (not found: {e})")),
    };
    let at = base + rva;
    // SAFETY: `at` is the entry of the function the structural locator found in this image;
    // `bytes` is a self-contained `mov al, 2; ret`, `xor eax, eax; ret` or (NoMiddleClickPaste,
    // shorter than the 39-byte `App::read_from_primary` it replaces) `mov qword [rdi], -1; mov rax,
    // rdi; ret`, which reads no argument but its return slot and returns the value the function's
    // callers already expect, so overwriting the entry with it is a complete replacement of the
    // function; no other thread may be inside it meanwhile (`patch_code`'s own contract, enforced
    // by `while_suspended`).
    if let Err(e) = unsafe { super::detour::patch_code(at, at, bytes) } {
        return log.log(&format!("{name}: off (cannot patch rva {rva:#x}: {e:?})"));
    }
    let mut buf = [0u8; 16];
    let back = &mut buf[..bytes.len().min(16)];
    let verified = super::memory::ProcessMemory.read(at, back) && back == bytes;
    log.log(&format!(
        "{name}: read patched to \"{answer}\" (rva {rva:#x}{})",
        if verified {
            ""
        } else {
            ", but the entry does not read back as the patch"
        }
    ));
}

/// The on-screen hooks of Linux: the view wraps and the theme, prepared first and then installed
/// in one window with the other threads held. Whether any went in.
fn install_ui(log: &Logger, scan: &crate::found::Scan<'_>, base: usize) -> bool {
    let Ok(mut set) = crate::hook::global().lock() else {
        log.log("UI hooks: off (hook set poisoned)");
        return false;
    };
    let before = set.len();
    let mut views = crate::worker::prepare_linux_views(log, &mut set, scan, base);
    if !crate::hooks::skip::skipped("server_list")
        && crate::worker::rail_wanted()
        && crate::worker::rail_surface(&mut set, scan, base, log)
    {
        views.push("server_list");
    }
    // SAFETY: both locators and the frame scheduler describe this running ELF image.
    if unsafe { crate::hooks::reaction_nodes::prepare(log, &mut set, scan, base) } {
        views.push("reaction_nodes");
    }
    if voice_marks(log, &mut set, scan, base) {
        views.push("voice_user_row");
    }
    views.extend(voice_colours(log, &mut set, base));
    let theme = if crate::hooks::skip::skipped("theme") {
        None
    } else {
        crate::worker::prepare_linux_theme(log, &mut set, base)
    };
    let settings = if crate::hooks::skip::skipped("settings") {
        None
    } else {
        crate::worker::prepare_linux_settings(log, &mut set, scan, base)
    };
    let menus = if crate::hooks::skip::skipped("menus") {
        None
    } else {
        crate::worker::prepare_unix_menus(log, &mut set, scan, base)
    };
    // SAFETY: `scan` and `base` come from this process's running ELF image.
    let mentions =
        unsafe { crate::hooks::mention_avatars::prepare_configured(log, &mut set, scan, base) };
    if views.is_empty()
        && theme.is_none()
        && settings.is_none()
        && menus.is_none()
        && mentions.is_none()
    {
        // The panel stack's hooks may be prepared: none is live, so this cannot fail.
        let _ = set.roll_back(before);
        #[cfg(target_arch = "x86_64")]
        crate::worker::linux_panel_stack_installed(log, false);
        return false;
    }
    let started = Instant::now();
    let installed = set.install_all();
    let left = super::suspend::left_running();
    if !left.is_empty() {
        log.log(&format!(
            "hooks: {} thread(s) block the stop signal and ran on: {}",
            left.len(),
            left.join(", ")
        ));
    }
    match installed {
        Ok(()) => {
            log.log(&format!(
                "hooks: installed in {} ms with the other threads held",
                started.elapsed().as_millis()
            ));
            #[cfg(target_arch = "x86_64")]
            crate::worker::linux_panel_stack_installed(log, true);
            if let Some(m) = mentions {
                crate::hooks::mention_avatars::installed(log, m);
            }
            if !views.is_empty() {
                log.log(&format!("view wrap: on ({})", views.join(", ")));
                if views.contains(&"server_list") {
                    crate::hooks::server_row::installed(log);
                    crate::hooks::server_row::report(log);
                }
            }
            if views.contains(&"hover_bar") {
                crate::hooks::toolbar::activate();
            }
            #[cfg(target_arch = "x86_64")]
            crate::hooks::collapsible_ui::widths_installed();
            // A plugin may open a window only once the root view's render is wrapped.
            if views.contains(&crate::found::View::App.signature()) {
                crate::ui::modal::set_available(true);
            }
            // As on Windows: the rows now say what was deleted or edited and show translations,
            // so the plugins in this process stop writing them into the messages' text.
            // As on Windows: the row hands MessageLogger's red text and earlier versions to the
            // message's body only once a closure that draws it is wrapped; until then the red
            // went on a wrapper only, which a body the client had cached did not take.
            if crate::hooks::message_body::VIEWS
                .iter()
                .any(|view| views.contains(&view.signature()))
            {
                crate::hooks::message_body::set_on();
            }
            if views.contains(&crate::found::View::MessageRow.signature()) {
                // Linux runs the plugins in the proxy: the rows draw its MessageLogger's marks
                // (`logger.sub`), so the proxy stops writing the history into the messages'
                // text, as on Windows' proxy transport.
                if crate::worker::in_process().is_none()
                    && crate::hooks::message_row::rows_known()
                    && phoecord_transport::config::Config::load(
                        &phoecord_transport::config::Paths::resolve().config,
                    )
                    .is_ok_and(|cfg| cfg.is_enabled("message_logger"))
                {
                    crate::hooks::logger_marks::start();
                }
                if crate::worker::in_process().is_none()
                    && crate::hooks::message_row::rows_known()
                    && phoecord_transport::config::Config::load(
                        &phoecord_transport::config::Paths::resolve().config,
                    )
                    .is_ok_and(|cfg| cfg.is_enabled("translate"))
                {
                    crate::hooks::translations::start();
                }
                crate::ui::restart::message_rows_are_in();
                phoecord_plugins::message_logger::shared_marks().show_in_rows();
                phoecord_plugins::translate::shared_translations().show_in_rows();
                phoecord_plugins::message_link_embeds::shared_previews().show_in_rows();
                phoecord_plugins::message_link_embeds::shared_previews().redraw_with(|id| {
                    crate::hooks::row_ui::redraw_at(id, std::time::Instant::now());
                });
                crate::hooks::fake_pictures::start();
            }
            if views.contains(&crate::found::View::ComposerButtons.signature()) {
                crate::hooks::chat_bar::ROW_WRAPPED
                    .store(true, std::sync::atomic::Ordering::Release);
            }
            if let Some(t) = theme {
                crate::worker::start_linux_theme(log, t);
            }
            if let Some(names) = menus {
                log.log(&format!(
                    "context menu: hooked ({names}); plugin entries show there"
                ));
            }
            if let Some(s) = settings {
                log.log("settings page: hooked (render, title; the sidebar's list call next)");
                crate::worker::start_linux_settings(log, s);
            }
            true
        }
        Err(e) => {
            let _ = set.roll_back(before);
            log.log(&format!(
                "UI hooks: not installed ({e}); the client runs untouched"
            ));
            #[cfg(target_arch = "x86_64")]
            crate::worker::linux_panel_stack_installed(log, false);
            false
        }
    }
}

/// FakeDeafen's marks on your own voice row (P.98), prepared in `set`: wherever the row builder and
/// the flags in its record are found, whether the plugin is on or not, as it is switched on without
/// a restart.
fn voice_marks(
    log: &Logger,
    set: &mut crate::hook::HookSet,
    scan: &crate::found::Scan<'_>,
    base: usize,
) -> bool {
    use crate::hooks::{voice_mark, voice_user_row};
    if crate::hooks::skip::skipped("voice_mark") {
        return false;
    }
    let off = |why: &str| {
        log.log(&format!(
            "fake deafen: no marks on your own voice row ({why})"
        ));
        false
    };
    let (row, flags) = match voice_mark::locate(scan, base) {
        Ok(found) => found,
        Err(why) => return off(&why),
    };
    let out: crate::hooks::guard::LogFn =
        std::sync::Arc::new(|line: &str| Logger::from_env().log(line));
    // SAFETY: `row` is the unique match of the row builder's locator in this image, which checked
    // where its record keeps the user and that it takes no more than the hook passes on.
    if let Err(e) = unsafe { voice_user_row::install(set, row) } {
        return off(&e.to_string());
    }
    if !voice_user_row::add(Box::new(voice_mark::Marks::new(flags, out))) {
        return off("no room in the voice row's hook");
    }
    log.log(&format!(
        "fake deafen: marks on your own voice row prepared (mute +{:#x}, deafen +{:#x})",
        flags.self_mute, flags.self_deaf
    ));
    // Discord's new channel list makes its rows elsewhere, out of the same record.
    let list = match crate::structural::layouts().map(|l| &l.voice_list_row) {
        // SAFETY: the unique match of that function's locator in this image, which checked that it
        // takes what the hook passes on.
        Some(Ok(rva)) => {
            unsafe { voice_user_row::install_list(set, base + rva) }.map_err(|e| e.to_string())
        }
        miss => Err(miss
            .and_then(|m| m.as_ref().err())
            .map_or("no structural layouts", String::as_str)
            .to_owned()),
    };
    log.log(&match list {
        Ok(()) => "fake deafen: marks in the new channel list prepared".to_owned(),
        Err(why) => format!("fake deafen: no marks in the new channel list ({why})"),
    });
    true
}

/// RoleColorEverywhere's voice users (P.97), prepared in `set` when the user switched the plugin on
/// with `voiceUsers`, as on Windows: the classic channel list's rows and the new one's names, each
/// on its own. The names of those prepared.
fn voice_colours(log: &Logger, set: &mut crate::hook::HookSet, base: usize) -> Vec<&'static str> {
    use crate::hooks::{voice_name_view, voice_user_color};
    use phoecord_transport::config::{Config, Paths};
    let paths = Paths::resolve();
    let on = paths.config.is_file()
        && Config::load(&paths.config).is_ok_and(|cfg| {
            cfg.is_enabled("role_color_everywhere")
                && crate::worker::plugin_flag(&cfg, "role_color_everywhere", "voiceUsers", true)
        });
    if !on {
        return Vec::new();
    }
    if crate::hooks::skip::skipped("voice_colours") {
        log.log("role colours: no voice users (PHOECORD_SKIP)");
        return Vec::new();
    }
    let Some(targets) = crate::structural::current().map(|s| &s.targets) else {
        log.log("role colours: no voice users (no structural locators on this build)");
        return Vec::new();
    };
    let out: crate::hooks::guard::LogFn =
        std::sync::Arc::new(|line: &str| Logger::from_env().log(line));
    let mut on = Vec::new();
    let mut say = |id: &'static str, prepared: Result<(), String>| match prepared {
        Ok(()) => {
            log.log(&format!("{id}: prepared"));
            on.push(id);
        }
        Err(why) => log.log(&format!("{id}: off ({why})")),
    };
    let row = targets.voice_user_row.clone().and_then(|v| {
        // SAFETY: the row builder and its theme lookup are the matches of the structural locator
        // in this image, with the arguments and the palette offset it read.
        unsafe {
            voice_user_color::prepare(
                set,
                base + v.builder,
                base + v.theme,
                v.args,
                v.name_at,
                out.clone(),
            )
        }
        .map_err(|e| e.to_string())
    });
    say(voice_user_color::ID, row);
    let view = targets.voice_name_view.clone().and_then(|v| {
        // SAFETY: the render and its theme lookup are the matches of the structural locator in
        // this image, which checked the arguments, the ids and the palette offset there.
        unsafe {
            voice_name_view::prepare(set, base + v.render, base + v.theme, v.name_at, out.clone())
        }
        .map_err(|e| e.to_string())
    });
    say(voice_name_view::ID, view);
    on
}

/// Which network entry points this build has, as on Windows (`entry::report_network_plan`).
fn report_network(log: &Logger, scan: &crate::found::Scan<'_>) -> Option<crate::found::HookPlan> {
    let found = crate::found::HookPlan::locate(scan);
    for line in found.failures() {
        log.log(&line);
    }
    let plan = crate::plan::Plan::from_hooks(&found);
    for line in plan.report_network() {
        log.log(&line);
    }
    Some(found)
}

/// Retries in the background a few times, then gives up quietly: no proxy means a client started
/// without `phoecord launch`, which is fine.
fn report_to_proxy(log: &Logger, r: &Report) {
    let name = match pipe::current_pipe_name() {
        Ok(n) => n,
        Err(e) => return log.log(&format!("ipc: cannot name the socket: {e}")),
    };
    // MessageLogger reads a message deleted before PhoeCord saw it from Phoenix's own cache:
    // in this process (in-process launch) and, over the pipe, in the proxy.
    let store_dir =
        phoecord_transport::phoenix_store::data_dir_here().map(|d| d.display().to_string());
    if let Some(dir) = &store_dir {
        phoecord_transport::phoenix_store::set_data_dir(std::path::PathBuf::from(dir));
    }
    let msgs = [
        Msg::Hello {
            loader_version: env!("CARGO_PKG_VERSION").to_string(),
            client_version: r.version.file_version.clone(),
            text_hash: r.version.text_hash.clone(),
            pid: std::process::id(),
            detect_ms: r.detect_ms,
        },
        Msg::Status {
            ui: r.ui,
            reason: r.reason.clone(),
        },
        // Last: an older proxy drops the connection at a type it does not know.
        Msg::PhoenixStore {
            dir: store_dir.clone().unwrap_or_default(),
        },
    ];
    // For a proxy that comes later than the tries below, or is started anew (`report::Told`).
    crate::report::keep(&msgs);
    let mut last = None;
    for (i, delay) in ipc::CONNECT_DELAYS_MS.iter().enumerate() {
        std::thread::sleep(Duration::from_millis(*delay));
        match pipe::send_all(&name, &msgs) {
            Ok(()) => return log.log(&format!("ipc: reported to the proxy (attempt {})", i + 1)),
            Err(e) => last = Some(e),
        }
    }
    if let Some(e) = last {
        log.log(&format!(
            "ipc: no proxy reachable on {name} ({e}); giving up, the client runs without it"
        ));
    }
}
