//! VoiceMessages: send an audio file as a voice message (Vencord: VoiceMessages), data part.
//!
//! Ported from Vencord `src/plugins/voiceMessages/index.tsx` (GPL-3.0-or-later, Copyright (c)
//! 2023 Vendicated and contributors; authors Ven, Vap, Nickyux). Vencord records (or takes) an
//! Ogg Opus file, works out its duration and a waveform (at most 256 bins, base64), uploads it as
//! `voice-message.ogg` and posts a message with flag `1 << 13` (`IS_VOICE_MESSAGE`) and the
//! attachment's `waveform` and `duration_secs`.
//!
//! **Recording (P.14).** `/phoecord voicemessage` with no link opens a PhoeCord window for the
//! channel it was typed in: Record, then Stop (the time recorded is shown while it records), then
//! Send, Record again or Cancel. The microphone is a lent one ([`set_microphone`]: the default
//! input device, mono at [`RATE`]); the plugin encodes the take as Ogg Opus with `opus-pure`
//! (pure Rust, BSD-3-Clause; speech settings, [`BITRATE`]) and, like Vencord, works out the
//! waveform from the recorded samples: the root mean square of each bin. A take stops by itself
//! at [`MAX_MS`]. Escape, a click outside the window or signing out of the account it was opened
//! as throws the take away; switched off, the microphone stops by itself. On a proxy launch the
//! plugin runs in `phoecord.exe`, which has a microphone of the same kind; the loader tells it the
//! channel on screen (`channel.shown`). Without a microphone (Linux, macOS) the command says so.
//!
//! **The button.** With `showButton` (off by default) the chat bar has a microphone that opens
//! the same window for the channel on screen, which the loader tells ([`set_shown_channel`]); a
//! window opened this way names that channel. Where nothing can record ([`can_record`]: Linux and
//! macOS) the loader leaves the button out. While it records the window shows a red mark,
//! the time and the level of the last seconds, and the button is lit ([`recording`]). A take can
//! be listened to before it is sent. A recording also ends when another channel is shown: the
//! take stays, and still goes to the channel it was started for, as the window then says. One that
//! could not be sent stays in the window too.
//!
//! The microphone is the setting `microphone` (its name or a part of it), also picked in the
//! window; empty, or one that is not there: the system's default.
//!
//! **A file.** `/phoecord voicemessage url:<link to an .ogg>` loads an Ogg Opus file from Discord's own hosts
//! (`cdn.discordapp.com`, `media.discordapp.net`, the only ones `Host::fetch` may reach, for
//! example a file you uploaded before), and sends it with `Host::rest_files` as a voice message
//! to the channel the command was typed in.
//!
//! The duration comes from the Ogg pages (last granule position minus the Opus pre-skip, at
//! 48 kHz). Vencord's waveform needs the decoded audio; here each bin is the Opus bytes per
//! millisecond of its packets (louder parts take more bytes at a variable bitrate), with
//! Vencord's bin count and normalization. That is an approximation of the shape, not the RMS.

use crate::commands::{Kept, Subcommand, invocation, is_interaction, kept_answer};
use phoecord_core::plugin::{FilePart, HostResponse, TIMER_EVENT};
use phoecord_core::{
    ButtonTone, CloseReason, Event, EventKind, Host, Manifest, MenuEntry, MenuKind, Modal,
    ModalButton, ModalItem, Plugin, UiEvent, Val, Verdict,
};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

pub const PLUGIN_ID: &str = "voice_messages";
const SUB: &str = "voicemessage";
const CDN: &str = "cdn.discordapp.com";
const MEDIA: &str = "media.discordapp.net";
/// Message flag `IS_VOICE_MESSAGE`.
const VOICE_MESSAGE: i64 = 1 << 13;
const FILENAME: &str = "voice-message.ogg";
/// The rate the microphone records at and the take is encoded at (Opus' super-wideband).
pub const RATE: u32 = 24_000;
/// The encoder's bitrate, in bits per second.
pub const BITRATE: i32 = 32_000;
/// The longest take, in milliseconds (Vencord has no limit; this one bounds the memory).
pub const MAX_MS: u64 = 10 * 60 * 1000;
/// The recording window's id.
pub const WINDOW: &str = "record";
/// The timer that shows the time recorded.
const TICK: &str = "tick";
/// Its pace while something is recorded or played, and while the window only waits.
const TICK_MS: u64 = 500;
const IDLE_MS: u64 = 1000;
/// The chat bar button.
pub const BUTTON: &str = "record";
/// The setting that names the microphone.
const MICROPHONE_KEY: &str = "microphone";
/// The window's lines that pick a microphone: this and its number, 0 for the system's default.
const PICK: &str = "microphone:";
/// The most microphones listed.
const MAX_LISTED: usize = 12;
/// The bars of the level and of a finished take: the recording window has room for 30 on a line.
pub const BARS: usize = 28;

/// The microphone the process that runs the plugin lends it (Windows: the loader, or `phoecord.exe`
/// on a proxy launch), and the output a take is listened to on. It stops by itself when the plugin no longer runs (which hears
/// nothing then, not even its timer) and a little after [`MAX_MS`], whatever the plugin does.
pub trait Microphone: Send + Sync {
    /// Start recording from the input device `device` ([`device_at`] finds it; empty or not
    /// there: the default one), mono at [`RATE`]; `Err` says why not.
    fn start(&self, device: &str) -> Result<(), String>;
    /// How much has been recorded since [`Microphone::start`], in milliseconds.
    fn recorded_ms(&self) -> u64;
    /// Stop, and give what was recorded: samples from -1 to 1 at [`RATE`]. Nothing recording:
    /// nothing.
    fn stop(&self) -> Vec<f32>;
    /// Whether it still records: a take may have ended by itself.
    fn is_recording(&self) -> bool {
        true
    }
    /// The names of the input devices there are now.
    fn devices(&self) -> Vec<String> {
        Vec::new()
    }
    /// How loud the last tenths of a second were (root mean square), oldest first, at most
    /// [`BARS`].
    fn levels(&self) -> Vec<f32> {
        Vec::new()
    }
    /// Play `samples` (as [`Microphone::stop`] gave them) once, instead of what plays now.
    fn play(&self, samples: Arc<Vec<f32>>) -> Result<(), String> {
        let _ = samples;
        Err("nothing to play it on".into())
    }
    /// How far [`Microphone::play`] is, in milliseconds; `None` when nothing plays.
    fn played_ms(&self) -> Option<u64> {
        None
    }
    fn stop_playing(&self) {}
}

static MICROPHONE: OnceLock<Arc<dyn Microphone>> = OnceLock::new();

/// The microphone is lent once, before the plugin runs.
pub fn set_microphone(microphone: Arc<dyn Microphone>) {
    let _ = MICROPHONE.set(microphone);
}

/// What the proxy said of its plugin, in the loader of a proxy launch: it cannot record (0), it can
/// (1), it records now (2).
static AT_PROXY: AtomicU8 = AtomicU8::new(0);

/// The loader of a proxy launch keeps what the proxy said: `None`, no microphone there (or the
/// plugin is off), else whether a take is being recorded.
pub fn set_at_proxy(recording: Option<bool>) {
    AT_PROXY.store(
        recording.map_or(0, |on| 1 + u8::from(on)),
        Ordering::Relaxed,
    );
}

/// Whether a take can be recorded: a microphone was lent here, or the proxy has one.
pub fn can_record() -> bool {
    MICROPHONE.get().is_some() || AT_PROXY.load(Ordering::Relaxed) > 0
}

/// Whether a take is being recorded now, for the chat bar's button.
static RECORDING: AtomicBool = AtomicBool::new(false);

pub fn recording() -> bool {
    let here = RECORDING.load(Ordering::Relaxed)
        // Switched off while it recorded, the plugin hears nothing; the microphone has stopped.
        && MICROPHONE.get().is_none_or(|m| m.is_recording());
    here || AT_PROXY.load(Ordering::Relaxed) == 2
}

/// The channel the client shows; `None` while that is not known.
pub type ShownChannel = fn() -> Option<u64>;

static SHOWN_CHANNEL: OnceLock<ShownChannel> = OnceLock::new();

/// Said once: how to ask which channel is on screen.
pub fn set_shown_channel(shown: ShownChannel) {
    let _ = SHOWN_CHANNEL.set(shown);
}

/// Which of `devices` the name `wanted` means: the same name, else the first that has it in its
/// own (or, cut short by the system, starts it). `None`: the system's default.
pub fn device_at(devices: &[String], wanted: &str) -> Option<usize> {
    let wanted = wanted.trim().to_lowercase();
    if wanted.is_empty() {
        return None;
    }
    let names: Vec<String> = devices.iter().map(|d| d.trim().to_lowercase()).collect();
    names.iter().position(|d| *d == wanted).or_else(|| {
        names
            .iter()
            .position(|d| !d.is_empty() && (d.contains(&wanted) || wanted.starts_with(d.as_str())))
    })
}

