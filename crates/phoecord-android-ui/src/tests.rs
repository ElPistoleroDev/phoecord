//! The page against a small Java of our own that keeps the tree of views and checks every number.
//! What Discord really draws, and how it looks, only a device shows.

use super::*;
use crate::ops::{Edit, Props, encode};
use std::collections::{BTreeMap, BTreeSet};

const GUEST: i64 = 77;
const NAV: i32 = 10;
/// The page under Settings, Settings itself, and its list.
const HOME: i32 = 11;
const SETTINGS: i32 = 12;
const LIST: i32 = 20;
const SEARCH: i32 = 21;

fn keys() -> Keys {
    Keys::from_table(&Keys::sample_table()).unwrap()
}

fn word(text: &str) -> Value<'static> {
    Value::Str(text.to_string().into())
}

fn create(id: i32, kind: &'static str, props: Props<'static>) -> Op<'static> {
    Op::Create { id, kind, props }
}

fn children(id: i32, ids: &[i32]) -> Op<'static> {
    Op::Children {
        id,
        ids: ids.to_vec(),
    }
}

/// Its kind, properties and children.
type View = (String, HashMap<u16, Value<'static>>, Vec<i32>);

/// `UIManager`: views by number.
#[derive(Default)]
struct Java {
    views: BTreeMap<i32, View>,
}

impl Java {
    fn apply(&mut self, batch: &[u8]) {
        for (_, op) in ops::decode(batch).expect("a batch Java can read") {
            match op {
                Op::Create { id, kind, props } => {
                    let props = props.iter().map(|(k, v)| (*k, v.owned())).collect();
                    let view = (kind.to_string(), props, Vec::new());
                    assert!(self.views.insert(id, view).is_none(), "{id} twice");
                }
                Op::Update { id, props } => {
                    let view = self.views.get_mut(&id).expect("updated");
                    view.1.extend(props.iter().map(|(k, v)| (*k, v.owned())));
                }
                Op::Children { id, ids } => self.set_children(id, ids),
                Op::ChildEdits { id, edits } => {
                    let new = ops::edited(&self.views[&id].2, &edits).expect("edits that fit");
                    self.set_children(id, new);
                }
                Op::Delete { ids } => {
                    for id in ids {
                        assert!(self.views.remove(&id).is_some(), "{id} is not there");
                    }
                }
                Op::Named { id, ids } => {
                    let known = |id| self.views.contains_key(id);
                    assert!(known(&id) && ids.iter().all(known));
                }
                Op::Other => {}
            }
        }
        // Nobody holds a view that is gone.
        for (id, (_, _, kids)) in &self.views {
            for kid in kids {
                assert!(self.views.contains_key(kid), "{id} holds {kid}");
            }
        }
    }

    fn set_children(&mut self, id: i32, ids: Vec<i32>) {
        assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), ids.len());
        assert!(ids.iter().all(|kid| self.views.contains_key(kid)));
        self.views.get_mut(&id).expect("a parent").2 = ids;
    }

    fn kids(&self, id: i32) -> &[i32] {
        &self.views[&id].2
    }

    fn prop(&self, id: i32, key: u16) -> Option<&Value<'static>> {
        self.views[&id].1.get(&key)
    }

    fn ours(&self) -> usize {
        self.views.range(FIRST_ID..).count()
    }

    fn named(&self, name: &str) -> i32 {
        let k = keys();
        let mut found = (self.views.iter())
            .filter(|(_, v)| v.1.get(&k.a11y_id).and_then(Value::str) == Some(name));
        let id = *found.next().expect(name).0;
        assert!(found.next().is_none(), "{name} twice");
        id
    }
}

struct Setup {
    k: Keys,
    java: Java,
    screens: Screens,
    plugins: Vec<Plugin>,
}

fn plugin(id: &str, on: bool) -> Plugin {
    Plugin {
        id: id.into(),
        name: id.to_uppercase(),
        description: format!("does {id}"),
        on,
        settings: Vec::new(),
    }
}

