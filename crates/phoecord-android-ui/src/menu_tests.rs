//! The entries against a small Java of our own and a chat and a menu built as the recorder saw
//! them on 359.24. How they look, and that `index` counts as it does here, only a device shows.

use super::*;
use crate::ops::encode;
use std::collections::BTreeMap;

const GUEST: i64 = 5;
const LIST: i32 = 100;
const SHEET: i32 = 1000;
const GROUPS: i32 = 1002;
const SECOND: i32 = 1040;
/// The number of the message in row 0; each row has the next one.
const OLDEST: u64 = 1_400_000_000_000_000_000;

fn table() -> Vec<String> {
    let names = "accessibilityId accessibilityLabel dismiss epoch first count index on press \
                 rowLongPress rowPress text uri radius radiusTopLeft radiusTopRight \
                 radiusBottomLeft radiusBottomRight activeRadiusTopLeft background height worklet";
    names.split_whitespace().map(String::from).collect()
}

fn k(name: &str) -> u16 {
    table().iter().position(|n| n == name).unwrap() as u16
}

fn word(text: &str) -> Value<'static> {
    Value::Str(text.to_string().into())
}

fn create(id: i32, kind: &'static str, props: &[(&str, Value<'static>)]) -> Op<'static> {
    let props = props.iter().map(|(n, v)| (k(n), v.clone())).collect();
    Op::Create { id, kind, props }
}

fn update(id: i32, props: &[(&str, Value<'static>)]) -> Op<'static> {
    let props = props.iter().map(|(n, v)| (k(n), v.clone())).collect();
    Op::Update { id, props }
}

fn children(id: i32, ids: &[i32]) -> Op<'static> {
    let ids = ids.to_vec();
    Op::Children { id, ids }
}

type View = (String, BTreeMap<u16, Value<'static>>, Vec<i32>);

#[derive(Default)]
struct Java(BTreeMap<i32, View>);

impl Java {
    fn apply(&mut self, batch: &[u8]) {
        for (_, op) in ops::decode(batch).expect("a batch Java can read") {
            match op {
                Op::Create { id, kind, props } => {
                    let props = props.iter().map(|(k, v)| (*k, v.owned())).collect();
                    let old = self.0.insert(id, (kind.into(), props, Vec::new()));
                    assert!(old.is_none(), "{id} twice");
                }
                Op::Update { id, props } => {
                    let view = self.0.get_mut(&id).expect("updated");
                    view.1.extend(props.iter().map(|(k, v)| (*k, v.owned())));
                }
                Op::Children { id, ids } => {
                    assert!(ids.iter().all(|kid| self.0.contains_key(kid)));
                    self.0.get_mut(&id).unwrap().2 = ids;
                }
                Op::ChildEdits { id, edits } => {
                    let view = self.0.get_mut(&id).unwrap();
                    view.2 = ops::edited(&view.2, &edits).unwrap();
                }
                Op::Delete { ids } => {
                    for id in ids {
                        assert!(self.0.remove(&id).is_some(), "{id} is not there");
                    }
                }
                Op::Named { .. } | Op::Other => {}
            }
        }
    }

    fn ours(&self) -> Vec<i32> {
        self.0.range(FIRST_ID..).map(|(id, _)| *id).collect()
    }

    fn prop(&self, id: i32, name: &str) -> Option<&Value<'static>> {
        self.0[&id].1.get(&k(name))
    }

    /// The only property `name` in `id` and below it.
    fn below(&self, id: i32, name: &str) -> String {
        let (mut all, mut at, mut found) = (vec![id], 0, Vec::new());
        while let Some(id) = all.get(at).copied() {
            found.extend(self.prop(id, name).and_then(Value::str).map(String::from));
            all.extend(&self.0[&id].2);
            at += 1;
        }
        assert_eq!(found.len(), 1, "{name}");
        found.remove(0)
    }
}

struct Setup {
    menus: Menus,
    java: Java,
    offers: Vec<Offer>,
    asked: Vec<Opened>,
    now: Instant,
    active: bool,
}

fn offer(entry: &str, picture: Option<&'static str>) -> Offer {
    Offer {
        plugin: "logger".into(),
        entry: entry.into(),
        waits: false,
        label: format!("Do {entry}"),
        channel: 9,
        picture,
    }
}

/// Row `at` of the chat: a view with the message's parts deep inside.
fn chat_row(at: i32) -> (i32, Vec<Op<'static>>) {
    let id = 200 + at * 10;
    let name = |part: &str| word(&format!("message.{part}:{}", OLDEST + at as u64));
    let ops = vec![
        create(id + 3, "text", &[("accessibilityId", name("content"))]),
        create(id + 2, "view", &[("accessibilityId", name("avatar"))]),
        create(id + 1, "view", &[]),
        children(id + 1, &[id + 2, id + 3]),
        create(id, "view", &[("accessibilityId", word("message-row"))]),
        children(id, &[id + 1]),
    ];
    (id, ops)
}

/// The chat with rows 10 to 14 of 50 drawn.
fn chat() -> Vec<Op<'static>> {
    let (rows, ops): (Vec<i32>, Vec<_>) = (10..15).map(chat_row).unzip();
    let mut ops: Vec<Op<'static>> = ops.into_iter().flatten().collect();
    let on = Value::List(vec![word("rowLongPress")]);
    let state = [
        ("first", Value::I32(10)),
        ("count", Value::I32(50)),
        ("epoch", Value::I32(3)),
        ("on", on),
    ];
    ops.push(create(LIST, "list", &state));
    ops.push(children(LIST, &rows));
    ops
}

/// A row of the menu with 5 views from `id` on.
fn menu_row(id: i32, name: &str, corners: &[&str]) -> Vec<Op<'static>> {
    let mut props = vec![
        ("background", Value::I32(7)),
        ("accessibilityId", word(&format!("message.actions.{name}"))),
        ("accessibilityLabel", word(name)),
        ("on", Value::List(vec![word("press")])),
    ];
    props.extend(corners.iter().map(|corner| (*corner, Value::F64(16.0))));
    let picture = word(&format!("res://ic_{name}"));
    vec![
        create(id + 4, "text", &[("text", word(name))]),
        create(id + 3, "view", &[]),
        children(id + 3, &[id + 4]),
        create(id + 2, "image", &[("uri", picture)]),
        create(id + 1, "view", &[("height", Value::F64(48.0))]),
        children(id + 1, &[id + 2, id + 3]),
        create(id, "view", &props),
        children(id, &[id + 1]),
    ]
}