/// Where a take is.
enum Take {
    /// The window is open, nothing recorded yet.
    Ready,
    Recording,
    Recorded {
        ogg: Vec<u8>,
        duration_secs: f64,
        waveform: String,
        /// The take itself, to listen to.
        samples: Arc<Vec<f32>>,
    },
}

/// Why a recording ended other than by a click, for the window to say.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ended {
    Limit,
    Moved,
}

/// The open recording window: the channel it sends to, the account it was opened as and the take.
struct Session {
    channel: u64,
    /// That channel's name, once known; asked for only when the button opened the window.
    place: Option<String>,
    account: Option<u64>,
    /// The microphone's name, as the setting has it.
    device: String,
    /// The channel on screen when the window opened, and whether another was shown since.
    shown: Option<u64>,
    moved: bool,
    ended: Option<Ended>,
    take: Take,
    /// The window as last drawn: one that would look the same is not opened again.
    drawn: Option<Modal>,
}

pub struct VoiceMessages {
    manifest: Manifest,
    kept: Kept,
    /// The microphone, when not the lent one ([`set_microphone`]); for tests.
    microphone: Option<Arc<dyn Microphone>>,
    /// The channel on screen, when not as was said ([`set_shown_channel`]); for tests.
    shown: Option<ShownChannel>,
    session: Mutex<Option<Session>>,
}

impl VoiceMessages {
    pub fn new() -> VoiceMessages {
        VoiceMessages {
            manifest: {
                let mut m = Manifest::new(
                    PLUGIN_ID,
                    "VoiceMessages",
                    env!("CARGO_PKG_VERSION"),
                    "Record a voice message, or send an .ogg file as one, with /phoecord voicemessage",
                );
                m.layers = vec![phoecord_core::Layer::Network, phoecord_core::Layer::Ui];
                m.authors = vec!["Cheterin Group".into()];
                m.vencord = Some("VoiceMessages".into());
                m.fetch = vec![CDN.into(), MEDIA.into()];
                m.menu = vec![
                    MenuEntry::new(BUTTON, "chat-bar-voice-message")
                        .with_icon("Microphone")
                        .in_menu(MenuKind::ChatBar),
                ];
                m
            },
            kept: Kept::default(),
            microphone: None,
            shown: None,
            session: Mutex::new(None),
        }
    }

    /// With its own microphone instead of the lent one.
    pub fn with_microphone(microphone: Arc<dyn Microphone>) -> VoiceMessages {
        VoiceMessages {
            microphone: Some(microphone),
            ..VoiceMessages::new()
        }
    }

    fn microphone(&self) -> Option<Arc<dyn Microphone>> {
        self.microphone
            .clone()
            .or_else(|| MICROPHONE.get().cloned())
    }

