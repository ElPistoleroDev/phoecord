//! What our row and page look like: Phoenix's own settings layouts, with the colours of the
//! screen Discord has just drawn.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.

use std::borrow::Cow;
use std::collections::HashMap;

use crate::Plugin;
use crate::keys::Keys;
use crate::ops::{Op, Props, Value, find};

const TITLE: &str = "PhoeCord";

/// Pictures by their names in Discord's resources.
const ICON_ENTRY: &str = "res://ic_mana_puzzle_piece";
const ICON_CHEVRON: &str = "res://ic_mana_chevron_small_right";
const ICON_BACK: &str = "res://ic_mana_arrow_large_left";

/// The colours of Discord's switches, the same in its dark and light themes.
const SWITCH_ON: i64 = 0xff58_65f2;
const SWITCH_OFF: i64 = 0x1f00_0000;
const SWITCH_BORDER_ON: i64 = 0x1f97_979f;
const SWITCH_BORDER_OFF: i64 = 0x3397_979f;
const SWITCH_KNOB: i64 = 0xffff_ffff;
/// How far the knob goes, in dp.
const KNOB_ON: f64 = 28.0;

/// ARGB colours of the open settings screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    page: i64,
    row: i64,
    row_active: i64,
    text: i64,
    muted: i64,
}

impl Default for Palette {
    /// Discord's dark theme, for what is not found on the screen.
    fn default() -> Self {
        Palette {
            page: 0xff24_2429,
            row: 0x1497_979f,
            row_active: 0x12ff_ffff,
            text: 0xfffb_fbfb,
            muted: 0xffab_acb2,
        }
    }
}

/// The header of Discord's settings page, which knows how high the status bar is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Header {
    padding: Option<Value<'static>>,
    height: Option<Value<'static>>,
}

/// What a batch created and who holds whom in it.
#[derive(Default)]
pub struct Drawn<'o, 'a> {
    pub creates: HashMap<i32, (&'a str, &'o Props<'a>)>,
    pub parents: HashMap<i32, i32>,
    pub kids: HashMap<i32, Vec<i32>>,
}

impl<'o, 'a> Drawn<'o, 'a> {
    pub fn new(ops: impl Iterator<Item = &'o Op<'a>>) -> Self
    where
        'a: 'o,
    {
        let mut drawn = Drawn::default();
        for op in ops {
            match op {
                Op::Create { id, kind, props } => {
                    drawn.creates.insert(*id, (kind, props));
                }
                Op::Children { id, ids } => {
                    drawn.parents.extend(ids.iter().map(|kid| (*kid, *id)));
                    drawn.kids.insert(*id, ids.clone());
                }
                Op::ChildEdits { id, edits } => {
                    let new = edits.iter().flat_map(|e| &e.ins);
                    drawn.parents.extend(new.map(|kid| (*kid, *id)));
                }
                _ => {}
            }
        }
        drawn
    }

    pub fn prop(&self, id: i32, key: u16) -> Option<&'o Value<'a>> {
        find(self.creates.get(&id)?.1, key)
    }

    /// `id` and all below it, a parent before its children.
    fn below(&self, id: i32) -> Vec<i32> {
        let mut found = vec![id];
        let mut at = 0;
        // A child is created once, so this ends; the limit is for a batch that says otherwise.
        while at < found.len() && found.len() < 20_000 {
            found.extend(self.kids.get(&found[at]).into_iter().flatten());
            at += 1;
        }
        found
    }

    /// A property as a colour.
    fn color(&self, id: i32, key: u16) -> Option<i64> {
        self.prop(id, key)?.int().map(|argb| argb & 0xffff_ffff)
    }

    /// The header of the page `list` is on.
    fn header_of(&self, k: &Keys, list: i32) -> Option<i32> {
        let mut top = list;
        // No tree is this high; the limit is for a batch that says otherwise.
        for _ in 0..64 {
            let above = self.parents.get(&top);
            let Some(above) = above.filter(|id| self.creates.contains_key(id)) else {
                break;
            };
            top = *above;
            let below = self.below(top);
            let found = below
                .iter()
                .find(|id| self.prop(**id, k.stack_header).is_some());
            if let Some(id) = found {
                return Some(*id);
            }
        }
        None
    }

