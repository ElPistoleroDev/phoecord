//! Colours in batches made by hand. Which ones Discord draws, and how it looks, only a device
//! shows.

use super::*;
use crate::keys::Keys;
use crate::ops::{decode, encode, put};

/// The names of the settings page, as in its tests, and the colours it does not need.
fn table() -> Vec<String> {
    let mut table = Keys::sample_table();
    for (name, _) in PLACES {
        if !table.iter().any(|known| known == name) {
            table.push(name.into());
        }
    }
    table
}

fn key(name: &str) -> u16 {
    let table = table();
    let at = table.iter().position(|known| known == name);
    u16::try_from(at.expect(name)).unwrap()
}

fn colors(paint: &str) -> Colors {
    let mut colors = Colors::default();
    assert!(colors.set_names(&table()).is_empty());
    colors.set_paint(Some(Paint::parse(paint).unwrap()));
    colors
}

fn update(id: i32, name: &str, value: Value<'static>) -> Op<'static> {
    Op::Update {
        id,
        props: vec![(key(name), value)],
    }
}

fn int(argb: u32) -> Value<'static> {
    Value::I32(argb.cast_signed())
}

fn long(argb: u32) -> Value<'static> {
    Value::I64(argb.into())
}

/// `ops` as Java gets them.
fn sent(colors: &mut Colors, ops: &[Op<'static>]) -> Vec<Op<'static>> {
    let batch = encode(ops);
    let sent = colors.on_ops(Some(1), &batch, false);
    owned(sent.as_deref().unwrap_or(&batch))
}

fn owned(batch: &[u8]) -> Vec<Op<'static>> {
    let own = |props: &ops::Props<'_>| props.iter().map(|(k, v)| (*k, v.owned())).collect();
    let ops = decode(batch).unwrap().into_iter().map(|(_, op)| match op {
        Op::Create { id, kind, props } => Op::Create {
            id,
            kind: if kind == "text" { "text" } else { "view" },
            props: own(&props),
        },
        Op::Update { id, props } => Op::Update {
            id,
            props: own(&props),
        },
        Op::Children { id, ids } => Op::Children { id, ids },
        Op::ChildEdits { id, edits } => Op::ChildEdits { id, edits },
        Op::Delete { ids } => Op::Delete { ids },
        Op::Named { id, ids } => Op::Named { id, ids },
        Op::Other => Op::Other,
    });
    ops.collect()
}

#[test]
fn both_kinds_of_numbers_are_changed_and_keep_kind_and_opacity() {
    let mut c = colors("midnight");
    let made = Op::Create {
        id: 1,
        kind: "text",
        props: vec![
            (key("background"), int(0xff1a_1a1e)),
            (key("color"), long(0xfffb_fbfb)),
            (key("text"), Value::Str("hi".into())),
            (key("tint"), int(0x80ab_acb2)),
        ],
    };
    let got = sent(&mut c, &[made, update(2, "borderColor", long(0x0024_2429))]);
    let want = [
        Op::Create {
            id: 1,
            kind: "text",
            props: vec![
                (key("background"), int(0xff16_181d)),
                (key("color"), long(0xff9f_acc6)),
                (key("text"), Value::Str("hi".into())),
                (key("tint"), int(0x8075_8199)),
            ],
        },
        update(2, "borderColor", long(0x001c_1f26)),
    ];
    assert_eq!(got, want);
}

#[test]
fn what_is_no_grey_of_ours_stays() {
    let mut c = colors("2a1f4a");
    let same = [
        // The light theme's page, its text and lines, a veil every theme has, and Discord's blue.
        update(1, "background", int(0xfffb_fbfb)),
        update(1, "activeBackground", long(0xfff3_f3f4)),
        update(1, "color", int(0xff2f_3035)),
        update(1, "borderColor", int(0x4797_979f)),
        update(1, "background", int(0xff58_65f2)),
        // The grey one off, and numbers that are no colours.
        update(1, "background", int(0xff1a_1a1f)),
        update(1, "background", Value::I64(-0x00e5_e5e2)),
        update(1, "background", Value::I64(0x1_ff1a_1a1e)),
        update(1, "background", Value::F64(f64::from(0x1a_1a1e))),
        update(1, "background", Value::Null),
        // The bar's and the muted grey anywhere else, and the light theme's muted one.
        update(1, "background", int(0xff0f_1014)),
        update(1, "color", int(0xff0f_1014)),
        update(1, "navScrimColor", int(0x8096_979e)),
        update(1, "background", int(0xff96_979e)),
        update(1, "handleColor", int(0xff96_979e)),
        update(1, "color", int(0xff97_979f)),
        update(1, "placeholderColor", int(0xff97_979f)),
        // The right number in the wrong place, or inside something.
        update(1, "maxLines", int(0x001a_1a1e)),
        update(1, "on", Value::List(vec![int(0xff1a_1a1e)])),
        Op::Delete {
            ids: vec![0x001a_1a1e],
        },
    ];
    let batch = encode(&same);
    assert_eq!(c.on_ops(Some(1), &batch, false), None);
    // Switched off, nothing is.
    c.set_paint(None);
    let batch = encode(&[update(1, "background", int(0xff1a_1a1e))]);
    assert_eq!(c.on_ops(Some(1), &batch, false), None);
}

#[test]
fn the_bar_becomes_the_chat_and_muted_texts_the_quieter_ones() {
    let mut c = colors("midnight");
    let drawn = [
        update(1, "navScrimColor", int(0x800f_1014)),
        update(1, "navScrimColor", long(0xff24_2429)),
        update(2, "color", int(0xff96_979e)),
        update(2, "placeholderColor", long(0xff96_979e)),
        update(2, "tint", int(0x4796_979e)),
    ];
    let want = [
        update(1, "navScrimColor", int(0x8016_181d)),
        update(1, "navScrimColor", long(0xff1c_1f26)),
        update(2, "color", int(0xff75_8199)),
        update(2, "placeholderColor", long(0xff75_8199)),
        update(2, "tint", int(0x4775_8199)),
    ];
    assert_eq!(sent(&mut c, &drawn), want);
}

#[test]
fn quieter_texts_can_be_read_on_the_chat_and_the_lowest_page() {
    // Black on white has 21; Midnight's own quieter text 2.85.
    assert!((contrast(0, 0xff_ffff) - 21.0).abs() < 0.01);
    assert!((contrast(0x57_6175, 0x16_181d) - 2.85).abs() < 0.01);
    let least = |Paint(colors): Paint| {
        contrast(colors[SUBTLE], colors[CHAT]).min(contrast(colors[SUBTLE], colors[LOWEST]))
    };
    for (id, _) in Paint::themes() {
        assert!(least(Paint::parse(id).unwrap()) >= READABLE, "{id}");
    }
    // Every colour: enough, or white, which is the lightest there is.
    for n in 0..4_096_u32 {
        let color = (n >> 8) * 0x11_0000 + (n >> 4 & 15) * 0x1100 + (n & 15) * 0x11;
        let paint = Paint::tint(color);
        assert!(
            least(paint) >= READABLE || paint.0[SUBTLE] == 0xff_ffff,
            "{color:06x}"
        );
    }
    // No lighter than it has to be, and of the same hue.
    let mut midnight = Paint::parse("midnight").unwrap().0;
    let (hue, ..) = to_hsl(midnight[SUBTLE]);
    assert!((hue - to_hsl(0x57_6175).0).abs() < 0.01);
    assert!(contrast(midnight[SUBTLE], midnight[CHAT]) < READABLE + 0.1);
    // What can be read stays as it is.
    midnight[SUBTLE] = 0xba_c2de;
    assert_eq!(readable(midnight), 0xba_c2de);
}

#[test]
fn a_batch_stays_as_it_is_from_the_place_that_cannot_be_read() {
    let mut c = colors("midnight");
    let known = encode(&[update(1, "background", int(0xff1a_1a1e))]);
    let mut behind = Vec::new();
    put(&mut behind, &update(2, "background", int(0xff1a_1a1e)));
    let unknown = [
        // An operation nobody knows, with a colour in it.
        [&[11][..], &behind].concat(),
        // One that begins well: its first colour is not changed either.
        [&behind[..behind.len() - 2], &[]].concat(),
        {
            let mut op = Vec::new();
            let props = vec![(key("background"), int(0xff1a_1a1e)), (key("tint"), int(1))];
            put(&mut op, &Op::Update { id: 3, props });
            // The kind of the second value: 99.
            let at = op.len() - 5;
            op[at] = 99;
            [op, behind.clone()].concat()
        },
    ];
    for rest in unknown {
        let batch = [&known[..], &rest].concat();
        let got = c.on_ops(Some(1), &batch, false).expect("the first one");
        assert_ne!(got[..known.len()], known[..]);
        assert_eq!(got[known.len()..], rest[..]);
    }
    for batch in [&[][..], &[1], &[2, 2], &[1, 2, 0]] {
        assert_eq!(c.on_ops(Some(1), batch, false), None);
    }
}

/// Operation 12, as 359024 sends it while a chat is scrolled: behind a change of children, with
/// more behind it.
#[test]
fn a_batch_with_a_12_in_the_middle_is_painted_to_its_end() {
    let batch = |argb| {
        encode(&[
            update(1, "background", int(argb)),
            Op::ChildEdits {
                id: 5,
                edits: vec![ops::Edit {
                    keep: 0,
                    del: 0,
                    ins: vec![1, 2],
                }],
            },
            Op::Update {
                id: 0,
                props: Vec::new(),
            },
            update(2, "background", int(argb)),
        ])
    };
    // The empty change is where the 12 goes: `encode` does not write one.
    let with_12 = |batch: Vec<u8>| {
        let hole = [2, 0, 0, 0, 0, 0, 0];
        let at = batch.windows(hole.len()).position(|w| w == hole).unwrap();
        let named = [12, 5, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0];
        [&batch[..at], &named, &batch[at + hole.len()..]].concat()
    };
    let (theirs, ours) = (batch(0xff1a_1a1e), batch(0xff16_181d));
    let theirs = with_12(theirs);
    let kinds = decode(&theirs).unwrap();
    assert!(matches!(&kinds[2].1, Op::Named { id: 5, ids } if *ids == [1, 2]));
    let got = colors("midnight").on_ops(Some(1), &theirs, false);
    assert_eq!(got, Some(with_12(ours)));
}

/// Numbers like dice, the same at each run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % sides
    }
}

