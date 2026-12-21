//! Translate's button in the client's native message hover bar (P.96).
//!
//! The hover bar is a row of native buttons built by `build(state, row, animate)`; it appends
//! each button with `append(row, button)` and wraps the row with `wrap(content, opacity)`, which
//! gives the container the element id `"hover-bar"`. We detour `build` to capture the message id
//! from the row state and `wrap` to append a button built with the client's own button builder.
//! The button gets PhoeCord's own click listener ([`Clicks::attach`]), routed to Translate's
//! `translate` menu action; the row's floating button is hidden while this hook is installed.
//!
//! The locator ([`phoecord_sigs::locate::hover_bar`]) finds the functions and the message id
//! offset from the client's own call graph; nothing here is a fixed address.

#[cfg(windows)]
use super::abi::Memory;
use super::{
    ProcessMemory,
    click::{self, Clicks},
    element::SharedString,
};
use crate::hook::HookSet;
use crate::log::Logger;
use crate::ui::actions::Actions;
use phoecord_transport::config::{Config, Paths};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Instant;

/// The click keys of the hover bar's Translate buttons: [`click::ROUTED_KEYS`] and up, clear of
/// the other surfaces' bases.
pub const HOVER_BAR_KEYS: usize = click::ROUTED_KEYS + (16 << 20);

/// `fn(state, row, animate) -> Div`.
type Build = unsafe extern "C-unwind" fn(usize, usize, u8) -> usize;
/// `fn(content, opacity) -> Div`.
type Wrap = unsafe extern "C-unwind" fn(usize, f32) -> usize;
/// `fn(context, key, key_len, icon, label, action, ..) -> Div`.
type Button = unsafe extern "C-unwind" fn(
    usize,
    usize,
    usize,
    usize,
    *const SharedString,
    usize,
    usize,
    usize,
) -> usize;
/// `fn(row, child) -> row`.
type Append = unsafe extern "C-unwind" fn(usize, usize) -> usize;

struct State {
    build: Build,
    wrap: Wrap,
    button: Button,
    append: Append,
    message_id: usize,
    icon: usize,
    label: &'static str,
    clicks: Clicks,
}

static STATE: OnceLock<State> = OnceLock::new();
static ACTIONS: LazyLock<Mutex<Actions<u64>>> = LazyLock::new(|| Mutex::new(Actions::default()));
static LOGGED: AtomicBool = AtomicBool::new(false);
static LOGGED_ADDED: AtomicBool = AtomicBool::new(false);
static LOGGED_BUILD: AtomicBool = AtomicBool::new(false);
/// Offsets in the hover bar's state that hold the message id. The `build` function passes the
/// address of one of them to the button builder: 0x58 on Canary 2.0.101989, 0x38 on Stable
/// 2.0.101652. Only a plausible snowflake is accepted.
const STATE_MESSAGE: [usize; 2] = [0x58, 0x38];

static LOGGED_EMPTY: AtomicBool = AtomicBool::new(false);

/// What the hover bar builder saw, for the wrapper that runs inside it.
#[derive(Clone, Copy)]
struct Current {
    state: usize,
    row: usize,
    message: u64,
}

thread_local! {
    static CURRENT: std::cell::Cell<Option<Current>> = const { std::cell::Cell::new(None) };
}

struct Scope(Option<Current>);
impl Drop for Scope {
    fn drop(&mut self) {
        CURRENT.set(self.0.take());
    }
}

fn read_u64(addr: usize) -> Option<u64> {
    let mut buf = [0u8; 8];
    ProcessMemory
        .read(addr, &mut buf)
        .then(|| u64::from_le_bytes(buf))
}

fn read_usize(addr: usize) -> Option<usize> {
    read_u64(addr).map(|v| v as usize)
}

fn read_u8(addr: usize) -> Option<u8> {
    let mut buf = [0u8; 1];
    ProcessMemory.read(addr, &mut buf).then_some(buf[0])
}

/// The hover bar builder: records the message id for the wrapper and calls through.
unsafe extern "C-unwind" fn build_detour(state: usize, row: usize, animate: u8) -> usize {
    let target = STATE.get().expect("hover bar prepared before install");
    let current = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // The message id is the value at state+0x38 (the build stores its address in the button
        // builder's context; the native buttons read the id from there for their action). The
        // row's offset the locator reports is only a fallback: on 2.0.101652 it holds an
        // unrelated flag pair.
        let plausible = |v: u64| crate::ui::context_menu::plausible_snowflake(v);
        let message = STATE_MESSAGE
            .iter()
            .find_map(|&off| read_u64(state.checked_add(off)?).filter(|&v| plausible(v)))
            .or_else(|| read_u64(row.checked_add(target.message_id)?).filter(|&v| plausible(v)))?;
        Some(Current {
            state,
            row,
            message,
        })
    }))
    .ok()
    .flatten();
    if !LOGGED_BUILD.swap(true, Ordering::Relaxed) {
        let mut words = String::new();
        if current.is_none() {
            for off in (0..0x70).step_by(8) {
                if let Some(v) = read_u64(state.wrapping_add(off)) {
                    words.push_str(&format!(" +{off:#x}={v:#x}"));
                }
            }
        }
        Logger::from_env().log(&format!(
            "hover bar: builder first called (message {:?}){words}",
            current.map(|c| c.message)
        ));
    }
    let scope = Scope(CURRENT.replace(current));
    // SAFETY: the client's arguments, forwarded once.
    let result = unsafe { (target.build)(state, row, animate) };
    drop(scope);
    result
}

