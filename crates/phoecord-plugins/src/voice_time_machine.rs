//! VoiceTimeMachine: the last minutes of a call, saved when you ask (a Vencord userplugin).
//!
//! After VoiceTimeMachine by n3k4a-Edu (<https://github.com/n3k4a-Edu/VoiceTimeMachine>,
//! GPL-3.0-or-later, Copyright (c) 2026 N3K4A): what Discord plays is taken with Windows' process
//! loopback, kept in memory while you are in voice and written to a file on a key or a click.
//! The idea and the way of capture are its; the code is PhoeCord's own. Not here: your microphone,
//! a track for each person, the timeline, the chat, video, automatic files.
//!
//! **Who does what.** The capture runs in PhoeCord's own process, the proxy
//! (`phoecord_proxy::voice_replay`), not in Discord: sound of the client's process tree, everybody
//! and Discord's own sounds in one track. The proxy follows your voice state on the gateway
//! ([`place`]), starts and stops by [`keeper`]'s rules and fills a [`ring`] for each client. This
//! plugin is the switch, the settings, the notice and the saving: `/phoecord voicereplay`, or the
//! loader's button and hotkey, which arrive as the menu entry [`SAVE`].
//!
//! **The mark.** While sound is kept, the loader draws a red mark on the account panel, and no
//! setting hides it. The proxy captures only for a client whose loader has told it that it can
//! draw that mark, and stops when that connection ends.
//!
//! **What stays.** Nothing is written to disk before you save. The buffer goes a minute after you
//! left the call, at once when the plugin is switched off or Discord closes.
//!
//! `[plugins.voice_time_machine]`, off by default, Windows x64: `seconds` (120, 30 to 600),
//! `hotkey` (none), `showButton` (true), `folder` (empty: Downloads). All are live.

pub mod keeper;
pub mod place;
pub mod ring;

use crate::commands::{Kept, Subcommand, invocation, is_interaction, kept_answer};
use crate::outside::{self, Toast, ToastKind};
use phoecord_core::{
    Event, EventKind, Host, Manifest, MenuEntry, MenuKind, Modal, ModalButton, Plugin, UiEvent,
    Val, Verdict,
};
use ring::{Clip, Ring};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

pub const PLUGIN_ID: &str = "voice_time_machine";
/// How many seconds are kept.
pub const SECONDS: &str = "seconds";
pub const DEFAULT_SECONDS: u32 = 120;
pub const MIN_SECONDS: u32 = 30;
pub const MAX_SECONDS: u32 = 600;
/// The global hotkey, none by default.
pub const HOTKEY: &str = "hotkey";
/// Whether the button is on the account panel. Without it the mark is still there.
pub const SHOW_BUTTON: &str = "showButton";
/// Where files go; empty for the Downloads folder.
pub const FOLDER: &str = "folder";
/// The entry the loader's button and hotkey send. Of the menu of keys, which draws nothing.
pub const SAVE: &str = "save";

const SUB: &str = "voicereplay";
/// Kept once the notice was shown.
const TOLD: &str = "told";
const NOTICE: &str = "notice";

/// `seconds` as set, within its bounds.
pub fn seconds_of(set: Option<i64>) -> u32 {
    let set = set.unwrap_or(i64::from(DEFAULT_SECONDS));
    set.clamp(i64::from(MIN_SECONDS), i64::from(MAX_SECONDS)) as u32
}

/// The sound kept of one client.
pub struct Buffer {
    pub ring: Arc<Mutex<Ring>>,
    /// Why the last capture did not start or ended.
    error: Mutex<Option<String>>,
}

impl Buffer {
    pub fn set_error(&self, error: Option<String>) {
        *self.error.lock().unwrap_or_else(PoisonError::into_inner) = error;
    }

    pub fn ring(&self) -> MutexGuard<'_, Ring> {
        self.ring.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The clients whose loader draws the mark, by process, and whether the notice was shown.
#[derive(Default)]
pub struct Buffers {
    clients: Mutex<Vec<(Option<u32>, Arc<Buffer>)>>,
    told: AtomicBool,
}

/// Why nothing was saved.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Refused {
    /// Not where the plugin can work (not Windows, or no PhoeCord process beside Discord).
    Unsupported,
    /// No loader that draws the mark.
    NoMark,
    /// Nothing was kept: not in a call, or not for long enough.
    Empty,
    Failed(String),
}

