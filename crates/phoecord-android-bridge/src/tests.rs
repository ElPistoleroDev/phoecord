//! The bridge with a real engine and MessageLogger in it. Every frame is made here.

use crate::wire::{self, Frame};
use crate::{Asks, Bridge, Invoke, Names, with_events};
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Val, Verdict};
use phoecord_plugin_runtime::Chain;
use phoecord_plugins::commands::{Commands, PluginInfo};
use phoecord_plugins::message_logger::{Marks, MessageLogger};
use phoecord_transport::{Engine, config::Config, host::Shared, phoenix_store};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

mod asks;
mod badges;
mod later;
mod plugins;

const NAMES: Names = Names {
    networking: 43,
    request: 168,
    http: 321,
    ws: 378,
    id: 417,
    method: 421,
    url: 422,
    headers: 423,
    status: 430,
    event: 443,
};
/// `rawLength` on 361205: a field this crate does not read.
const RAW_LENGTH: u16 = 445;

const GUEST: i64 = 0x7000_1234;
const SOCKET: u32 = 5;
const ME: u64 = 900;
/// A token of [`ME`]: base64 of `900`, then nothing real.
const TOKEN: &str = "OTAw.x.y";
const HISTORY: &str = "/channels/10/messages?limit=50";

/// Drops `TYPING_START`; on `PRESENCE_UPDATE`, and on requests for `/queue` and their answers,
/// queues a payload for the client and a frame for Discord.
struct Other(Manifest);

impl Plugin for Other {
    fn manifest(&self) -> &Manifest {
        &self.0
    }
    fn wants(&self, event: &EventKind) -> bool {
        match event {
            EventKind::Dispatch { name } => ["TYPING_START", "PRESENCE_UPDATE"].contains(name),
            EventKind::RestRequest { route, .. } | EventKind::RestResponse { route, .. } => {
                *route == "/queue"
            }
            _ => false,
        }
    }
    fn wants_gateway(&self) -> bool {
        true
    }
    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        match event {
            Event::Dispatch {
                name: "TYPING_START",
                ..
            } => Verdict::Drop,
            _ => {
                host.emit_dispatch(Val::from_json(
                    json!({"op": 0, "t": "LOCAL", "d": {"a": 1}}),
                ));
                host.emit_send(3, Val::map());
                Verdict::Pass
            }
        }
    }
}

/// A bridge with its own folder, which goes with it.
struct Test {
    bridge: Bridge,
    marks: Arc<Marks>,
    dir: PathBuf,
}

impl Drop for Test {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Test {
    fn new() -> Test {
        let marks = Arc::new(Marks::default());
        let other = Box::new(Other(Manifest::new("other", "other", "0", "")));
        let logger = Box::new(MessageLogger::with_marks(marks.clone()));
        let mut test = Test::with(vec![logger, other]);
        test.marks = marks;
        test
    }

    /// With these plugins, all switched on.
    fn with(plugins: Vec<Box<dyn Plugin>>) -> Test {
        Test::asking(plugins, Asks::new(|_, _| false))
    }

