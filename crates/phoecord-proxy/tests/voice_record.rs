//! VoiceMessages on a proxy launch, end to end without a client or a device: the loader's lines go
//! through the proxy's IPC to the real plugin, its windows come back through `modal.poll`'s queue,
//! and a stand-in microphone says what is recorded. One test: the microphone, the plugin chain
//! behind the IPC and the clients are the process's.

use phoecord_core::{CloseReason, UiEvent};
use phoecord_loader::ipc::{self, Click, ModalOp, Msg};
use phoecord_plugin_runtime::Chain;
use phoecord_plugins::voice_messages::{BUTTON, Microphone, PLUGIN_ID, VoiceMessages, WINDOW};
use phoecord_proxy::config::{Config, Paths};
use phoecord_proxy::ipc::{ConfigSettings, Sink, UiHost, serve_connection, set_ui};
use phoecord_proxy::{Proxy, modal_relay, voice_record};
use std::io::{BufReader, Read};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, OnceLock, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

const STABLE: Option<u32> = Some(10);
const CANARY: Option<u32> = Some(20);

static ON: AtomicBool = AtomicBool::new(false);
static WANTED: OnceLock<Box<dyn Fn() -> bool + Send + Sync>> = OnceLock::new();

struct Mic;

impl Microphone for Mic {
    fn start(&self, _: &str) -> Result<(), String> {
        ON.store(true, SeqCst);
        Ok(())
    }
    fn recorded_ms(&self) -> u64 {
        1_000
    }
    fn stop(&self) -> Vec<f32> {
        if ON.swap(false, SeqCst) {
            vec![0.1; 24_000]
        } else {
            Vec::new()
        }
    }
    fn is_recording(&self) -> bool {
        ON.load(SeqCst)
    }
}

/// Lines as they are sent; the end once the sender is gone.
struct Lines(mpsc::Receiver<Vec<u8>>, Vec<u8>);

impl Read for Lines {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.1.is_empty() {
            self.1 = self.0.recv().unwrap_or_default();
        }
        let n = self.1.len().min(buf.len());
        buf[..n].copy_from_slice(&self.1[..n]);
        self.1.drain(..n);
        Ok(n)
    }
}

/// The `channel.shown` connection of a client.
struct Loader(mpsc::Sender<Vec<u8>>, JoinHandle<String>);

fn settings() -> ConfigSettings {
    ConfigSettings::new(std::env::temp_dir().join("phoecord-test-voice-record-none.toml"))
}