impl Buffers {
    fn lock(&self) -> MutexGuard<'_, Vec<(Option<u32>, Arc<Buffer>)>> {
        self.clients.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A buffer for the client process `client`, there until the answer is dropped.
    pub fn open(self: &Arc<Buffers>, client: Option<u32>, seconds: u32) -> Open {
        let buffer = Arc::new(Buffer {
            ring: Arc::new(Mutex::new(Ring::new(seconds))),
            error: Mutex::default(),
        });
        self.lock().push((client, buffer.clone()));
        Open {
            buffers: self.clone(),
            buffer,
        }
    }

    /// Whether the user has been told what the plugin does: nothing is captured before.
    pub fn told(&self) -> bool {
        self.told.load(Ordering::Acquire)
    }

    /// What is kept of `client`; of the only client when it is not known which one asks.
    fn clip(&self, client: Option<u32>) -> Result<Clip, Refused> {
        let buffer = {
            let clients = self.lock();
            let own = clients.iter().rev().find(|(of, _)| *of == client);
            let alone = (client.is_none() && clients.len() == 1).then(|| &clients[0]);
            own.or(alone).map(|(_, b)| b.clone())
        }
        .ok_or(Refused::NoMark)?;
        let clip = buffer.ring().clip().map_err(Refused::Failed)?;
        clip.ok_or_else(|| {
            let error = buffer.error.lock().unwrap_or_else(PoisonError::into_inner);
            error.clone().map_or(Refused::Empty, Refused::Failed)
        })
    }
}

/// A client's place in [`Buffers`].
pub struct Open {
    buffers: Arc<Buffers>,
    pub buffer: Arc<Buffer>,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.buffers
            .lock()
            .retain(|(_, b)| !Arc::ptr_eq(b, &self.buffer));
    }
}

/// What the proxy fills and the plugin saves from.
pub fn shared_buffers() -> Arc<Buffers> {
    static SHARED: OnceLock<Arc<Buffers>> = OnceLock::new();
    SHARED.get_or_init(Arc::default).clone()
}

/// Which client's process the event being handled is of; set by the process that captures.
pub type ClientOf = fn() -> Option<u32>;
static CLIENT_OF: OnceLock<ClientOf> = OnceLock::new();

/// This process captures. The first one set stays.
pub fn set_capturing(client_of: ClientOf) {
    let _ = CLIENT_OF.set(client_of);
}

pub struct VoiceTimeMachine {
    manifest: Manifest,
    kept: Kept,
    buffers: Arc<Buffers>,
    client_of: fn() -> Option<ClientOf>,
    save: outside::FileSaver,
}

impl VoiceTimeMachine {
    pub fn new() -> VoiceTimeMachine {
        VoiceTimeMachine::with(
            shared_buffers(),
            || CLIENT_OF.get().copied(),
            outside::save_file,
        )
    }