/// Whatever the bytes are: the length stays, and only bytes of a number that was one of the
/// greys are different.
#[test]
fn damaged_batches_never_get_another_length_or_other_bytes() {
    let mut c = colors("ff8000");
    let ops: Vec<Op<'static>> = (0..40)
        .map(|n| {
            let grey = 0xff00_0000 | GREYS[n % GREYS.len()];
            let props = vec![
                (key("text"), Value::Str("some text".into())),
                (
                    key("color"),
                    if n % 2 == 0 { int(grey) } else { long(grey) },
                ),
                (key("background"), int(grey)),
                (key("flex"), Value::F64(1.0)),
            ];
            Op::Update {
                id: n as i32,
                props,
            }
        })
        .collect();
    let whole = encode(&ops);
    let mut dice = Dice(7);
    let mut changed = 0;
    for _ in 0..20_000 {
        let mut batch = whole.clone();
        for _ in 0..=dice.roll(4) {
            let at = dice.roll(batch.len());
            batch[at] = dice.roll(256) as u8;
        }
        batch.truncate(batch.len() - dice.roll(3) * dice.roll(200));
        let Some(got) = c.on_ops(None, &batch, false) else {
            continue;
        };
        changed += 1;
        assert_eq!(got.len(), batch.len());
        let mut at = 0;
        while at < got.len() {
            if got[at] == batch[at] {
                at += 1;
                continue;
            }
            // The first different byte is one of three, of a grey that stands there whole.
            let grey = (at.saturating_sub(2)..=at).any(|from| {
                batch.get(from..from + 3).is_some_and(|b| {
                    GREYS.contains(&u32::from_le_bytes([b[0], b[1], b[2], 0]))
                        && got[from + 3..].first() == batch[from + 3..].first()
                })
            });
            assert!(grey, "at {at}");
            at += 3;
        }
    }
    assert!(changed > 10_000, "{changed}");
}