impl Loader {
    fn connect(client: Option<u32>) -> Loader {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let sink: Sink = Arc::new(|_| {});
            let reader = BufReader::new(Lines(rx, Vec::new()));
            ipc::serving(client, || {
                serve_connection(reader, Vec::new(), &settings(), &sink)
            })
        });
        Loader(tx, thread)
    }

    /// Says the channel; back once the proxy has it.
    fn shows(&self, channel: u64) {
        for msg in [Msg::ChannelShown { channel }, Msg::MenuGet { id: 1 }] {
            let line: Vec<u8> = ipc::encode_line(&msg).unwrap().into();
            self.0.send(line).unwrap();
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    fn quit(self) {
        drop(self.0);
        assert_eq!(self.1.join().unwrap(), "closed");
    }
}

/// One message of `client` on a connection of its own.
fn say(client: Option<u32>, msg: &Msg) {
    let line: Vec<u8> = ipc::encode_line(msg).unwrap().into();
    let sink: Sink = Arc::new(|_| {});
    ipc::serving(client, || {
        serve_connection(&line[..], Vec::new(), &settings(), &sink)
    });
}

fn press(client: Option<u32>, channel: Option<u64>) {
    let click = Click {
        menu: "chat_bar".into(),
        channel_id: channel,
        ..Click::default()
    };
    say(client, &ipc::menu_action(PLUGIN_ID, BUTTON, &click));
}

fn action(client: Option<u32>, action: &str) {
    let modal = WINDOW;
    let event = UiEvent::ModalAction { modal, action };
    say(client, &ipc::modal_event(PLUGIN_ID, &event).unwrap());
}

/// The buttons of the newest window `client` was told to draw, or `closed`; empty: nothing new.
fn drawn(client: Option<u32>) -> Vec<String> {
    let mut last = Vec::new();
    while let Some(op) = modal_relay::shared().next(client, Duration::ZERO) {
        last = match op {
            ModalOp::Open { modal, .. } => {
                let modal: phoecord_core::Modal = modal.into();
                modal.buttons.into_iter().map(|b| b.id).collect()
            }
            ModalOp::Close { .. } => vec!["closed".into()],
            _ => last,
        };
    }
    last
}

#[test]
fn a_take_is_recorded_for_the_clicking_client_and_ends_with_it() {
    let dir = std::env::temp_dir().join(format!("phoecord-test-voice-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let paths = Paths {
        config: dir.join("config.toml"),
        data: dir.join("data"),
    };
    let mut on = Config::default();
    on.set_enabled(PLUGIN_ID, true).unwrap();
    let chain = Chain::new(vec![Box::new(VoiceMessages::new())]);
    let proxy = Proxy::new(paths, on, chain, false).unwrap();
    phoecord_plugins::register_strings(&proxy.shared.strings);
    let state = {
        let proxy = proxy.clone();
        move || {
            let items = UiHost::menu_items(&*proxy);
            items
                .into_iter()
                .find(|i| i.plugin == PLUGIN_ID)
                .unwrap()
                .on
        }
    };
    assert_eq!(state(), None, "no microphone: the loader hides the button");
    voice_record::lend(&proxy, |wanted| {
        assert!(WANTED.set(wanted).is_ok());
        Mic
    });
    set_ui(proxy.clone());
    assert_eq!(state(), Some(false));
    let wanted = || WANTED.get().unwrap()();
    assert!(!wanted(), "no window, no take");
    assert!(drawn(STABLE).is_empty() && drawn(CANARY).is_empty());

    // No channel is known: no window, and never the other client's channel.
    let canary = Loader::connect(CANARY);
    canary.shows(20);
    press(STABLE, None);
    assert!(drawn(STABLE).is_empty() && drawn(CANARY).is_empty());

    let stable = Loader::connect(STABLE);
    stable.shows(9);
    press(STABLE, Some(9));
    assert_eq!(drawn(STABLE), ["record", "cancel"]);
    action(STABLE, "record");
    assert_eq!(drawn(STABLE), ["stop", "cancel"]);
    assert!(ON.load(SeqCst) && wanted());
    assert_eq!(state(), Some(true), "the icon is lit");

    // The other client goes elsewhere: nothing to this take. Its own does: the take is kept.
    canary.shows(21);
    proxy.fire_timer(PLUGIN_ID, "tick");
    assert!(ON.load(SeqCst));
    stable.shows(10);
    proxy.fire_timer(PLUGIN_ID, "tick");
    assert!(!ON.load(SeqCst));
    assert_eq!(drawn(STABLE), ["send", "listen", "again", "cancel"]);

    // Escape closes the window, also one drawn again meanwhile.
    action(STABLE, "again");
    assert!(ON.load(SeqCst));
    let (modal, reason) = (WINDOW, CloseReason::Escape);
    let escape = UiEvent::ModalClosed { modal, reason };
    say(STABLE, &ipc::modal_event(PLUGIN_ID, &escape).unwrap());
    assert!(!ON.load(SeqCst));
    assert_eq!(drawn(STABLE), ["closed"]);

    // Another client quits: the take goes on. This one does: it ends, with nothing sent.
    press(STABLE, Some(10));
    action(STABLE, "record");
    canary.quit();
    assert!(ON.load(SeqCst));
    stable.quit();
    assert!(!ON.load(SeqCst));
    assert_eq!(state(), Some(false));

    // Switched off, the plugin hears nothing: the microphone is told to stop by itself.
    press(STABLE, Some(10));
    action(STABLE, "record");
    assert!(ON.load(SeqCst) && wanted());
    let mut off = Config::default();
    off.set_enabled(PLUGIN_ID, false).unwrap();
    proxy.apply(off);
    assert!(!wanted());
    let _ = std::fs::remove_dir_all(&dir);
}
