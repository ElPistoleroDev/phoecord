//! The entries in the menu of a message (5.4.3) on their way through the calls. What the menu
//! needs to look like is tested in `phoecord-android-ui`.

use super::*;

const LIST: i32 = 100;
const SHEET: i32 = 200;
const MESSAGE: u64 = 1_400_000_000_000_000_000;

fn names() -> Vec<String> {
    let more = ["epoch", "rowLongPress", "dismiss", "radiusTopLeft", "count"];
    let all = Screens::wanted_names().chain(more);
    all.map(String::from).collect()
}

fn key(name: &str) -> [u8; 2] {
    let at = names().iter().position(|n| n == name).unwrap();
    (at as u16).to_le_bytes()
}

fn text(text: &str) -> Vec<u8> {
    [
        &[6],
        &(text.len() as u32).to_le_bytes()[..],
        text.as_bytes(),
    ]
    .concat()
}

fn number(number: i32) -> Vec<u8> {
    [&[3], &number.to_le_bytes()[..]].concat()
}

/// A list of one word, as `on` has it.
fn only(word: &str) -> Vec<u8> {
    [&[7, 1, 0, 0, 0][..], &text(word)].concat()
}

fn create(id: i32, kind: &str, props: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = drawing::create(id, kind, None);
    out.truncate(out.len() - 2);
    out.extend((props.len() as u16).to_le_bytes());
    for (name, value) in props {
        out.extend(key(name));
        out.extend(value);
    }
    out
}

fn chat() -> Vec<u8> {
    let name = text(&format!("message.content:{MESSAGE}"));
    [
        &[1][..],
        &create(101, "text", &[("accessibilityId", name)]),
        &create(LIST, "list", &[("first", number(7)), ("epoch", number(2))]),
        &drawing::children(LIST, &[101]),
    ]
    .concat()
}

fn menu() -> Vec<u8> {
    let mut out = vec![1];
    for (id, name) in [(210, "copy_text"), (220, "delete")] {
        out.extend(create(id + 2, "text", &[("text", text(name))]));
        let picture = text("res://ic");
        out.extend(create(id + 1, "image", &[("uri", picture)]));
        let name = text(&format!("message.actions.{name}"));
        let props = [("accessibilityId", name), ("on", only("press"))];
        let grey = 0xff24_2429_u32.cast_signed();
        let props = [&props[..], &[("background", number(grey))]].concat();
        out.extend(create(id, "view", &props));
        out.extend(drawing::children(id, &[id + 1, id + 2]));
    }
    out.extend(create(202, "view", &[("radius", number(16))]));
    out.extend(drawing::children(202, &[210, 220]));
    out.extend(create(201, "view", &[]));
    out.extend(drawing::children(201, &[202]));
    out.extend(create(SHEET, "sheet", &[("on", only("dismiss"))]));
    out.extend(drawing::children(SHEET, &[201]));
    out
}

fn event(view: i32, name: &str, places: &[(&str, i32)]) -> Vec<u8> {
    let mut out = [&[0, 0, 0, 0, 1, 1][..], &view.to_le_bytes(), &key(name)].concat();
    out.push(8);
    out.extend((places.len() as u32).to_le_bytes());
    for (name, value) in places {
        out.extend(key(name));
        out.extend(number(*value));
    }
    out
}

/// The menu as Java gets it after a long press on the only row.
fn opened(s: &Setup, host: jobject) -> Vec<u8> {
    s.calls.show_page(&names()).unwrap();
    s.vm.received();
    assert!(s.invoke(host, &[&DRAWING, &chat()[..]].concat()));
    let press = event(LIST, "rowLongPress", &[("index", 7), ("epoch", 2)]);
    s.dispatch(1, &batch(&[&press]));
    assert_eq!(s.vm.dispatched(), [(1, batch(&[&press]))]);
    assert!(s.invoke(host, &[&DRAWING, &menu()[..]].concat()));
    let mut got = s.vm.received();
    assert_eq!(got.len(), 2);
    got.remove(1)
}

#[test]
fn a_press_closes_the_menu_and_then_its_plugin_hears_of_it() {
    let s = setup();
    let host = s.known_host(1);
    let offer = Offer {
        plugin: "one".into(),
        entry: "remove".into(),
        waits: false,
        label: "Remove".into(),
        channel: 9,
        picture: None,
    };
    *lock(&s.script.entries) = vec![offer.clone()];
    let row = drawing::named(&opened(&s, host), "phoecord.message.remove");
    let own = false;
    let message = MESSAGE;
    assert_eq!(*lock(&s.script.opened), [Opened { message, own }]);

    *lock(&s.script.queue) = Vec::new();
    *lock(&s.script.when_chosen) = Some(b"gone".to_vec());
    s.dispatch(1, &batch(&[&event(row, "press", &[])]));
    let dismiss = event(SHEET, "dismiss", &[]);
    assert_eq!(s.vm.dispatched(), [(1, batch(&[&dismiss]))]);
    assert_eq!(*lock(&s.script.chosen), [Chosen { offer, message }]);
    // What the plugin says comes behind it, in a turn of its own.
    s.run(host, 1);
    assert_eq!(s.vm.dispatched(), [(1, batch(&[b"gone"]))]);
    assert_eq!(s.vm.references(), (1, 1));
}

