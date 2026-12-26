//! `Host::rest` over the bridge: the test's thread is Discord's `wasm-guest`, and a second one
//! runs the timers of the plugins that ask.

use super::*;
use crate::{Due, ONLY_A_TIMER, waits_here};
use phoecord_core::plugin::TIMER_EVENT;
use phoecord_plugins as p;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};

const PATIENCE: Duration = Duration::from_secs(20);
/// A field of a request we know nothing about.
const OTHER: u16 = 425;
/// base64 of `901`.
const TOKEN_2: &str = "OTAx.x.y";
const LATE: &str = p::late::TAG;

/// What came of each `rest`.
type Said = Arc<Mutex<Vec<Result<(u16, Option<Value>), String>>>>;

/// Asks `GET /ask/<tag>` when a timer fires, and at once on `ASK_NOW`; says what it got.
struct Asker(Manifest, Said);

impl Plugin for Asker {
    fn manifest(&self) -> &Manifest {
        &self.0
    }
    fn wants(&self, event: &EventKind) -> bool {
        matches!(event, EventKind::Dispatch { name }
            if ["ASK_NOW", "ASK_SOON", "ASK_TWICE", TIMER_EVENT].contains(name))
    }
    fn wants_gateway(&self) -> bool {
        true
    }
    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        let Event::Dispatch { name, payload, .. } = event else {
            return Verdict::Pass;
        };
        if name == "ASK_SOON" || name == "ASK_TWICE" {
            host.schedule_as_event(50, name).unwrap();
            return Verdict::Pass;
        }
        let tag = payload.str_at(&["d", "tag"]).unwrap_or(name).to_string();
        for _ in 0..if tag == "ASK_TWICE" { 2 } else { 1 } {
            let got = host.rest("GET", &format!("/ask/{tag}"), None);
            let got = got.map(|r| (r.status, r.body.map(|b| b.to_json())));
            self.1.lock().unwrap().push(got);
        }
        Verdict::Pass
    }
}

fn asks() -> Asks {
    Asks::new(|plugin, tag| plugin != "quiet" || tag.starts_with(LATE))
}

fn asker(net: Asks) -> (Test, Said) {
    let said = Said::default();
    let manifest = Manifest::new("asker", "asker", "0", "");
    let test = Test::asking(vec![Box::new(Asker(manifest, said.clone()))], net);
    (test, said)
}

/// A request of ours as Java gets it.
pub struct Asked {
    pub guest: i64,
    pub id: u32,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub others: Vec<(u16, Vec<u8>)>,
    pub body: Vec<u8>,
}

impl Asked {
    fn read(guest: i64, id: u32, frame: &[u8]) -> Asked {
        assert_eq!(wire::called(frame), Some((NAMES.networking, NAMES.request)));
        let frame = Frame::parse(frame).unwrap();
        assert_eq!(frame.call_id, 1, "as the client's");
        let mut asked = Asked {
            guest,
            id: 0,
            method: String::new(),
            url: String::new(),
            headers: Vec::new(),
            others: Vec::new(),
            body: frame.body.to_vec(),
        };
        wire::Reader(frame.args)
            .record(|field, value| {
                match field {
                    f if f == NAMES.id => asked.id = value.number_u32()?,
                    f if f == NAMES.method => asked.method = value.str()?.into(),
                    f if f == NAMES.url => asked.url = value.str()?.into(),
                    f if f == NAMES.headers => {
                        let headers = value.headers()?.into_iter();
                        asked.headers = headers.map(|(n, v)| (n.into(), v.into())).collect();
                    }
                    _ => asked.others.push((field, value.raw()?.to_vec())),
                }
                Some(())
            })
            .unwrap();
        assert_eq!(asked.id, id);
        asked
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(n, _)| n == name);
        found.map(|(_, v)| v.as_str())
    }
}

/// Runs what `next_asking` waits for, on this thread, which may wait for Discord.
fn fire(bridge: &Bridge, turns: Sender<i64>) {
    waits_here(Box::new(move |guest| turns.send(guest).is_ok()));
    for timer in due(bridge) {
        bridge.fire_asking(timer);
    }
}

fn due(bridge: &Bridge) -> Vec<Due> {
    let at = bridge.next_asking().expect("a timer");
    std::thread::sleep(at.saturating_duration_since(Instant::now()));
    assert!(bridge.next_timer().is_none(), "for the other thread");
    bridge.take_asking(at)
}

