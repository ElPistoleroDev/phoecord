//! What the user sees of a safe start in Discord ([`crate::safe_mode`]): a window that says what
//! happened with a button for each [`Choice`], the same as a card on PhoeCord's pages until one
//! is picked ([`notice`]), and what a choice does here.
//!
//! PhoeCord's own window offers the choices too and writes them into the client's file; [`start`]'s
//! thread sees that and does the same.

use crate::log::Logger;
use crate::safe_mode::{self, Choice, Safe, State, Why};
use crate::ui::modal::{Outgoing, SharedSink};
use crate::ui::system::{Desktop, System as _};
use phoecord_core::modal::ButtonTone;
use phoecord_core::{Modal, ModalButton, ModalItem};
use phoecord_i18n::{Args, Localizer};
use phoecord_transport::config::{Config, Paths, hold_plugins};
use phoecord_transport::modal::ModalSink as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Who the window belongs to: not a plugin, so what the user does with it comes to [`own`].
const OWNER: &str = "phoecord.safe_mode";
/// The window's id.
const WINDOW: &str = "safe-mode";
/// How often the client's file is looked at.
const POLL: Duration = Duration::from_millis(500);
/// How long the window has to be possible. Then the system's notification says it.
const NO_WINDOW: Duration = Duration::from_secs(60);

/// The buttons in their order, with their strings and tones.
pub const CHOICES: [(Choice, &str, ButtonTone); 3] = [
    (Choice::BackOn, "phoenix-safe-back-on", ButtonTone::Primary),
    (Choice::KeepOff, "phoenix-safe-keep-off", ButtonTone::Plain),
    (Choice::Never, "phoenix-safe-never", ButtonTone::Plain),
];

/// The notice of a safe start that waits for the user, in their words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub lines: Vec<String>,
    pub buttons: Vec<(Choice, String, ButtonTone)>,
}

/// The words for `safe`. `name` gives a plugin's name by its id.
pub fn words(safe: &Safe, tr: &Localizer, name: impl Fn(&str) -> String) -> Notice {
    let mut lines = vec![tr.t(match safe.why {
        Why::Failed => "phoenix-safe-failed",
        Why::Asked => "phoenix-safe-asked",
    })];
    if let Some(id) = &safe.suspect {
        let mut args = Args::new();
        args.set("plugin", name(id));
        lines.push(tr.t_args("phoenix-safe-suspect", &args));
    }
    lines.push(tr.t("phoenix-safe-hint"));
    Notice {
        title: tr.t("phoenix-safe-title"),
        lines,
        buttons: CHOICES
            .iter()
            .map(|(choice, key, tone)| (*choice, tr.t(key), *tone))
            .collect(),
    }
}

/// The name of plugin `id`; the id itself of one that is not built in.
pub fn plugin_name(id: &str) -> String {
    let built_in = phoecord_plugins::builtin();
    let mut manifests = built_in.iter().map(|p| p.manifest());
    manifests
        .find(|m| m.id == id)
        .map_or_else(|| id.to_string(), |m| m.name.clone())
}

fn window(notice: &Notice) -> Modal {
    let mut lines = notice.lines.iter();
    let mut modal = Modal::new(WINDOW, &notice.title);
    // The last line is the small print.
    let small = lines.next_back();
    for line in lines {
        modal = modal.text(line.clone());
    }
    if let Some(line) = small {
        modal.body.push(ModalItem::Muted(line.clone()));
    }
    for (choice, label, tone) in &notice.buttons {
        modal = modal.button(ModalButton::new(id_of(*choice), label).tone(*tone));
    }
    modal
}

fn id_of(choice: Choice) -> &'static str {
    match choice {
        Choice::BackOn => "back-on",
        Choice::KeepOff => "keep-off",
        Choice::Never => "never",
    }
}

fn choice_of(action: &str) -> Option<Choice> {
    let mut choices = CHOICES.iter().map(|(c, ..)| *c);
    choices.find(|c| id_of(*c) == action)
}

/// The safe start this client runs in, until the user picked something.
static SAFE: Mutex<Option<Safe>> = Mutex::new(None);
/// A choice was carried out: the second of two clicks, or the file's echo of the first, does
/// nothing.
static DONE: AtomicBool = AtomicBool::new(false);

fn strings(paths: &Paths) -> Localizer {
    let config = Config::load(&paths.config).unwrap_or_default();
    Localizer::new(&crate::ui::settings::language(&config))
}

/// The card of PhoeCord's pages; `None` in a normal start and once the user picked.
pub fn notice(tr: &Localizer) -> Option<Notice> {
    let safe = SAFE.lock().unwrap_or_else(PoisonError::into_inner).clone();
    safe.map(|safe| words(&safe, tr, plugin_name))
}

/// Tells the user about a safe start; nothing in any other. Called once by the loader's worker.
pub fn start(log: &Logger) {
    let Some(client) = safe_mode::client() else {
        return;
    };
    let paths = Paths::resolve();
    let file = safe_mode::path(&paths.data, client);
    let Some(safe) = State::load(&file).safe else {
        log.log(&format!(
            "safe mode: every plugin is off for this start ({} does not say why)",
            file.display()
        ));
        return;
    };
    log.log(&format!(
        "safe mode: every plugin is off for this start ({:?}; new since the last good start: {})",
        safe.why,
        safe.suspect.as_deref().unwrap_or("no single plugin")
    ));
    *SAFE.lock().unwrap_or_else(PoisonError::into_inner) = Some(safe.clone());
    let spawned = std::thread::Builder::new()
        .name("phoecord-safe-mode".into())
        .spawn(move || tell_and_follow(&paths, &file, &safe));
    if let Err(e) = spawned {
        log.log(&format!("safe mode: the user is not told ({e})"));
    }
}