    fn with(
        buffers: Arc<Buffers>,
        client_of: fn() -> Option<ClientOf>,
        save: outside::FileSaver,
    ) -> VoiceTimeMachine {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "VoiceTimeMachine",
            env!("CARGO_PKG_VERSION"),
            "Keep the last minutes of a call in memory and save them when you ask",
        );
        m.layers = vec![phoecord_core::Layer::Ui];
        m.authors = vec!["n3k4a-Edu".into()];
        m.menu = vec![MenuEntry::new(SAVE, "vtm-save").in_menu(MenuKind::Shortcut)];
        VoiceTimeMachine {
            manifest: m,
            kept: Kept::default(),
            buffers,
            client_of,
            save,
        }
    }

    /// `/phoecord voicereplay`.
    pub fn command(&self) -> Box<dyn Subcommand> {
        kept_answer(
            PLUGIN_ID,
            SUB,
            "Save the last minutes of the call to a file",
            &self.kept,
        )
        .boxed()
    }

    /// Writes what is kept to a file; what to tell the user, and whether it worked.
    fn save(&self, host: &mut dyn Host) -> (bool, String) {
        let text = |key: &str| {
            host.setting(key)
                .as_ref()
                .and_then(Val::as_str)
                .map(str::to_owned)
        };
        let folder = text(FOLDER).unwrap_or_default();
        let saved = (self.client_of)()
            .ok_or(Refused::Unsupported)
            .and_then(|client_of| self.buffers.clip(client_of()))
            .and_then(|clip| {
                let name = file_name(crate::rmcord::now_ms());
                (self.save)(folder.trim(), &name, &clip.ogg)
                    .map(|path| (path, clip.length))
                    .map_err(|e| Refused::Failed(e.to_string()))
            });
        match saved {
            Ok((path, length)) => {
                // The file's own name: another of the same second has a number.
                let name = path.rsplit(['/', '\\']).next().unwrap_or(&path);
                let length = clock(length);
                host.log(&format!("{PLUGIN_ID}: saved {length}"));
                (
                    true,
                    host.t("vtm-saved", &[("file", name), ("length", &length)]),
                )
            }
            Err(why) => {
                host.log(&format!("{PLUGIN_ID}: not saved: {why:?}"));
                let said = match &why {
                    Refused::Unsupported => host.t("vtm-unsupported", &[]),
                    Refused::NoMark => host.t("vtm-no-mark", &[]),
                    Refused::Empty => host.t("vtm-empty", &[]),
                    Refused::Failed(e) => host.t("vtm-failed", &[("error", e)]),
                };
                (false, said)
            }
        }
    }

    /// Says once, before the first capture, what the plugin does.
    fn tell(&self, host: &mut dyn Host) {
        if host.kv_get(TOLD).as_ref().and_then(Val::as_bool) != Some(true) {
            let title = host.t("vtm-title", &[]);
            let text = host.t("vtm-notice", &[]);
            let window = Modal::new(NOTICE, title.clone())
                .text(text.clone())
                .button(ModalButton::new("ok", host.t("vtm-ok", &[])));
            if host.open_modal(window).is_err() {
                host.notify(&title, &text);
            }
            host.kv_set(TOLD, Val::Bool(true));
        }
        self.buffers.told.store(true, Ordering::Release);
    }
}

impl Default for VoiceTimeMachine {
    fn default() -> Self {
        Self::new()
    }
}

/// `VoiceTimeMachine 2026-12-25 14-03-22.ogg`, in local time.
fn file_name(now_ms: i64) -> String {
    let at = crate::export_messages::local_time(now_ms).replace(':', "-");
    format!("VoiceTimeMachine {at}.ogg")
}

/// `m:ss`.
fn clock(length: Duration) -> String {
    let secs = length.as_secs();
    format!("{}:{:02}", secs / 60, secs % 60)
}