impl Test {
    /// The asking timers run on a thread of their own while `discord` plays Discord's.
    pub fn while_asking(&self, discord: impl FnOnce(&Receiver<i64>)) {
        let (tx, rx) = channel();
        std::thread::scope(|scope| {
            let asking = scope.spawn(move || fire(&self.bridge, tx));
            discord(&rx);
            asking.join().unwrap();
        });
        assert_eq!(rx.try_iter().count(), 0, "a turn nobody expected");
    }

    /// The turn a request has asked for: Java gets it.
    pub fn asked(&self, turns: &Receiver<i64>) -> Asked {
        let guest = turns.recv_timeout(PATIENCE).expect("no request");
        assert!(self.bridge.has_asks(guest));
        let ask = self.bridge.take_ask(guest).unwrap();
        assert!(self.bridge.take_ask(guest).is_none());
        assert!(!ask.rusts);
        Asked::read(guest, ask.id, &ask.frame)
    }

    /// Java's answer, alone in its batch.
    pub fn answers(&self, asked: &Asked, status: u32, body: &Value) {
        let record = answer(asked.id, status, body.to_string().as_bytes());
        let batch = with_events(&[], &[record]).unwrap();
        let left = self.bridge.take_answers(asked.guest, &batch);
        assert_eq!(left, Some(Vec::new()), "Rust does not hear of it");
    }

    /// The client has asked Discord something as `token`'s account.
    fn client(&self, guest: i64, id: u32, token: &str) {
        let headers = [
            string("Authorization"),
            string(token),
            string("X-Super-Properties"),
            string("props"),
            string("X-Fingerprint"),
            string("not ours to repeat"),
        ];
        let headers: Vec<_> = headers.chunks(2).map(list).collect();
        let args = record(&[
            (NAMES.id, number(id)),
            (NAMES.method, string("GET")),
            (NAMES.url, string("https://discord.com/api/v9/users/@me")),
            (NAMES.headers, list(&headers)),
            (OTHER, vec![2]),
        ]);
        let call = Frame {
            kind: wire::CALL,
            module: NAMES.networking,
            method: NAMES.request,
            call_id: 1,
            args: &args,
            body: b"",
        };
        let passed = self.bridge.on_invoke(Some(guest), &call.encode().unwrap());
        assert_eq!(passed, Invoke::Pass);
    }

    fn soon(&self, guest: i64, name: &str) {
        self.message(guest, SOCKET, &event(name, 5, json!({})));
    }
}

/// A bridge whose client has made a request, and a timer that will ask.
fn ready_to_ask(net: Asks) -> (Test, Said) {
    let (test, said) = asker(net);
    test.client(GUEST, 7, TOKEN);
    test.passes(ready(ME, 10));
    test.soon(GUEST, "ASK_SOON");
    (test, said)
}

fn only(said: &Said) -> Result<(u16, Option<Value>), String> {
    let mut said = said.lock().unwrap();
    assert_eq!(said.len(), 1, "{said:?}");
    said.pop().unwrap()
}

#[test]
fn a_request_goes_out_like_the_clients_and_its_answer_comes_back() {
    let (test, said) = ready_to_ask(asks());
    test.while_asking(|turns| {
        let asked = test.asked(turns);
        assert_eq!(asked.guest, GUEST);
        assert!((0x4000_0000..=0x7fff_ffff).contains(&asked.id));
        assert_eq!(asked.method, "GET");
        assert_eq!(asked.url, "https://discord.com/api/v9/ask/ASK_SOON");
        assert_eq!(asked.header("authorization"), Some(TOKEN));
        assert_eq!(asked.header("x-super-properties"), Some("props"));
        assert_eq!(asked.headers.len(), 2, "no others, and no type of a body");
        assert_eq!(asked.others, [(OTHER, vec![2])]);
        assert!(asked.body.is_empty());

        // An event without a status is not the answer, and still not Rust's.
        let args = record(&[(NAMES.id, number(asked.id))]);
        let progress = host_event(NAMES.http, &args, b"");
        let theirs = [answer(7, 200, b"{}"), ws(9, &json!({"op": 11}))];
        let batch = with_events(&[], &[theirs[0].clone(), progress, theirs[1].clone()]);
        let left = test.bridge.take_answers(GUEST, &batch.unwrap());
        assert_eq!(left, with_events(&[], &theirs));
        assert!(said.lock().unwrap().is_empty());
        test.answers(&asked, 200, &json!({"a": 1}));
    });
    assert_eq!(only(&said), Ok((200, Some(json!({"a": 1})))));
    // Nothing of ours is open any more.
    let batch = with_events(&[], &[answer(7, 200, b"{}")]).unwrap();
    assert_eq!(test.bridge.take_answers(GUEST, &batch), None);
}

