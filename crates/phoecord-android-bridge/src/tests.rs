//! The bridge with a real engine and MessageLogger in it. Every frame is made here.

use crate::wire::{self, Frame};
use crate::{Bridge, Names, with_events};
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Val, Verdict};
use phoecord_plugin_runtime::Chain;
use phoecord_plugins::message_logger::{Marks, MessageLogger};
use phoecord_transport::{Engine, config::Config, host::Shared, phoenix_store};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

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

/// Drops `TYPING_START`; on `PRESENCE_UPDATE` queues a payload for the client and a frame for
/// Discord.
struct Other(Manifest);

impl Plugin for Other {
    fn manifest(&self) -> &Manifest {
        &self.0
    }
    fn wants(&self, event: &EventKind) -> bool {
        matches!(event, EventKind::Dispatch { name } if ["TYPING_START", "PRESENCE_UPDATE"].contains(name))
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
            Event::Dispatch { .. } => {
                host.emit_dispatch(Val::from_json(
                    json!({"op": 0, "t": "LOCAL", "d": {"a": 1}}),
                ));
                let _ = host.emit_send(3, Val::map());
                Verdict::Pass
            }
            _ => Verdict::Pass,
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
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("phoecord-test-gateway-{}-{number}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        // MessageLogger asks Phoenix's own store about messages it does not know: not the one of
        // whoever runs the tests.
        phoenix_store::set_data_dir(std::env::temp_dir().join("phoecord-test-no-phoenix"));
        let marks = Arc::new(Marks::default());
        let chain = Chain::new(vec![
            Box::new(MessageLogger::with_marks(marks.clone())),
            Box::new(Other(Manifest::new("other", "other", "0", ""))),
        ]);
        let mut cfg = Config::default();
        cfg.set_enabled("message_logger", true).unwrap();
        cfg.set_enabled("other", true).unwrap();
        let engine = Engine::new(chain, Shared::new(dir.clone()), cfg);
        phoecord_plugins::register_strings(&engine.shared.strings);
        Test {
            bridge: Bridge::new(NAMES, engine),
            marks,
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