    pub fn header(&self, k: &Keys, list: i32) -> Option<Header> {
        let (_, props) = self.creates.get(&self.header_of(k, list)?)?;
        let copy = |key| find(props, key).map(Value::owned);
        Some(Header {
            padding: copy(k.padding).filter(|v| matches!(v, Value::Rect(_))),
            height: copy(k.height).filter(|v| matches!(v, Value::F64(_))),
        })
    }

    /// The colours of `list`, from its first row that is a plain button.
    pub fn palette(&self, k: &Keys, list: i32, logout: i32) -> Palette {
        let mut palette = Palette::default();
        let is = |id, key, word| self.prop(id, key).and_then(Value::str) == Some(word);
        let below = self.below(list);
        let row = below.iter().copied().find(|&id| {
            id != logout
                && is(id, k.role, "button")
                && self.color(id, k.background).is_some()
                && self.color(id, k.active_background).is_some()
        });
        if let Some(row) = row {
            palette.row = self.color(row, k.background).unwrap_or(palette.row);
            palette.row_active = self
                .color(row, k.active_background)
                .unwrap_or(palette.row_active);
            let inside = self.below(row);
            let text = inside.iter().find(|id| self.prop(**id, k.text).is_some());
            if let Some(color) = text.and_then(|id| self.color(*id, k.color)) {
                palette.text = color;
            }
        }
        // The names above the groups of rows.
        let title = below.iter().find(|id| is(**id, k.role, "header"));
        if let Some(color) = title.and_then(|id| self.color(*id, k.color)) {
            palette.muted = color;
        }
        let page = self.header_of(k, list);
        let page = page.and_then(|id| self.color(id, k.background));
        // A header may be see-through; under ours rows pass.
        let page = page.filter(|argb| argb >> 24 == 0xff);
        palette.page = page.unwrap_or(palette.page);
        palette
    }
}

/// What a node of ours is, when we have to find it again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// Opens the page.
    Entry,
    Back,
    /// The row of the plugin with this place in the list, its switch, and the switch's knob.
    Row(usize),
    Track(usize),
    Knob(usize),
}

pub struct Node {
    kind: &'static str,
    props: Props<'static>,
    kids: Vec<Node>,
    mark: Option<Mark>,
}

impl Node {
    fn marked(mut self, mark: Mark) -> Node {
        self.mark = Some(mark);
        self
    }
}

/// A node of ours that is drawn.
#[derive(Debug, Default, PartialEq)]
pub struct Built {
    pub root: i32,
    pub ids: Vec<i32>,
    pub marks: Vec<(Mark, i32)>,
}

impl Built {
    pub fn mark_of(&self, id: i32) -> Option<Mark> {
        self.marks.iter().find(|(_, i)| *i == id).map(|(m, _)| *m)
    }

    pub fn id_of(&self, mark: Mark) -> Option<i32> {
        self.marks.iter().find(|(m, _)| *m == mark).map(|(_, i)| *i)
    }
}

/// The operations that create `node` and all in it, children first, with numbers from `next` on.
pub fn build(node: Node, next: &mut i32, ops: &mut Vec<Op<'static>>) -> Built {
    fn add(node: Node, next: &mut i32, ops: &mut Vec<Op<'static>>, built: &mut Built) -> i32 {
        let kids: Vec<i32> = node
            .kids
            .into_iter()
            .map(|kid| add(kid, next, ops, built))
            .collect();
        let id = *next;
        *next += 1;
        built.ids.push(id);
        built.marks.extend(node.mark.map(|mark| (mark, id)));
        ops.push(Op::Create {
            id,
            kind: node.kind,
            props: node.props,
        });
        if !kids.is_empty() {
            ops.push(Op::Children { id, ids: kids });
        }
        id
    }
    let mut built = Built::default();
    built.root = add(node, next, ops, &mut built);
    built
}

fn word(text: &'static str) -> Value<'static> {
    Value::Str(Cow::Borrowed(text))
}

fn text(text: &str) -> Value<'static> {
    Value::Str(Cow::Owned(text.to_string()))
}

fn dp(value: f64) -> Value<'static> {
    Value::F64(value)
}

const YES: Value<'static> = Value::Bool(true);

/// Draws with the names of one build and the colours of one screen.
pub struct Look<'k> {
    pub k: &'k Keys,
    pub palette: Palette,
}