/// What the loader makes of a press: a number goes from 1 to 3.
fn set(control: &mut Control, change: Change) {
    match (control, change) {
        (Control::Switch(on), Change::Switch(new)) => *on = new,
        (Control::Choice { chosen, .. }, Change::Choose(at)) => *chosen = Some(at),
        (Control::Number { value, less, more }, Change::Less | Change::More) => {
            let step = if change == Change::More { 1 } else { -1 };
            let new = value.parse::<i32>().unwrap() + step;
            (*value, *less, *more) = (new.to_string(), new > 1, new < 3);
        }
        other => panic!("{other:?}"),
    }
}

/// One setting of each kind.
fn with_settings() -> Plugin {
    let setting = |key: &str, control| Setting {
        key: key.into(),
        label: format!("the {key}"),
        control,
    };
    let settings = vec![
        setting("flag", Control::Switch(false)),
        setting(
            "size",
            Control::Number {
                value: "2".into(),
                less: true,
                more: true,
            },
        ),
        setting(
            "way",
            Control::Choice {
                options: vec!["First".into(), "Second".into()],
                chosen: Some(0),
            },
        ),
        setting(
            "words",
            Control::Fixed {
                value: "a, b".into(),
                note: "not here".into(),
            },
        ),
    ];
    Plugin {
        settings,
        ..plugin("three", false)
    }
}

/// The app with its first page, before Settings are opened.
fn app() -> Setup {
    let mut s = Setup {
        k: keys(),
        java: Java::default(),
        screens: Screens::default(),
        plugins: vec![plugin("one", true), plugin("two", false), with_settings()],
    };
    s.screens.set_names(&Keys::sample_table()).unwrap();
    let start = [
        create(1, "view", vec![]),
        create(NAV, "navigator", vec![(s.k.index, Value::I32(0))]),
        create(HOME, "view", vec![]),
        children(NAV, &[HOME]),
        children(1, &[NAV]),
    ];
    // Before the guest's number is known.
    assert!(!s.rust_as(None, &start), "nothing of ours in it");
    assert_eq!(s.dispatch(&[event(HOME, 9999, &[])]), Rest::Same);
    s
}

/// What Rust sends when the user opens Settings.
fn settings(k: &Keys, list: i32) -> Vec<Op<'static>> {
    let row = |id: i32, name: &str| {
        vec![
            create(
                id + 1,
                "text",
                vec![(k.text, word(name)), (k.color, Value::I64(0xff11_1111))],
            ),
            create(
                id,
                "view",
                vec![
                    (k.a11y_id, word(name)),
                    (k.role, word("button")),
                    (k.background, Value::I32(0x1122_3344)),
                    (k.active_background, Value::I32(0x5566_7788)),
                    (k.width, word("fill")),
                ],
            ),
            children(id, &[id + 1]),
        ]
    };
    let mut ops = Vec::new();
    ops.extend(row(list + 10, "settings.row.account"));
    ops.extend(row(list + 20, LOGOUT));
    ops.extend([
        create(list + 1, "stack", vec![]),
        create(list + 2, "view", vec![]),
        children(list + 2, &[list + 10]),
        create(list + 3, "view", vec![]),
        children(list + 3, &[list + 2]),
        create(list + 4, "view", vec![]),
        children(list + 4, &[list + 20]),
        create(list + 5, "view", vec![]),
        children(list + 5, &[list + 4]),
        create(list, "view", vec![(k.gap, Value::F64(24.0))]),
        children(list, &[list + 1, list + 3, list + 5]),
    ]);
    ops
}

/// The page around the list, pushed onto the navigator.
fn page(k: &Keys) -> Vec<Op<'static>> {
    vec![
        create(
            13,
            "view",
            vec![
                (k.stack_header, Value::Bool(true)),
                (k.height, Value::F64(99.0)),
                (k.padding, Value::Rect([6.0, 40.0, 6.0, 0.0])),
                (k.background, Value::I64(0xffaa_bbcc)),
            ],
        ),
        create(SETTINGS, "view", vec![(k.uikit_push, Value::Bool(true))]),
        children(SETTINGS, &[LIST, 13]),
    ]
}

