//! VoiceTimeMachine's capture on a proxy launch: the last seconds of what a client plays, taken in
//! this process (`phoecord_loader::loopback`) and kept in memory for the plugin to save.
//!
//! A loader that can draw the red mark opens a `replay.sub` connection. [`serve`] runs on that
//! connection's thread as long as it is open: every [`TICK`] it asks
//! [`phoecord_plugins::voice_time_machine::keeper`] whether to capture (the plugin on, its notice
//! shown, you in voice), and pushes what is so to the loader. The loader is told that sound is kept
//! before the capture begins, and a push that cannot be written ends it, so nothing is ever kept
//! without a client that shows it. With the connection the buffer goes too: Discord was closed.

use crate::ipc::reply_to;
use phoecord_loader::ipc::{Msg, WireReplay};
use phoecord_plugins::voice_time_machine::keeper::Keeper;
use phoecord_plugins::voice_time_machine::place::shared_places;
use phoecord_plugins::voice_time_machine::ring::{Recorder, Ring};
use phoecord_plugins::voice_time_machine::{PLUGIN_ID, shared_buffers};
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often the rules are asked; also how soon a switch or the end of a call is noticed.
pub const TICK: Duration = Duration::from_millis(500);

/// The client process the event being handled on this thread or task is of.
pub fn client() -> Option<u32> {
    phoecord_loader::ipc::served_client().or_else(|| {
        crate::mic_relay::CLIENT
            .try_with(|peer| crate::peer::process_of(*peer))
            .ok()
            .flatten()
    })
}

/// A running capture; it stops when it is dropped.
pub trait Capture {
    /// Why it is over; `None` while it runs.
    fn ended(&self) -> Option<String>;
}

/// Where the sound comes from.
pub trait Source {
    /// Fills `ring` with what `client` plays.
    fn start(
        &self,
        client: Option<u32>,
        ring: Arc<Mutex<Ring>>,
    ) -> Result<Box<dyn Capture>, String>;
}

/// Windows' process loopback; everywhere else there is none.
pub struct Windows;

#[cfg(windows)]
impl Capture for phoecord_loader::loopback::Loopback {
    fn ended(&self) -> Option<String> {
        phoecord_loader::loopback::Loopback::ended(self)
    }
}

impl Source for Windows {
    #[cfg(windows)]
    fn start(
        &self,
        client: Option<u32>,
        ring: Arc<Mutex<Ring>>,
    ) -> Result<Box<dyn Capture>, String> {
        let client = client.ok_or("the client's process is not known")?;
        let mut recorder = Recorder::new(ring)?;
        let hear = move |samples: &[f32]| recorder.hear(samples, Instant::now());
        let capture = phoecord_loader::loopback::Loopback::start(client, hear)?;
        Ok(Box::new(capture))
    }

    #[cfg(not(windows))]
    fn start(&self, _: Option<u32>, ring: Arc<Mutex<Ring>>) -> Result<Box<dyn Capture>, String> {
        Recorder::new(ring)?;
        Err("only on Windows".into())
    }
}