#[test]
fn an_event_on_discords_thread_is_refused_at_once() {
    let (test, said) = ready_to_ask(asks());
    let started = Instant::now();
    for _ in 0..20 {
        test.soon(GUEST, "ASK_NOW");
    }
    assert!(started.elapsed() < Duration::from_secs(5));
    let refused = std::mem::take(&mut *said.lock().unwrap());
    assert_eq!(refused, vec![Err(ONLY_A_TIMER.to_string()); 20]);
    assert!(p::late::asks_later(ONLY_A_TIMER));
    assert!(!test.bridge.has_asks(GUEST));
    // They have cost the plugin nothing: at most five requests may go out in five seconds.
    test.while_asking(|turns| {
        let asked = test.asked(turns);
        test.answers(&asked, 204, &json!(null));
    });
    assert!(only(&said).is_ok());
}

#[test]
fn a_request_without_an_answer_ends() {
    let short = Duration::from_millis(150);
    let (test, said) = ready_to_ask(asks().with_limits(short, PATIENCE));
    let mut late = None;
    test.while_asking(|turns| late = Some(test.asked(turns)));
    assert_eq!(only(&said), Err("the request timed out".into()));
    // The answer after all: thrown away, and once more.
    let late = late.unwrap();
    test.answers(&late, 200, &json!({}));
    test.answers(&late, 200, &json!({}));

    // No turn comes, as with the app in the background: it is not sent later.
    test.soon(GUEST, "ASK_SOON");
    test.while_asking(|turns| assert_eq!(turns.recv_timeout(PATIENCE), Ok(GUEST)));
    assert_eq!(only(&said), Err("the request timed out".into()));
    assert!(test.bridge.take_ask(GUEST).is_none());
}

#[test]
fn an_event_does_not_wait_again_and_again() {
    let short = Duration::from_millis(150);
    let (test, said) = asker(asks().with_limits(PATIENCE, short));
    test.client(GUEST, 7, TOKEN);
    test.passes(ready(ME, 10));
    test.soon(GUEST, "ASK_TWICE");
    test.while_asking(|turns| drop(test.asked(turns)));
    let said = std::mem::take(&mut *said.lock().unwrap());
    let why = [
        "the request timed out",
        "this event has waited long enough for Discord",
    ];
    assert_eq!(said, why.map(|w| Err(w.to_string())));
}

#[test]
fn a_guest_that_goes_away_ends_its_requests() {
    let (test, said) = ready_to_ask(asks());
    test.while_asking(|turns| {
        turns.recv_timeout(PATIENCE).unwrap();
        test.bridge.closed(GUEST);
        // Its number is given to the next one, which has nothing of it.
        test.client(GUEST, 1, TOKEN);
        assert!(!test.bridge.has_asks(GUEST));
    });
    let error = only(&said).unwrap_err();
    assert_eq!(error, "Discord closed the window the request was for");
}

#[test]
fn what_java_does_not_take_or_cannot_send_is_an_error() {
    let (test, said) = ready_to_ask(asks());
    test.while_asking(|turns| {
        let asked = test.asked(turns);
        test.bridge.ask_failed(GUEST, asked.id, false);
    });
    let not_taken = Err("Discord did not take the request".to_string());
    assert_eq!(only(&said), not_taken);

    // No turn: the receiver is gone.
    test.soon(GUEST, "ASK_SOON");
    std::thread::scope(|scope| {
        let (deaf, _) = channel();
        scope.spawn(|| fire(&test.bridge, deaf));
    });
    assert_eq!(only(&said), not_taken);
    assert!(!test.bridge.has_asks(GUEST));

    test.soon(GUEST, "ASK_SOON");
    test.while_asking(|turns| {
        let asked = test.asked(turns);
        test.answers(&asked, 0, &json!("some text of Java's"));
    });
    assert_eq!(only(&said), Err("the request failed".into()));
}