/// As it is drawn: reactions, a group with one row, and one with three.
fn menu(own: bool) -> Vec<Op<'static>> {
    let mut ops = menu_row(1010, "reply", &["radius"]);
    let first = if own { "edit" } else { "copy_text" };
    ops.extend(menu_row(1020, first, &["radiusTopLeft", "radiusTopRight"]));
    ops.extend(menu_row(1025, "mark_unread", &[]));
    let bottom = ["radiusBottomLeft", "radiusBottomRight"];
    ops.extend(menu_row(1030, "delete", &bottom));
    let round = [("radius", Value::F64(16.0))];
    let line = [("height", Value::F64(1.0))];
    ops.extend([
        create(1015, "view", &round),
        children(1015, &[1010]),
        create(1035, "view", &line),
        create(1036, "view", &line),
        create(SECOND, "view", &round),
        children(SECOND, &[1020, 1035, 1025, 1036, 1030]),
        create(GROUPS, "view", &[]),
        children(GROUPS, &[1015, SECOND]),
        create(1003, "view", &[]),
        create(
            1001,
            "view",
            &[("accessibilityId", word("message.actions.root"))],
        ),
        children(1001, &[1003, GROUPS]),
        create(
            SHEET,
            "sheet",
            &[("on", Value::List(vec![word("dismiss")]))],
        ),
        children(SHEET, &[1001]),
    ]);
    ops
}

fn event(view: i32, name: &str, payload: &[(&str, i32)]) -> Vec<u8> {
    let mut out = vec![0, 0, 0, 0, 1, 1];
    out.extend(view.to_le_bytes());
    out.extend(k(name).to_le_bytes());
    out.push(8);
    out.extend((payload.len() as i32).to_le_bytes());
    for (name, value) in payload {
        out.extend(k(name).to_le_bytes());
        out.push(3);
        out.extend(value.to_le_bytes());
    }
    out
}

fn together(events: &[Vec<u8>]) -> Vec<u8> {
    let mut out = BATCH.to_vec();
    for event in events {
        out.extend((event.len() as u32).to_le_bytes());
        out.extend(event);
    }
    out
}

impl Setup {
    fn new() -> Setup {
        let mut menus = Menus::default();
        menus.set_names(&table()).unwrap();
        Setup {
            menus,
            java: Java::default(),
            offers: vec![offer("remove", Some("delete")), offer("clear", None)],
            asked: Vec::new(),
            now: Instant::now(),
            active: true,
        }
    }

