//! What the recorder writes, and above all what it does not. The batches are made up: how Discord
//! really draws a menu is what the recorder is there to find out.

use super::*;
use crate::ops::{Edit, encode};

const NAMES: [&str; 16] = [
    "accessibilityId",
    "accessibilityLabel",
    "background",
    "change",
    "color",
    "longPress",
    "on",
    "press",
    "role",
    "scroll",
    "text",
    "uri",
    "width",
    "index",
    "metadata",
    "name42",
];

fn key(name: &str) -> u16 {
    NAMES.iter().position(|n| *n == name).unwrap() as u16
}

fn recorder() -> Recorder {
    let table: Vec<String> = NAMES.map(String::from).to_vec();
    let mut recorder = Recorder::new(&table);
    recorder.take_log();
    recorder
}

fn text(text: &str) -> Value<'_> {
    Value::Str(text.into())
}

fn create<'a>(id: i32, kind: &'a str, props: Vec<(&str, Value<'a>)>) -> Op<'a> {
    let props = props.into_iter().map(|(n, v)| (key(n), v)).collect();
    Op::Create { id, kind, props }
}

fn children(id: i32, ids: &[i32]) -> Op<'static> {
    let ids = ids.to_vec();
    Op::Children { id, ids }
}

fn event(view: i32, name: &str, payload: &[u8]) -> Vec<u8> {
    let head = [0, 0, 0, 0, 1, 1];
    let (view, name) = (view.to_le_bytes(), key(name).to_le_bytes());
    [&head[..], &view, &name, payload].concat()
}

fn batch(events: &[Vec<u8>]) -> Vec<u8> {
    let mut out = BATCH.to_vec();
    for event in events {
        out.extend((event.len() as u32).to_le_bytes());
        out.extend(event);
    }
    out
}

/// A chat with one message.
fn chat() -> Vec<Op<'static>> {
    vec![
        create(1, "view", vec![]),
        create(2, "scroll", vec![]),
        create(
            3,
            "view",
            vec![("accessibilityId", text("message.1234567890"))],
        ),
        children(2, &[3]),
        children(1, &[2]),
    ]
}

/// The menu of a message, held by the view 1.
fn menu() -> Vec<Op<'static>> {
    let mut ops = vec![create(10, "sheet", vec![("width", text("fill"))])];
    for (at, name) in ["message.reply", "message.copy", "message.copy"]
        .into_iter()
        .enumerate()
    {
        let id = 20 + 2 * at as i32;
        ops.extend([
            create(id + 1, "text", vec![("text", text("Reply to Ann"))]),
            create(
                id,
                "view",
                vec![
                    ("accessibilityId", text(name)),
                    ("role", text("button")),
                    ("on", Value::List(vec![text("press"), text("Ann")])),
                    ("background", Value::I64(0xff24_2429)),
                ],
            ),
            children(id, &[id + 1]),
        ]);
    }
    ops.push(children(10, &[20, 22, 24]));
    ops.push(Op::ChildEdits {
        id: 1,
        edits: vec![Edit {
            keep: 1,
            del: 0,
            ins: vec![10],
        }],
    });
    ops
}

#[test]
fn a_long_press_shows_the_menu_it_brings() {
    let mut r = recorder();
    let now = Instant::now();
    r.on_ops(None, &encode(&chat()), now);
    assert!(r.take_log().is_empty(), "nothing was pressed");
    r.on_dispatch(7, &batch(&[event(3, "longPress", &[])]), now);
    r.on_ops(Some(7), &encode(&menu()), now);
    let update = Op::Update {
        id: 3,
        props: vec![(key("background"), Value::I64(0x1f97_979f))],
    };
    r.on_ops(Some(7), &encode(&[update]), now);
    // The same again, as another tap on the message would bring it.
    r.on_ops(Some(7), &encode(&menu()), now);
    r.on_dispatch(7, &batch(&[]), now + SCENE);
    assert_eq!(
        r.take_log(),
        [
            "screens: event longPress on view message.#, with nothing",
            "screens:   it is in scroll < view",
            "screens: tree 1: 7 views, in view",
            "screens:   sheet: width=fill",
            "screens:     view message.reply button: accessibilityId=message.reply role=button \
             on=[press ?] background:long",
            "screens:       text: text:text",
            "screens:     view message.copy button: accessibilityId=message.copy role=button \
             on=[press ?] background:long",
            "screens:       text: text:text",
            "screens:     (1 more like it)",
            "screens: change of view message.#: background:long",
            "screens: tree 1 again, in view",
            "screens: after it: 3 batches (0 not understood), 14 views made, 1 changed (1 in \
             colour), 0 deleted; focus 0, scrolling 0, animations 0",
            "screens: colours: 7 numbers, 2 different, 0 not numbers; of the desktop's: \
             #242429 x6, #97979f x1",
            "screens: colours by property: background 7",
        ]
    );
}