#[test]
fn discords_limits_and_a_refused_session_are_kept() {
    let (test, said) = ready_to_ask(asks());
    test.while_asking(|turns| {
        let asked = test.asked(turns);
        test.answers(&asked, 429, &json!({"retry_after": 600.0}));
    });
    assert_eq!(only(&said).unwrap().0, 429);
    test.soon(GUEST, "ASK_SOON");
    test.while_asking(|_| ());
    let error = only(&said).unwrap_err();
    assert!(error.starts_with("rate limited by Discord"), "{error}");

    let (test, said) = ready_to_ask(asks());
    test.while_asking(|turns| {
        let asked = test.asked(turns);
        test.answers(&asked, 401, &json!({}));
    });
    assert_eq!(only(&said).unwrap().0, 401);
    test.soon(GUEST, "ASK_SOON");
    test.while_asking(|_| ());
    assert!(only(&said).unwrap_err().contains("not signed in"));
}

#[test]
fn before_the_client_has_asked_anything_nobody_can() {
    let (test, said) = asker(asks());
    test.passes(ready(ME, 10));
    test.soon(GUEST, "ASK_SOON");
    test.while_asking(|_| ());
    assert!(only(&said).unwrap_err().contains("not signed in"));
}

#[test]
fn two_guests_have_their_own_requests() {
    let (test, said) = asker(asks());
    let other = GUEST + 1;
    test.client(GUEST, 7, TOKEN);
    test.client(other, 7, TOKEN_2);
    test.message(GUEST, SOCKET, &ready(ME, 10));
    test.message(other, SOCKET, &ready(901, 11));
    test.soon(other, "ASK_SOON");
    test.while_asking(|turns| {
        let asked = test.asked(turns);
        assert_eq!(asked.guest, other);
        assert_eq!(asked.header("authorization"), Some(TOKEN_2));
        // The same number in the other guest is Rust's own.
        let batch = with_events(&[], &[answer(asked.id, 200, b"{}")]).unwrap();
        assert_eq!(test.bridge.take_answers(GUEST, &batch), None);
        test.answers(&asked, 200, &json!({}));
    });
    assert_eq!(only(&said).unwrap().0, 200);
}

#[test]
fn our_numbers_keep_away_from_rusts() {
    let (test, said) = asker(asks());
    test.client(GUEST, 0x4000_0100, TOKEN);
    test.passes(ready(ME, 10));
    test.soon(GUEST, "ASK_SOON");
    let mut id = 0;
    test.while_asking(|turns| {
        let asked = test.asked(turns);
        assert!(asked.id < 0x1000_0000, "{:x}", asked.id);
        // Rust takes it all the same: its request fails, and ours goes on.
        let call = super::plugins::call(asked.id, "GET", "/users/@me", &[], b"");
        let Invoke::Answer { event } = test.bridge.on_invoke(Some(GUEST), &call) else {
            panic!("it went out");
        };
        let frame = Frame::parse(&event).unwrap();
        let failed = [(NAMES.id, asked.id.into()), (NAMES.status, 0)];
        assert_eq!(frame.args, wire::number_record(&failed));
        test.answers(&asked, 200, &json!({}));
        id = asked.id;
    });
    assert_eq!(only(&said).unwrap().0, 200);
    // Now it is free.
    let call = super::plugins::call(id, "GET", "/users/@me", &[], b"");
    assert_eq!(test.bridge.on_invoke(Some(GUEST), &call), Invoke::Pass);
}

#[test]
fn a_cut_or_damaged_answer_never_panics() {
    let (test, said) = ready_to_ask(asks().with_limits(Duration::from_secs(2), PATIENCE));
    test.while_asking(|turns| {
        let asked = test.asked(turns);
        let batch = with_events(&[], &[answer(asked.id, 200, b"{}")]).unwrap();
        for cut in 0..batch.len() {
            let _ = test.bridge.take_answers(GUEST, &batch[..cut]);
        }
        for at in 0..batch.len() {
            for value in [0, 9, 0x7f, 0xff] {
                let mut damaged = batch.clone();
                damaged[at] = value;
                let _ = test.bridge.take_answers(GUEST, &damaged);
            }
        }
    });
    let said = said.lock().unwrap();
    assert!(!format!("{said:?}").contains(TOKEN));
}

/// Runs `ask` where a plugin may wait.
fn on_the_asking_thread<R: Send>(ask: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        let asking = scope.spawn(|| {
            waits_here(Box::new(|_| false));
            ask()
        });
        asking.join().unwrap()
    })
}

