//! Requests of plugins to Discord (5.4.2) through the calls, with the real bridge: the test's
//! threads are Discord's, and one more is the loader's `phoecord-asks`.

use std::path::PathBuf;
use std::sync::atomic::AtomicU32;

use phoecord_android_bridge::{Asks, Names};
use phoecord_transport::host::Network;

use super::*;

const PATIENCE: Duration = Duration::from_secs(20);
/// Their places in [`names`].
const NETWORKING: u16 = 1;
const REQUEST_CALL: u16 = 2;
const HTTP: u16 = 3;
const WS: u16 = 4;
const ID: u16 = 5;
const METHOD_NAME: u16 = 6;
const URL: u16 = 7;
const HEADERS: u16 = 8;
const STATUS: u16 = 9;
const EVENT: u16 = 10;
/// The accounts of the tests, 920 and on, as the first part of a token: the store of messages that
/// wait is one for the process, and sets one timer for an account.
const TOKENS: [&str; 4] = ["OTIw.x.y", "OTIx.x.y", "OTIy.x.y", "OTIz.x.y"];

fn names() -> Names {
    let table =
        "\nNetworking\nNetworking.request\n@http\n@ws\nid\nmethod\nurl\nheaders\nstatus\nevent";
    Names::from_table(table).unwrap()
}

fn text(s: &str) -> Vec<u8> {
    [&[6][..], &(s.len() as u32).to_le_bytes(), s.as_bytes()].concat()
}

fn number(n: u32) -> Vec<u8> {
    [&[3][..], &n.to_le_bytes()].concat()
}

fn list(items: &[Vec<u8>]) -> Vec<u8> {
    let len = (items.len() as u32).to_le_bytes();
    [&[7][..], &len, &items.concat()].concat()
}

fn frame(kind: u8, module: u16, method: u16, fields: &[(u16, Vec<u8>)], body: &str) -> Vec<u8> {
    let mut args = [&[8][..], &(fields.len() as u32).to_le_bytes()].concat();
    for (field, value) in fields {
        args.extend(field.to_le_bytes());
        args.extend(value);
    }
    let mut out = vec![kind, 0];
    out.extend(module.to_le_bytes());
    out.extend(method.to_le_bytes());
    out.extend([0; 6]);
    out.extend((args.len() as u32).to_le_bytes());
    [out, args, body.as_bytes().to_vec()].concat()
}

/// A request of the client's, as account `n` of [`TOKENS`].
fn request(n: usize, id: u32) -> Vec<u8> {
    let token = list(&[text("Authorization"), text(TOKENS[n])]);
    let fields = [
        (ID, number(id)),
        (METHOD_NAME, text("GET")),
        (URL, text("https://discord.com/api/v9/users/@me")),
        (HEADERS, list(&[token])),
    ];
    frame(1, NETWORKING, REQUEST_CALL, &fields, "")
}

fn gateway(name: &str, d: &str) -> Vec<u8> {
    let fields = [(ID, number(3)), (EVENT, text("text"))];
    let body = format!(r#"{{"t":"{name}","s":1,"op":0,"d":{d}}}"#);
    batch(&[&frame(3, 0, WS, &fields, &body)])
}

/// The number of a request of ours, which is the first field we write.
fn asked(frame: &[u8]) -> Option<u32> {
    let id = u32::from_le_bytes(frame.get(24..28)?.try_into().ok()?);
    (frame[0] == 1 && id >= 0x1000_0000).then_some(id)
}

/// Java and Discord: every request of ours is answered with the message `50`.
fn java(frame_of_ours: &[u8]) -> Option<Vec<u8>> {
    let id = asked(frame_of_ours)?;
    let fields = [(ID, number(id)), (STATUS, number(200))];
    let body = r#"[{"id":"50","content":"first"}]"#;
    Some(batch(&[&frame(3, 0, HTTP, &fields, body)]))
}

/// The engine as the loader makes it, with ValidReply on.
struct Real {
    setup: Setup,
    files: PathBuf,
}

impl Drop for Real {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.files);
    }
}

/// Each test has its own account `n`.
fn real(n: usize) -> Real {
    let name = format!("phoecord-asks-{}-{n}", std::process::id());
    let files = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&files);
    let bridge = engine::bridge(names(), &files, false).unwrap();
    bridge.switch("valid_reply", true).unwrap();
    let setup = setup_with(Box::new(bridge));
    let (env, calls) = (setup.vm.env() as usize, setup.calls);
    // SAFETY: the fake's env serves every thread.
    std::thread::spawn(move || unsafe { calls.run_asking(env as *mut JNIEnv) });
    Real { setup, files }
}