    fn session(&self) -> MutexGuard<'_, Option<Session>> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn shown_channel(&self) -> Option<u64> {
        self.shown.or_else(|| SHOWN_CHANNEL.get().copied())?()
    }

    /// Open the window for `channel`; `Err` says why not.
    fn open(&self, host: &mut dyn Host, channel: u64) -> Result<(), String> {
        if self.microphone().is_none() {
            return Err(host.t("voice_messages-no-microphone", &[]));
        }
        // A take of another window is thrown away.
        self.cancel();
        let device = host.setting(MICROPHONE_KEY);
        *self.session() = Some(Session {
            channel,
            place: None,
            account: host.self_id(),
            device: device.as_ref().and_then(Val::as_str).unwrap_or("").into(),
            shown: self.shown_channel(),
            moved: false,
            ended: None,
            take: Take::Ready,
            drawn: None,
        });
        if let Err(e) = self.show(host) {
            *self.session() = None;
            return Err(host.t("voice_messages-failed", &[("error", &e)]));
        }
        self.again_in(host, IDLE_MS);
        Ok(())
    }

    /// The chat bar's button: the window for the channel on screen, which it names.
    fn button(&self, host: &mut dyn Host) {
        // Never a guess: the take would go to whoever is in that channel.
        let opened = match self.shown_channel() {
            Some(channel) => self.open(host, channel).map(|()| channel),
            None => Err(host.t("voice_messages-no-channel", &[])),
        };
        match opened {
            Ok(channel) => {
                let place = place(host, channel);
                if let Some(s) = self.session().as_mut().filter(|s| s.channel == channel) {
                    s.place = place;
                }
                let _ = self.show(host);
            }
            Err(e) => {
                let title = host.t("voice_messages-window", &[]);
                host.notify(&title, &e);
            }
        }
    }

    /// Asks for the next [`TICK`], the only one pending.
    fn again_in(&self, host: &mut dyn Host, ms: u64) {
        host.cancel_schedule(TICK);
        let _ = host.schedule(ms, TICK);
    }

    /// Draw the window for where the take is (opening it again replaces it), unless it looks so
    /// already.
    fn show(&self, host: &mut dyn Host) -> Result<(), String> {
        let Some(window) = self.window(host) else {
            return Ok(());
        };
        match self.session().as_mut() {
            Some(s) if s.drawn.as_ref() != Some(&window) => s.drawn = Some(window.clone()),
            _ => return Ok(()),
        }
        host.open_modal(window)
    }

    fn window(&self, host: &dyn Host) -> Option<Modal> {
        let microphone = self.microphone()?;
        let session = self.session();
        let s = session.as_ref()?;
        let mut body = Vec::new();
        let buttons = match &s.take {
            Take::Ready => {
                let key = if s.moved {
                    "voice_messages-ready-there"
                } else {
                    "voice_messages-ready"
                };
                body.push(ModalItem::Text(host.t(key, &[])));
                body.extend(picks(host, &microphone.devices(), &s.device));
                vec![
                    button(host, "record", ButtonTone::Primary).keep_open(),
                    button(host, "cancel", ButtonTone::Plain),
                ]
            }
            Take::Recording => {
                let time = clock(microphone.recorded_ms());
                body.push(ModalItem::Alert(host.t(
                    "voice_messages-recording",
                    &[("time", &time), ("limit", &clock(MAX_MS))],
                )));
                let levels = microphone.levels();
                body.push(ModalItem::Text(bars(&levels)));
                vec![
                    button(host, "stop", ButtonTone::Primary).keep_open(),
                    button(host, "cancel", ButtonTone::Danger),
                ]
            }
            Take::Recorded {
                duration_secs,
                samples,
                ..
            } => {
                let time = clock((duration_secs * 1000.0) as u64);
                match s.ended {
                    Some(Ended::Limit) => {
                        body.push(ModalItem::Muted(
                            host.t("voice_messages-limit", &[("limit", &clock(MAX_MS))]),
                        ));
                    }
                    Some(Ended::Moved) => {
                        body.push(ModalItem::Muted(host.t("voice_messages-moved", &[])));
                    }
                    None => {}
                }
                // "This channel" is no longer the one on screen after a move.
                let key = if s.moved {
                    "voice_messages-recorded-there"
                } else {
                    "voice_messages-recorded"
                };
                let text = host.t(key, &[("time", &time)]);
                body.insert(0, ModalItem::Text(text));
                body.push(ModalItem::Text(bars(&shape(samples))));
                let listen = match microphone.played_ms() {
                    Some(at) => {
                        let at = clock(at);
                        body.push(ModalItem::Muted(
                            host.t("voice_messages-playing", &[("time", &at), ("total", &time)]),
                        ));
                        "quiet"
                    }
                    None => "listen",
                };
                vec![
                    // Open until the take is there: one that was not sent stays in it.
                    button(host, "send", ButtonTone::Primary).keep_open(),
                    button(host, listen, ButtonTone::Plain).keep_open(),
                    button(host, "again", ButtonTone::Plain).keep_open(),
                    button(host, "cancel", ButtonTone::Danger),
                ]
            }
        };
        if let Some(place) = &s.place {
            body.push(ModalItem::Muted(
                host.t("voice_messages-place", &[("place", place)]),
            ));
        }
        let mut window = Modal::new(WINDOW, host.t("voice_messages-window", &[]));
        for item in body {
            window = window.with(item);
        }
        for b in buttons {
            window = window.button(b);
        }
        Some(window)
    }

    /// Start a take; if the microphone will not, the window says why.
    fn record(&self, host: &mut dyn Host) {
        let Some(microphone) = self.microphone() else {
            return;
        };
        microphone.stop_playing();
        let device = self
            .session()
            .as_ref()
            .map_or_else(String::new, |s| s.device.clone());
        if let Err(e) = microphone.start(&device) {
            self.fail(host, &e);
            return;
        }
        let shown = self.shown_channel();
        match self.session().as_mut() {
            Some(s) => {
                s.take = Take::Recording;
                s.ended = None;
                // Changes count from here: the take is for the window's channel either way.
                s.shown = shown;
                RECORDING.store(true, Ordering::Relaxed);
            }
            // The window went while the device opened.
            None => {
                microphone.stop();
                return;
            }
        }
        let _ = self.show(host);
        self.again_in(host, TICK_MS);
    }

    /// Stop the take and encode it.
    fn stop(&self, host: &mut dyn Host, ended: Option<Ended>) {
        let Some(microphone) = self.microphone() else {
            return;
        };
        let samples = microphone.stop();
        RECORDING.store(false, Ordering::Relaxed);
        if samples.is_empty() {
            let empty = host.t("voice_messages-empty", &[]);
            self.fail(host, &empty);
            return;
        }
        let ogg = match encode(&samples) {
            Ok(ogg) => ogg,
            Err(e) => return self.fail(host, &e),
        };
        let take = Take::Recorded {
            duration_secs: samples.len() as f64 / f64::from(RATE),
            waveform: waveform_of(&samples),
            ogg,
            samples: Arc::new(samples),
        };
        if let Some(s) = self.session().as_mut() {
            s.take = take;
            s.ended = ended;
        }
        let _ = self.show(host);
    }

    /// Say what went wrong and go back to the start.
    fn fail(&self, host: &mut dyn Host, error: &str) {
        RECORDING.store(false, Ordering::Relaxed);
        if let Some(s) = self.session().as_mut() {
            s.take = Take::Ready;
        }
        let title = host.t("voice_messages-window", &[]);
        host.notify(
            &title,
            &host.t("voice_messages-record-failed", &[("error", error)]),
        );
        let _ = self.show(host);
    }

    /// Play the finished take.
    fn listen(&self, host: &mut dyn Host) {
        let samples = match self.session().as_ref().map(|s| &s.take) {
            Some(Take::Recorded { samples, .. }) => samples.clone(),
            _ => return,
        };
        let Some(microphone) = self.microphone() else {
            return;
        };
        if let Err(e) = microphone.play(samples) {
            let title = host.t("voice_messages-window", &[]);
            let body = host.t("voice_messages-listen-failed", &[("error", &e)]);
            host.notify(&title, &body);
            return;
        }
        let _ = self.show(host);
        self.again_in(host, TICK_MS);
    }

    /// The `n`th line of the microphones: 0 is the system's default.
    fn pick(&self, host: &mut dyn Host, n: usize) {
        let Some(microphone) = self.microphone() else {
            return;
        };
        let name = match n.checked_sub(1) {
            None => String::new(),
            Some(n) => match microphone.devices().get(n) {
                Some(name) => name.clone(),
                None => return,
            },
        };
        match self.session().as_mut() {
            Some(s) if matches!(s.take, Take::Ready) => s.device = name.clone(),
            _ => return,
        }
        if let Err(e) = host.set_setting(MICROPHONE_KEY, Val::Str(name)) {
            host.log(&format!("the microphone is not kept: {e}"));
        }
        let _ = self.show(host);
    }

    fn action(&self, host: &mut dyn Host, action: &str) {
        // A click from a window drawn for an earlier step (or one already gone) does nothing.
        let recording = match self.session().as_ref().map(|s| &s.take) {
            None => return,
            Some(take) => matches!(take, Take::Recording),
        };
        match action {
            "record" | "again" if !recording => self.record(host),
            "stop" if recording => self.stop(host, None),
            "listen" => self.listen(host),
            "quiet" => {
                if let Some(microphone) = self.microphone() {
                    microphone.stop_playing();
                }
                let _ = self.show(host);
            }
            "send" => {
                // Only a finished take leaves: a late click must not drop one still recording,
                // with nothing left that would stop the microphone.
                let recorded = |s: &mut Session| matches!(s.take, Take::Recorded { .. });
                // Out of its place while it is sent, so a second click sends nothing.
                let Some(session) = self.session().take_if(recorded) else {
                    return;
                };
                if let Some(microphone) = self.microphone() {
                    microphone.stop_playing();
                }
                self.send_take(host, session);
            }
            "cancel" => {
                self.cancel();
            }
            _ => {
                if let Some(n) = action.strip_prefix(PICK).and_then(|n| n.parse().ok()) {
                    self.pick(host, n);
                }
            }
        }
    }

    /// Sends the finished take of `session` and closes its window. A take that could not be sent
    /// is kept, in the window, to be sent again.
    fn send_take(&self, host: &mut dyn Host, mut session: Session) {
        let Take::Recorded {
            ogg,
            duration_secs,
            waveform,
            ..
        } = &session.take
        else {
            return;
        };
        let error = upload(
            host,
            session.channel,
            ogg.clone(),
            *duration_secs,
            waveform.clone(),
        );
        // Another window may have been opened meanwhile: it stays.
        let mut place = self.session();
        let free = place.is_none();
        if free && !error.is_empty() {
            // The window may have been closed meanwhile: drawn anew.
            session.drawn = None;
            *place = Some(session);
        }
        drop(place);
        if error.is_empty() {
            if free {
                host.close_modal(WINDOW);
            }
            return;
        }
        let title = host.t("voice_messages-window", &[]);
        host.notify(&title, &error);
        if free {
            if self.show(host).is_err() {
                self.cancel();
                return;
            }
            self.again_in(host, IDLE_MS);
        }
    }

    /// The window is gone: throw the take away. `false` when there was none.
    fn cancel(&self) -> bool {
        let Some(session) = self.session().take() else {
            return false;
        };
        let Some(microphone) = self.microphone() else {
            return true;
        };
        microphone.stop_playing();
        if matches!(session.take, Take::Recording) {
            microphone.stop();
            RECORDING.store(false, Ordering::Relaxed);
        }
        true
    }

    /// The user left the window. On a proxy launch the timer may have drawn it once more before
    /// this was heard, so it is closed again.
    fn left(&self, host: &mut dyn Host) {
        if self.cancel() {
            host.close_modal(WINDOW);
        }
    }

    /// `account` signs out: its window goes, and what it records.
    fn signed_out(&self, host: &mut dyn Host, account: Option<u64>) {
        let theirs = self
            .session()
            .as_ref()
            .is_some_and(|s| s.account.is_none() || account.is_none() || s.account == account);
        if theirs {
            self.cancel();
            host.close_modal(WINDOW);
        }
    }

    /// The timer: the time recorded or played, and the stop at [`MAX_MS`] or once another
    /// channel is on screen.
    fn tick(&self, host: &mut dyn Host) {
        let shown = self.shown_channel();
        let (recording, moved) = match self.session().as_mut() {
            None => return,
            Some(s) => {
                let moved = shown.is_some() && s.shown.is_some() && shown != s.shown;
                s.moved = shown.map_or(s.moved, |shown| shown != s.channel);
                (matches!(s.take, Take::Recording), moved)
            }
        };
        let Some(microphone) = self.microphone() else {
            return;
        };
        if recording && moved {
            self.stop(host, Some(Ended::Moved));
        } else if recording && microphone.recorded_ms() >= MAX_MS {
            self.stop(host, Some(Ended::Limit));
        } else if recording && !microphone.is_recording() {
            // The device is gone, pulled out for one: what it gave is the take.
            self.stop(host, None);
        } else if self.show(host).is_err() && recording {
            // Nowhere to draw it any more (the client is gone): nobody could stop the take.
            self.cancel();
            return;
        }
        let busy = microphone.played_ms().is_some()
            || matches!(
                self.session().as_ref().map(|s| &s.take),
                Some(Take::Recording)
            );
        self.again_in(host, if busy { TICK_MS } else { IDLE_MS });
    }

    /// `/phoecord voicemessage`.
    pub fn command(&self) -> Box<dyn Subcommand> {
        kept_answer(
            PLUGIN_ID,
            SUB,
            "Send an .ogg file as a voice message",
            &self.kept,
        )
        .option(
            "url",
            "Link to an Ogg Opus file on cdn.discordapp.com or media.discordapp.net (none: record one)",
            false,
        )
        .boxed()
    }
}

impl Default for VoiceMessages {
    fn default() -> Self {
        Self::new()
    }
}

/// What an Ogg Opus file says about itself.
#[derive(Debug, PartialEq)]
pub struct Audio {
    pub duration_secs: f64,
    /// `(duration in ms, bytes)` of every audio packet, in order.
    pub packets: Vec<(f64, usize)>,
}