/// The wrapper: appends Translate's native button to the content row before the client wraps it.
unsafe extern "C-unwind" fn wrap_detour(content: usize, opacity: f32) -> usize {
    let target = STATE.get().expect("hover bar prepared before install");
    match CURRENT.with(|c| c.get()) {
        Some(current) => {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // SAFETY: the button is built and wired on the client's UI thread during this draw.
                if let Some(button) = unsafe { make_button(target, current) } {
                    // SAFETY: both are live `Div` handles from this draw.
                    unsafe { (target.append)(content, button) };
                }
            }));
        }
        None => {
            if !LOGGED_EMPTY.swap(true, Ordering::Relaxed) {
                Logger::from_env()
                    .log("hover bar: wrapped a bar with no message id read (button skipped)");
            }
        }
    }
    // SAFETY: the client's arguments, forwarded once.
    unsafe { (target.wrap)(content, opacity) }
}

/// Builds and wires Translate's button for `current`, or `None` when it should not show.
unsafe fn make_button(target: &State, current: Current) -> Option<usize> {
    let translations = phoecord_plugins::translate::shared_translations();
    if translations.get(current.message).is_some() {
        return None;
    }
    if !LOGGED_ADDED.swap(true, Ordering::Relaxed) {
        Logger::from_env().log(&format!(
            "hover bar: Translate button built for message {} (channel {:?})",
            current.message,
            translations.channel_of(current.message)
        ));
    }
    let key = ACTIONS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .key(&current.message);
    // The button builder reads the message id and the row's flag from the context the hover bar
    // builder passes: pointers to copies of those two values.
    let message_value = current.message;
    let flag = read_u8(current.state.checked_add(0x8a)?)
        .or_else(|| read_u8(current.state.checked_add(0x6a)?))?;
    let context = [
        current.state,
        current.row,
        (&message_value as *const u64) as usize,
        (&flag as *const u8) as usize,
    ];
    let label = SharedString::of(target.label);
    // SAFETY: the client's own button builder; `context` and `label` live for the call. The
    // stack arguments match the client's native hover-bar buttons (the first selects the action's
    // fields, the second is the button's flag: 1 on the native buttons).
    let button = unsafe {
        (target.button)(
            context.as_ptr() as usize,
            "translate".as_ptr() as usize,
            "translate".len(),
            target.icon,
            &label as *const SharedString,
            0,
            0,
            1,
        )
    };
    if button == 0 {
        if !LOGGED_EMPTY.swap(true, Ordering::Relaxed) {
            Logger::from_env().log(&format!(
                "hover bar: button builder returned none for message {}",
                current.message
            ));
        }
        return None;
    }
    // The button builder returns an `Arc<Div>`: the `Div` is at +0x10, and its pointer to the
    // `Interactivity` sits at the build's `div_interactivity_offset()` (`+0x8` on 2.0.101989;
    // the structural locator decodes it). `attach_to` checks the fresh id and listener list
    // before writing, so an unexpected layout leaves the button as it was.
    let id = crate::hooks::element::intern(&format!("phoenix-hover-translate-{key}"))
        .unwrap_or("phoenix-hover-translate");
    let div = button.wrapping_add(0x10);
    let div_off = crate::hooks::click::div_interactivity_offset();
    let inter = read_usize(div.wrapping_add(div_off)).filter(|&p| p >= 0x10000);
    // SAFETY: `inter` is the interactivity pointer the button `Div` carries (from this draw).
    let attached = inter.is_some_and(|inter| unsafe {
        target
            .clicks
            .attach_to(inter, id, HOVER_BAR_KEYS + key, true)
    });
    if !attached && !LOGGED.swap(true, Ordering::Relaxed) {
        let id_off = crate::hooks::click::element_id_at();
        let list_off = crate::hooks::click::CLICK_LISTENERS;
        let seen = inter.map(|p| {
            (
                read_u8(p.wrapping_add(id_off)),
                read_usize(p.wrapping_add(list_off)),
                read_usize(p.wrapping_add(list_off + 8)),
                read_usize(p.wrapping_add(list_off + 16)),
            )
        });
        Logger::from_env().log(&format!(
            "hover bar: Translate button has no click (interactivity {inter:?}, div offset {div_off:#x}, id/list {seen:?})"
        ));
    }
    Some(button)
}