    /// With plugins that may ask Discord, as `net` says.
    fn asking(plugins: Vec<Box<dyn Plugin>>, net: Asks) -> Test {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("phoecord-test-gateway-{}-{number}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        // MessageLogger asks Phoenix's own store about messages it does not know: not the one of
        // whoever runs the tests.
        phoenix_store::set_data_dir(std::env::temp_dir().join("phoecord-test-no-phoenix"));
        let mut cfg = Config::default();
        for plugin in &plugins {
            cfg.set_enabled(&plugin.manifest().id, true).unwrap();
        }
        let net = Arc::new(net);
        let mut shared =
            Shared::with_network_and_notifier(dir.clone(), net.clone(), Box::new(|_, _| ()));
        shared.messages = phoecord_plugins::late::saw_frame;
        let engine = Engine::new(Chain::new(plugins), shared, cfg);
        phoecord_plugins::register_strings(&engine.shared.strings);
        // The tests read English text, whatever language the computer is in.
        engine.shared.set_os_language(Some("en".into()));
        Test {
            bridge: Bridge::with_asks(NAMES, engine, net),
            marks: Arc::default(),
            dir,
        }
    }

    /// Hands over `records` in one batch and returns the records Rust gets.
    fn records(&self, guest: i64, records: &[Vec<u8>]) -> Vec<Vec<u8>> {
        let batch = with_events(&[], records).unwrap();
        let new = self.bridge.on_dispatch(guest, &batch).unwrap_or(batch);
        wire::records(&new).unwrap().map(<[u8]>::to_vec).collect()
    }

    /// One gateway message; the messages Rust gets for it.
    fn message(&self, guest: i64, socket: u32, message: &Value) -> Vec<Value> {
        let records = self.records(guest, &[ws(socket, message)]);
        records.iter().map(|r| body(r)).collect()
    }

    /// [`Test::message`] on the usual connection.
    fn gateway(&self, message: Value) -> Vec<Value> {
        self.message(GUEST, SOCKET, &message)
    }

    /// A request of the account `token` names, or of nobody known.
    fn request(&self, guest: Option<i64>, id: u32, token: &str, method: &str, path: &str) {
        let url = format!("https://discord.com/api/v9{path}");
        let header = list(&[string("Authorization"), string(token)]);
        let args = record(&[
            (NAMES.id, number(id)),
            (NAMES.method, string(method)),
            (NAMES.url, string(&url)),
            (NAMES.headers, list(&[header])),
        ]);
        let call = Frame {
            kind: wire::CALL,
            module: NAMES.networking,
            method: NAMES.request,
            call_id: 1,
            args: &args,
            body: b"",
        };
        let call = call.encode().unwrap();
        assert!(self.bridge.wants(&call[..wire::HEADER]));
        assert_eq!(self.bridge.on_invoke(guest, &call), Invoke::Pass);
    }

    /// The events that wait for `guest`: the connection and the event's name.
    fn taken(&self, guest: i64) -> Vec<(u32, String)> {
        let events = self.bridge.take_events(guest);
        assert!(with_events(&[], &events).is_some());
        let what = |event: &Vec<u8>| {
            let frame = Frame::parse(event).unwrap();
            assert_eq!(wire::event(event), Some(NAMES.ws));
            let (socket, _) = crate::gateway::read_args(&self.bridge, frame.args).unwrap();
            (socket, body(event)["t"].as_str().unwrap().to_string())
        };
        events.iter().map(what).collect()
    }

    fn passes(&self, message: Value) {
        self.passes_batch(&with_events(&[], &[ws(SOCKET, &message)]).unwrap());
    }

    fn passes_batch(&self, batch: &[u8]) {
        assert_eq!(self.bridge.on_dispatch(GUEST, batch), None);
    }
}

fn string(s: &str) -> Vec<u8> {
    [&[6][..], &(s.len() as u32).to_le_bytes(), s.as_bytes()].concat()
}

fn number(n: u32) -> Vec<u8> {
    [&[3][..], &n.to_le_bytes()].concat()
}

fn list(items: &[Vec<u8>]) -> Vec<u8> {
    [
        &[7][..],
        &(items.len() as u32).to_le_bytes(),
        &items.concat(),
    ]
    .concat()
}

fn record(fields: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut out = [&[8][..], &(fields.len() as u32).to_le_bytes()].concat();
    for (field, value) in fields {
        out.extend_from_slice(&field.to_le_bytes());
        out.extend_from_slice(value);
    }
    out
}

fn host_event(method: u16, args: &[u8], body: &[u8]) -> Vec<u8> {
    Frame {
        kind: wire::EVENT,
        module: 0,
        method,
        call_id: 0,
        args,
        body,
    }
    .encode()
    .unwrap()
}

/// An `@ws` event as Java makes it of an inflated message.
fn ws_event(socket: u32, event: &str, body: &[u8]) -> Vec<u8> {
    let args = record(&[
        (NAMES.id, number(socket)),
        (NAMES.event, string(event)),
        (RAW_LENGTH, vec![4, 9, 0, 0, 0, 0, 0, 0, 0]),
    ]);
    host_event(NAMES.ws, &args, body)
}

fn ws(socket: u32, message: &Value) -> Vec<u8> {
    ws_event(socket, "binary", message.to_string().as_bytes())
}

fn answer(id: u32, status: u32, body: &[u8]) -> Vec<u8> {
    let headers = [&[10, 1, 0, 0, 0][..], &string("a")[1..], &string("b")].concat();
    let args = record(&[
        (NAMES.id, number(id)),
        (NAMES.status, number(status)),
        (NAMES.headers, headers),
    ]);
    host_event(NAMES.http, &args, body)
}

fn body(record: &[u8]) -> Value {
    serde_json::from_slice(Frame::parse(record).unwrap().body).unwrap()
}

fn event(name: &str, s: i64, d: Value) -> Value {
    json!({"t": name, "s": s, "op": 0, "d": d})
}

fn ready(account: u64, channel: u64) -> Value {
    let d = json!({
        "user": {"id": account.to_string()},
        "guilds": [],
        "private_channels": [{"id": channel.to_string()}],
    });
    event("READY", 1, d)
}

fn chat(channel: u64, id: u64, text: &str) -> Value {
    json!({
        "id": id.to_string(),
        "channel_id": channel.to_string(),
        "author": {"id": "7", "username": "somebody"},
        "content": text,
        "timestamp": "2026-12-25T12:00:00.000000+00:00",
        "attachments": [],
    })
}

fn deletion(channel: u64, id: u64) -> Value {
    json!({"id": id.to_string(), "channel_id": channel.to_string()})
}

fn content(message: &Value) -> &str {
    message["d"]["content"].as_str().unwrap()
}

#[test]
fn a_deleted_message_becomes_an_update_that_keeps_its_text() {
    let test = Test::new();
    test.passes(ready(ME, 10));
    test.passes(event("MESSAGE_CREATE", 2, chat(10, 100, "hello")));

    let deleted = ws(SOCKET, &event("MESSAGE_DELETE", 3, deletion(10, 100)));
    let new = test.records(GUEST, std::slice::from_ref(&deleted));
    assert_eq!(new.len(), 1);
    // Java's header and arguments stay, byte for byte.
    let (old, new_frame) = (
        Frame::parse(&deleted).unwrap(),
        Frame::parse(&new[0]).unwrap(),
    );
    let head = wire::HEADER + old.args.len();
    assert_eq!(new[0][..head], deleted[..head]);
    assert_eq!(new_frame.args, old.args);
    let update = body(&new[0]);
    assert_eq!(update["t"], "MESSAGE_UPDATE");
    assert_eq!((&update["s"], &update["op"]), (&json!(3), &json!(0)));
    assert_eq!(update["d"]["id"], "100");
    let text = content(&update);
    assert!(text.starts_with("hello\n-# Deleted"), "{text}");
    assert!(test.marks.is_deleted(100));
    assert_eq!(test.bridge.dropped(), crate::Dropped::default());
}

#[test]
fn an_edited_message_keeps_its_earlier_text() {
    let test = Test::new();
    test.passes(event("MESSAGE_CREATE", 2, chat(10, 100, "first")));
    let update = event("MESSAGE_UPDATE", 3, chat(10, 100, "second"));
    let new = test.gateway(update);
    assert_eq!((new.len(), &new[0]["s"]), (1, &json!(3)));
    let text = content(&new[0]);
    assert!(text.starts_with("second\n-# first"), "{text}");
}

#[test]
fn a_bulk_deletion_becomes_an_update_each_and_a_deletion_of_the_rest() {
    let test = Test::new();
    test.passes(event("MESSAGE_CREATE", 2, chat(10, 100, "one")));
    test.passes(event("MESSAGE_CREATE", 3, chat(10, 101, "two")));
    let ids = json!({"ids": ["100", "101", "555"], "channel_id": "10"});
    let batch = [ws(SOCKET, &event("MESSAGE_DELETE_BULK", 4, ids))];
    let new = test.records(GUEST, &batch);
    let messages: Vec<Value> = new.iter().map(|r| body(r)).collect();
    let seen: Vec<_> = messages.iter().map(|m| (&m["t"], &m["s"])).collect();
    // Only the message that came has a sequence number: the others are ours.
    assert_eq!(
        seen,
        [
            (&json!("MESSAGE_UPDATE"), &json!(4)),
            (&json!("MESSAGE_UPDATE"), &Value::Null),
            (&json!("MESSAGE_DELETE_BULK"), &Value::Null),
        ]
    );
    assert!(content(&messages[0]).starts_with("one\n"));
    assert!(content(&messages[1]).starts_with("two\n"));
    assert_eq!(messages[2]["d"]["ids"], json!(["555"]));
    // On the same connection, in the shape of what Java sent.
    let args = |r: &Vec<u8>| Frame::parse(r).unwrap().args.to_vec();
    assert!(new.iter().all(|r| args(r) == args(&batch[0])));
}

#[test]
fn a_dropped_dispatch_leaves_its_sequence_number() {
    let test = Test::new();
    let typing = event("TYPING_START", 41, json!({"channel_id": "10"}));
    let expected = json!({"t": "PHOECORD_DROPPED", "s": 41, "op": 0, "d": {}});
    assert_eq!(test.gateway(typing), [expected]);
}

#[test]
fn what_an_event_queues_follows_it_and_frames_for_discord_are_counted() {
    let test = Test::new();
    let presence = event("PRESENCE_UPDATE", 8, json!({"user": {"id": "7"}}));
    let local = json!({"t": "LOCAL", "s": null, "op": 0, "d": {"a": 1}});
    assert_eq!(test.gateway(presence.clone()), [presence, local]);
    assert_eq!(test.bridge.dropped().frames, 1);
}

#[test]
fn only_what_changed_in_a_batch_is_touched() {
    let test = Test::new();
    let spaced = br#"{ "t" : "MESSAGE_CREATE", "s": 2, "op": 0, "d": {"id":"100","channel_id":"10","author":{"id":"7"},"content":"a\u0062"}}"#;
    let drawn = [&[0, 0, 0, 0][..], b"a view's event"].concat();
    let records = [
        host_event(99, &[], b"{}"),
        ws_event(SOCKET, "text", spaced),
        drawn,
        ws(SOCKET, &event("MESSAGE_DELETE", 3, deletion(10, 100))),
        host_event(NAMES.http, &record(&[(NAMES.id, number(1))]), b"{}"),
        ws(SOCKET, &event("TYPING_START", 4, json!({}))),
        Vec::new(),
    ];
    let new = test.records(GUEST, &records);
    assert_eq!(new.len(), records.len());
    for at in [0, 1, 2, 4, 6] {
        assert_eq!(new[at], records[at], "{at}");
    }
    assert!(content(&body(&new[3])).starts_with("ab\n"));
    assert_eq!(body(&new[5])["t"], "PHOECORD_DROPPED");
}

#[test]
fn what_is_not_a_json_dispatch_passes() {
    let test = Test::new();
    let dropped = event("TYPING_START", 4, json!({})).to_string();
    let typing = dropped.as_bytes();
    for (what, event, body) in [
        ("zstd", "binary", &b"\x28\xb5\x2f\xfd\x00\x01"[..]),
        ("zlib", "binary", b"\x78\x9c\x01\x02\x00\x00\xff\xff"),
        ("ETF", "binary", b"\x83t\x00\x00\x00\x01w\x02opa\x00"),
        ("nothing", "text", b""),
        ("cut JSON", "text", &typing[..typing.len() - 1]),
        (
            "not UTF-8",
            "text",
            b"{\"op\":0,\"t\":\"TYPING_START\",\"d\":\"\xff\"}",
        ),
        ("hello", "text", br#"{"op":10,"t":null,"s":null,"d":{}}"#),
        ("no name", "text", br#"{"op":0,"d":{}}"#),
        ("a voice connection", "text", br#"{"op":2,"d":{"ssrc":1}}"#),
        ("another program's", "text", br#"{"op":"hello"}"#),
        ("an opened connection", "open", typing),
        ("an event nobody knows", "other", typing),
    ] {
        let batch = with_events(&[], &[ws_event(SOCKET, event, body)]).unwrap();
        assert_eq!(test.bridge.on_dispatch(GUEST, &batch), None, "{what}");
    }
    let no_id = record(&[(NAMES.event, string("text"))]);
    let long = record(&[
        (NAMES.id, number(SOCKET)),
        (NAMES.event, string("text")),
        (RAW_LENGTH, string(&"x".repeat(2000))),
    ]);
    for args in [no_id, long, Vec::new()] {
        let batch = with_events(&[], &[host_event(NAMES.ws, &args, typing)]).unwrap();
        test.passes_batch(&batch);
    }
    test.passes_batch(&[]);
    test.passes_batch(&with_events(&[], &[]).unwrap());
}

#[test]
fn a_cut_or_damaged_batch_never_panics() {
    let test = Test::new();
    let records = [
        ws(SOCKET, &event("MESSAGE_CREATE", 2, chat(10, 100, "a"))),
        ws(SOCKET, &event("MESSAGE_DELETE", 3, deletion(10, 100))),
    ];
    let batch = with_events(&[], &records).unwrap();
    for cut in 0..batch.len() {
        if cut != wire::HEADER && cut != wire::HEADER + 4 + records[0].len() {
            assert_eq!(test.bridge.on_dispatch(GUEST, &batch[..cut]), None, "{cut}");
        }
    }
    for at in 0..batch.len() {
        for value in [0, 9, 0x7f, 0xff] {
            let mut damaged = batch.clone();
            damaged[at] = value;
            if let Some(new) = test.bridge.on_dispatch(GUEST, &damaged) {
                assert!(wire::records(&new).is_some());
            }
        }
    }
}

#[test]
fn without_a_plugin_that_reads_the_gateway_nothing_is_read() {
    let test = Test::new();
    let mut cfg = Config::default();
    cfg.set_enabled("message_logger", false).unwrap();
    test.bridge.engine().apply(cfg);
    test.passes(ready(ME, 10));
    assert_eq!(
        test.bridge.engine().shared.account.lock().unwrap().user_id,
        None
    );
}

#[test]
fn a_message_known_only_from_a_loaded_history_is_kept_and_put_back() {
    let test = Test::new();
    let page = json!([chat(10, 100, "from history")]).to_string();
    test.request(Some(GUEST), 1, TOKEN, "GET", HISTORY);
    test.passes_batch(&with_events(&[], &[answer(1, 200, page.as_bytes())]).unwrap());
    let new = test.gateway(event("MESSAGE_DELETE", 3, deletion(10, 100)));
    assert!(content(&new[0]).starts_with("from history\n-# Deleted"));

    // The next page Discord sends has it no more.
    test.request(Some(GUEST), 2, TOKEN, "GET", HISTORY);
    let old = answer(2, 200, b"[]");
    let new = test.records(GUEST, &[ws(SOCKET, &json!({"op": 11})), old.clone()]);
    let head = old.len() - 2;
    assert_eq!(new[1][..head], old[..head]);
    let page = body(&new[1]);
    assert_eq!(page.as_array().unwrap().len(), 1);
    assert_eq!(page[0]["id"], "100");
    // Each request has one answer.
    test.passes_batch(&with_events(&[], &[old]).unwrap());
}

/// The client loads a channel again: Discord's page has only the newest text of an edited message.
#[test]
fn an_edited_message_keeps_its_earlier_texts_when_its_channel_is_loaded_again() {
    let test = Test::new();
    test.passes(ready(ME, 10));
    test.passes(event("MESSAGE_CREATE", 2, chat(10, 100, "one")));
    test.gateway(event("MESSAGE_UPDATE", 3, chat(10, 100, "two")));
    let shown = test.gateway(event("MESSAGE_UPDATE", 4, chat(10, 100, "three")));
    let shown = content(&shown[0]).to_string();
    assert!(shown.starts_with("three\n-# one"), "{shown}");

    let mut other = chat(10, 101, "never edited");
    other["mentions"] = json!([{"id": ME.to_string()}]);
    let mut edited = chat(10, 100, "three");
    edited["mentions"] = other["mentions"].clone();
    let page = json!([other, edited]);
    let load = |id| {
        test.request(Some(GUEST), id, TOKEN, "GET", HISTORY);
        let batch = [answer(id, 200, page.to_string().as_bytes())];
        body(&test.records(GUEST, &batch)[0])
    };
    // Twice: what the first answer was given must not be taken for Discord's text.
    for id in [1, 2] {
        let new = load(id);
        assert_eq!(new[0], page[0]);
        assert_eq!(new[1]["content"], shown.as_str());
        assert_eq!(new[1]["mentions"], page[1]["mentions"]);
    }
    // Nor by the next edit, the deletion, and the page after it.
    let new = test.gateway(event("MESSAGE_UPDATE", 5, chat(10, 100, "four")));
    let text = content(&new[0]);
    assert!(text.starts_with("four\n-# one"), "{text}");
    for word in ["one", "two", "three", "four"] {
        assert_eq!(text.matches(word).count(), 1, "{word}: {text}");
    }
    let new = test.gateway(event("MESSAGE_DELETE", 6, deletion(10, 100)));
    let deleted = content(&new[0]).to_string();
    assert!(
        deleted.starts_with(&format!("{text}\n-# Deleted")),
        "{deleted}"
    );
    test.request(Some(GUEST), 3, TOKEN, "GET", HISTORY);
    let page = answer(3, 200, json!([page[0]]).to_string().as_bytes());
    let new = body(&test.records(GUEST, &[page])[0]);
    assert_eq!(new[1]["content"], deleted.as_str());

    // Where a row draws the marks the page stays as it is.
    let test = Test::new();
    test.marks.show_in_rows();
    test.passes(event("MESSAGE_CREATE", 2, chat(10, 100, "one")));
    test.passes(event("MESSAGE_UPDATE", 3, chat(10, 100, "two")));
    test.request(Some(GUEST), 1, TOKEN, "GET", HISTORY);
    let page = json!([chat(10, 100, "two")]).to_string();
    test.passes_batch(&with_events(&[], &[answer(1, 200, page.as_bytes())]).unwrap());
}

#[test]
fn an_answer_that_is_not_ours_to_read_passes() {
    let test = Test::new();
    let page = json!([chat(10, 100, "text")]).to_string();
    let page = page.as_bytes();
    let history = |guest, id| test.request(guest, id, TOKEN, "GET", HISTORY);
    for (what, id, status, body) in [
        ("a refusal", 1, 403, page),
        ("a failure", 2, 0, &b""[..]),
        ("a status that is none", 3, 70_200, page),
        ("compressed", 4, 200, b"\x1f\x8b\x08\x00"),
        ("empty", 5, 200, b""),
    ] {
        history(Some(GUEST), id);
        let batch = with_events(&[], &[answer(id, status, body)]).unwrap();
        assert_eq!(test.bridge.on_dispatch(GUEST, &batch), None, "{what}");
    }
    // Asked by nobody known, by another guest, or before its number went to another request.
    history(None, 6);
    history(Some(GUEST + 1), 7);
    history(Some(GUEST), 8);
    test.request(Some(GUEST), 8, TOKEN, "GET", "/users/@me");
    let answers = [6, 7, 8].map(|id| answer(id, 200, page));
    test.passes_batch(&with_events(&[], &answers).unwrap());
    // None of them taught MessageLogger the message.
    test.passes(event("MESSAGE_DELETE", 3, deletion(10, 100)));
}

#[test]
fn requests_without_an_answer_do_not_pile_up() {
    let test = Test::new();
    for id in 0..300 {
        test.request(Some(GUEST), id, TOKEN, "GET", HISTORY);
    }
    assert!(test.bridge.guests.answered(GUEST, 43).is_none());
    assert!(test.bridge.guests.answered(GUEST, 44).is_some());
    test.bridge.closed(GUEST);
    assert!(test.bridge.guests.answered(GUEST, 299).is_none());
}

#[test]
fn what_a_request_queues_waits_for_its_guest_only_with_a_connection() {
    let test = Test::new();
    let queue = |guest| test.request(guest, 1, TOKEN, "POST", "/queue");
    let dropped = || test.bridge.dropped().locals;
    queue(Some(GUEST));
    assert_eq!((test.taken(GUEST), dropped()), (vec![], 1));

    test.passes(ready(ME, 10));
    // A voice connection says nothing of its own there: the events go to the gateway.
    test.message(GUEST, 77, &json!({"op": 2, "d": {"ssrc": 1}}));
    queue(None);
    assert_eq!((test.taken(GUEST), dropped()), (vec![], 2));
    queue(Some(GUEST));
    assert_eq!(test.taken(GUEST), [(SOCKET, "LOCAL".to_string())]);
    assert_eq!(test.taken(GUEST), []);

    // Not taken: it goes in front of the next gateway message.
    queue(Some(GUEST));
    let ack = event("MESSAGE_ACK", 9, json!({}));
    let new = test.gateway(ack.clone());
    assert_eq!((&new[0]["t"], &new[1]), (&json!("LOCAL"), &ack));
    assert_eq!(test.taken(GUEST), []);

    // What an answer queues is in its batch.
    queue(Some(GUEST));
    test.taken(GUEST);
    let new = test.records(GUEST, &[answer(1, 200, b"{}"), host_event(9, &[], b"")]);
    assert_eq!((new.len(), &body(&new[1])["t"]), (3, &json!("LOCAL")));

    // Queued, and then the connection is lost.
    queue(Some(GUEST));
    test.passes_batch(&with_events(&[], &[ws_event(SOCKET, "close", b"")]).unwrap());
    assert_eq!((test.taken(GUEST), dropped()), (vec![], 3));
}

#[test]
fn a_full_queue_loses_the_oldest() {
    let test = Test::new();
    test.passes(ready(ME, 10));
    for id in 0..1030 {
        test.request(Some(GUEST), id, TOKEN, "POST", "/queue");
    }
    assert_eq!(test.taken(GUEST).len(), 1024);
    assert_eq!(test.bridge.dropped().locals, 6);
}

#[test]
fn a_new_session_takes_over_from_a_connection_that_died_in_silence() {
    let test = Test::new();
    test.passes(ready(ME, 10));
    let queue = || test.request(Some(GUEST), 1, TOKEN, "POST", "/queue");
    // Resumed: nothing says whose it is.
    test.message(GUEST, 6, &event("RESUMED", 9, json!({})));
    queue();
    assert_eq!(test.taken(GUEST)[0].0, 6);
    test.message(GUEST, 7, &ready(ME, 10));
    queue();
    assert_eq!(test.taken(GUEST)[0].0, 7);
    // Another account's connection is newer, and not the one.
    test.message(GUEST, 8, &ready(901, 20));
    queue();
    assert_eq!(test.taken(GUEST)[0].0, 7);
}

#[test]
fn a_timer_reaches_the_guest_that_has_its_channel() {
    let test = Test::new();
    let (other, later) = (GUEST + 1, Instant::now() + Duration::from_secs(60));
    // As if a row drew the marks: MessageLogger then drops the deletion and sends a bare update
    // from a timer.
    test.marks.show_in_rows();
    test.passes(ready(ME, 10));
    test.message(other, SOCKET, &ready(901, 20));
    assert_eq!(test.bridge.next_timer(), None);
    test.message(
        other,
        SOCKET,
        &event("MESSAGE_CREATE", 2, chat(20, 200, "b")),
    );
    let new = test.message(
        other,
        SOCKET,
        &event("MESSAGE_DELETE", 3, deletion(20, 200)),
    );
    assert_eq!(new[0]["t"], "PHOECORD_DROPPED");

    assert!(test.bridge.next_timer().is_some_and(|due| due < later));
    assert!(test.bridge.fire_timers(Instant::now()).is_empty());
    assert_eq!(test.bridge.fire_timers(later), [other]);
    assert_eq!(test.bridge.next_timer(), None);
    assert_eq!(test.taken(GUEST), []);
    assert_eq!(test.taken(other), [(SOCKET, "MESSAGE_UPDATE".to_string())]);
}

#[test]
fn a_closed_guest_is_forgotten() {
    let test = Test::new();
    test.marks.show_in_rows();
    test.passes(ready(ME, 10));
    test.passes(event("MESSAGE_CREATE", 2, chat(10, 100, "a")));
    test.gateway(event("MESSAGE_DELETE", 3, deletion(10, 100)));
    test.request(Some(GUEST), 1, TOKEN, "POST", "/queue");
    test.bridge.closed(GUEST);
    assert_eq!(test.taken(GUEST), []);
    // The timer it left has nobody to go to.
    let later = Instant::now() + Duration::from_secs(60);
    assert!(test.bridge.fire_timers(later).is_empty());
    assert_eq!(test.bridge.dropped().locals, 1);
    // Its number, given to another: no connection is known of that one.
    test.request(Some(GUEST), 1, TOKEN, "POST", "/queue");
    assert_eq!(test.bridge.dropped().locals, 2);
}

#[test]
fn two_guests_do_not_mix() {
    let test = Test::new();
    let other = GUEST + 1;
    test.passes(ready(ME, 10));
    test.message(other, 6, &ready(901, 20));
    // The same request number on both.
    test.request(Some(GUEST), 1, TOKEN, "POST", "/queue");
    test.request(Some(other), 1, "OTAx.x.y", "GET", "/channels/20/messages");
    assert_eq!(test.taken(other), []);
    assert_eq!(test.taken(GUEST), [(SOCKET, "LOCAL".to_string())]);
    let page = json!([chat(20, 200, "b")]).to_string();
    let batch = [answer(1, 200, page.as_bytes())];
    test.bridge.closed(GUEST);
    assert_eq!(test.records(GUEST, &batch), batch);
    test.records(other, &batch);
    let new = test.message(other, 6, &event("MESSAGE_DELETE", 3, deletion(20, 200)));
    assert!(content(&new[0]).starts_with("b\n"));
}

/// What a batch costs. `cargo test --release -p phoecord-android-bridge -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn what_batches_cost() {
    let test = Test::new();
    let channel = |id: u64| {
        json!({"id": id.to_string(), "type": 0, "name": format!("channel-{id}"),
            "topic": "Something about this channel, as people write it", "position": 3,
            "permission_overwrites": [{"id": "1", "type": 0, "allow": "0", "deny": "1024"}]})
    };
    let guild = |id: u64| {
        let channels: Vec<Value> = (0..150).map(|c| channel(id * 1000 + c)).collect();
        json!({"id": id.to_string(), "name": "A server", "channels": channels, "emojis": []})
    };
    let guilds: Vec<Value> = (1..=100).map(guild).collect();
    let d = json!({"user": {"id": ME.to_string()}, "guilds": guilds});
    let bytes = |records: &[Vec<u8>]| with_events(&[], records).unwrap();
    let measure = |what: &str, times: u32, batch: &[u8]| {
        let started = Instant::now();
        for _ in 0..times {
            assert_eq!(test.bridge.on_dispatch(GUEST, batch), None);
        }
        let each = started.elapsed() / times;
        eprintln!("{what}, {} bytes: {each:?}", batch.len());
    };
    let ready = bytes(&[ws(SOCKET, &event("READY", 1, d))]);
    measure("READY", 10, &ready);
    let message = bytes(&[ws(
        SOCKET,
        &event("MESSAGE_CREATE", 2, chat(10, 100, "hello")),
    )]);
    measure("one message", 10_000, &message);
    let other = vec![host_event(9, &[], &[0; 200]); 20];
    measure("20 other events", 100_000, &bytes(&other));
    let picture = [answer(1, 200, &vec![0; 4 << 20])];
    measure("an answer nobody asked for", 100_000, &bytes(&picture));
    let mut off = Config::default();
    off.set_enabled("message_logger", false).unwrap();
    test.bridge.engine().apply(off);
    measure("READY that no plugin wants", 100_000, &ready);
}

/// `/phoecord` is in the client's list of commands, and `/phoecord toggle`, sent as the form the
/// client makes of it, is answered here, takes effect at once and is kept.
#[test]
fn the_toggle_command_switches_a_plugin_and_never_leaves() {
    let test = Test::new();
    let logger = MessageLogger::new();
    let switches = vec![PluginInfo {
        gateway: false,
        ..PluginInfo::of(&logger)
    }];
    let mut shared = Shared::new(test.dir.clone());
    shared.config_path = test.dir.join("config.toml");
    let config = shared
        .persist(|c| {
            c.set_enabled("message_logger", true).unwrap();
            c.set_enabled("commands", true).unwrap();
            Ok(())
        })
        .unwrap();
    phoecord_plugins::register_strings(&shared.strings);
    let chain = Chain::new(vec![Box::new(logger), Box::new(Commands::new(switches))]);
    let bridge = Bridge::new(NAMES, Engine::new(chain, shared, config));
    let batch = |record: Vec<u8>| with_events(&[], &[record]).unwrap();
    bridge.on_dispatch(GUEST, &batch(ws(SOCKET, &ready(ME, 10))));

    let call = |id: u32, method: &str, path: &str, content_type: &str, body: &[u8]| {
        let args = record(&[
            (NAMES.id, number(id)),
            (NAMES.method, string(method)),
            (
                NAMES.url,
                string(&format!("https://discord.com/api/v9{path}")),
            ),
            (
                NAMES.headers,
                list(&[
                    list(&[string("Authorization"), string(TOKEN)]),
                    list(&[string("Content-Type"), string(content_type)]),
                ]),
            ),
        ]);
        let call = Frame {
            kind: wire::CALL,
            module: NAMES.networking,
            method: NAMES.request,
            call_id: 1,
            args: &args,
            body,
        };
        bridge.on_invoke(Some(GUEST), &call.encode().unwrap())
    };

    let index = "/users/@me/application-command-index";
    assert_eq!(call(1, "GET", index, "", b""), Invoke::Pass);
    let empty = br#"{"applications":[],"application_commands":[]}"#;
    let new = bridge
        .on_dispatch(GUEST, &batch(answer(1, 200, empty)))
        .unwrap();
    let list = body(wire::records(&new).unwrap().next().unwrap());
    assert_eq!(list["application_commands"][0]["name"], "phoecord");

    let form = |name: &str| {
        let payload = json!({
            "type": 2, "channel_id": "10", "nonce": "77",
            "data": {"name": name, "options": [{"type": 1, "name": "toggle", "options": [
                {"type": 3, "name": "id", "value": "message_logger"},
            ]}]},
        });
        format!(
            "--B\r\nContent-Disposition: form-data; name=\"payload_json\"\r\n\r\n{payload}\r\n--B--\r\n"
        )
    };
    let send = |id, name| {
        let kind = "multipart/form-data; boundary=B";
        call(id, "POST", "/interactions", kind, form(name).as_bytes())
    };
    assert_eq!(send(2, "giphy"), Invoke::Pass, "somebody else's command");
    for (id, on) in [(3, false), (4, true)] {
        assert!(matches!(send(id, "phoecord"), Invoke::Answer { .. }));
        assert_eq!(bridge.engine().cfg().is_enabled("message_logger"), on);
        let saved = Config::load(&test.dir.join("config.toml")).unwrap();
        assert_eq!(saved.is_enabled("message_logger"), on);
        let shown: Vec<Value> = bridge.take_events(GUEST).iter().map(|e| body(e)).collect();
        assert_eq!(shown.first().unwrap()["t"], "INTERACTION_SUCCESS");
        let text = content(shown.last().unwrap());
        assert!(text.contains("message_logger"), "{text}");
        assert!(!text.contains("Ctrl"), "{text}");
    }

    // The same from the settings page.
    for wanted in [false, true] {
        bridge.switch("message_logger", wanted).unwrap();
        let engine = bridge.engine();
        assert_eq!(engine.cfg().is_enabled("message_logger"), wanted);
        let saved = Config::load(&test.dir.join("config.toml")).unwrap();
        assert_eq!(saved.is_enabled("message_logger"), wanted);
    }
    let set = |key, value| bridge.set("message_logger", key, &value);
    set("ignoreSelf", Val::Bool(true)).unwrap();
    let saved = Config::load(&test.dir.join("config.toml")).unwrap();
    for config in [&saved, &*bridge.engine().cfg()] {
        assert_eq!(
            config.plugins["message_logger"]["ignoreSelf"].as_bool(),
            Some(true)
        );
        assert!(config.is_enabled("message_logger"));
    }
    assert!(set("enabled", Val::Bool(false)).is_err(), "not a setting");
    assert!(set("ignoreSelf", Val::Null).is_err());
}