#[test]
fn a_colour_moves_the_greys_as_on_the_desktop() {
    let paint = |text: &str| Paint::parse(text).unwrap().0;
    // The chat gets the colour itself.
    for color in [0x31_3338, 0x1a_2b4c, 0x00_0000, 0xff_8000] {
        assert_eq!(paint(&format!("{color:06x}"))[1], color);
    }
    // Black: what is darker than the chat cannot get darker.
    assert_eq!(paint("000000")[0], 0);
    // Its own greys give themselves, but for the hue of the chat's.
    for (got, own) in paint("#1a1a1e").iter().zip(GREYS) {
        let near =
            (got.to_be_bytes().iter().zip(own.to_be_bytes())).all(|(a, b)| a.abs_diff(b) <= 12);
        assert!(near, "{got:06x} {own:06x}");
    }
    // The distance in lightness stays.
    let (hue, _, chat) = to_hsl(paint("1a2b4c")[1]);
    let (other, _, cards) = to_hsl(paint("1a2b4c")[3]);
    let own = to_hsl(GREYS[3]).2 - to_hsl(GREYS[1]).2;
    assert!((hue - other).abs() < 0.02 && (cards - chat - own).abs() < 0.01);

    assert_eq!(paint(" midnight ")[0], 0x16_181d);
    for wrong in ["", "fff", "12345g", "+12345", "ünder", "nothing"] {
        assert_eq!(Paint::parse(wrong), None, "{wrong}");
    }
    for (id, name) in Paint::themes() {
        assert!(Paint::parse(id).is_some() && !name.is_empty());
    }
}