#[test]
fn a_fetch_goes_to_the_plugins_hosts_without_anything_of_discords() {
    use phoecord_transport::host::Network;
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = calls.clone();
    let net = asks().with_fetch(Box::new(move |call| {
        seen.lock().unwrap().push(call);
        Ok(crate::Fetched {
            status: 200,
            headers: vec![
                ("content-type".into(), "application/json".into()),
                ("set-cookie".into(), "a=b".into()),
            ],
            body: br#"{"a":1}"#.to_vec(),
        })
    }));
    let allowed = ["example.org".to_string()];
    let get = |url| net.fetch(&allowed, "GET", url, None, None);
    let error = get("https://example.org/x").unwrap_err();
    assert_eq!(error, ONLY_A_TIMER, "nobody waits on Discord's thread");
    on_the_asking_thread(|| {
        for bad in [
            "https://other.org/x",
            "http://example.org/x",
            "https://example.org:8443/x",
            "https://a:b@example.org/x",
        ] {
            assert!(get(bad).is_err(), "{bad}");
        }
        let token = [("Authorization", TOKEN)];
        let url = "https://example.org/x";
        assert!(
            net.fetch_with(&allowed, "GET", url, &token, None, None)
                .is_err()
        );
        let got = get("https://EXAMPLE.org/x?y=1").unwrap();
        assert_eq!(got.body.unwrap().to_json(), json!({"a": 1}));
        assert_eq!(
            got.headers,
            [("content-type".into(), "application/json".into())]
        );
    });
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        (calls[0].method, &*calls[0].url),
        ("GET", "https://example.org/x?y=1")
    );
    assert_eq!(calls[0].headers.len(), 1, "the user agent");
    assert!(calls[0].timeout <= Duration::from_secs(15));
}

#[test]
fn dearrow_names_a_video_a_moment_after_its_message() {
    let net = asks().with_fetch(Box::new(|call| {
        assert!(
            call.url
                .starts_with("https://sponsor.ajay.app/api/branding?videoID=")
        );
        Ok(crate::Fetched {
            status: 200,
            headers: Vec::new(),
            body: br#"{"titles":[{"title":"calm","votes":1}],"thumbnails":[]}"#.to_vec(),
        })
    }));
    let test = Test::asking(vec![Box::new(p::dearrow::Dearrow::new())], net);
    test.client(GUEST, 7, TOKEN);
    test.passes(ready(ME, 10));
    let mut message = chat(10, 70077, "look");
    message["embeds"] = json!([{
        "provider": {"name": "YouTube"}, "title": "WOW",
        "video": {"url": "https://www.youtube.com/embed/abcdefghijk"},
    }]);
    test.passes(event("MESSAGE_CREATE", 2, message.clone()));
    test.while_asking(|_| ());
    let updates = test.bridge.take_events(GUEST);
    assert_eq!(updates.len(), 1);
    let update = body(&updates[0]);
    assert_eq!(update["t"], "MESSAGE_UPDATE");
    assert_eq!(update["d"]["embeds"][0]["title"], "calm");
    // Known now, so the page has it at once.
    test.request(Some(GUEST), 8, TOKEN, "GET", HISTORY);
    let page = json!([message]).to_string();
    let new = test.records(GUEST, &[answer(8, 200, page.as_bytes())]);
    assert_eq!(body(&new[0])[0]["embeds"][0]["title"], "calm");
}

#[test]
fn a_link_you_receive_gets_a_preview_from_the_mirror() {
    let page = r#"<html><head><meta property="og:title" content="Somebody (@a)">
        <meta property="og:description" content="the post"></head></html>"#;
    let net = asks().with_fetch(Box::new(|call| {
        assert_eq!(call.url, "https://fixupx.com/a/status/1");
        Ok(crate::Fetched {
            status: 200,
            headers: vec![("content-type".into(), "text/html".into())],
            body: page.into(),
        })
    }));
    let test = Test::asking(vec![Box::new(p::fix_embeds::FixEmbeds::new())], net);
    let mut config = (*test.bridge.engine.cfg()).clone();
    let on = config.set_plugin_setting("fix_embeds", "fixReceived", true.into());
    on.unwrap();
    test.bridge.engine.apply(config);
    test.client(GUEST, 7, TOKEN);
    test.passes(ready(ME, 10));
    let message = chat(10, 70088, "https://x.com/a/status/1");
    test.passes(event("MESSAGE_CREATE", 2, message));
    let mut updates = Vec::new();
    let end = Instant::now() + PATIENCE;
    while updates.is_empty() {
        assert!(Instant::now() < end, "no preview");
        test.while_asking(|_| ());
        updates = test.bridge.take_events(GUEST);
    }
    let update = body(&updates[0]);
    assert_eq!(update["d"]["id"], "70088");
    let embed = update["d"]["embeds"][0].to_string();
    assert!(embed.contains("the post"), "{embed}");
}