/// Milliseconds of audio in one Opus packet (RFC 6716 §3.1: the TOC byte).
fn packet_ms(packet: &[u8]) -> f64 {
    let Some(&toc) = packet.first() else {
        return 0.0;
    };
    let config = toc >> 3;
    let frame = match config {
        0..=11 => [10.0, 20.0, 40.0, 60.0][usize::from(config % 4)],
        12..=15 => [10.0, 20.0][usize::from(config % 2)],
        _ => [2.5, 5.0, 10.0, 20.0][usize::from(config % 4)],
    };
    let frames = match toc & 0b11 {
        0 => 1.0,
        1 | 2 => 2.0,
        _ => packet.get(1).map_or(0.0, |b| f64::from(b & 0x3f)),
    };
    frame * frames
}

/// Read an Ogg Opus file: duration and packets; `Err` for anything else.
pub fn parse_ogg_opus(data: &[u8]) -> Result<Audio, &'static str> {
    let mut pos = 0;
    let mut packet = Vec::new();
    let mut packets = Vec::new();
    let mut index = 0usize;
    let mut pre_skip = 0u64;
    let mut last_granule = 0u64;
    while pos < data.len() {
        let header = data.get(pos..pos + 27).ok_or("cut Ogg page")?;
        if &header[..4] != b"OggS" {
            return Err("not an Ogg file");
        }
        let granule = u64::from_le_bytes(header[6..14].try_into().expect("8 bytes"));
        let segments = usize::from(header[26]);
        let table = data
            .get(pos + 27..pos + 27 + segments)
            .ok_or("cut Ogg page")?;
        let mut body = pos + 27 + segments;
        for &lace in table {
            let len = usize::from(lace);
            packet.extend_from_slice(data.get(body..body + len).ok_or("cut Ogg page")?);
            body += len;
            if lace < 255 {
                match index {
                    0 if packet.starts_with(b"OpusHead") && packet.len() >= 12 => {
                        pre_skip = u64::from(u16::from_le_bytes([packet[10], packet[11]]));
                    }
                    0 => return Err("not an Opus file"),
                    1 => {}
                    _ => packets.push((packet_ms(&packet), packet.len())),
                }
                index += 1;
                packet.clear();
            }
        }
        if granule != u64::MAX {
            last_granule = last_granule.max(granule);
        }
        pos = body;
    }
    if packets.is_empty() {
        return Err("no audio in the file");
    }
    Ok(Audio {
        duration_secs: last_granule.saturating_sub(pre_skip) as f64 / 48_000.0,
        packets,
    })
}

/// Vencord's bins: `clamp(floor(duration * 10), min(32, samples), 256)` bins, each the average of
/// its share, then the same easing normalization; base64.
pub fn waveform(audio: &Audio) -> String {
    let total_ms: f64 = audio.packets.iter().map(|(ms, _)| ms).sum();
    let n = ((audio.duration_secs * 10.0).floor() as usize).clamp(audio.packets.len().min(32), 256);
    let mut sums = vec![(0.0f64, 0.0f64); n.max(1)];
    let mut at = 0.0;
    for &(ms, bytes) in &audio.packets {
        let bin = if total_ms > 0.0 {
            ((at / total_ms) * sums.len() as f64) as usize
        } else {
            0
        };
        let last = sums.len() - 1;
        let slot = &mut sums[bin.min(last)];
        slot.0 += bytes as f64;
        slot.1 += ms.max(1.0);
        at += ms;
    }
    let rate: Vec<f64> = sums
        .iter()
        .map(|(b, ms)| if *ms > 0.0 { b / ms } else { 0.0 })
        .collect();
    let peak = rate.iter().cloned().fold(0.0, f64::max);
    let mut bins: Vec<u8> = rate
        .iter()
        .map(|r| {
            if peak > 0.0 {
                (r / peak * 255.0) as u8
            } else {
                0
            }
        })
        .collect();
    let max = f64::from(bins.iter().copied().max().unwrap_or(0));
    if max > 0.0 {
        let ratio = 1.0 + (255.0 / max - 1.0) * (100.0 * (max / 255.0).powi(3)).min(1.0);
        for b in &mut bins {
            *b = (f64::from(*b) * ratio).min(255.0) as u8;
        }
    }
    base64(&bins)
}

/// Vencord's waveform from the samples themselves: the same bin count, each bin the root mean
/// square of its samples, then the same easing normalization; base64.
pub fn waveform_of(samples: &[f32]) -> String {
    let secs = samples.len() as f64 / f64::from(RATE);
    let n = ((secs * 10.0).floor() as usize)
        .clamp(samples.len().min(32), 256)
        .max(1);
    let per_bin = (samples.len() / n).max(1);
    let mut bins: Vec<u8> = (0..n)
        .map(|i| {
            let part = samples.get(i * per_bin..(i + 1) * per_bin).unwrap_or(&[]);
            let squares: f64 = part.iter().map(|s| f64::from(*s).powi(2)).sum();
            ((squares / per_bin as f64).sqrt() * 255.0).min(255.0) as u8
        })
        .collect();
    let max = f64::from(bins.iter().copied().max().unwrap_or(0));
    if max > 0.0 {
        let ratio = 1.0 + (255.0 / max - 1.0) * (100.0 * (max / 255.0).powi(3)).min(1.0);
        for b in &mut bins {
            *b = (f64::from(*b) * ratio).min(255.0) as u8;
        }
    }
    base64(&bins)
}

/// The take as an Ogg Opus file that plays back exactly these samples (the encoder's delay
/// flushed with silence and trimmed by the last page's granule position).
pub fn encode(samples: &[f32]) -> Result<Vec<u8>, String> {
    use opus_pure::{Application, MAX_PACKET_BYTES, OggOpusWriter, OpusEncoder, OpusHead};
    let fail = |e: opus_pure::Error| e.to_string();
    let rate = RATE as i32;
    let frame = (RATE / 50) as usize;
    let mut encoder = OpusEncoder::new(rate, 1, Application::Voip).map_err(fail)?;
    encoder.bitrate_bps = BITRATE;
    let head = OpusHead::for_encoder(&encoder, RATE);
    let ticks = (48_000 / RATE) as usize;
    let frames = (samples.len() + usize::from(head.pre_skip).div_ceil(ticks)).div_ceil(frame);
    let end = u64::from(head.pre_skip) + (samples.len() * ticks) as u64;
    let mut writer = OggOpusWriter::new(Vec::new(), head).map_err(fail)?;
    let mut packet = vec![0u8; MAX_PACKET_BYTES];
    let mut block = vec![0.0f32; frame];
    for i in 0..frames {
        let from = (i * frame).min(samples.len());
        let to = (from + frame).min(samples.len());
        block[..to - from].copy_from_slice(&samples[from..to]);
        block[to - from..].fill(0.0);
        let n = encoder.encode(&block, frame, &mut packet).map_err(fail)?;
        if i + 1 == frames {
            let left = end.saturating_sub(writer.granule().max(0) as u64);
            writer
                .write_packet_with_duration(&packet[..n], left as u32)
                .map_err(fail)?;
        } else {
            writer.write_packet(&packet[..n]).map_err(fail)?;
        }
    }
    writer.finish().map_err(fail)
}