/// Serves the `replay.sub` connection of `client` until writing to it fails; why it ended.
/// `seconds` is how much to keep, `None` while the plugin is off.
pub fn serve<W: Write>(
    writer: &mut W,
    client: Option<u32>,
    seconds: &dyn Fn() -> Option<u32>,
    source: &dyn Source,
    tick: Duration,
) -> String {
    let buffers = shared_buffers();
    let places = shared_places();
    let open = buffers.open(
        client,
        seconds().unwrap_or(phoecord_plugins::voice_time_machine::DEFAULT_SECONDS),
    );
    let mut keeper = Keeper::default();
    let mut capture: Option<Box<dyn Capture>> = None;
    // One line in the log for each reason, until a capture works.
    let mut said: Option<String> = None;
    let mut keeps = 0;
    loop {
        let now = Instant::now();
        let set = seconds();
        if let Some(seconds) = set.filter(|s| *s != keeps) {
            keeps = seconds;
            open.buffer.ring().set_seconds(seconds);
        }
        let on = set.is_some() && buffers.told();
        let mut fail = |why: String| {
            if said.as_ref() != Some(&why) {
                tracing::warn!("{PLUGIN_ID}: the call's sound is not kept: {why}");
                said = Some(why.clone());
            }
            open.buffer.set_error(Some(why));
        };
        let ended = capture.as_ref().and_then(|c| c.ended());
        let alive = capture.is_some() && ended.is_none();
        if let Some(why) = ended {
            fail(why);
        }
        let step = keeper.step(on, places.channel(client, now), alive, now);
        if step.stop {
            // Waits for its thread: nothing is written into the ring after this.
            capture = None;
        }
        if step.drop {
            open.buffer.ring().clear();
            open.buffer.set_error(None);
        }
        let mut push = |state| {
            let seconds = keeps;
            reply_to(writer, &Msg::ReplayPush { state, seconds })
                .map_err(|e| format!("replay push: write failed: {e}"))
        };
        if step.start {
            // The mark first.
            if let Err(e) = push(WireReplay::Recording) {
                return e;
            }
            match source.start(client, open.buffer.ring.clone()) {
                Ok(started) => {
                    capture = Some(started);
                    open.buffer.set_error(None);
                    tracing::info!("{PLUGIN_ID}: keeping the last {keeps} s of the call");
                }
                Err(why) => fail(why),
            }
            keeper.started(capture.is_some(), now);
            if capture.is_some() {
                said = None;
            }
        }
        let state = match () {
            _ if keeper.capturing() => WireReplay::Recording,
            _ if !on => WireReplay::Off,
            _ if !open.buffer.ring().is_empty() => WireReplay::Left,
            _ => WireReplay::Idle,
        };
        if let Err(e) = push(state) {
            return e;
        }
        std::thread::sleep(tick);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoecord_loader::ipc;
    use phoecord_plugins::voice_time_machine::place::Follow;
    use phoecord_plugins::voice_time_machine::{Buffers, VoiceTimeMachine};
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
    use std::sync::mpsc::{Receiver, Sender, channel};

    const TICK: Duration = Duration::from_millis(5);

    /// The loader's end: every state the proxy pushes.
    struct Pipe(Sender<WireReplay>);

    impl Write for Pipe {
        fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
            let msg = ipc::decode_line(line.strip_suffix(b"\n").unwrap()).unwrap();
            let Msg::ReplayPush { state, .. } = msg else {
                panic!("{msg:?}")
            };
            self.0
                .send(state)
                .map_err(|_| std::io::Error::from(std::io::ErrorKind::BrokenPipe))?;
            Ok(line.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Captures five seconds at once, or refuses.
    #[derive(Default)]
    struct Fake {
        running: Arc<AtomicUsize>,
        started: AtomicUsize,
        refuses: AtomicBool,
    }

    struct Running(Arc<AtomicUsize>);

    impl Capture for Running {
        fn ended(&self) -> Option<String> {
            None
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl Source for Fake {
        fn start(
            &self,
            _: Option<u32>,
            ring: Arc<Mutex<Ring>>,
        ) -> Result<Box<dyn Capture>, String> {
            if self.refuses.load(Ordering::SeqCst) {
                return Err("no device".into());
            }
            let mut ring = ring.lock().unwrap();
            (0..250).for_each(|_| ring.push(&[0xF8, 1]));
            self.running.fetch_add(1, Ordering::SeqCst);
            self.started.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(Running(self.running.clone())))
        }
    }

    /// Waits until the loader is told `state`; what it was told until then.
    fn until(rx: &Receiver<WireReplay>, state: WireReplay) -> Vec<WireReplay> {
        let mut told = Vec::new();
        while told.last() != Some(&state) {
            told.push(rx.recv_timeout(Duration::from_secs(10)).expect("a push"));
        }
        told
    }

    fn voice(f: &mut Follow, channel: &str) {
        let frame = format!(r#"{{"d":{{"user_id":"7","session_id":"s","channel_id":{channel}}}}}"#);
        let frame = phoecord_core::Val::from_json(serde_json::from_str(&frame).unwrap());
        f.frame(Some(7), "VOICE_STATE_UPDATE", &frame);
    }

    /// The notice as shown: the plugin hears one frame.
    fn tell(buffers: &Buffers) {
        use phoecord_core::{Event, Plugin, Val};
        phoecord_plugins::voice_time_machine::set_capturing(client);
        VoiceTimeMachine::new().on_event(
            &mut phoecord_plugin_runtime::NullHost::default(),
            Event::Dispatch {
                name: "TYPING_START",
                payload: &mut Val::map(),
                extra: &mut Vec::new(),
            },
        );
        assert!(buffers.told());
    }

    /// One client from the switch to its end: the shared state is this test's alone.
    #[test]
    fn it_keeps_sound_only_in_a_call_and_always_with_the_mark() {
        const CLIENT: Option<u32> = Some(4_000_000_001);
        let (tx, rx) = channel();
        let fake = Fake::default();
        // 0: the plugin is off.
        let seconds = AtomicU32::new(0);
        std::thread::scope(|s| {
            let served = s.spawn(|| {
                let set = || Some(seconds.load(Ordering::SeqCst)).filter(|s| *s > 0);
                serve(&mut Pipe(tx), CLIENT, &set, &fake, TICK)
            });
            let mut place = shared_places().follow(CLIENT);
            voice(&mut place, "\"1\"");
            until(&rx, WireReplay::Off);
            seconds.store(30, Ordering::SeqCst);
            std::thread::sleep(TICK * 10);
            assert_eq!(fake.started.load(Ordering::SeqCst), 0, "not told yet");
            tell(&shared_buffers());
            let told = until(&rx, WireReplay::Recording);
            assert!(told[..told.len() - 1].iter().all(|t| *t == WireReplay::Off));
            until(&rx, WireReplay::Recording);
            assert_eq!(fake.running.load(Ordering::SeqCst), 1);
            voice(&mut place, "\"2\"");
            std::thread::sleep(TICK * 10);
            assert_eq!(fake.started.load(Ordering::SeqCst), 1, "moved");
            voice(&mut place, "null");
            until(&rx, WireReplay::Left);
            assert_eq!(fake.running.load(Ordering::SeqCst), 0);
            seconds.store(0, Ordering::SeqCst);
            until(&rx, WireReplay::Off);
            seconds.store(30, Ordering::SeqCst);
            until(&rx, WireReplay::Idle);
            fake.refuses.store(true, Ordering::SeqCst);
            voice(&mut place, "\"3\"");
            until(&rx, WireReplay::Recording);
            until(&rx, WireReplay::Idle);
            voice(&mut place, "null");
            std::thread::sleep(TICK * 10);
            fake.refuses.store(false, Ordering::SeqCst);
            voice(&mut place, "\"3\"");
            while fake.running.load(Ordering::SeqCst) == 0 {
                std::thread::yield_now();
            }
            // Discord closes.
            drop(rx);
            assert!(served.join().unwrap().contains("write failed"));
            assert_eq!(fake.running.load(Ordering::SeqCst), 0);
        });
    }
}