/// Prepares the hover bar detours and routes their clicks. Whether they were prepared.
///
/// # Safety
/// `scan` and `base` must describe this running image before hook installation.
pub unsafe fn prepare(
    log: &Logger,
    set: &mut HookSet,
    scan: &crate::found::Scan<'_>,
    base: usize,
) -> bool {
    if super::skip::skipped("hover_bar") {
        return false;
    }
    let config = Config::load(&Paths::resolve().config).unwrap_or_default();
    if !config.is_enabled("translate") {
        return false;
    }
    // The native button hook crashes the client on 2.0.101989 right after the button is built
    // (SIGSEGV at 0x0 while painting): kept off until that is fixed, so the old floating button
    // stays on instead. `PHOECORD_HOVER_BAR=1` turns it back on for debugging.
    if std::env::var_os("PHOECORD_HOVER_BAR").is_none() {
        log.log("hover bar: off (native hover-bar button disabled; using the floating button)");
        return false;
    }
    let target = scan
        .structural
        .and_then(|s| s.targets.hover_bar.as_ref().ok());
    let Some(target) = target else {
        log.log("hover bar: off (no hover bar locator)");
        return false;
    };
    let lang = crate::ui::settings::language(&config);
    let label = crate::hooks::element::intern(
        &phoecord_i18n::Localizer::new(&lang).t("phoenix-translate-button"),
    )
    .unwrap_or("Translate");
    let before = set.len();
    let started = Instant::now();
    let mut try_prepare = || -> Result<State, String> {
        // SAFETY: each address is the structural locator's match in this image, and the detours
        // take the client's System V arguments.
        let build = unsafe {
            set.add(
                (base + target.build) as *const (),
                build_detour as Build as *const (),
            )
            .map_err(|e| e.to_string())?
        };
        let wrap = unsafe {
            set.add(
                (base + target.wrap) as *const (),
                wrap_detour as Wrap as *const (),
            )
            .map_err(|e| e.to_string())?
        };
        // The client's own `Div` interactivity getter and allocator, from the same structural
        // locator the settings page uses (`element_group`, `rust_alloc`).
        let clicks_found = scan.element_clicks().map_err(|e| e.to_string())?;
        let interactivity = base + clicks_found.target.interactivity_rva as usize;
        // SAFETY: the allocator is the client's own and `interactivity` is the located getter;
        // both are valid for the life of the process.
        let clicks =
            unsafe { Clicks::at(interactivity, base + clicks_found.target.alloc_rva as usize) };
        // SAFETY: each address is the client function the structural locator matched, with the
        // ABI the detours and calls above use.
        Ok(unsafe {
            State {
                build: std::mem::transmute::<usize, Build>(build.original() as usize),
                wrap: std::mem::transmute::<usize, Wrap>(wrap.original() as usize),
                button: std::mem::transmute::<usize, Button>(base + target.button),
                append: std::mem::transmute::<usize, Append>(base + target.append),
                message_id: target.message_id,
                icon: target.icon as usize,
                label,
                clicks,
            }
        })
    };
    match try_prepare().and_then(|s| STATE.set(s).map_err(|_| "already prepared".to_owned())) {
        Ok(()) => {
            let routed = click::route(HOVER_BAR_KEYS, |key, app| {
                let message = ACTIONS
                    .lock()
                    .ok()
                    .and_then(|actions| actions.get(key).copied());
                let Some(message) = message else {
                    return;
                };
                // The hover bar's draw is over: wake the row so Translate's "Translating…" is
                // drawn and its pulse keeps the frames coming until the result arrives (P.96).
                // SAFETY: a click runs on the UI thread with the client's own app.
                unsafe {
                    crate::hooks::row_ui::wake_row(
                        app,
                        message,
                        click::last_context().map(|(w, _)| w),
                        false,
                    );
                }
                let channel = phoecord_plugins::translate::shared_translations()
                    .channel_of(message)
                    .unwrap_or(0);
                let spawned = std::thread::Builder::new()
                    .name("phoecord-hover-translate".into())
                    .spawn(move || {
                        use crate::hooks::menu_sink::MenuSink as _;
                        let click = phoecord_transport::menu::MenuClick::Message {
                            channel_id: channel,
                            message_id: message,
                        };
                        crate::worker::LazyMenu.click("translate", "translate", click);
                    });
                if let Err(e) = spawned {
                    Logger::from_env().log(&format!("hover bar: no thread for Translate ({e})"));
                }
            });
            if !routed {
                log.log("hover bar: clicks not routed");
            }
            log.log(&format!(
                "hover bar: Translate button prepared for the native hover bar (build {:#x}, wrap {:#x}, button {:#x}, message id +{:#x}, icon {:#x}) in {} ms",
                base + target.build,
                base + target.wrap,
                base + target.button,
                target.message_id,
                target.icon,
                started.elapsed().as_millis()
            ));
            true
        }
        Err(e) => {
            let _ = set.roll_back(before);
            log.log(&format!("hover bar: off ({e})"));
            false
        }
    }
}