impl Plugin for VoiceTimeMachine {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        match event {
            EventKind::RestRequest { method, route } => is_interaction(method, route),
            EventKind::Ui { name } => *name == "shortcut_action",
            // Whatever comes first: the notice waits for nothing else.
            EventKind::Dispatch { .. } => !self.buffers.told() && (self.client_of)().is_some(),
            _ => false,
        }
    }

    /// The proxy reads your voice state from the decoded gateway.
    fn wants_gateway(&self) -> bool {
        true
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        match event {
            Event::Dispatch { .. } if !self.buffers.told() => self.tell(host),
            Event::Ui(UiEvent::ShortcutAction { entry: SAVE, .. }) => {
                let (saved, text) = self.save(host);
                let toast = Toast {
                    kind: if saved {
                        ToastKind::Success
                    } else {
                        ToastKind::Critical
                    },
                    text,
                    title: host.t("vtm-title", &[]),
                };
                outside::toast_or_notify(host, &toast);
            }
            Event::RestRequest {
                method,
                route,
                body: Some(body),
            } if is_interaction(method, route) => {
                if invocation(body).is_some_and(|i| i.sub == SUB) {
                    let (_, answer) = self.save(host);
                    *self.kept.lock() = Some(answer);
                }
            }
            _ => {}
        }
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Rec, j};
    use std::io;

    fn saver(folder: &str, name: &str, data: &[u8]) -> io::Result<String> {
        assert!(data.starts_with(b"OggS"));
        match folder {
            "full" => Err(io::ErrorKind::StorageFull.into()),
            _ => Ok(format!("{folder}\\{name}")),
        }
    }

    fn plugin() -> (VoiceTimeMachine, Arc<Buffers>) {
        let buffers = Arc::<Buffers>::default();
        let p = VoiceTimeMachine::with(buffers.clone(), || Some(|| Some(10)), saver);
        (p, buffers)
    }

    fn fill(open: &Open, seconds: usize) {
        let mut ring = open.buffer.ring();
        (0..seconds * 50).for_each(|_| ring.push(&[0xF8, 1, 2]));
    }

    fn press(p: &VoiceTimeMachine, h: &mut Rec) -> String {
        p.on_event(
            h,
            Event::Ui(UiEvent::ShortcutAction {
                entry: SAVE,
                channel_id: None,
            }),
        );
        h.notes.pop().expect("a toast").1
    }

    #[test]
    fn seconds_stay_within_their_bounds() {
        assert_eq!(seconds_of(None), 120);
        assert_eq!(seconds_of(Some(45)), 45);
        assert_eq!(seconds_of(Some(-3)), 30);
        assert_eq!(seconds_of(Some(i64::MAX)), 600);
    }

    #[test]
    fn a_press_saves_and_says_the_name_and_the_length() {
        let (p, buffers) = plugin();
        let mut h = Rec::default();
        let open = buffers.open(Some(10), 120);
        fill(&open, 200);
        h.settings
            .insert(FOLDER.into(), Val::Str(" D:\\calls ".into()));
        let said = press(&p, &mut h);
        assert!(said.contains("VoiceTimeMachine 20"), "{said}");
        assert!(said.contains(".ogg") && said.contains("2:00"), "{said}");
        assert!(!said.contains("calls"), "the name alone: {said}");
    }

    #[test]
    fn a_press_with_nothing_to_save_says_why() {
        let (p, buffers) = plugin();
        let mut h = Rec::default();
        let no_mark = press(&p, &mut h);
        let other = buffers.open(Some(11), 120);
        fill(&other, 5);
        assert_eq!(press(&p, &mut h), no_mark, "another client's is not saved");
        let open = buffers.open(Some(10), 120);
        let empty = press(&p, &mut h);
        assert_ne!(empty, no_mark);
        open.buffer.set_error(Some("0x80070490".into()));
        assert!(press(&p, &mut h).contains("0x80070490"));
        fill(&open, 5);
        h.settings.insert(FOLDER.into(), Val::Str("full".into()));
        assert_ne!(press(&p, &mut h), empty);
        drop(open);
        assert_eq!(press(&p, &mut h), no_mark, "Discord closed");
        let elsewhere = VoiceTimeMachine::with(buffers, || None, saver);
        assert_ne!(press(&elsewhere, &mut h), no_mark);
    }

    #[test]
    fn the_notice_is_shown_once_and_before_anything_is_captured() {
        let (p, buffers) = plugin();
        let mut h = Rec::default();
        let any = EventKind::Dispatch {
            name: "TYPING_START",
        };
        let send = |p: &VoiceTimeMachine, h: &mut Rec| {
            p.on_event(
                h,
                Event::Dispatch {
                    name: "TYPING_START",
                    payload: &mut j(r#"{"op":0,"t":"TYPING_START","d":{}}"#),
                    extra: &mut Vec::new(),
                },
            );
        };
        assert!(p.wants(&any) && !buffers.told());
        send(&p, &mut h);
        assert_eq!(h.notes.len(), 1);
        assert!(!p.wants(&any) && buffers.told());
        // The next start reads that it was shown.
        let (p, buffers) = plugin();
        send(&p, &mut h);
        assert_eq!(h.notes.len(), 1);
        assert!(buffers.told());
        // Where nothing is captured there is nothing to tell.
        let elsewhere = VoiceTimeMachine::with(Arc::default(), || None, saver);
        assert!(!elsewhere.wants(&any));
    }

    #[test]
    fn the_command_answers_with_the_file() {
        let (p, buffers) = plugin();
        let open = buffers.open(Some(10), 120);
        fill(&open, 61);
        let mut h = Rec::default();
        let mut body = j(
            r#"{"type":2,"channel_id":"5","data":{"name":"phoecord","options":[{"type":1,"name":"voicereplay"}]}}"#,
        );
        p.on_event(
            &mut h,
            Event::RestRequest {
                method: "POST",
                route: "/interactions",
                body: Some(&mut body),
            },
        );
        let answer = p.kept.lock().clone().expect("an answer");
        assert!(answer.contains("1:00"), "{answer}");
        assert!(h.notes.is_empty());
    }

    #[test]
    fn a_files_name_has_no_character_windows_refuses() {
        let name = file_name(1_798_207_402_000);
        assert!(name.starts_with("VoiceTimeMachine 2026-12-2"), "{name}");
        assert!(!name.contains(':') && name.ends_with(".ogg"));
        assert_eq!(name.len(), "VoiceTimeMachine 2026-12-25 14-03-22.ogg".len());
    }
}