/// Whatever Discord writes into a batch or Java into an event, none of it gets out.
#[test]
fn texts_names_numbers_tokens_and_addresses_do_not_get_out() {
    const SECRETS: [&str; 12] = [
        "Ann",
        "ann.smith",
        "123456789012345678",
        "mfa.invented_TOKEN",
        "MTk4.Cl2F.invented",
        "https://cdn.discordapp.com/avatars/123/abc.png",
        "res://secretpicture",
        "ann@example.com",
        "192.168.10.20",
        "see you at eight, reply to me",
        "message.zoe",
        "привет",
    ];
    let mut r = recorder();
    let now = Instant::now();
    let mut lines = Vec::new();
    let mut names = NAMES.to_vec();
    names.retain(|name| *name != "name42");
    for (at, secret) in SECRETS.iter().enumerate() {
        let id = 100 * at as i32;
        // As every property, alone, in a list and in a record, and in the name of the kind.
        let all = |value: &dyn Fn() -> Value<'static>| -> Vec<(&str, Value<'static>)> {
            names.iter().map(|name| (*name, value())).collect()
        };
        let one = text(secret);
        let nested = Value::Record(vec![
            (key("text"), one.clone()),
            (9999, Value::List(vec![one.clone()])),
        ]);
        let odd_kind = format!("{secret} 1");
        let ops = [
            create(id + 1, "view", all(&|| one.owned())),
            create(id + 2, "text", all(&|| nested.owned())),
            create(id + 3, "view", all(&|| Value::List(vec![one.owned()]))),
            create(id + 4, &odd_kind, vec![]),
            children(id + 1, &[id + 2, id + 3, id + 4]),
        ];
        let updates = ops.iter().filter_map(|op| match op {
            Op::Create { id, props, .. } => Some(Op::Update {
                id: *id,
                props: props.clone(),
            }),
            _ => None,
        });
        let updates: Vec<Op<'_>> = updates.collect();
        // An event that carries it: a record with one field.
        let mut payload = vec![8, 1, 0, 0, 0];
        payload.extend(key("text").to_le_bytes());
        payload.push(6);
        payload.extend((secret.len() as u32).to_le_bytes());
        payload.extend(secret.as_bytes());
        r.on_ops(Some(1), &encode(&ops), now);
        for name in ["press", "change", "scroll"] {
            for view in [id + 1, id + 4, 5000] {
                r.on_dispatch(1, &event(view, name, &payload), now);
                r.on_ops(Some(1), &encode(&ops), now);
                r.on_ops(Some(1), &encode(&updates), now);
            }
        }
        // Numbers may be somebody's too.
        let number = Value::I64(123_456_789_012_345_678);
        let numbers = [create(id + 5, "view", all(&|| number.owned()))];
        r.on_ops(Some(1), &encode(&numbers), now);
        r.on_dispatch(1, &event(id + 5, "press", &[]), now);
        lines.extend(r.take_log());
        // A recorder that has reached its limit would prove nothing.
        assert!(!r.finished());
        r.out.said = 0;
    }
    assert!(lines.len() > 100);
    let log = lines.join("\n");
    assert!(log.is_ascii());
    for part in [
        "Ann", "ann", "smith", "123", "mfa", "TOKEN", "MTk4", "Cl2F", "http", "cdn", "avatars",
        "secret", "@", "192", "168", "eight", "zoe", "see you", "invented",
    ] {
        assert!(!log.contains(part), "{part} in {log}");
    }
    assert!(log.contains("message.?"), "the name in an id is hidden");
}

#[test]
fn events_that_come_all_the_time_count_once_and_ours_never() {
    let mut r = recorder();
    let now = Instant::now();
    r.on_ops(Some(7), &encode(&chat()), now);
    for step in 0..50 {
        let later = now + SCENE * step;
        r.on_dispatch(7, &event(2, "scroll", &[]), later);
        r.on_dispatch(7, &event(FIRST_ID, "press", &[]), later);
    }
    let log = r.take_log();
    let events = log.iter().filter(|line| line.contains("event"));
    assert_eq!(events.count(), 1, "{log:?}");
    // What comes while a press is looked at does not end that.
    r.on_dispatch(7, &event(3, "press", &[]), now + SCENE * 60);
    r.on_dispatch(7, &event(3, "change", &[]), now + SCENE * 60);
    let log = r.take_log().concat();
    assert!(!log.contains("after it"), "{log}");
}