fn tell_and_follow(paths: &Paths, file: &Path, safe: &Safe) {
    let notice = words(safe, &strings(paths), plugin_name);
    let started = Instant::now();
    let mut told = false;
    while !DONE.load(Ordering::Acquire) {
        if !told {
            told = SharedSink.open(OWNER, window(&notice)).is_ok();
            if !told && started.elapsed() >= NO_WINDOW {
                told = true;
                Logger::from_env()
                    .log("safe mode: no window can be shown in Discord; told by a notification");
                phoecord_transport::host::desktop_notify(&notice.title, &notice.lines.join(" "));
            }
        }
        // Picked in PhoeCord's own window.
        if let Some(now) = State::load(file).safe
            && now.at == safe.at
            && let Some(choice) = now.choice
        {
            act(choice, paths);
            return;
        }
        std::thread::sleep(POLL);
    }
}

/// Takes what the user did with the safe start's window out of `said`; the rest is for plugins.
pub fn own(said: Vec<Outgoing>) -> Vec<Outgoing> {
    let (mine, rest): (Vec<_>, Vec<_>) = said.into_iter().partition(|o| o.plugin() == OWNER);
    for one in mine {
        if let Outgoing::Action { action, .. } = one
            && let Some(choice) = choice_of(&action)
        {
            pick(choice);
        }
    }
    rest
}

/// The user picked `choice` in Discord. The work is done off the client's UI thread.
pub fn pick(choice: Choice) {
    let Some(client) = safe_mode::client() else {
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("phoecord-safe-choice".into())
        .spawn(move || {
            let paths = Paths::resolve();
            match safe_mode::choose(&paths.data, &paths.config, client, choice) {
                Ok(_) => act(choice, &paths),
                Err(e) => failed(&paths, &e),
            }
        });
    if let Err(e) = spawned {
        Logger::from_env().log(&format!("safe mode: the choice is not carried out ({e})"));
    }
}

/// Does what `choice` means for this client; it is in the files already.
fn act(choice: Choice, paths: &Paths) {
    if DONE.swap(true, Ordering::AcqRel) {
        return;
    }
    Logger::from_env().log(&format!("safe mode: the user picked {}", id_of(choice)));
    if choice.restarts() {
        // Returns only when it failed.
        if let Err(e) = Desktop.restart_client() {
            DONE.store(false, Ordering::Release);
            failed(paths, &format!("{e:?}"));
        }
        return;
    }
    *SAFE.lock().unwrap_or_else(PoisonError::into_inner) = None;
    SharedSink.close(OWNER, WINDOW);
    // Every plugin is off in the file now: from here on the switches mean what they say.
    hold_plugins(false);
    if let (Some(engine), Ok(config)) = (crate::start::engine(), Config::load(&paths.config)) {
        engine.apply(config);
    }
    let tr = strings(paths);
    toast(
        &tr.t("phoenix-safe-kept-title"),
        &tr.t("phoenix-safe-kept-body"),
    );
}

fn failed(paths: &Paths, why: &str) {
    Logger::from_env().log(&format!("safe mode: the choice is not carried out ({why})"));
    toast(&strings(paths).t("phoenix-safe-error"), why);
}

fn toast(title: &str, body: &str) {
    crate::hooks::overlay::shared()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .toast(title, body);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn safe(why: Why, suspect: Option<&str>) -> Safe {
        Safe {
            at: 1,
            why,
            suspect: suspect.map(str::to_string),
            watcher: 1,
            choice: None,
        }
    }

    #[test]
    fn the_window_says_what_happened_and_names_the_new_plugin() {
        for lang in ["en", "ru", "pl", "es", "tr"] {
            let tr = Localizer::new(lang);
            let notice = words(&safe(Why::Failed, Some("clear_urls")), &tr, plugin_name);
            assert_eq!(notice.lines.len(), 3);
            assert!(notice.lines[1].contains("ClearURLs"), "{lang}: {notice:?}");
            let modal = window(&notice);
            assert!(modal.check().is_ok());
            assert!(matches!(modal.body.last(), Some(ModalItem::Muted(_))));
            let picked: Vec<_> = modal.buttons.iter().map(|b| choice_of(&b.id)).collect();
            assert_eq!(
                picked,
                [Choice::BackOn, Choice::KeepOff, Choice::Never].map(Some)
            );
            let asked = words(&safe(Why::Asked, None), &tr, plugin_name);
            assert_eq!(asked.lines.len(), 2);
            assert_ne!(asked.lines[0], notice.lines[0]);
        }
    }

    #[test]
    fn a_package_is_named_by_its_id() {
        assert_eq!(plugin_name("hello_wasm"), "hello_wasm");
    }

    #[test]
    fn only_its_own_windows_events_are_taken() {
        let said = |plugin: &str| Outgoing::Action {
            plugin: plugin.into(),
            modal: WINDOW.into(),
            action: "keep-off".into(),
        };
        // No safe start in this process: the click does nothing, and no plugin hears of it.
        assert_eq!(own(vec![said(OWNER), said("raw")]), [said("raw")]);
        assert_eq!(notice(&Localizer::new("en")), None);
    }
}