impl Setup {
    /// A guest that is signed in, and whose client has asked something.
    fn signed_in(&self, n: usize, handle: i64) -> jobject {
        let host = self.known_host(handle);
        assert!(self.invoke(host, &request(n, 7)));
        let user = format!(r#"{{"user":{{"id":"{}"}},"guilds":[]}}"#, 920 + n);
        self.dispatch(handle, &gateway("READY", &user));
        self.vm.received();
        self.vm.dispatched();
        host
    }

    /// A reply to a message the client does not have.
    fn reply(&self, handle: i64, id: u32) {
        let d = format!(
            r#"{{"id":"{id}","channel_id":"10","type":19,"content":"yes",
            "author":{{"id":"7"}},"message_reference":{{"message_id":"50"}}}}"#
        );
        self.dispatch(handle, &gateway("MESSAGE_CREATE", &d));
    }

    /// The host's thread works until `done`.
    fn run_until(&self, host: jobject, handle: i64, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + PATIENCE;
        while !done() {
            assert!(Instant::now() < end, "nothing comes");
            self.run(host, handle);
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

fn holds(bytes: &[u8], text: &str) -> bool {
    bytes.windows(text.len()).any(|w| w == text.as_bytes())
}

#[test]
fn a_plugin_asks_discord_and_the_client_gets_what_it_learned() {
    let real = real(0);
    let s = &real.setup;
    *s.vm.java.lock().unwrap() = Some(java);
    let host = s.signed_in(0, 1);
    s.reply(1, 9200);
    let (mut sent, mut got) = (Vec::new(), Vec::new());
    s.run_until(host, 1, || {
        sent.extend(s.vm.received());
        got.extend(s.vm.dispatched());
        got.iter().any(|(_, b)| holds(b, "MESSAGE_UPDATE"))
    });
    assert_eq!(sent.len(), 1);
    assert!(holds(
        &sent[0],
        "/api/v9/channels/10/messages?limit=1&around=50"
    ));
    assert!(holds(&sent[0], TOKENS[0]));
    // Rust gets the update, and neither the answer nor an empty batch in its place.
    let id = asked(&sent[0]).unwrap().to_le_bytes();
    assert!(!got.iter().any(|(_, b)| b.windows(4).any(|w| w == id)));
    assert!(!got.iter().any(|(_, b)| b.len() == HEADER));
    let update = got.iter().find(|(_, b)| holds(b, "MESSAGE_UPDATE"));
    assert!(holds(&update.unwrap().1, r#""content":"first""#));
    assert_eq!(s.vm.references(), (1, 1));
}

#[test]
fn a_request_does_not_go_out_inside_a_call() {
    let real = real(1);
    let s = &real.setup;
    let host = s.signed_in(1, 1);
    s.reply(1, 9210);
    let end = Instant::now() + PATIENCE;
    while s.vm.tasks(host) == 0 {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(2));
    }
    // Java dispatches while Rust is calling it.
    calling(|| s.dispatch(1, &gateway("TYPING_START", "{}")));
    assert!(s.vm.received().is_empty());
    assert_eq!(s.vm.tasks(host), 2, "another turn is asked for");
    s.run(host, 1);
    assert_eq!(s.vm.received().len(), 1);
}

#[test]
fn a_guest_is_destroyed_while_a_plugin_waits_for_it() {
    let real = real(2);
    let s = &real.setup;
    let host = s.signed_in(2, 1);
    s.reply(1, 9220);
    let mut sent = Vec::new();
    s.run_until(host, 1, || {
        sent.extend(s.vm.received());
        !sent.is_empty()
    });
    // No answer has come, and none will.
    let started = Instant::now();
    s.destroy(1);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "it waits for nobody"
    );
    assert_eq!(s.vm.references(), (1, 0));

    // The thread is free for the next guest.
    *s.vm.java.lock().unwrap() = Some(java);
    let host = s.signed_in(2, 2);
    s.reply(2, 9221);
    s.run_until(host, 2, || {
        let got = s.vm.dispatched();
        got.iter().any(|(_, b)| holds(b, "MESSAGE_UPDATE"))
    });
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn java_that_throws_ends_the_request() {
    let real = real(3);
    let s = &real.setup;
    let host = s.signed_in(3, 1);
    s.vm.refuse_calls.store(true, Ordering::Relaxed);
    s.reply(1, 9230);
    let mut sent = 0;
    s.run_until(host, 1, || {
        sent += s.vm.received().len();
        sent == 1
    });
    s.vm.refuse_calls.store(false, Ordering::Relaxed);
    assert!(!s.vm.caught());
    // The next one goes out at once, long before the first would have run out of time.
    *s.vm.java.lock().unwrap() = Some(java);
    let started = Instant::now();
    s.reply(1, 9231);
    s.run_until(host, 1, || {
        let got = s.vm.dispatched();
        got.iter().any(|(_, b)| holds(b, "MESSAGE_UPDATE"))
    });
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(s.vm.references(), (1, 1));
}

/// The bridge with a timer that is always due and asks past the limits of a plugin.
struct Always {
    bridge: Bridge,
    net: Arc<Asks>,
    stop: AtomicBool,
    answered: AtomicU32,
    failed: AtomicU32,
}

impl Plugins for Arc<Always> {
    fn wants(&self, header: &[u8]) -> bool {
        self.bridge.wants(header)
    }
    fn on_invoke(&self, guest: Option<i64>, frame: &[u8]) -> Invoke {
        self.bridge.on_invoke(guest, frame)
    }
    fn on_dispatch(&self, guest: i64, batch: &[u8]) -> Option<Vec<u8>> {
        self.bridge.on_dispatch(guest, batch)
    }
    fn take_events(&self, guest: i64) -> Vec<Vec<u8>> {
        self.bridge.take_events(guest)
    }
    fn next_timer(&self) -> Option<Instant> {
        None
    }
    fn fire_timers(&self, _: Instant) -> Vec<i64> {
        Vec::new()
    }
    fn closed(&self, guest: i64) {
        self.bridge.closed(guest);
    }
    fn list(&self) -> Vec<Plugin> {
        Vec::new()
    }
    fn switch(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn change(&self, _: &str, _: &str, _: Change) -> Result<(), String> {
        Ok(())
    }
    fn take_answers(&self, guest: i64, batch: &[u8]) -> Option<Vec<u8>> {
        self.bridge.take_answers(guest, batch)
    }
    fn has_asks(&self, guest: i64) -> bool {
        self.bridge.has_asks(guest)
    }
    fn take_ask(&self, guest: i64) -> Option<(u32, Vec<u8>)> {
        self.bridge.take_ask(guest)
    }
    fn ask_failed(&self, guest: i64, id: u32) {
        self.bridge.ask_failed(guest, id);
    }
    fn next_asking(&self) -> Option<Instant> {
        None
    }
    fn fire_asking(&self, _: Due) -> Vec<i64> {
        let got = self.net.rest(Some(920), "GET", "/ask", None, None);
        match got {
            Ok(_) => &self.answered,
            Err(_) => &self.failed,
        }
        .fetch_add(1, Ordering::Relaxed);
        Vec::new()
    }
}

/// Guests come and go on two threads, each with requests of ours open, while a third thread asks
/// without a pause. The fake ends the run at the first bad reference or handle, and a request that
/// is forgotten would hold the run up for its whole time limit.
#[test]
fn requests_and_guests_that_go_away_do_not_meet() {
    let files = std::env::temp_dir().join(format!("phoecord-asks-race-{}", std::process::id()));
    let net = Arc::new(Asks::new(|_, _| true));
    let engine = engine::new(&files, false, net.clone()).unwrap();
    let always = Arc::new(Always {
        bridge: Bridge::with_asks(names(), engine, net.clone()),
        net,
        stop: AtomicBool::new(false),
        answered: AtomicU32::new(0),
        failed: AtomicU32::new(0),
    });
    let s = setup_with(Box::new(always.clone()));
    *s.vm.java.lock().unwrap() = Some(java);
    let started = Instant::now();
    std::thread::scope(|scope| {
        let (calls, env, plugins) = (s.calls, s.vm.env() as usize, always.clone());
        let asking = scope.spawn(move || {
            // SAFETY: the fake's env serves every thread, and this one asks from now on.
            unsafe { calls.may_ask(env as *mut JNIEnv) };
            while !plugins.stop.load(Ordering::Relaxed) {
                plugins.fire_asking((None, String::new(), String::new()));
            }
        });
        let guests: Vec<_> = (0..2)
            .map(|thread| {
                let s = &s;
                scope.spawn(move || {
                    for round in 0..200 {
                        let handle = 1 + thread + 2 * round;
                        let host = s.vm.host();
                        lock(&s.calls.guests).pair(handle, {
                            // SAFETY: the fake's env and a live host.
                            unsafe { jni!(s.vm.env(), NewWeakGlobalRef, host) as usize }
                        });
                        for id in 0..3 + round as u32 % 3 {
                            assert!(s.invoke(host, &request(0, id)));
                            s.dispatch(handle, &batch(&[b"message"]));
                            s.run(host, handle);
                        }
                        s.destroy(handle);
                    }
                })
            })
            .collect();
        for guest in guests {
            guest.join().unwrap();
        }
        always.stop.store(true, Ordering::Relaxed);
        asking.join().unwrap();
    });
    assert!(
        started.elapsed() < Duration::from_secs(14),
        "one was forgotten"
    );
    assert!(always.answered.load(Ordering::Relaxed) > 0);
    assert_eq!(s.vm.references(), (400, 0));
    let _ = std::fs::remove_dir_all(&files);
}