#[test]
fn operation_12_is_compared_with_the_children_before_it() {
    let mut r = recorder();
    let now = Instant::now();
    r.on_ops(Some(7), &encode(&chat()), now);
    let put = |ins: &[i32]| Op::ChildEdits {
        id: 2,
        edits: vec![Edit {
            keep: 0,
            del: 0,
            ins: ins.to_vec(),
        }],
    };
    let named = |ids: &[i32]| Op::Named {
        id: 2,
        ids: ids.to_vec(),
    };
    for ids in [&[30, 31][..], &[30], &[31], &[3], &[30]] {
        let ops = [
            create(30, "view", vec![]),
            create(31, "view", vec![]),
            put(&[30, 31]),
            named(ids),
        ];
        r.on_ops(Some(7), &encode(&ops), now);
    }
    let what = [
        "all the children just put in",
        "the first of the children just put in",
        "some of the children just put in",
        "other views",
    ];
    let lines = what.map(|what| format!("screens: operation 12 on scroll: {what}"));
    assert_eq!(r.take_log(), lines);
}

#[test]
fn a_sheet_is_written_further_and_long_lines_go_on() {
    for (kind, most) in [("sheet", MAX_SHEET), ("view", MAX_TREE)] {
        let mut r = recorder();
        let now = Instant::now();
        let long = vec![("accessibilityLabel", Value::Null); 40];
        let mut ops = vec![create(1, kind, long)];
        for at in 0..300 {
            let props = vec![("text", Value::Null); (at % 7) as usize];
            ops.push(create(10 + at, "view", props));
        }
        ops.push(children(1, &(10..310).collect::<Vec<_>>()));
        r.on_dispatch(7, &event(1, "press", &[]), now);
        r.on_ops(Some(7), &encode(&ops), now);
        let log = r.take_log();
        let tree = log.iter().filter(|line| line.contains("view:"));
        assert_eq!(tree.count(), most - usize::from(kind == "sheet"));
        // Nothing of the forty properties is lost.
        let names = log.concat().matches("accessibilityLabel:nothing").count();
        assert_eq!(names, 40);
        assert!(log.iter().all(|line| line.len() <= MAX_LINE + 20));
    }
}

#[test]
fn there_is_an_end_to_lines_and_their_length() {
    let mut r = recorder();
    let now = Instant::now();
    let mut lines = Vec::new();
    for round in 0..2000 {
        // Each time another shape, wide and with long lines.
        let props = |n: usize| vec![("accessibilityLabel", Value::Null); n % 60];
        let mut ops: Vec<Op<'_>> = (0..200)
            .map(|at| create(2 + at, "view", props(round + at as usize)))
            .collect();
        ops.push(create(1, "view", vec![]));
        ops.push(children(1, &(2..202).collect::<Vec<_>>()));
        r.on_dispatch(7, &event(1, "press", &[]), now);
        r.on_ops(Some(7), &encode(&ops), now);
        lines.extend(r.take_log());
    }
    assert!(r.finished());
    assert!(lines.len() < MAX_LINES);
    assert!(lines.last().unwrap().contains("the limit is reached"));
    let longest = lines.iter().map(String::len).max().unwrap();
    assert!((MAX_LINE..MAX_LINE + 20).contains(&longest), "{longest}");
    r.on_dispatch(7, &event(1, "press", &[]), now + SCENE);
    assert!(r.take_log().is_empty());
}

#[test]
fn broken_batches_do_no_harm() {
    let mut r = recorder();
    let now = Instant::now();
    r.on_dispatch(7, &event(3, "press", &[]), now);
    let whole = encode(&menu());
    for cut in 0..whole.len() {
        r.on_ops(Some(7), &whole[..cut], now);
        r.on_dispatch(7, &whole[..cut], now);
    }
    // Views that hold each other, and themselves.
    let round = [
        create(1, "view", vec![]),
        create(2, "view", vec![]),
        create(3, "view", vec![]),
        children(1, &[1, 2, 2]),
        children(2, &[1, 2]),
        children(3, &[3, 1]),
    ];
    r.on_ops(Some(7), &encode(&round), now);
    r.on_dispatch(7, &event(2, "press", &[]), now);
    r.on_dispatch(7, &batch(&[vec![1; 3]])[..20], now);
    r.closed(7);
    r.on_dispatch(7, &event(2, "press", &[]), now);
    let log = r.take_log().concat();
    assert!(log.contains("press on a view not seen"), "{log}");
}

#[test]
fn the_names_that_tell_most_come_first() {
    let table: Vec<String> = NAMES.map(String::from).to_vec();
    assert_eq!(
        Recorder::new(&table).take_log(),
        [
            "screens: recording, 16 names of properties and events",
            "screens: names: change color longPress press text",
        ]
    );
}