/// `m:ss`.
fn clock(ms: u64) -> String {
    let secs = ms / 1000;
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// The lines that pick a microphone, `wanted` marked; none when there is nothing to pick.
fn picks(host: &dyn Host, devices: &[String], wanted: &str) -> Vec<ModalItem> {
    if devices.is_empty() {
        return Vec::new();
    }
    let picked = device_at(devices, wanted).map_or(0, |n| n + 1);
    let line = |n: usize, label: String| ModalItem::Entry {
        action: format!("{PICK}{n}"),
        label,
        color: None,
        icon: None,
        selected: n == picked,
    };
    let mut out = vec![
        ModalItem::Muted(host.t("voice_messages-microphone", &[])),
        line(0, host.t("voice_messages-default-microphone", &[])),
    ];
    let listed = devices.iter().take(MAX_LISTED).enumerate();
    out.extend(listed.map(|(n, name)| line(n + 1, name.clone())));
    out
}

/// What the window calls `channel`: `#name`, or who a direct message is with. `None` when
/// Discord does not say.
fn place(host: &mut dyn Host, channel: u64) -> Option<String> {
    let answer = host
        .rest("GET", &format!("/channels/{channel}"), None)
        .ok()?;
    let c = answer
        .body
        .filter(|_| (200..300).contains(&answer.status))?;
    let name = c.str_at(&["name"]).filter(|n| !n.is_empty());
    // A DM and a group DM.
    if !matches!(c.get("type").and_then(Val::as_i64), Some(1 | 3)) {
        return name.map(|n| format!("#{n}"));
    }
    if let Some(name) = name {
        return Some(name.to_string());
    }
    let people: Vec<&str> = c
        .get("recipients")
        .map(Val::as_list)
        .unwrap_or(&[])
        .iter()
        .filter_map(|u| u.str_at(&["global_name"]).or(u.str_at(&["username"])))
        .collect();
    (!people.is_empty()).then(|| people.join(", "))
}

/// The root mean square of `part`.
pub fn loudness(part: &[f32]) -> f32 {
    let squares: f64 = part.iter().map(|s| f64::from(*s).powi(2)).sum();
    (squares / part.len().max(1) as f64).sqrt() as f32
}

/// How loud each of [`BARS`] equal parts of a take is.
fn shape(samples: &[f32]) -> Vec<f32> {
    let part = samples.len().div_ceil(BARS).max(1);
    samples.chunks(part).map(loudness).collect()
}

/// Levels as a line of bars, [`BARS`] wide: what is not there yet is flat, on the left. The
/// scale is the ear's: 60 dB from flat to full.
fn bars(levels: &[f32]) -> String {
    const BAR: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let bar = |level: &f32| {
        let height = (20.0 * level.max(1e-6).log10() + 60.0) / 60.0;
        BAR[((height.clamp(0.0, 1.0) * BAR.len() as f32) as usize).min(BAR.len() - 1)]
    };
    let last = &levels[levels.len().saturating_sub(BARS)..];
    std::iter::repeat_n(BAR[0], BARS - last.len())
        .chain(last.iter().map(bar))
        .collect()
}

fn button(host: &dyn Host, id: &str, tone: ButtonTone) -> ModalButton {
    ModalButton::new(id, host.t(&format!("voice_messages-{id}"), &[])).tone(tone)
}

pub(crate) fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn send(host: &mut dyn Host, channel: u64, url: &str) -> String {
    let name = url
        .strip_prefix("https://")
        .and_then(|r| r.split(['/', '?']).next())
        .unwrap_or("");
    if name != CDN && name != MEDIA {
        return host.t("voice_messages-bad-url", &[]);
    }
    let data = match host.fetch("GET", url, None) {
        Ok(HostResponse {
            status: 200..=299,
            bytes: Some(b),
            ..
        }) => b,
        Ok(HostResponse { status, .. }) => {
            return host.t(
                "voice_messages-failed",
                &[("error", &format!("HTTP {status}"))],
            );
        }
        Err(e) => return host.t("voice_messages-failed", &[("error", &e)]),
    };
    let audio = match parse_ogg_opus(&data) {
        Ok(a) => a,
        Err(e) => return host.t("voice_messages-not-opus", &[("error", e)]),
    };
    let waveform = waveform(&audio);
    upload(host, channel, data, audio.duration_secs, waveform)
}

/// Post `data` (Ogg Opus) to `channel` as a voice message. Empty on success, else what failed.
fn upload(
    host: &mut dyn Host,
    channel: u64,
    data: Vec<u8>,
    duration_secs: f64,
    waveform: String,
) -> String {
    let mut attachment = Val::map();
    attachment.set("id", Val::Str("0".into()));
    attachment.set("filename", Val::Str(FILENAME.into()));
    attachment.set("waveform", Val::Str(waveform));
    attachment.set("duration_secs", Val::Float(duration_secs.max(0.1)));
    let mut payload = Val::map();
    payload.set("flags", Val::Int(VOICE_MESSAGE));
    payload.set("content", Val::Str(String::new()));
    payload.set("attachments", Val::List(vec![attachment]));
    let file = FilePart {
        filename: FILENAME.into(),
        content_type: "audio/ogg".into(),
        data,
    };
    match host.rest_files(
        "POST",
        &format!("/channels/{channel}/messages"),
        Some(&payload),
        &[file],
    ) {
        Ok(HostResponse {
            status: 200..=299, ..
        }) => String::new(),
        Ok(HostResponse { status, .. }) => host.t(
            "voice_messages-failed",
            &[("error", &format!("HTTP {status}"))],
        ),
        Err(e) => host.t("voice_messages-failed", &[("error", &e)]),
    }
}

fn is_logout(method: &str, route: &str) -> bool {
    method == "POST" && route.trim_matches('/') == "auth/logout"
}

impl Plugin for VoiceMessages {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        match event {
            EventKind::RestRequest { method, route } => {
                is_interaction(method, route) || is_logout(method, route)
            }
            EventKind::Dispatch { name } => *name == TIMER_EVENT,
            EventKind::Ui { name } => {
                matches!(*name, "chat_bar_action" | "modal_action" | "modal_closed")
            }
            _ => false,
        }
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        match event {
            Event::RestRequest {
                method,
                route,
                body: Some(body),
            } if is_interaction(method, route) => {
                if let Some(inv) = invocation(body)
                    && inv.sub == SUB
                {
                    let answer = match (inv.channel_id, inv.get("url")) {
                        (Some(channel), Some(url)) => send(host, channel, url),
                        (Some(channel), None) => match self.open(host, channel) {
                            Ok(()) => host.t("voice_messages-opened", &[]),
                            Err(e) => e,
                        },
                        _ => host.t("voice_messages-bad-url", &[]),
                    };
                    *self.kept.lock() = Some(answer);
                }
            }
            Event::RestRequest { method, route, .. } if is_logout(method, route) => {
                let account = host.self_id();
                self.signed_out(host, account);
            }
            Event::Dispatch { name, payload, .. } if name == TIMER_EVENT => {
                if payload.str_at(&["d", "tag"]) == Some(TICK) {
                    self.tick(host);
                }
            }
            Event::Ui(UiEvent::ChatBarAction { entry: BUTTON }) => self.button(host),
            Event::Ui(UiEvent::ModalAction {
                modal: WINDOW,
                action,
            }) => self.action(host, action),
            // A window drawn again, or closed by its own button, is not the user leaving it.
            Event::Ui(UiEvent::ModalClosed {
                modal: WINDOW,
                reason,
            }) if !matches!(reason, CloseReason::Replaced | CloseReason::Button) => self.left(host),
            _ => {}
        }
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::Args;
    use crate::testutil::j;
    use std::collections::HashMap;

    /// One Ogg page holding `packets` (each under 255 bytes) with this granule position.
    fn page(granule: u64, packets: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"OggS".to_vec();
        out.extend([0, 0]);
        out.extend(granule.to_le_bytes());
        out.extend([0; 12]);
        out.push(packets.len() as u8);
        out.extend(packets.iter().map(|p| p.len() as u8));
        for p in packets {
            out.extend(p);
        }
        out
    }

    /// A 2-second Ogg Opus file: 100 packets of 20 ms, loud in the middle.
    fn ogg() -> Vec<u8> {
        let mut head = b"OpusHead".to_vec();
        head.extend([1, 1, 0x38, 0x01, 0x80, 0xbb, 0, 0, 0, 0, 0]); // pre-skip 312
        let mut file = page(0, &[head]);
        file.extend(page(0, &[b"OpusTags........".to_vec()]));
        let audio: Vec<Vec<u8>> = (0..100)
            .map(|i| {
                // TOC 0xf8: config 31 (CELT, 20 ms), one frame.
                let size = if (40..60).contains(&i) { 120 } else { 20 };
                let mut p = vec![0xf8];
                p.resize(size, 0);
                p
            })
            .collect();
        for (n, chunk) in audio.chunks(50).enumerate() {
            file.extend(page(312 + (n as u64 + 1) * 48_000, chunk));
        }
        file
    }

    #[test]
    fn reads_duration_and_packets_of_ogg_opus() {
        let a = parse_ogg_opus(&ogg()).unwrap();
        assert_eq!(a.duration_secs, 2.0);
        assert_eq!(a.packets.len(), 100);
        assert_eq!(a.packets[0], (20.0, 20));
        assert_eq!(parse_ogg_opus(b"RIFF....").unwrap_err(), "cut Ogg page");
        assert_eq!(
            parse_ogg_opus(&page(0, &[b"Vorbis....".to_vec()])),
            Err("not an Opus file")
        );
        assert_eq!(packet_ms(&[0x18]), 60.0, "SILK 60 ms");
        assert_eq!(packet_ms(&[0xfb, 0x03]), 60.0, "CELT 20 ms x 3 frames");
    }

    #[test]
    fn waveform_has_vencords_bin_count_and_a_loud_middle() {
        let w = waveform(&parse_ogg_opus(&ogg()).unwrap());
        // 2 s gives 20, but Vencord takes at least 32 bins → 44 base64 characters.
        assert_eq!(w.len(), 44);
        let bins = decode64(&w);
        assert_eq!(bins.len(), 32);
        assert_eq!(bins[16], 255);
        assert!(bins[0] < bins[16] / 3, "{bins:?}");
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"abc"), "YWJj");
    }

    fn decode64(s: &str) -> Vec<u8> {
        const ABC: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let vals: Vec<u32> = s
            .bytes()
            .filter(|b| *b != b'=')
            .map(|b| ABC.find(b as char).unwrap() as u32)
            .collect();
        let mut out = Vec::new();
        for c in vals.chunks(4) {
            let n = c
                .iter()
                .enumerate()
                .fold(0, |n, (i, v)| n | v << (18 - 6 * i));
            for i in 0..c.len() - 1 {
                out.push((n >> (16 - 8 * i)) as u8);
            }
        }
        out
    }

    #[derive(Default)]
    struct Files {
        files: HashMap<String, Vec<u8>>,
        uploads: Vec<(String, Option<Val>, Vec<FilePart>)>,
        windows: Vec<Modal>,
        timers: usize,
        notes: Vec<String>,
        me: Option<u64>,
        closed: usize,
        settings: HashMap<String, Val>,
        /// What `GET /channels/..` answers.
        channel: Option<Val>,
        /// Discord takes no message.
        refuses: bool,
        /// There is no client to draw a window in.
        no_window: bool,
    }

    impl Host for Files {
        fn setting(&self, key: &str) -> Option<Val> {
            self.settings.get(key).cloned()
        }
        fn set_setting(&mut self, key: &str, value: Val) -> Result<(), String> {
            self.settings.insert(key.into(), value);
            Ok(())
        }
        fn rest(
            &mut self,
            method: &str,
            route: &str,
            _: Option<&Val>,
        ) -> Result<HostResponse, String> {
            assert_eq!((method, route), ("GET", "/channels/9"));
            let mut r = HostResponse::new(if self.channel.is_some() { 200 } else { 403 });
            r.body = self.channel.clone();
            Ok(r)
        }
        fn kv_get(&self, _: &str) -> Option<Val> {
            None
        }
        fn kv_set(&mut self, _: &str, _: Val) {}
        fn self_id(&self) -> Option<u64> {
            self.me
        }
        fn close_modal(&mut self, id: &str) {
            assert_eq!(id, WINDOW);
            self.closed += 1;
        }
        fn notify(&mut self, _: &str, body: &str) {
            self.notes.push(body.into());
        }
        fn log(&mut self, _: &str) {}
        fn t(&self, key: &str, args: &[(&str, &str)]) -> String {
            crate::testutil::tr("", key, args)
        }
        fn open_modal(&mut self, modal: Modal) -> Result<(), String> {
            if self.no_window {
                return Err("no client window to show it in".into());
            }
            self.windows.push(modal);
            Ok(())
        }
        fn schedule(&mut self, _: u64, tag: &str) -> Result<(), String> {
            assert_eq!(tag, TICK);
            self.timers += 1;
            Ok(())
        }
        fn emit_send(&mut self, _: i64, _: Val) {}
        fn guild_emojis(&self, _: u64) -> Vec<u64> {
            Vec::new()
        }
        fn channel_guild(&self, _: u64) -> Option<u64> {
            None
        }
        fn fetch(&mut self, _: &str, url: &str, _: Option<&Val>) -> Result<HostResponse, String> {
            let bytes = self.files.get(url).cloned();
            Ok({
                let mut r = HostResponse::new(if bytes.is_some() { 200 } else { 404 });
                r.bytes = bytes;
                r
            })
        }
        fn rest_files(
            &mut self,
            _: &str,
            route: &str,
            payload: Option<&Val>,
            files: &[FilePart],
        ) -> Result<HostResponse, String> {
            self.uploads
                .push((route.into(), payload.cloned(), files.to_vec()));
            Ok({
                let mut r = HostResponse::new(if self.refuses { 500 } else { 200 });
                r.body = Some(Val::map());
                r
            })
        }
    }

    impl phoecord_core::ChainHost for Files {}

    /// The command; an empty `url` leaves the option out.
    fn run(p: &VoiceMessages, h: &mut Files, url: &str) -> String {
        let options = if url.is_empty() {
            String::new()
        } else {
            format!(r#"{{"type":3,"name":"url","value":"{url}"}}"#)
        };
        let mut body = j(&format!(
            r#"{{"type":2,"channel_id":"9","data":{{"name":"phoecord","options":[{{"type":1,"name":"voicemessage","options":[{options}]}}]}}}}"#
        ));
        p.on_event(
            h,
            Event::RestRequest {
                method: "POST",
                route: "/interactions",
                body: Some(&mut body),
            },
        );
        p.command().run(h, &Args { options: vec![] })
    }

    #[test]
    fn sends_a_voice_message_like_vencord() {
        let p = VoiceMessages::new();
        let url = "https://cdn.discordapp.com/attachments/1/2/hi.ogg";
        let mut h = Files::default();
        h.files.insert(url.into(), ogg());
        assert_eq!(run(&p, &mut h, url), "");
        let (route, payload, files) = &h.uploads[0];
        assert_eq!(route, "/channels/9/messages");
        let payload = payload.as_ref().unwrap();
        assert_eq!(payload.get("flags"), Some(&Val::Int(8192)));
        let a = &payload.get("attachments").unwrap().as_list()[0];
        assert_eq!(a.str_at(&["filename"]), Some("voice-message.ogg"));
        assert_eq!(a.get("duration_secs"), Some(&Val::Float(2.0)));
        assert_eq!(a.str_at(&["waveform"]).unwrap().len(), 44);
        assert_eq!(files[0].filename, "voice-message.ogg");
        assert_eq!(files[0].content_type, "audio/ogg");
    }

    #[test]
    fn refuses_other_hosts_and_other_files() {
        let p = VoiceMessages::new();
        let mut h = Files::default();
        assert!(run(&p, &mut h, "https://evil.example/a.ogg").contains("cdn.discordapp.com"));
        let url = "https://media.discordapp.net/a.mp3";
        h.files.insert(url.into(), b"ID3...".to_vec());
        assert!(run(&p, &mut h, url).contains("Ogg Opus"));
        assert!(run(&p, &mut h, "https://cdn.discordapp.com/none.ogg").contains("HTTP 404"));
        assert!(h.uploads.is_empty());
    }

    /// `secs` of a 440 Hz tone, loud in the middle third.
    fn tone(secs: f64) -> Vec<f32> {
        let n = (secs * f64::from(RATE)) as usize;
        (0..n)
            .map(|i| {
                let loud = if (n / 3..2 * n / 3).contains(&i) {
                    0.8
                } else {
                    0.05
                };
                let t = i as f32 / RATE as f32;
                loud * (t * 440.0 * std::f32::consts::TAU).sin()
            })
            .collect()
    }

    #[test]
    fn a_take_is_encoded_to_ogg_opus_of_its_own_length() {
        let ogg = encode(&tone(1.5)).unwrap();
        let audio = parse_ogg_opus(&ogg).unwrap();
        assert_eq!(audio.duration_secs, 1.5);
        assert!(audio.packets.iter().all(|(ms, _)| *ms == 20.0));
        // Speech settings: about BITRATE, far below the raw samples.
        assert!(
            ogg.len() < (1.5 * f64::from(BITRATE) / 8.0 * 2.0) as usize,
            "{}",
            ogg.len()
        );
        // Read back by the codec itself.
        let mut reader = opus_pure::OggOpusReader::new(std::io::Cursor::new(ogg)).unwrap();
        assert_eq!(reader.head().channel_count, 1);
        let mut read = 0;
        while reader.read_packet().unwrap().is_some() {
            read += 1;
        }
        assert_eq!(read, audio.packets.len());
    }

    #[test]
    fn the_waveform_of_a_take_is_vencords_rms() {
        let w = decode64(&waveform_of(&tone(4.0)));
        assert_eq!(w.len(), 40, "4 s: 40 bins");
        assert_eq!(w.iter().copied().max(), Some(255));
        assert!(w[20] > 200 && w[0] < w[20] / 4, "{w:?}");
        assert_eq!(decode64(&waveform_of(&[0.0; 100])), vec![0; 32]);
        assert_eq!(clock(61_999), "1:01");
    }

    #[derive(Default)]
    struct Mic {
        on: std::sync::atomic::AtomicBool,
        starts: std::sync::atomic::AtomicUsize,
        stops: std::sync::atomic::AtomicUsize,
        ms: std::sync::atomic::AtomicU64,
        /// The device gave nothing.
        silent: std::sync::atomic::AtomicBool,
        /// The device the last take was asked from.
        device: Mutex<String>,
        playing: std::sync::atomic::AtomicBool,
        /// The device was pulled out.
        gone: std::sync::atomic::AtomicBool,
    }

    impl Microphone for Mic {
        fn is_recording(&self) -> bool {
            !self.gone.load(Ordering::SeqCst)
        }
        fn devices(&self) -> Vec<String> {
            vec!["Headset".into(), "Webcam mic".into()]
        }
        fn levels(&self) -> Vec<f32> {
            vec![1.0]
        }
        fn play(&self, samples: Arc<Vec<f32>>) -> Result<(), String> {
            assert_eq!(samples.len(), RATE as usize);
            self.playing.store(true, Ordering::SeqCst);
            Ok(())
        }
        fn played_ms(&self) -> Option<u64> {
            self.playing.load(Ordering::SeqCst).then_some(400)
        }
        fn stop_playing(&self) {
            self.playing.store(false, Ordering::SeqCst);
        }
        fn start(&self, device: &str) -> Result<(), String> {
            use std::sync::atomic::Ordering::SeqCst;
            *self.device.lock().unwrap() = device.into();
            self.on.store(true, SeqCst);
            self.starts.fetch_add(1, SeqCst);
            Ok(())
        }
        fn recorded_ms(&self) -> u64 {
            self.ms.load(std::sync::atomic::Ordering::SeqCst)
        }
        fn stop(&self) -> Vec<f32> {
            use std::sync::atomic::Ordering::SeqCst;
            self.stops.fetch_add(1, SeqCst);
            if self.on.swap(false, SeqCst) && !self.silent.load(SeqCst) {
                tone(1.0)
            } else {
                Vec::new()
            }
        }
    }

    fn ui(p: &VoiceMessages, h: &mut Files, event: UiEvent<'_>) {
        assert!(p.wants(&EventKind::Ui { name: event.name() }));
        p.on_event(h, Event::Ui(event));
    }

    fn click(p: &VoiceMessages, h: &mut Files, action: &str) {
        ui(
            p,
            h,
            UiEvent::ModalAction {
                modal: WINDOW,
                action,
            },
        );
    }

    fn last(h: &Files) -> (String, Vec<String>) {
        let w = h.windows.last().unwrap();
        let text = match &w.body[0] {
            ModalItem::Text(t) | ModalItem::Alert(t) => t.clone(),
            other => panic!("{other:?}"),
        };
        (text, w.buttons.iter().map(|b| b.id.clone()).collect())
    }

    #[test]
    fn the_window_records_and_sends_a_voice_message() {
        use std::sync::atomic::Ordering::SeqCst;
        let mic = Arc::new(Mic::default());
        let p = VoiceMessages::with_microphone(mic.clone());
        let mut h = Files::default();
        assert!(run(&p, &mut h, "").contains("recording window"));
        assert_eq!(last(&h).1, ["record", "cancel"]);
        click(&p, &mut h, "record");
        assert!(mic.on.load(SeqCst));
        assert_eq!(
            last(&h),
            (
                "● Recording… 0:00 of 10:00".into(),
                vec!["stop".into(), "cancel".into()]
            )
        );
        // The timer shows the time; Opening the window again replaces it, which is not a cancel.
        mic.ms.store(2_500, SeqCst);
        let mut timer = j(r#"{"op":0,"t":"PHOECORD_TIMER","d":{"tag":"tick"}}"#);
        assert!(p.wants(&EventKind::Dispatch { name: TIMER_EVENT }));
        p.on_event(
            &mut h,
            Event::Dispatch {
                name: TIMER_EVENT,
                payload: &mut timer,
                extra: &mut Vec::new(),
            },
        );
        assert_eq!(last(&h).0, "● Recording… 0:02 of 10:00");
        assert_eq!(
            h.timers, 3,
            "one for the window, the take and its first tick"
        );
        ui(
            &p,
            &mut h,
            UiEvent::ModalClosed {
                modal: WINDOW,
                reason: CloseReason::Replaced,
            },
        );
        click(&p, &mut h, "stop");
        assert_eq!(
            last(&h),
            (
                "Recorded 0:01. Send it to this channel?".into(),
                ["send", "listen", "again", "cancel"]
                    .map(String::from)
                    .into()
            )
        );
        click(&p, &mut h, "send");
        assert_eq!(h.closed, 1);
        let (route, payload, files) = &h.uploads[0];
        assert_eq!(route, "/channels/9/messages");
        let payload = payload.as_ref().unwrap();
        assert_eq!(payload.get("flags"), Some(&Val::Int(8192)));
        let a = &payload.get("attachments").unwrap().as_list()[0];
        assert_eq!(a.get("duration_secs"), Some(&Val::Float(1.0)));
        assert_eq!(a.str_at(&["waveform"]).unwrap().len(), 44, "1 s: 32 bins");
        assert_eq!(parse_ogg_opus(&files[0].data).unwrap().duration_secs, 1.0);
        assert!(h.notes.is_empty(), "{:?}", h.notes);
        // Sent once: the window is gone.
        click(&p, &mut h, "send");
        assert_eq!(h.uploads.len(), 1);
    }

    #[test]
    fn a_take_that_was_not_sent_stays_to_be_sent_again() {
        let p = VoiceMessages::with_microphone(Arc::new(Mic::default()));
        let mut h = Files {
            refuses: true,
            ..Files::default()
        };
        run(&p, &mut h, "");
        for action in ["record", "stop", "send"] {
            click(&p, &mut h, action);
        }
        assert!(h.notes[0].contains("HTTP 500"), "{:?}", h.notes);
        assert_eq!((h.uploads.len(), h.closed), (1, 0));
        assert_eq!(last(&h).1, ["send", "listen", "again", "cancel"]);
        h.refuses = false;
        click(&p, &mut h, "send");
        assert_eq!((h.uploads.len(), h.closed), (2, 1));
        assert_eq!(h.uploads[0].2[0].data, h.uploads[1].2[0].data);
        click(&p, &mut h, "send");
        assert_eq!(h.uploads.len(), 2, "sent once");
    }

    #[test]
    fn escape_throws_the_take_away_and_no_microphone_is_said() {
        use std::sync::atomic::Ordering::SeqCst;
        let mic = Arc::new(Mic::default());
        let p = VoiceMessages::with_microphone(mic.clone());
        let mut h = Files::default();
        run(&p, &mut h, "");
        click(&p, &mut h, "record");
        ui(
            &p,
            &mut h,
            UiEvent::ModalClosed {
                modal: WINDOW,
                reason: CloseReason::Escape,
            },
        );
        assert!(!mic.on.load(SeqCst));
        assert_eq!(mic.stops.load(SeqCst), 1);
        click(&p, &mut h, "stop");
        assert!(h.uploads.is_empty());
        // A click from an earlier step does nothing.
        run(&p, &mut h, "");
        click(&p, &mut h, "stop");
        assert!(h.notes.is_empty());
        // Nothing recorded: said, and back to the start.
        mic.silent.store(true, SeqCst);
        click(&p, &mut h, "record");
        click(&p, &mut h, "stop");
        assert_eq!(h.notes, ["Could not record: nothing was recorded"]);
        assert_eq!(last(&h).1, ["record", "cancel"]);
        // None was lent (Linux, macOS).
        let p = VoiceMessages::new();
        assert!(run(&p, &mut Files::default(), "").contains("on Windows only"));
    }

    #[test]
    fn a_window_that_cannot_be_drawn_any_more_ends_the_take() {
        let mic = Arc::new(Mic::default());
        let p = with_screen(&mic);
        let mut h = Files::default();
        SCREEN.set(Some(9));
        press(&p, &mut h);
        click(&p, &mut h, "record");
        // The client has closed.
        h.no_window = true;
        mic.ms.store(1_000, Ordering::SeqCst);
        let timers = h.timers;
        tick(&p, &mut h);
        assert!(!mic.on.load(Ordering::SeqCst));
        assert_eq!(h.timers, timers, "and nothing ticks on");
        h.no_window = false;
        tick(&p, &mut h);
        click(&p, &mut h, "stop");
        assert!(h.uploads.is_empty() && h.notes.is_empty());
    }

    #[test]
    fn the_loader_of_a_proxy_launch_knows_only_what_the_proxy_said() {
        // No microphone is lent in the tests' process.
        assert!(!can_record());
        set_at_proxy(Some(false));
        assert!(can_record());
        set_at_proxy(Some(true));
        assert!(can_record() && recording());
        set_at_proxy(None);
        assert!(!can_record());
    }

    #[test]
    fn a_late_click_on_send_does_not_leave_the_microphone_on() {
        use std::sync::atomic::Ordering::SeqCst;
        let mic = Arc::new(Mic::default());
        let p = VoiceMessages::with_microphone(mic.clone());
        let mut h = Files::default();
        run(&p, &mut h, "");
        for action in ["record", "stop", "again", "send"] {
            click(&p, &mut h, action);
        }
        assert!(h.uploads.is_empty() && mic.on.load(SeqCst));
        click(&p, &mut h, "cancel");
        assert!(!mic.on.load(SeqCst));
    }

    #[test]
    fn signing_out_of_the_recording_account_stops_the_microphone() {
        use std::sync::atomic::Ordering::SeqCst;
        let mic = Arc::new(Mic::default());
        let p = VoiceMessages::with_microphone(mic.clone());
        let mut h = Files {
            me: Some(7),
            ..Files::default()
        };
        run(&p, &mut h, "");
        click(&p, &mut h, "record");
        let sign_out = |h: &mut Files, account| {
            let (method, route) = ("POST", "/auth/logout");
            assert!(p.wants(&EventKind::RestRequest { method, route }));
            h.me = Some(account);
            let body = None;
            p.on_event(
                h,
                Event::RestRequest {
                    method,
                    route,
                    body,
                },
            );
        };
        sign_out(&mut h, 8);
        assert!(mic.on.load(SeqCst), "the other account's");
        sign_out(&mut h, 7);
        assert!(!mic.on.load(SeqCst));
        assert_eq!((h.closed, h.uploads.len()), (1, 0));
    }

    /// The channel on screen for the tests of the button, one per thread.
    fn screen() -> Option<u64> {
        SCREEN.get()
    }

    thread_local! {
        static SCREEN: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    }

    fn with_screen(mic: &Arc<Mic>) -> VoiceMessages {
        VoiceMessages {
            shown: Some(screen),
            ..VoiceMessages::with_microphone(mic.clone())
        }
    }

    fn press(p: &VoiceMessages, h: &mut Files) {
        ui(p, h, UiEvent::ChatBarAction { entry: BUTTON });
    }

    fn tick(p: &VoiceMessages, h: &mut Files) {
        let mut payload = j(r#"{"op":0,"t":"PHOECORD_TIMER","d":{"tag":"tick"}}"#);
        p.on_event(
            h,
            Event::Dispatch {
                name: TIMER_EVENT,
                payload: &mut payload,
                extra: &mut Vec::new(),
            },
        );
    }

    /// Every text of the last window.
    fn texts(h: &Files) -> String {
        let one = |item: &ModalItem| match item {
            ModalItem::Text(t) | ModalItem::Muted(t) | ModalItem::Alert(t) => t.clone(),
            ModalItem::Entry {
                label, selected, ..
            } => format!("{}{label}", if *selected { "*" } else { "" }),
            other => panic!("{other:?}"),
        };
        let body = &h.windows.last().unwrap().body;
        body.iter().map(one).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn the_button_is_a_chat_bar_entry_for_the_channel_on_screen() {
        let mic = Arc::new(Mic::default());
        let p = with_screen(&mic);
        let entry = &p.manifest().menu[0];
        assert_eq!((entry.id.as_str(), entry.menu), (BUTTON, MenuKind::ChatBar));
        // No channel known: said, and no window to send from.
        let mut h = Files::default();
        press(&p, &mut h);
        assert!(h.windows.is_empty() && h.notes[0].contains("which channel"));
        SCREEN.set(Some(9));
        h.channel = Some(j(r#"{"id":"9","type":0,"name":"general"}"#));
        press(&p, &mut h);
        assert!(texts(&h).contains("Goes to: #general"), "{}", texts(&h));
        for action in ["record", "stop", "send"] {
            click(&p, &mut h, action);
        }
        assert_eq!(h.uploads[0].0, "/channels/9/messages");
        h.channel = Some(j(
            r#"{"id":"9","type":1,"recipients":[{"username":"u","global_name":"Ann"}]}"#,
        ));
        assert_eq!(place(&mut h, 9).as_deref(), Some("Ann"));
        h.channel = None;
        assert_eq!(place(&mut h, 9), None);
    }

    #[test]
    fn another_channel_or_the_limit_ends_the_recording_and_keeps_the_take() {
        let mic = Arc::new(Mic::default());
        let p = with_screen(&mic);
        let mut h = Files::default();
        SCREEN.set(Some(9));
        press(&p, &mut h);
        click(&p, &mut h, "record");
        tick(&p, &mut h);
        assert!(mic.on.load(Ordering::SeqCst));
        SCREEN.set(Some(10));
        tick(&p, &mut h);
        assert!(!mic.on.load(Ordering::SeqCst));
        assert!(texts(&h).contains("Another channel was opened"));
        assert!(last(&h).0.contains("the channel it was started in"));
        click(&p, &mut h, "send");
        assert_eq!(
            h.uploads[0].0, "/channels/9/messages",
            "never the other one"
        );
        SCREEN.set(Some(9));
        press(&p, &mut h);
        click(&p, &mut h, "record");
        mic.ms.store(MAX_MS, Ordering::SeqCst);
        tick(&p, &mut h);
        assert!(!mic.on.load(Ordering::SeqCst));
        assert!(texts(&h).contains("limit of 10:00"), "{}", texts(&h));
    }

    #[test]
    fn a_microphone_that_is_pulled_out_ends_the_take_and_keeps_it() {
        let mic = Arc::new(Mic::default());
        let p = with_screen(&mic);
        let mut h = Files::default();
        SCREEN.set(Some(9));
        press(&p, &mut h);
        click(&p, &mut h, "record");
        tick(&p, &mut h);
        assert_eq!(last(&h).1, ["stop", "cancel"]);
        mic.gone.store(true, Ordering::SeqCst);
        tick(&p, &mut h);
        assert_eq!(last(&h).1, ["send", "listen", "again", "cancel"]);
        assert!(h.notes.is_empty());
    }

    #[test]
    fn a_take_is_listened_to_and_closing_the_window_ends_that() {
        let mic = Arc::new(Mic::default());
        let p = with_screen(&mic);
        let mut h = Files::default();
        SCREEN.set(Some(9));
        press(&p, &mut h);
        for action in ["listen", "record", "listen", "stop", "listen"] {
            assert!(!mic.playing.load(Ordering::SeqCst), "{action} comes first");
            click(&p, &mut h, action);
        }
        assert!(texts(&h).contains("Playing 0:00 of 0:01"));
        assert_eq!(last(&h).1[1], "quiet");
        click(&p, &mut h, "quiet");
        assert_eq!(last(&h).1[1], "listen");
        click(&p, &mut h, "listen");
        let (modal, reason) = (WINDOW, CloseReason::Outside);
        ui(&p, &mut h, UiEvent::ModalClosed { modal, reason });
        assert!(!mic.playing.load(Ordering::SeqCst));
        assert!(h.uploads.is_empty());
        // Nothing is left to tick.
        let timers = h.timers;
        tick(&p, &mut h);
        assert_eq!(h.timers, timers);
    }

    #[test]
    fn the_microphone_is_picked_in_the_window_and_kept() {
        let mic = Arc::new(Mic::default());
        let p = with_screen(&mic);
        let mut h = Files::default();
        SCREEN.set(Some(9));
        press(&p, &mut h);
        assert!(texts(&h).contains("*System default\nHeadset\nWebcam mic"));
        click(&p, &mut h, "microphone:2");
        assert!(texts(&h).contains("\n*Webcam mic"));
        assert_eq!(
            h.settings.get(MICROPHONE_KEY),
            Some(&Val::Str("Webcam mic".into()))
        );
        click(&p, &mut h, "microphone:9");
        click(&p, &mut h, "record");
        assert_eq!(*mic.device.lock().unwrap(), "Webcam mic");
        let names = ["Headset (USB)", "Microphone (Realtek High Defini"].map(String::from);
        assert_eq!(device_at(&names, "headset"), Some(0));
        let whole = "Microphone (Realtek High Definition Audio)";
        assert_eq!(device_at(&names, whole), Some(1));
        assert_eq!(device_at(&names, " "), None);
        assert_eq!(device_at(&names, "gone"), None);
    }

    #[test]
    fn the_bars_are_one_line_of_a_fixed_width() {
        assert_eq!(bars(&[]), "▁".repeat(BARS));
        let line = bars(&[0.0, 0.03, 1.0]);
        assert_eq!(line.chars().count(), BARS);
        assert!(line.ends_with("▁▄█"), "{line}");
        assert_eq!(bars(&[1.0; 100]).chars().count(), BARS);
        assert_eq!(shape(&tone(1.0)).len(), BARS);
        assert!(shape(&[]).is_empty());
    }
}