impl Look<'_> {
    fn view(&self, direction: &'static str, props: Props<'static>, kids: Vec<Node>) -> Node {
        let mut all = vec![(self.k.direction, word(direction))];
        all.extend(props);
        Node {
            kind: "view",
            props: all,
            kids,
            mark: None,
        }
    }

    /// A column as wide as what holds it.
    fn column(&self, align: &'static str, props: Props<'static>, kids: Vec<Node>) -> Node {
        let mut all = vec![(self.k.width, word("fill")), (self.k.align, word(align))];
        all.extend(props);
        self.view("column", all, kids)
    }

    fn label(&self, value: &str, size: f64, color: i64, more: Props<'static>) -> Node {
        let k = self.k;
        let mut props = vec![
            (k.text, text(value)),
            (k.color, Value::I64(color)),
            (k.font_size, dp(size)),
            (k.font_weight, Value::I32(500)),
            (k.line_height, dp(size + 4.0)),
        ];
        props.extend(more);
        Node {
            kind: "text",
            props,
            kids: Vec::new(),
            mark: None,
        }
    }

    fn image(&self, uri: &'static str, width: f64, tint: i64, margin: [f32; 4]) -> Node {
        let k = self.k;
        Node {
            kind: "image",
            props: vec![
                (k.uri, word(uri)),
                (k.margin, Value::Rect(margin)),
                (k.width, dp(width)),
                (k.height, dp(24.0)),
                (k.tint, Value::I64(tint)),
                (k.scale, word("fit")),
            ],
            kids: Vec::new(),
            mark: None,
        }
    }

    /// Rows with round corners around all of them, and `title` above.
    fn section(&self, title: Option<&str>, rows: Vec<Node>) -> Node {
        let k = self.k;
        let mut kids = Vec::new();
        if let Some(title) = title {
            let props = vec![
                (k.margin, Value::Rect([0.0, 0.0, 0.0, 8.0])),
                (k.role, word("header")),
            ];
            kids.push(self.label(title, 16.0, self.palette.muted, props));
        }
        let round = vec![(k.radius, dp(12.0)), (k.clip, YES), (k.gap, dp(1.0))];
        kids.push(self.column("start", round, rows));
        self.column("stretch", Vec::new(), kids)
    }

    /// One row to press.
    fn row(&self, role: &'static str, id: &str, label: &str, kids: Vec<Node>) -> Node {
        let k = self.k;
        let inner = vec![
            (k.padding, Value::Rect([12.0; 4])),
            (k.width, word("fill")),
            (k.min_height, dp(56.0)),
            (k.align, word("center")),
        ];
        let props = vec![
            (k.background, Value::I64(self.palette.row)),
            (k.active_background, Value::I64(self.palette.row_active)),
            (k.role, word(role)),
            (k.a11y_label, text(label)),
            (k.a11y_id, text(&format!("phoecord.{id}"))),
            (k.on, Value::List(vec![word("press")])),
        ];
        self.column("stretch", props, vec![self.view("row", inner, kids)])
    }

    /// What stands in Discord's list of settings.
    pub fn entry(&self) -> Node {
        let k = self.k;
        let colors = self.palette;
        let kids = vec![
            self.image(ICON_ENTRY, 24.0, colors.text, [4.0, 4.0, 16.0, 4.0]),
            self.label(TITLE, 16.0, colors.text, vec![(k.flex, dp(1.0))]),
            self.image(ICON_CHEVRON, 12.0, colors.muted, [8.0, 0.0, 8.0, 0.0]),
        ];
        let row = self.row("button", "entry", TITLE, kids).marked(Mark::Entry);
        self.section(None, vec![row])
    }

    fn switch(&self, at: usize, on: bool) -> Node {
        let k = self.k;
        let mut knob = vec![
            (k.width, dp(20.0)),
            (k.height, dp(20.0)),
            (k.background, Value::I64(SWITCH_KNOB)),
            (k.radius, dp(10.0)),
        ];
        knob.extend(self.knob(on));
        let mut track = vec![
            (k.padding, Value::Rect([4.0; 4])),
            (k.width, dp(56.0)),
            (k.height, dp(28.0)),
            (k.radius, dp(16.0)),
            (k.border_width, dp(1.0)),
            (k.a11y_hidden, YES),
        ];
        track.extend(self.track(on));
        let knob = self.view("row", knob, Vec::new()).marked(Mark::Knob(at));
        self.view("row", track, vec![knob]).marked(Mark::Track(at))
    }

    /// What of a switch's track changes with its state.
    pub fn track(&self, on: bool) -> Props<'static> {
        let (fill, border) = if on {
            (SWITCH_ON, SWITCH_BORDER_ON)
        } else {
            (SWITCH_OFF, SWITCH_BORDER_OFF)
        };
        vec![
            (self.k.background, Value::I64(fill)),
            (self.k.border_color, Value::I64(border)),
        ]
    }

    pub fn knob(&self, on: bool) -> Props<'static> {
        vec![(self.k.translate_x, dp(if on { KNOB_ON } else { 0.0 }))]
    }

    pub fn checked(&self, on: bool) -> Props<'static> {
        vec![(self.k.checked, Value::Bool(on))]
    }

    fn plugin(&self, at: usize, plugin: &Plugin) -> Node {
        let k = self.k;
        let colors = self.palette;
        let texts = self.view(
            "column",
            vec![(k.flex, dp(1.0)), (k.align, word("stretch"))],
            vec![
                self.label(&plugin.name, 16.0, colors.text, Vec::new()),
                self.label(&plugin.description, 12.0, colors.muted, Vec::new()),
            ],
        );
        let switch = self.view(
            "column",
            vec![(k.margin, Value::Rect([18.0, 0.0, 0.0, 0.0]))],
            vec![self.switch(at, plugin.on)],
        );
        let label = format!("{}, {}", plugin.name, plugin.description);
        let mut row = self.row("switch", &plugin.id, &label, vec![texts, switch]);
        row.props.extend(self.checked(plugin.on));
        row.marked(Mark::Row(at))
    }

    /// The page with a row for each plugin.
    pub fn page(&self, header: &Header, plugins: &[Plugin]) -> Node {
        let k = self.k;
        let colors = self.palette;
        let height = header.height.clone().unwrap_or(dp(64.0));
        let padding = header
            .padding
            .clone()
            .unwrap_or(Value::Rect([6.0, 8.0, 6.0, 0.0]));
        let rows = plugins.iter().enumerate();
        let rows = rows.map(|(at, p)| self.plugin(at, p)).collect();

        // Under the header, which lies over the page.
        let space = self.column("stretch", vec![(k.height, height.clone())], Vec::new());
        let content = self.column(
            "start",
            vec![
                (k.padding, Value::Rect([16.0, 24.0, 16.0, 16.0])),
                (k.gap, dp(24.0)),
            ],
            vec![self.section(Some("Plugins"), rows)],
        );
        let scroll = Node {
            kind: "scroll",
            props: vec![(k.width, word("fill")), (k.flex, dp(1.0))],
            kids: vec![content],
            mark: None,
        };
        let back = self
            .view(
                "row",
                vec![
                    (k.width, dp(40.0)),
                    (k.height, dp(40.0)),
                    (k.align, word("center")),
                    (k.justify, word("center")),
                    (k.role, word("button")),
                    (k.a11y_label, word("Back")),
                    (k.a11y_id, word("phoecord.back")),
                    (k.hit_slop, dp(8.0)),
                    (k.on, Value::List(vec![word("press")])),
                ],
                vec![self.image(ICON_BACK, 24.0, colors.muted, [0.0; 4])],
            )
            .marked(Mark::Back);
        let title = self.label(
            TITLE,
            18.0,
            colors.text,
            vec![
                (k.flex, dp(1.0)),
                (k.max_lines, Value::I32(1)),
                (k.padding, Value::Rect([8.0, 0.0, 8.0, 0.0])),
                (k.role, word("header")),
            ],
        );
        let bar = self.view(
            "row",
            vec![
                (k.padding, padding),
                (k.absolute, YES),
                (k.padding_box, YES),
                (k.gravity, word("top|start")),
                (k.width, word("fill")),
                (k.height, height),
                (k.gap, dp(6.0)),
                (k.align, word("center")),
                (k.background, Value::I64(colors.page)),
            ],
            vec![back, title],
        );
        let body = self.column(
            "start",
            vec![
                (k.height, word("fill")),
                (k.background, Value::I64(colors.page)),
            ],
            vec![space, scroll, bar],
        );
        // The names Discord's own settings pages carry on the navigator.
        self.view(
            "column",
            vec![
                (k.full_screen_back, YES),
                (k.uikit_push, YES),
                (k.pane_title, word(TITLE)),
                (k.width, word("fill")),
                (k.height, word("fill")),
            ],
            vec![body],
        )
    }
}