const VIEW: i32 = FIRST_ID + 5;

#[test]
fn our_page_gets_a_new_colour_at_once_and_only_what_is_there() {
    let mut c = colors("midnight");
    c.set_paint(None);
    let page = |id| Op::Create {
        id,
        kind: "view",
        props: vec![
            (key("background"), long(0xff24_2429)),
            (key("color"), long(0xffab_acb2)),
            (key("tint"), long(0xff58_65f2)),
        ],
    };
    // Drawn with Discord's colours, with a view of Discord's beside it.
    let batch = encode(&[page(VIEW), page(VIEW + 1), page(7)]);
    assert_eq!(c.on_ops(Some(1), &batch, true), None);
    let delete = encode(&[Op::Delete {
        ids: vec![VIEW + 1],
    }]);
    assert_eq!(c.on_ops(Some(1), &delete, true), None);

    let switch = encode(&[Op::Update {
        id: VIEW + 9,
        props: Vec::new(),
    }]);
    assert_eq!(c.on_page(1, switch.clone()), switch, "nothing to change");
    c.set_paint(Paint::parse("midnight"));
    let got = c.on_page(1, switch.clone());
    assert!(got.starts_with(&switch));
    let props = vec![
        (key("background"), long(0xff1c_1f26)),
        (key("color"), long(0xff75_8199)),
    ];
    assert_eq!(owned(&got)[1..], [Op::Update { id: VIEW, props }]);
    assert_eq!(c.on_page(1, switch.clone()), switch, "once");

    // And back.
    c.set_paint(None);
    let props = vec![
        (key("background"), long(0xff24_2429)),
        (key("color"), long(0xffab_acb2)),
    ];
    assert_eq!(
        owned(&c.on_page(1, switch.clone()))[1..],
        [Op::Update { id: VIEW, props }]
    );
    // Another guest's page, and one that is gone.
    c.set_paint(Paint::parse("midnight"));
    assert_eq!(c.on_page(2, switch.clone()), switch);
    c.forget(1);
    assert_eq!(c.on_page(1, switch.clone()), switch);
}