fn push(k: &Keys, edits: bool) -> Vec<Op<'static>> {
    let list = if edits {
        let ins = vec![SETTINGS];
        let edits = vec![Edit {
            keep: 1,
            del: 0,
            ins,
        }];
        Op::ChildEdits { id: NAV, edits }
    } else {
        children(NAV, &[HOME, SETTINGS])
    };
    vec![list, index_op(k, NAV, 1)]
}

fn event(view: i32, event: u16, payload: &[u8]) -> Vec<u8> {
    let head = [0, 0, 0, 0, 1, 1];
    [
        &head,
        &view.to_le_bytes()[..],
        &event.to_le_bytes(),
        payload,
    ]
    .concat()
}

fn batch(events: &[Vec<u8>]) -> Vec<u8> {
    let mut out = BATCH.to_vec();
    for event in events {
        out.extend((event.len() as u32).to_le_bytes());
        out.extend(event);
    }
    out
}

impl Setup {
    /// Rust draws; whether we changed it.
    fn rust_as(&mut self, guest: Option<i64>, ops: &[Op<'_>]) -> bool {
        let came = encode(ops);
        let changed = self.screens.on_ops(guest, &came);
        self.java.apply(changed.as_deref().unwrap_or(&came));
        changed.is_some()
    }

    fn rust(&mut self, ops: &[Op<'_>]) -> bool {
        self.rust_as(Some(GUEST), ops)
    }

    fn dispatch(&mut self, events: &[Vec<u8>]) -> Rest {
        let rest = self.screens.on_dispatch(GUEST, &batch(events));
        while let Some(job) = self.screens.next_job(GUEST) {
            let mut plugins = self.plugins.iter_mut();
            match &job {
                Job::Switch { id, on } => plugins.find(|p| p.id == *id).unwrap().on = *on,
                Job::Set { id, key, change } => {
                    let plugin = plugins.find(|p| p.id == *id).unwrap();
                    let setting = plugin.settings.iter_mut().find(|s| s.key == *key);
                    set(&mut setting.unwrap().control, *change);
                }
                _ => {}
            }
            if let Some(ops) = self.screens.run(GUEST, &job, &self.plugins) {
                self.java.apply(&ops);
            }
        }
        rest
    }

    fn press(&mut self, name: &str) {
        let view = self.java.named(name);
        let press = event(view, self.k.press, &[]);
        assert_eq!(self.dispatch(&[press]), Rest::Nothing);
    }

    fn navigate(&mut self, index: Option<i32>) -> Rest {
        let mut payload = Vec::new();
        if let Some(index) = index {
            payload.extend([8, 1, 0, 0, 0]);
            payload.extend(self.k.index.to_le_bytes());
            payload.push(3);
            payload.extend(index.to_le_bytes());
        }
        self.dispatch(&[event(NAV, self.k.navigate, &payload)])
    }

    fn open_settings(&mut self) {
        let mut ops = settings(&self.k, LIST);
        ops.extend(page(&self.k));
        ops.extend(push(&self.k, true));
        assert!(self.rust(&ops));
    }

    fn index(&self) -> i64 {
        self.java.prop(NAV, self.k.index).unwrap().int().unwrap()
    }
}

fn opened() -> Setup {
    let mut s = app();
    s.open_settings();
    s.press("phoecord.entry");
    assert_eq!(s.java.kids(NAV).len(), 3, "the page is open");
    s
}

#[test]
fn the_row_comes_behind_the_search_box_in_discords_colours() {
    let mut s = app();
    s.open_settings();
    let kids = s.java.kids(LIST);
    assert_eq!((kids[0], kids.len()), (SEARCH, 4));
    assert!(kids[1] >= FIRST_ID);
    let row = s.java.named("phoecord.entry");
    let background = s.java.prop(row, s.k.background).unwrap();
    assert_eq!(background.int(), Some(0x1122_3344));
    assert_eq!(s.screens.take_log().len(), 1);
    assert_eq!(s.java.kids(NAV), [HOME, SETTINGS]);
}

#[test]
fn rusts_changes_of_the_list_keep_our_row_and_its_end_takes_it_away() {
    let mut s = app();
    s.open_settings();
    let ours = s.java.kids(LIST)[1];
    // Rust counts without us.
    let edits = vec![Edit {
        keep: 2,
        del: 0,
        ins: vec![90],
    }];
    s.rust(&[
        create(90, "view", vec![]),
        Op::ChildEdits { id: LIST, edits },
    ]);
    let (first, third) = (LIST + 3, LIST + 5);
    assert_eq!(s.java.kids(LIST), [SEARCH, ours, first, 90, third]);
    s.rust(&[children(LIST, &[first, third])]);
    assert_eq!(s.java.kids(LIST), [ours, first, third], "no search box");

    s.rust(&[children(NAV, &[HOME]), index_op(&s.k.clone(), NAV, 0)]);
    s.rust(&[Op::Delete {
        ids: vec![SETTINGS, LIST],
    }]);
    assert_eq!(s.java.ours(), 0);
    assert!(!s.rust(&[children(1, &[NAV])]), "nothing of ours any more");
}

#[test]
fn the_page_opens_switches_and_closes() {
    let mut s = opened();
    let page = s.java.kids(NAV)[2];
    assert_eq!(s.index(), 2);
    let title = s.java.prop(page, s.k.pane_title).unwrap();
    assert_eq!(title.str(), Some("PhoeCord"));
    let heights: Vec<_> = (s.java.views.range(FIRST_ID..))
        .filter(|(_, v)| v.1.get(&s.k.height) == Some(&Value::F64(99.0)))
        .collect();
    assert_eq!(heights.len(), 2, "the header is as high as Discord's");

    let on = |s: &Setup, name: &str| {
        let row = s.java.named(name);
        s.java.prop(row, s.k.checked) == Some(&Value::Bool(true))
    };
    assert!(on(&s, "phoecord.one") && !on(&s, "phoecord.two"));
    s.press("phoecord.two");
    s.press("phoecord.one");
    assert!(!on(&s, "phoecord.one") && on(&s, "phoecord.two"));
    assert_eq!(s.plugins[..2], [plugin("one", false), plugin("two", true)]);
    let knobs: Vec<_> = (s.java.views.values())
        .filter_map(|v| v.1.get(&s.k.translate_x).cloned())
        .collect();
    assert_eq!(knobs, [0.0, 28.0, 0.0].map(Value::F64));

    s.press("phoecord.back");
    assert_eq!(s.java.kids(NAV), [HOME, SETTINGS]);
    assert_eq!(s.index(), 1);
    // Opened anew it shows what is on now.
    s.press("phoecord.entry");
    assert!(!on(&s, "phoecord.one") && on(&s, "phoecord.two"));
}

/// With the page of the third plugin open.
fn options() -> Setup {
    let mut s = opened();
    s.press("phoecord.options.three");
    assert_eq!((s.java.kids(NAV).len(), s.index()), (4, 3));
    s
}

impl Setup {
    fn checked(&self, name: &str) -> bool {
        self.java.prop(self.java.named(name), self.k.checked) == Some(&Value::Bool(true))
    }

    /// The texts in the view `id`, from left to right and from top to bottom.
    fn texts(&self, id: i32) -> Vec<String> {
        let own = self.java.prop(id, self.k.text).and_then(Value::str);
        let kids = self.java.kids(id).iter().flat_map(|kid| self.texts(*kid));
        own.map(String::from).into_iter().chain(kids).collect()
    }
}

#[test]
fn a_plugin_with_settings_is_switched_and_opened_at_two_places() {
    let mut s = opened();
    s.press("phoecord.three");
    assert!(s.checked("phoecord.three") && s.plugins[2].on);
    assert_eq!(s.java.kids(NAV).len(), 3);
    let (open, switch) = ("phoecord.options.three", "phoecord.three");
    let below = |s: &Setup, id: i32| s.java.kids(id).to_vec();
    let (open, switch) = (s.java.named(open), s.java.named(switch));
    assert!(!below(&s, open).contains(&switch) && !below(&s, switch).contains(&open));
    // One without settings is a single button, as before.
    assert!(
        (s.java.views.values())
            .all(|v| v.1.get(&s.k.a11y_id).and_then(Value::str) != Some("phoecord.options.one"))
    );
}

#[test]
fn settings_are_shown_and_changed() {
    let mut s = options();
    let page = s.java.kids(NAV)[3];
    let texts = s.texts(page);
    let expected = [
        "does three",
        "the flag",
        "the size",
        "\u{2212}",
        "2",
        "+",
        "the way",
        "First",
        "Second",
        "the words",
        "a, b",
        "not here",
        "THREE",
    ];
    assert_eq!(texts, expected);

    s.press("phoecord.three.flag");
    assert!(s.checked("phoecord.three.flag"));
    s.press("phoecord.three.way.1");
    assert!(!s.checked("phoecord.three.way.0") && s.checked("phoecord.three.way.1"));

    let number = |s: &Setup| s.texts(s.java.kids(NAV)[3])[4].clone();
    s.press("phoecord.three.size.more");
    assert_eq!(number(&s), "3");
    // At the end the button does nothing.
    s.press("phoecord.three.size.more");
    assert_eq!(number(&s), "3");
    s.press("phoecord.three.size.less");
    s.press("phoecord.three.size.less");
    assert_eq!(number(&s), "1");

    // Opened anew it shows what is set now.
    s.press("phoecord.options.back");
    s.press("phoecord.options.three");
    assert!(s.checked("phoecord.three.flag") && s.checked("phoecord.three.way.1"));
    assert_eq!(number(&s), "1");
}

#[test]
fn back_goes_from_a_plugin_to_the_list_and_then_to_discord() {
    let mut s = options();
    let ours = s.java.ours();
    s.press("phoecord.options.back");
    assert_eq!((s.java.kids(NAV).len(), s.index()), (3, 2));
    assert!(s.java.ours() < ours, "its views are gone");
    s.press("phoecord.back");
    assert_eq!((s.java.kids(NAV), s.index()), (&[HOME, SETTINGS][..], 1));

    // By the system's button, with and without the number of the page it goes to.
    for index in [Some(2), None] {
        let mut s = options();
        assert_eq!(s.navigate(Some(3)), Rest::Nothing, "our own arrival");
        assert_eq!(s.java.kids(NAV).len(), 4);
        assert_eq!(s.navigate(index), Rest::Nothing);
        assert_eq!((s.java.kids(NAV).len(), s.index()), (3, 2));
        assert_eq!(s.navigate(index.map(|i| i - 1)), Rest::Nothing);
        assert_eq!((s.java.kids(NAV), s.index()), (&[HOME, SETTINGS][..], 1));
        assert_eq!(s.navigate(Some(0)), Rest::Same, "now it is Rust's");
    }

    // Both at once, and past them.
    for (index, rest) in [(1, Rest::Nothing), (0, Rest::Same)] {
        let mut s = options();
        assert_eq!(s.navigate(Some(index)), rest);
        assert_eq!(s.java.kids(NAV), [HOME, SETTINGS]);
    }

    // Two presses on the arrow before anything is drawn close one page.
    let mut s = options();
    let press = event(s.java.named("phoecord.options.back"), s.k.press, &[]);
    s.dispatch(&[press.clone(), press]);
    assert_eq!(s.java.kids(NAV).len(), 3);
}

#[test]
fn rust_going_elsewhere_closes_both_pages() {
    let k = keys();
    let mut s = options();
    s.rust(&push(&k, false));
    assert_eq!((s.java.kids(NAV).len(), s.index()), (4, 3), "still open");
    s.rust(&[
        create(50, "view", vec![]),
        children(NAV, &[HOME, SETTINGS, 50]),
        index_op(&k, NAV, 2),
    ]);
    assert_eq!(s.java.kids(NAV), [HOME, SETTINGS, 50]);
    assert_eq!(s.index(), 2);

    let mut s = options();
    s.rust(&[index_op(&k, NAV, 0)]);
    assert_eq!((s.java.kids(NAV), s.index()), (&[HOME, SETTINGS][..], 0));

    let mut s = options();
    s.rust(&[children(SETTINGS, &[13]), Op::Delete { ids: vec![LIST] }]);
    assert_eq!((s.java.kids(NAV), s.index()), (&[HOME, SETTINGS][..], 1));
    assert_eq!(s.java.ours(), 0);

    // After a batch that cannot be read both can still be left, and nothing opens.
    let mut s = options();
    assert_eq!(s.screens.on_ops(Some(GUEST), &[1, 99]), None);
    s.press("phoecord.options.back");
    s.press("phoecord.options.three");
    assert_eq!(s.java.kids(NAV).len(), 3);
    s.press("phoecord.back");
    assert_eq!(s.java.kids(NAV), [HOME, SETTINGS]);
}

#[test]
fn going_back_by_a_gesture_closes_ours_first() {
    for index in [Some(1), None] {
        let mut s = opened();
        assert_eq!(s.navigate(index), Rest::Nothing, "Rust is where it was");
        assert_eq!(s.java.kids(NAV), [HOME, SETTINGS]);
        assert_eq!(s.navigate(Some(0)), Rest::Same, "now it is Rust's");
    }
    let mut s = opened();
    assert_eq!(s.navigate(Some(2)), Rest::Nothing, "our own arrival");
    assert_eq!(s.java.kids(NAV).len(), 3);
    assert_eq!(s.navigate(Some(0)), Rest::Same, "two pages at once");
    assert_eq!(s.java.kids(NAV), [HOME, SETTINGS]);
}

#[test]
fn only_our_events_are_taken_out_of_a_batch() {
    let mut s = opened();
    let entry = s.java.named("phoecord.two");
    let theirs = [event(LIST, s.k.press, &[2]), vec![3, 0, 1, 2]];
    let ours = event(entry, 9999, &[]);
    let all = [theirs[0].clone(), ours.clone(), theirs[1].clone()];
    assert_eq!(s.dispatch(&all), Rest::Changed(batch(&theirs)));
    assert_eq!(s.dispatch(&theirs), Rest::Same);
    assert_eq!(s.screens.on_dispatch(GUEST, &ours), Rest::Nothing);
    assert_eq!(s.screens.on_dispatch(GUEST, &theirs[0]), Rest::Same);
    // A batch that breaks off passes, whatever was in it.
    let press = batch(&[event(entry, s.k.press, &[]), theirs[0].clone()]);
    let cut = &press[..press.len() - 1];
    assert_eq!(s.screens.on_dispatch(GUEST, cut), Rest::Same);
    assert!(!s.screens.has_job(GUEST));
}

#[test]
fn rust_going_elsewhere_closes_the_page_and_saying_the_same_does_not() {
    let k = keys();
    let mut s = opened();
    s.rust(&push(&k, false));
    assert_eq!((s.java.kids(NAV).len(), s.index()), (3, 2), "still open");

    s.rust(&[
        create(50, "view", vec![]),
        children(NAV, &[HOME, SETTINGS, 50]),
        index_op(&k, NAV, 2),
    ]);
    assert_eq!(s.java.kids(NAV), [HOME, SETTINGS, 50]);
    assert_eq!(s.index(), 2);

    let mut s = opened();
    s.rust(&[index_op(&k, NAV, 0)]);
    assert_eq!((s.java.kids(NAV), s.index()), (&[HOME, SETTINGS][..], 0));

    // Settings go while our page is on them.
    let mut s = opened();
    s.rust(&[children(SETTINGS, &[13]), Op::Delete { ids: vec![LIST] }]);
    assert_eq!((s.java.kids(NAV), s.index()), (&[HOME, SETTINGS][..], 1));
    assert_eq!(s.java.ours(), 0);

    // The whole app goes.
    let mut s = opened();
    s.rust(&[
        children(1, &[]),
        Op::Delete {
            ids: vec![NAV, SETTINGS, LIST],
        },
    ]);
    assert_eq!(s.java.ours(), 0);
}

#[test]
fn a_list_drawn_anew_gets_a_new_row_and_the_page_stays() {
    let mut s = opened();
    let before = s.java.ours();
    let mut ops = settings(&s.k, 200);
    ops.extend([
        children(SETTINGS, &[200, 13]),
        Op::Delete { ids: vec![LIST] },
    ]);
    s.rust(&ops);
    assert_eq!(s.java.kids(200).len(), 4);
    assert_eq!(s.java.ours(), before, "the old row is gone");
    assert_eq!(s.java.kids(NAV).len(), 3);
    s.press("phoecord.back");
    s.press("phoecord.entry");
    assert_eq!(s.java.kids(NAV).len(), 3);
}

#[test]
fn a_navigator_from_before_us_is_known_when_all_its_pages_come() {
    for (edits, drawn) in [(false, true), (true, false)] {
        let mut s = app();
        s.screens = Screens::default();
        s.screens.set_names(&Keys::sample_table()).unwrap();
        s.dispatch(&[]);
        let mut ops = settings(&s.k, LIST);
        ops.extend(page(&s.k));
        ops.extend(push(&s.k, edits));
        assert_eq!(s.rust(&ops), drawn);
        let log = s.screens.take_log().concat();
        assert_eq!(log.contains("their navigator was not seen"), !drawn);
        if drawn {
            s.press("phoecord.entry");
            assert_eq!(s.java.kids(NAV).len(), 3);
        }
    }
}

/// A link opens screens that have navigators of their own. What was forgotten of the one Settings
/// are on cannot be learned again from a change of its pages.
#[test]
fn settings_come_back_after_many_other_navigators() {
    let mut s = opened();
    let k = keys();
    // The link: Rust takes Settings away.
    s.rust(&[
        children(NAV, &[HOME]),
        index_op(&k, NAV, 0),
        Op::Delete {
            ids: vec![SETTINGS, LIST],
        },
    ]);
    assert_eq!(s.java.ours(), 0);
    // The app's own navigator, below the one Settings are on.
    s.rust(&[create(2, "navigator", vec![])]);
    for number in 0..50 {
        let id = 1000 + number;
        s.rust(&[create(id, "navigator", vec![])]);
        s.rust(&[create(id + 1000, "view", vec![])]);
        s.rust(&[children(NAV, &[HOME, id + 1000]), children(NAV, &[HOME])]);
    }
    s.screens.take_log();
    let mut ops = settings(&k, 5000);
    ops.extend([
        create(5100, "view", vec![(k.uikit_push, Value::Bool(true))]),
        children(5100, &[5000]),
        Op::ChildEdits {
            id: NAV,
            edits: vec![Edit {
                keep: 1,
                del: 0,
                ins: vec![5100],
            }],
        },
    ]);
    s.rust(&ops);
    assert_eq!(s.screens.take_log(), Vec::<String>::new());
    s.press("phoecord.entry");
    assert_eq!(s.java.kids(NAV).len(), 3);
}

/// Rust may give the number of a navigator that is gone to a view between Settings and theirs.
#[test]
fn a_number_used_again_is_no_navigator() {
    let mut s = app();
    let k = keys();
    s.rust(&[create(300, "navigator", vec![])]);
    // It went in a batch that has nothing for us.
    s.java.views.remove(&300);
    let mut ops = settings(&k, LIST);
    ops.extend([
        create(300, "view", vec![]),
        children(300, &[LIST]),
        create(SETTINGS, "view", vec![(k.uikit_push, Value::Bool(true))]),
        children(SETTINGS, &[300]),
    ]);
    ops.extend(push(&k, true));
    assert!(s.rust(&ops));
    s.press("phoecord.entry");
    assert_eq!(s.java.kids(NAV).len(), 3, "on the navigator, not in a view");
}

/// Nothing of ours is drawn, and the log says why.
fn refused(mut s: Setup, ops: &[Op<'_>], why: &str) {
    assert!(!s.rust(ops), "as Rust sent it");
    let log = s.screens.take_log();
    assert!(log.len() == 1 && log[0].contains(why), "{log:?}");
}

#[test]
fn what_is_not_understood_stays_as_it_is() {
    let k = keys();
    let whole = || {
        let mut ops = settings(&k, LIST);
        ops.extend(page(&k));
        ops.extend(push(&k, true));
        ops
    };
    let with = |op| [whole(), vec![op]].concat();
    let odd = create(300, "view", vec![(k.flex, Value::Bool(true))]);
    refused(app(), &with(odd), "flex");
    let number = create(FIRST_ID + 5, "view", vec![]);
    refused(app(), &with(number), "our numbers");
    let flat = [create(400, "view", vec![(k.a11y_id, word(LOGOUT))])];
    refused(app(), &flat, "another way");
    refused(app(), &settings(&k, LIST), "no navigator");
    let mut virtual_list = whole();
    for op in &mut virtual_list {
        if let Op::Create {
            id: LIST, props, ..
        } = op
        {
            props.push((k.first, Value::I32(0)));
        }
    }
    refused(app(), &virtual_list, "virtual");

    // Without the names of this build nothing is even looked at.
    let mut s = app();
    s.screens = Screens::default();
    s.dispatch(&[]);
    assert!(!s.rust(&whole()));
    assert!(s.screens.set_names(&["text".into()]).is_err());

    // Drawn from another thread than the one the events come on.
    let mut s = app();
    let batch = encode(&whole());
    let screens = &mut s.screens;
    let changed = std::thread::scope(|scope| {
        let drawing = scope.spawn(|| screens.on_ops(Some(GUEST), &batch));
        drawing.join().unwrap()
    });
    assert_eq!(changed, None);
}

/// Operation 12, of which only the form is known.
#[test]
fn a_twelve_elsewhere_changes_nothing_and_on_our_lists_nothing_new_is_drawn() {
    let named = |id, ids: &[i32]| Op::Named {
        id,
        ids: ids.to_vec(),
    };
    let mut s = opened();
    assert!(!s.rust(&[named(1, &[NAV])]), "as Rust sent it");
    s.press("phoecord.back");
    s.press("phoecord.entry");
    assert_eq!(s.java.kids(NAV).len(), 3);

    for (list, child) in [(NAV, SETTINGS), (LIST, SEARCH)] {
        let mut s = opened();
        assert!(!s.rust(&[named(list, &[child])]), "as Rust sent it");
        assert!(s.screens.take_log().concat().contains("operation 12"));
        s.press("phoecord.back");
        assert_eq!((s.java.kids(NAV), s.index()), (&[HOME, SETTINGS][..], 1));
        s.press("phoecord.entry");
        assert_eq!(s.java.kids(NAV), [HOME, SETTINGS], "not again");
    }

    // On the navigator before Settings came: its pages are not known any more.
    let mut s = app();
    s.rust(&[named(NAV, &[HOME])]);
    let k = keys();
    let mut ops = settings(&k, LIST);
    ops.extend(page(&k));
    ops.extend(push(&k, true));
    refused(s, &ops, "a change of them was not understood");
}

#[test]
fn after_an_unknown_operation_the_page_can_only_be_left() {
    let mut s = opened();
    assert_eq!(s.screens.on_ops(Some(GUEST), &[1, 99]), None);
    s.press("phoecord.back");
    assert_eq!((s.java.kids(NAV), s.index()), (&[HOME, SETTINGS][..], 1));
    s.press("phoecord.entry");
    assert_eq!(s.java.kids(NAV), [HOME, SETTINGS], "not again");

    let mut s = opened();
    s.screens.failed(GUEST);
    let entry = s.java.named("phoecord.entry");
    let press = event(entry, s.k.press, &[]);
    assert_eq!(s.screens.on_dispatch(GUEST, &press), Rest::Nothing);
    let job = s.screens.next_job(GUEST).unwrap();
    assert_eq!(s.screens.run(GUEST, &job, &s.plugins), None);
}

#[test]
fn each_guest_has_its_own_screen() {
    let mut s = app();
    s.open_settings();
    let other = GUEST + 1;
    let entry = s.java.named("phoecord.entry");
    let press = event(entry, s.k.press, &[]);
    assert_eq!(s.screens.on_dispatch(other, &press), Rest::Same);
    assert!(!s.screens.has_job(other));
    s.screens.closed(GUEST);
    assert_eq!(s.screens.on_dispatch(GUEST, &press), Rest::Same);
}