#[test]
fn an_entry_that_waits_does_not_hold_up_discords_thread() {
    let s = setup();
    let host = s.known_host(1);
    let (env, calls) = (s.vm.env() as usize, s.calls);
    // SAFETY: the fake's env serves every thread.
    std::thread::spawn(move || unsafe { calls.run_asking(env as *mut JNIEnv) });
    while !s.calls.asks_run.load(Ordering::Acquire) {
        std::thread::yield_now();
    }
    *lock(&s.script.entries) = vec![Offer {
        plugin: "one".into(),
        entry: "ask".into(),
        waits: true,
        label: "Ask".into(),
        channel: 9,
        picture: None,
    }];
    let row = drawing::named(&opened(&s, host), "phoecord.message.ask");
    // The plugin cannot go on until this is given back.
    let chosen = lock(&s.script.chosen);
    s.dispatch(1, &batch(&[&event(row, "press", &[])]));
    drop(chosen);
    let end = Instant::now() + Duration::from_secs(20);
    while lock(&s.script.chosen).is_empty() {
        assert!(Instant::now() < end, "nobody runs it");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn without_entries_the_menu_is_discords() {
    let s = setup();
    let host = s.known_host(1);
    assert_eq!(opened(&s, host), [&DRAWING, &menu()[..]].concat());
    assert!(lock(&s.script.opened).is_empty(), "no plugin has any");
}

/// All of it with the real plugin: a message is deleted, stays, and is taken off by its entry.
#[test]
fn message_loggers_entry_takes_a_kept_message_off() {
    let _alone = engine::events_alone();
    use phoecord_android_bridge::Asks;
    use phoecord_core::Val;

    let files = std::env::temp_dir().join(format!("phoecord-menu-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&files);
    let net = Arc::new(Asks::new(|_, _| false));
    let engine = engine::new(&files, false, net, |_, _| {}).unwrap();
    let opened = |message| {
        let found = entries::of(
            &engine,
            Opened {
                message,
                own: false,
            },
        );
        let found = found.into_iter().map(|offer| {
            assert_eq!(
                (offer.plugin.as_str(), offer.channel),
                ("message_logger", 910)
            );
            assert_eq!(offer.picture, Some("delete"));
            (offer.entry, offer.label)
        });
        found.collect::<Vec<_>>()
    };
    let dispatch = |name: &str, data: serde_json::Value| {
        let payload = serde_json::json!({"op": 0, "s": 1, "t": name, "d": data});
        engine.on_dispatch(Val::from_json(payload));
    };
    for id in ["920", "921", "922"] {
        dispatch(
            "MESSAGE_CREATE",
            serde_json::json!({
                "id": id, "channel_id": "910", "content": "hello",
                "author": {"id": "930", "username": "a"},
            }),
        );
        assert_eq!(opened(id.parse().unwrap()), []);
    }
    let place = serde_json::json!({"id": "920", "channel_id": "910"});
    dispatch("MESSAGE_DELETE", place);
    let edit = serde_json::json!({
        "id": "921", "channel_id": "910", "content": "new",
        "edited_timestamp": "2026-12-25T00:00:00+00:00",
        "author": {"id": "930", "username": "a"},
    });
    dispatch("MESSAGE_UPDATE", edit);
    let remove = ("remove_deleted_message", "Remove Deleted Message");
    let clear = ("clear_message_history", "Clear This Message's History");
    let texts = |(entry, label): (&str, &str)| vec![(entry.to_string(), label.to_string())];
    assert_eq!(opened(920), texts(remove));
    assert_eq!(opened(921), texts(clear));
    assert_eq!(opened(922), []);

    // A menu that edits it cannot be that of somebody else's message.
    phoecord_core::message_facts::note_account(931);
    let (message, own) = (921, true);
    assert_eq!(entries::of(&engine, Opened { message, own }), []);

    let click = |entry: &str, message_id| {
        let click = phoecord_transport::menu::MenuClick::Message {
            channel_id: 910,
            message_id,
        };
        engine.menu_action("message_logger", entry, click).unwrap()
    };
    let gone = click(remove.0, 920).locals;
    assert_eq!(gone.len(), 1);
    assert_eq!(gone[0].str_at(&["t"]), Some("MESSAGE_DELETE"));
    assert_eq!(gone[0].str_at(&["d", "id"]), Some("920"));
    let plain = click(clear.0, 921).locals;
    assert_eq!(plain[0].str_at(&["d", "content"]), Some("new"));
    assert_eq!((opened(920), opened(921)), (vec![], vec![]));

    assert!(entries::any(&engine));
    engine.chain.set_enabled(Vec::new());
    assert!(!entries::any(&engine));
    std::fs::remove_dir_all(&files).unwrap();
}

/// ClientTheme comes last: the group is copied from Discord's own colours and painted with them.
#[test]
fn the_group_has_the_colours_of_client_theme() {
    let count = |bytes: &[u8], argb: u32| {
        let value = number(argb.cast_signed());
        bytes.windows(value.len()).filter(|w| *w == value).count()
    };
    let s = setup();
    let host = s.known_host(1);
    *lock(&s.script.paint) = Paint::parse("midnight");
    *lock(&s.script.entries) = vec![Offer {
        plugin: "one".into(),
        entry: "remove".into(),
        waits: false,
        label: "Remove".into(),
        channel: 9,
        picture: None,
    }];
    let got = opened(&s, host);
    drawing::named(&got, "phoecord.message.remove");
    assert_eq!((count(&got, 0xff24_2429), count(&got, 0xff1c_1f26)), (0, 3));
}
