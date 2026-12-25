//! VoiceTimeMachine in the client: what the proxy keeps now, the red mark's state, the hotkey and
//! a click on the button.
//!
//! The sound is captured in the proxy, and only while a `replay.sub` connection from here is open.
//! It is opened once the account panel's hook has run ([`start`]), and closed for good when the
//! mark could not be drawn ([`no_mark`]): what cannot be shown is not kept. While the connection is
//! down nothing is kept either, so the mark goes with it. The look is
//! [`crate::hooks::panel_buttons`]'.

// The mark and the capture are Windows x64 only; the reading of the pushes is tested everywhere.
#![cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]

use crate::ipc::{self, Msg, WireReplay};
use std::io::BufRead;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// What the proxy does for this client, and how many seconds it keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Now {
    pub state: WireReplay,
    pub seconds: u32,
}

/// The last push of the open connection.
#[derive(Default)]
pub struct Board {
    now: Mutex<Now>,
    /// The mark cannot be drawn: nothing may be kept.
    no_mark: AtomicBool,
}

impl Board {
    pub const fn new() -> Board {
        Board {
            now: Mutex::new(Now {
                state: WireReplay::Off,
                seconds: 0,
            }),
            no_mark: AtomicBool::new(false),
        }
    }

    pub fn now(&self) -> Now {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes `now`; whether it differs.
    fn set(&self, now: Now) -> bool {
        let mut held = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *held, now) != now
    }

    /// Reads `replay.push` lines from `r` until the connection ends or the mark cannot be drawn,
    /// calling `redraw` on each change. Returns why it ended.
    fn read_pushes<R: BufRead>(&self, r: &mut R, redraw: impl Fn()) -> String {
        loop {
            // The proxy pushes twice a second: this is seen soon after it is said.
            if self.no_mark.load(Ordering::Acquire) {
                return "the mark cannot be drawn".into();
            }
            match ipc::read_line(r) {
                Err(e) => return format!("read failed: {e}"),
                Ok(Err(e)) => return format!("bad line: {e}"),
                Ok(Ok(ipc::Read1::Eof)) => return "closed".into(),
                Ok(Ok(ipc::Read1::Line(l))) => match ipc::decode_line(&l) {
                    Ok(Msg::ReplayPush { state, seconds }) => {
                        if self.set(Now { state, seconds }) {
                            redraw();
                        }
                    }
                    Ok(_) => return "not a replay.push".into(),
                    Err(e) => return format!("bad line: {e}"),
                },
            }
        }
    }
}

static BOARD: Board = Board::new();

/// What the proxy does for this client now.
pub fn now() -> Now {
    BOARD.now()
}

/// The mark could not be drawn: the connection ends, and with it the capture.
pub fn no_mark() {
    BOARD.no_mark.store(true, Ordering::Release);
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub use win::{hotkey, save, start};

#[cfg(all(windows, target_arch = "x86_64"))]
mod win {
    use super::{BOARD, Now};
    use crate::hooks::element_rules::refresh::want_frame;
    use crate::hooks::hotkeys::{self, Feature};
    use crate::ipc::{self, Click, Msg};
    use crate::log::Logger;
    use phoecord_i18n::Localizer;
    use phoecord_plugins::voice_time_machine::{HOTKEY, PLUGIN_ID, SAVE};
    use phoecord_transport::config::Config;
    use std::io::{BufReader, Write};
    use std::path::PathBuf;
    use std::sync::atomic::Ordering;
    use std::sync::{Mutex, Once, PoisonError};
    use std::time::{Duration, Instant};

    const RECONNECT: Duration = Duration::from_secs(2);
    const RECONNECT_MAX: Duration = Duration::from_secs(30);
    /// A second press this soon is the same one.
    const AGAIN: Duration = Duration::from_secs(1);

    fn subscribe_forever() {
        let mut pause = RECONNECT;
        let mut said = false;
        while !BOARD.no_mark.load(Ordering::Acquire) {
            let began = Instant::now();
            let Ok(name) = crate::pipe::current_pipe_name() else {
                return;
            };
            if let Ok(mut f) = crate::pipe::connect_waiting(&name)
                && let Ok(line) = ipc::encode_line(&Msg::ReplaySub)
                && f.write_all(&line).and_then(|()| f.flush()).is_ok()
            {
                let why = BOARD.read_pushes(&mut BufReader::new(f), want_frame);
                if BOARD.set(Now::default()) {
                    want_frame();
                }
                let long = began.elapsed() > RECONNECT_MAX;
                if !said || long {
                    Logger::from_env()
                        .log(&format!("{PLUGIN_ID}: proxy subscription ended ({why})"));
                    said = true;
                }
                if long {
                    pause = RECONNECT;
                }
            }
            std::thread::sleep(pause);
            pause = (pause * 2).min(RECONNECT_MAX);
        }
    }

    /// The account panel is drawn, so the mark can be: the proxy may capture. Once per process;
    /// in-process there is no process beside the client to capture in.
    pub fn start() {
        static STARTED: Once = Once::new();
        STARTED.call_once(|| {
            if crate::worker::in_process().is_some() {
                return;
            }
            let spawned = std::thread::Builder::new()
                .name("phoecord-voice-replay".into())
                .spawn(subscribe_forever);
            if let Err(e) = spawned {
                Logger::from_env().log(&format!("{PLUGIN_ID}: off (no thread: {e})"));
            }
        });
    }

    /// Asks the plugin to save what is kept; it answers with a toast. Returns at once.
    pub fn save() {
        static LAST: Mutex<Option<Instant>> = Mutex::new(None);
        {
            let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
            if last.is_some_and(|at| at.elapsed() < AGAIN) {
                return;
            }
            *last = Some(Instant::now());
        }
        let send = || {
            let sent = match crate::worker::in_process() {
                Some(engine) => {
                    let click = phoecord_transport::menu::MenuClick::Shortcut { channel_id: None };
                    engine.menu_action(PLUGIN_ID, SAVE, click)
                }
                None => {
                    let click = Click {
                        menu: "shortcut".into(),
                        ..Click::default()
                    };
                    let msg = ipc::menu_action(PLUGIN_ID, SAVE, &click);
                    crate::pipe::current_pipe_name()
                        .and_then(|name| crate::pipe::send_all(&name, &[msg]))
                        .map_err(|e| e.to_string())
                }
            };
            if let Err(e) = sent {
                Logger::from_env().log(&format!("{PLUGIN_ID}: the press was not sent ({e})"));
            }
        };
        let spawned = std::thread::Builder::new()
            .name("phoecord-voice-save".into())
            .spawn(send);
        if let Err(e) = spawned {
            Logger::from_env().log(&format!("{PLUGIN_ID}: not saved (no thread: {e})"));
        }
    }

    /// The plugin's hotkey.
    struct Keys(PathBuf);

    impl Feature for Keys {
        fn id(&self) -> &'static str {
            PLUGIN_ID
        }

        fn follow(&mut self, config: &Config) -> String {
            super::wanted_hotkey(config)
        }

        fn pressed(&mut self) {
            save();
        }

        fn refused(&mut self, hotkey: &str) {
            let cfg = Config::load(&self.0).unwrap_or_default();
            let tr = Localizer::new(&crate::ui::settings::language(&cfg));
            let mut args = phoecord_i18n::Args::new();
            args.set("key", hotkey.to_string());
            crate::hooks::overlay::shared()
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .toast(
                    &tr.t("voice-replay-title"),
                    &tr.t_args("voice-replay-hotkey", &args),
                );
        }
    }

    /// Follows the hotkey set in the file `config`, once per process.
    pub fn hotkey(config: PathBuf) {
        static ADDED: Once = Once::new();
        ADDED.call_once(|| {
            let log = |line: &str| Logger::from_env().log(line);
            if !hotkeys::add(Box::new(Keys(config.clone())), config, log) {
                Logger::from_env().log(&format!("{PLUGIN_ID}: no thread for the {HOTKEY}"));
            }
        });
    }
}