#[test]
fn names_that_are_missing_leave_their_colours_alone() {
    let mut c = Colors::default();
    let mut table = table();
    table.retain(|name| name != "handleColor");
    table.push("tint".into());
    assert_eq!(c.set_names(&table), ["tint", "handleColor"]);
    assert_eq!(c.set_names(&[]).len(), PLACES.len());
}

#[test]
fn the_log_names_only_greys_and_each_once() {
    let mut c = colors("midnight");
    let batch = encode(&[
        update(1, "background", int(0xff2c_2d32)),
        update(2, "background", int(0xff2c_2d32)),
        update(2, "background", int(0xff1a_1a1e)),
        // A grey of nobody's, one see-through, and a colour somebody may have chosen.
        update(3, "color", int(0xff12_3123)),
        update(3, "color", int(0xff77_7879)),
        update(3, "color", int(0x0077_7879)),
        update(3, "color", int(0xff12_ab99)),
    ]);
    c.on_ops(None, &batch, false);
    assert!(c.take_log().is_empty(), "not asked");
    c.tell_left();
    c.on_ops(None, &batch, false);
    c.on_ops(None, &batch, false);
    assert_eq!(
        c.take_log(),
        [
            "colours: left #2c2d32 in background",
            "colours: left a grey not on the list in color",
        ]
    );
}

/// `cargo test -p phoecord-android-ui --release what_a_large_batch_costs -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn what_a_large_batch_costs() {
    let mut ops = Vec::new();
    for id in 0..2_000 {
        ops.push(Op::Create {
            id,
            kind: "view",
            props: vec![
                (key("direction"), Value::Str("column".into())),
                (key("width"), Value::Str("fill".into())),
                (key("padding"), Value::Rect([12.0; 4])),
                (key("radius"), Value::F64(12.0)),
                (key("background"), int(0xff24_2429)),
                (key("activeBackground"), int(0x1497_979f)),
                (key("on"), Value::List(vec![Value::Str("press".into())])),
                (key("color"), long(0xfffb_fbfb)),
                (
                    key("text"),
                    Value::Str("a line of a message, not too long".into()),
                ),
                (
                    key("accessibilityLabel"),
                    Value::Str("a line of a message".into()),
                ),
            ],
        });
        ops.push(Op::Children {
            id,
            ids: vec![id + 1, id + 2],
        });
    }
    let batch = encode(&ops);
    let mut c = colors("1a2b4c");
    for (name, paint) in [("off", None), ("on", Paint::parse("1a2b4c"))] {
        c.set_paint(paint);
        let rounds = 200;
        let from = std::time::Instant::now();
        for _ in 0..rounds {
            std::hint::black_box(c.on_ops(Some(1), std::hint::black_box(&batch), false));
        }
        let each = from.elapsed() / rounds;
        println!("{name}: {} bytes, {} views: {each:?}", batch.len(), 2_000);
    }
}

/// Painted as Discord's views are, and never drawn on later: nobody may have seen the menu go.
#[test]
fn a_group_in_the_menu_of_a_message_is_painted_once() {
    let mut c = colors("midnight");
    let group = |argb| Op::Create {
        id: menu::FIRST_ID + 5,
        kind: "view",
        props: vec![(key("background"), long(argb))],
    };
    let got = c.on_ops(Some(1), &encode(&[group(0xff24_2429)]), true);
    assert_eq!(owned(&got.unwrap()), [group(0xff1c_1f26)]);
    c.set_paint(None);
    let switch = encode(&[Op::Update {
        id: VIEW,
        props: Vec::new(),
    }]);
    assert_eq!(c.on_page(1, switch.clone()), switch);
}