    fn with_chat() -> Setup {
        let mut s = Setup::new();
        assert!(!s.draw(&chat()));
        s
    }

    /// Whether the batch was changed.
    fn draw(&mut self, ops: &[Op<'_>]) -> bool {
        let batch = encode(ops);
        let changed = self
            .menus
            .on_ops(Some(GUEST), &batch, self.now, self.active, |opened| {
                self.asked.push(opened);
                self.offers.clone()
            });
        self.java.apply(changed.as_ref().unwrap_or(&batch));
        changed.is_some()
    }

    fn send(&mut self, frame: &[u8]) -> Rest {
        self.menus.on_dispatch(GUEST, frame, self.now, self.active)
    }

    fn long_press(&mut self, index: i32, epoch: i32) {
        let press = event(LIST, "rowLongPress", &[("index", index), ("epoch", epoch)]);
        assert_eq!(self.send(&together(&[press])), Rest::Same);
    }

    /// Nothing of ours is in the menu, and the log says `why`.
    fn refused(&mut self, why: &str) {
        self.refused_menu(&menu(false), why);
    }

    fn refused_menu(&mut self, menu: &[Op<'_>], why: &str) {
        assert!(!self.draw(menu), "{why}");
        let log = self.menus.take_log();
        assert!(log.len() == 1 && log[0].contains(why), "{log:?}, not {why}");
    }
}

/// All views of the menu, as Rust deletes them.
fn all_of(ops: &[Op<'_>]) -> Op<'static> {
    let created = ops.iter().filter_map(|op| match op {
        Op::Create { id, .. } => Some(*id),
        _ => None,
    });
    let ids = created.collect();
    Op::Delete { ids }
}

#[test]
fn a_group_like_discords_stands_last_and_goes_with_the_menu() {
    let mut s = Setup::with_chat();
    s.long_press(12, 3);
    assert!(s.draw(&menu(false)));
    let message = OLDEST + 12;
    assert_eq!(
        s.asked,
        [Opened {
            message,
            own: false
        }]
    );

    let java = &s.java;
    let groups = java.0[&GROUPS].2.clone();
    assert_eq!(groups[..2], [1015, SECOND]);
    let ours = &java.0[&groups[2]];
    assert_eq!((groups.len(), &ours.1), (3, &java.0[&SECOND].1));
    let [top, line, bottom] = ours.2[..] else {
        panic!("{:?}", ours.2);
    };
    assert_eq!(java.0[&line].1, java.0[&1035].1);
    for (row, label, picture) in [
        (top, "Do remove", "res://ic_delete"),
        (bottom, "Do clear", PUZZLE),
    ] {
        assert_eq!(java.below(row, "text"), label);
        assert_eq!(java.below(row, "uri"), picture);
        assert_eq!(java.prop(row, "accessibilityLabel"), Some(&word(label)));
        assert_eq!(java.prop(row, "background"), Some(&Value::I32(7)));
        assert_eq!(java.prop(row, "on"), java.prop(1020, "on"));
    }
    let corners = |row| {
        let names = ["TopLeft", "TopRight", "BottomLeft", "BottomRight"];
        names.map(|name| java.prop(row, &format!("radius{name}")).is_some())
    };
    assert_eq!(corners(top), [true, true, false, false]);
    assert_eq!(corners(bottom), [false, false, true, true]);
    // Discord's own are as they were drawn.
    let mut plain = Java::default();
    plain.apply(&encode(&menu(false)));
    plain.0.get_mut(&GROUPS).unwrap().2 = groups;
    for (id, view) in &plain.0 {
        assert_eq!(java.0[id], *view, "{id}");
    }

    // Rust draws the groups anew, or edits them, and we stay last.
    s.draw(&[children(GROUPS, &[SECOND, 1015])]);
    assert_eq!(s.java.0[&GROUPS].2.len(), 3);
    let edits = vec![Edit {
        keep: 1,
        del: 1,
        ins: vec![],
    }];
    s.draw(&[Op::ChildEdits { id: GROUPS, edits }]);
    assert_eq!(s.java.0[&GROUPS].2, [SECOND, groups_last(&s)]);
    assert!(s.draw(&[all_of(&menu(false))]));
    assert_eq!(s.java.ours(), []);
    assert!(s.java.0.contains_key(&LIST));

    // The next one, of the user's own message, with one entry: all four corners.
    s.offers.truncate(1);
    s.long_press(14, 3);
    assert!(s.draw(&menu(true)));
    let message = OLDEST + 14;
    assert_eq!(s.asked[1], Opened { message, own: true });
    let row = s.java.0[&groups_last(&s)].2.clone();
    assert_eq!(row.len(), 1);
    assert!(s.java.prop(row[0], "radiusTopLeft").is_some());
    assert!(s.java.prop(row[0], "radiusBottomLeft").is_some());
}

fn groups_last(s: &Setup) -> i32 {
    *s.java.0[&GROUPS].2.last().unwrap()
}

#[test]
fn a_press_becomes_the_dismiss_of_the_sheet_once() {
    let mut s = Setup::with_chat();
    s.long_press(11, 3);
    s.draw(&menu(false));
    let rows = s.java.0[&groups_last(&s)].2.clone();
    let other = event(LIST, "rowPress", &[]);
    let press = event(rows[2], "press", &[]);
    let dismiss = event(SHEET, "dismiss", &[]);
    assert_eq!(
        s.send(&together(&[other.clone(), press.clone()])),
        Rest::Changed(together(&[other, dismiss.clone()]))
    );
    let chosen = s.menus.take_chosen(GUEST);
    let offer = s.offers[1].clone();
    let message = OLDEST + 11;
    assert_eq!(chosen, [Chosen { offer, message }]);
    // Once more while it closes, on the line, and after it is gone.
    assert_eq!(
        s.send(&together(std::slice::from_ref(&press))),
        Rest::Nothing
    );
    assert_eq!(s.send(&event(rows[1], "press", &[])), Rest::Nothing);
    s.draw(&[all_of(&menu(false))]);
    s.active = false;
    assert_eq!(s.send(&press), Rest::Nothing);
    assert!(s.menus.take_chosen(GUEST).is_empty());

    // An event that comes alone.
    s.active = true;
    s.draw(&[all_of(&chat())]);
    s.draw(&chat());
    s.long_press(11, 3);
    s.draw(&menu(false));
    let row = s.java.0[&groups_last(&s)].2[0];
    assert_eq!(s.send(&event(row, "press", &[])), Rest::Changed(dismiss));
}

#[test]
fn the_message_is_the_one_of_the_row_as_it_is_now() {
    let mut s = Setup::with_chat();
    // Older rows come in front, the list begins earlier.
    let (row, mut ops) = chat_row(9);
    let edits = vec![Edit {
        keep: 0,
        del: 0,
        ins: vec![row],
    }];
    ops.push(Op::ChildEdits { id: LIST, edits });
    ops.push(update(
        LIST,
        &[("first", Value::I32(9)), ("epoch", Value::I32(4))],
    ));
    s.draw(&ops);
    s.long_press(9, 4);
    s.draw(&menu(false));
    s.draw(&[all_of(&menu(false))]);
    // A message that was sent gets its real number on the same views.
    let name = |part: &str| [("accessibilityId", word(&format!("message.{part}:77")))];
    s.draw(&[update(343, &name("content")), update(342, &name("avatar"))]);
    s.long_press(14, 4);
    s.draw(&menu(false));
    let asked: Vec<u64> = s.asked.iter().map(|o| o.message).collect();
    assert_eq!(asked, [OLDEST + 9, 77]);
}

#[test]
fn without_a_certain_message_there_is_no_entry() {
    let mut s = Setup::with_chat();
    s.refused("without a long press");
    let mut s = Setup::with_chat();
    s.long_press(12, 2);
    s.refused("has changed since the press");
    for index in [9, 15, -1, i32::MIN] {
        let mut s = Setup::with_chat();
        s.long_press(index, 3);
        s.refused("not among those of the list");
    }
    // Only one of two ids has changed.
    let mut s = Setup::with_chat();
    s.draw(&[update(
        323,
        &[("accessibilityId", word("message.content:77"))],
    )]);
    s.long_press(12, 3);
    s.refused("ids of two messages");
    // A line with a date, say.
    let mut s = Setup::with_chat();
    let none = [("accessibilityId", Value::Null)];
    s.draw(&[update(322, &none), update(323, &none)]);
    s.long_press(12, 3);
    s.refused("no id of a message");
    let mut s = Setup::with_chat();
    s.long_press(12, 3);
    s.now += SCENE + Duration::from_millis(1);
    s.refused("too long after");
    // Something else was pressed in between.
    let mut s = Setup::with_chat();
    s.long_press(12, 3);
    s.send(&event(SHEET, "press", &[]));
    s.refused("without a long press");
    // One long press is for one menu.
    let mut s = Setup::with_chat();
    s.long_press(12, 3);
    s.draw(&menu(false));
    s.draw(&[all_of(&menu(false))]);
    s.menus.take_log();
    s.refused("without a long press");
    for (name, value, why) in [
        ("epoch", Value::Null, "does not name its state"),
        ("epoch", word("3"), "has changed"),
        ("first", word("3"), "is not a number"),
    ] {
        let mut s = Setup::with_chat();
        s.draw(&[update(LIST, &[(name, value)])]);
        s.long_press(12, 3);
        s.refused(why);
    }
}

#[test]
fn after_a_batch_that_is_not_read_the_list_has_to_come_anew() {
    let unread = [1, 200, 0];
    let mut s = Setup::with_chat();
    s.long_press(12, 3);
    let none = |_: Opened| -> Vec<Offer> { panic!("nothing is asked") };
    let sent = s.menus.on_ops(Some(GUEST), &unread, s.now, true, none);
    assert_eq!(sent, None);
    s.refused("without a long press");
    s.draw(&[all_of(&menu(false))]);
    // New rows in the old list do not make it known.
    let (row, mut ops) = chat_row(15);
    let edits = vec![Edit {
        keep: 5,
        del: 0,
        ins: vec![row],
    }];
    ops.push(Op::ChildEdits { id: LIST, edits });
    ops.push(update(LIST, &[("first", Value::I32(10))]));
    s.draw(&ops);
    s.long_press(15, 3);
    s.refused("not seen from its beginning");
    s.draw(&[all_of(&menu(false)), all_of(&chat())]);
    s.draw(&[Op::Delete {
        ids: vec![350, 351, 352, 353],
    }]);
    s.draw(&chat());
    s.long_press(12, 3);
    assert!(s.draw(&menu(false)));

    // It closed in a batch that was not read: its number does not block the next.
    let none = |_: Opened| -> Vec<Offer> { panic!("nothing is asked") };
    s.menus.on_ops(Some(GUEST), &unread, s.now, true, none);
    s.java = Java::default();
    s.draw(&chat());
    s.long_press(12, 3);
    assert!(s.draw(&menu(false)));
}

/// Operation 12, of which only the form is known: it may move the rows.
#[test]
fn after_a_twelve_on_the_list_all_its_rows_have_to_be_told_again() {
    let mut s = Setup::with_chat();
    let twelve = |id| Op::Named { id, ids: vec![350] };
    s.draw(&[twelve(LIST)]);
    s.long_press(12, 3);
    s.refused("operation 12 was on it");
    s.draw(&[all_of(&menu(false))]);
    s.draw(&[children(LIST, &[300, 310, 320, 330, 340])]);
    s.long_press(12, 3);
    assert!(s.draw(&menu(false)));

    // Inside the row that is held.
    let mut s = Setup::with_chat();
    s.draw(&[twelve(321)]);
    s.long_press(12, 3);
    s.refused("a part of the row is not known");

    let mut s = Setup::with_chat();
    s.long_press(12, 3);
    let mut ops = menu(false);
    ops.push(twelve(GROUPS));
    s.refused_menu(&ops, "groups are not known");
}

#[test]
fn a_menu_built_another_way_stays_as_it_is() {
    let refused = |change: &dyn Fn(&mut Vec<Op<'static>>), why: &str| {
        let mut s = Setup::with_chat();
        s.long_press(12, 3);
        let mut menu = menu(false);
        change(&mut menu);
        s.refused_menu(&menu, why);
        assert_eq!(s.java.ours(), []);
    };
    fn without(menu: &mut [Op<'static>], id: i32, name: &str) {
        for op in menu {
            if let Op::Create { id: at, props, .. } = op
                && *at == id
            {
                props.retain(|(key, _)| *key != k(name));
            }
        }
    }
    let kids = |menu: &mut Vec<Op<'static>>, of: i32, new: &[i32]| {
        for op in menu {
            if let Op::Children { id, ids } = op
                && *id == of
            {
                *ids = new.to_vec();
            }
        }
    };
    // The group with one row is no pattern, so the other one has to be right.
    let rows = "not rows with one line between two";
    refused(&|m| without(m, SHEET, "on"), "does not listen to dismiss");
    refused(&|m| kids(m, SECOND, &[1020, 1025, 1035, 1036, 1030]), rows);
    refused(&|m| kids(m, SECOND, &[1020, 1035]), rows);
    refused(&|m| without(m, SECOND, "radius"), "no round corners");
    refused(
        &|m| {
            without(m, 1022, "uri");
            without(m, 1027, "uri");
        },
        "not one picture and one text",
    );
    refused(&|m| kids(m, SHEET, &[]), "in no sheet");
}

#[test]
fn rows_may_stand_without_a_line_and_what_cannot_be_written_is_left_out() {
    let mut s = Setup::with_chat();
    s.long_press(12, 3);
    let mut menu = menu(false);
    for op in &mut menu {
        if let Op::Children { id: SECOND, ids } = op {
            *ids = vec![1020, 1025, 1030];
        }
    }
    let mut batch = encode(&menu);
    // A program of an animation on the row that is copied, as Rust sends it.
    let made = batch
        .windows(5)
        .position(|w| w[0] == 1 && w[1..] == 1020_i32.to_le_bytes())
        .unwrap();
    let count = made + 5 + 2 + "view".len();
    batch[count] += 1;
    let program = [k("worklet").to_le_bytes().as_slice(), &[11, 0, 0, 0, 0]].concat();
    batch.splice(count + 2..count + 2, program);
    let offers = s.offers.clone();
    let sent = s
        .menus
        .on_ops(Some(GUEST), &batch, s.now, true, |_| offers)
        .unwrap();
    s.java.apply(&sent);
    let group = &s.java.0[&groups_last(&s)];
    assert_eq!(group.2.len(), 2);
    assert_eq!(s.java.prop(group.2[0], "worklet"), None);
    assert!(s.java.prop(1020, "worklet").is_some());
}

#[test]
fn it_is_off_without_names_entries_or_plugins() {
    let mut s = Setup::with_chat();
    s.offers.clear();
    s.long_press(12, 3);
    assert!(!s.draw(&menu(false)));
    assert!(s.menus.take_log().is_empty(), "that is no fault");

    let mut s = Setup::new();
    s.active = false;
    s.draw(&chat());
    s.long_press(12, 3);
    assert!(!s.draw(&menu(false)));
    assert!(s.asked.is_empty() && s.menus.take_log().is_empty());
    let guest = &s.menus.guests[&GUEST];
    assert!(guest.kids.is_empty() && guest.messages.is_empty());

    // Switched off while a menu is open: ours still goes with it.
    let mut s = Setup::with_chat();
    s.long_press(12, 3);
    s.draw(&menu(false));
    s.active = false;
    assert!(s.draw(&[all_of(&menu(false))]));
    assert_eq!(s.java.ours(), []);

    let mut names = table();
    names.retain(|name| name != "epoch");
    let mut menus = Menus::default();
    let wrong = menus.set_names(&names).unwrap_err();
    assert_eq!(wrong, "not once in the table: epoch");
    let batch = encode(&chat());
    let sent = menus.on_ops(Some(GUEST), &batch, Instant::now(), true, |_| Vec::new());
    assert_eq!(sent, None);
}

#[test]
fn the_one_who_tests_is_told_the_place_and_no_number_of_a_message() {
    let mut s = Setup::with_chat();
    s.long_press(12, 3);
    assert!(s.menus.take_log().is_empty());
    s.menus.tell();
    s.long_press(12, 3);
    let log = s.menus.take_log();
    assert_eq!(
        log,
        [
            "message menu: long press at index Some(12), epoch Some(3); the list has Some(5) rows \
             here, (first, count, epoch) Some((Some(10), Some(50), Some(Some(3)))); its message is \
             known"
        ]
    );
}

#[test]
fn a_frame_that_breaks_off_goes_on_as_it_came() {
    let mut s = Setup::with_chat();
    s.long_press(12, 3);
    s.draw(&menu(false));
    let row = s.java.0[&groups_last(&s)].2[0];
    let frame = together(&[event(row, "press", &[]), event(LIST, "rowPress", &[])]);
    for cut in BATCH.len()..frame.len() {
        let mut menus = Setup::with_chat();
        menus.long_press(12, 3);
        menus.draw(&menu(false));
        // Whatever comes of it, nothing is chosen from a frame that is not whole.
        if menus.send(&frame[..cut]) == Rest::Same {
            assert!(menus.menus.take_chosen(GUEST).is_empty());
        }
    }
}