/// The hotkey `config` wants registered: none while the plugin is off.
fn wanted_hotkey(config: &phoecord_transport::config::Config) -> String {
    use phoecord_plugins::voice_time_machine::{HOTKEY, PLUGIN_ID};
    let set = config.plugins.get(PLUGIN_ID).and_then(|t| t.get(HOTKEY));
    let set = set.and_then(toml::Value::as_str);
    set.filter(|_| config.is_enabled(PLUGIN_ID))
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn push(state: WireReplay, seconds: u32) -> Vec<u8> {
        ipc::encode_line(&Msg::ReplayPush { state, seconds }).unwrap()
    }

    #[test]
    fn a_change_redraws_and_a_keep_alive_does_not() {
        let board = Board::new();
        let redrawn = Cell::new(0);
        let lines = [
            push(WireReplay::Off, 120),
            push(WireReplay::Idle, 120),
            push(WireReplay::Recording, 120),
            push(WireReplay::Recording, 120),
            push(WireReplay::Recording, 60),
        ];
        let why = board.read_pushes(&mut lines.concat().as_slice(), || {
            redrawn.set(redrawn.get() + 1)
        });
        assert_eq!((why.as_str(), redrawn.get()), ("closed", 4));
        let now = Now {
            state: WireReplay::Recording,
            seconds: 60,
        };
        assert_eq!(board.now(), now);
    }

    #[test]
    fn without_a_mark_the_connection_ends() {
        let board = Board::new();
        let why = board.read_pushes(
            &mut [push(WireReplay::Recording, 60), push(WireReplay::Idle, 60)]
                .concat()
                .as_slice(),
            || board.no_mark.store(true, Ordering::Release),
        );
        assert_eq!(why, "the mark cannot be drawn");
        assert_eq!(board.now().state, WireReplay::Recording, "read no further");
    }

    #[test]
    fn another_message_ends_the_connection() {
        let line = ipc::encode_line(&Msg::ReplaySub).unwrap();
        let why = Board::new().read_pushes(&mut line.as_slice(), || {});
        assert_eq!(why, "not a replay.push");
    }

    #[test]
    fn the_hotkey_is_wanted_only_while_the_plugin_is_on() {
        let of = |text: &str| wanted_hotkey(&toml::from_str(text).unwrap());
        assert_eq!(of(""), "");
        assert_eq!(of("[plugins.voice_time_machine]\nhotkey = \"f13\""), "");
        assert_eq!(of("[plugins.voice_time_machine]\nenabled = true"), "");
        assert_eq!(
            of("[plugins.voice_time_machine]\nenabled = true\nhotkey = \"f13\""),
            "f13"
        );
    }
}
