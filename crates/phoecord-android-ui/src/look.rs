//! What our row and page look like: Phoenix's own settings layouts, with the colours of the
//! screen Discord has just drawn.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.

use std::borrow::Cow;
use std::collections::HashMap;

use crate::keys::Keys;
use crate::ops::{Op, Props, Value, edited, find};
use crate::{Control, Plugin, Setting};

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
                    // Of a view from an earlier batch they do not give the whole list.
                    if drawn.creates.contains_key(id) {
                        let old = drawn.kids.get(id).map_or(&[][..], Vec::as_slice);
                        if let Some(new) = edited(old, edits) {
                            drawn.kids.insert(*id, new);
                        }
                    }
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
    pub fn below(&self, id: i32) -> Vec<i32> {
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
    /// Opens the settings of the plugin with this place in the list.
    Open(usize),
    /// What switches the plugin or setting with this place, its switch, and the switch's knob.
    Row(usize),
    Track(usize),
    Knob(usize),
    /// Of the setting with this place: the option with that one, and the circle in front of it.
    Option(usize, usize),
    Circle(usize, usize),
    /// The buttons beside a number, their signs, and the number.
    Less(usize),
    More(usize),
    LessSign(usize),
    MoreSign(usize),
    Number(usize),
}

impl Mark {
    /// The place of the plugin or setting it belongs to.
    pub fn row(self) -> Option<usize> {
        match self {
            Mark::Entry | Mark::Back => None,
            Mark::Open(at)
            | Mark::Row(at)
            | Mark::Track(at)
            | Mark::Knob(at)
            | Mark::Option(at, _)
            | Mark::Circle(at, _)
            | Mark::Less(at)
            | Mark::More(at)
            | Mark::LessSign(at)
            | Mark::MoreSign(at)
            | Mark::Number(at) => Some(at),
        }
    }
}

/// The properties of views of ours that change with what they show.
pub type State = Vec<(Mark, Props<'static>)>;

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

    /// The views of a switch and what they look like.
    pub fn switched(&self, at: usize, on: bool) -> State {
        vec![
            (Mark::Row(at), self.checked(on)),
            (Mark::Track(at), self.track(on)),
            (Mark::Knob(at), self.knob(on)),
        ]
    }

    /// A name and what is said about it, in the space the rest of the row leaves.
    fn texts(&self, name: &str, more: &[&str]) -> Node {
        let k = self.k;
        let mut kids = vec![self.label(name, 16.0, self.palette.text, Vec::new())];
        let more = more.iter();
        kids.extend(more.map(|text| self.label(text, 12.0, self.palette.muted, Vec::new())));
        let props = vec![(k.flex, dp(1.0)), (k.align, word("stretch"))];
        self.view("column", props, kids)
    }

    /// A row that switches something wherever it is pressed.
    fn switch_row(&self, at: usize, id: &str, label: &str, texts: Node, on: bool) -> Node {
        let margin = vec![(self.k.margin, Value::Rect([18.0, 0.0, 0.0, 0.0]))];
        let switch = self.view("column", margin, vec![self.switch(at, on)]);
        let mut row = self.row("switch", id, label, vec![texts, switch]);
        row.props.extend(self.checked(on));
        row.marked(Mark::Row(at))
    }

    /// A part of a row that is pressed by itself.
    fn part(&self, role: &'static str, id: &str, label: &str, kids: Vec<Node>) -> Node {
        let k = self.k;
        let props = vec![
            (k.padding, Value::Rect([12.0; 4])),
            (k.min_height, dp(56.0)),
            (k.align, word("center")),
            (k.active_background, Value::I64(self.palette.row_active)),
            (k.role, word(role)),
            (k.a11y_label, text(label)),
            (k.a11y_id, text(&format!("phoecord.{id}"))),
            (k.on, Value::List(vec![word("press")])),
        ];
        self.view("row", props, kids)
    }

    /// A row that is no button itself.
    fn still(&self, direction: &'static str, more: Props<'static>, kids: Vec<Node>) -> Node {
        let k = self.k;
        let mut props = vec![
            (k.width, word("fill")),
            (k.background, Value::I64(self.palette.row)),
        ];
        props.extend(more);
        self.view(direction, props, kids)
    }

    fn plugin(&self, at: usize, plugin: &Plugin) -> Node {
        let k = self.k;
        let texts = self.texts(&plugin.name, &[&plugin.description]);
        let label = format!("{}, {}", plugin.name, plugin.description);
        if plugin.settings.is_empty() {
            return self.switch_row(at, &plugin.id, &label, texts, plugin.on);
        }
        // Side by side, not one in the other: a press is for one of them only.
        let chevron = self.image(ICON_CHEVRON, 12.0, self.palette.muted, [8.0, 0.0, 0.0, 0.0]);
        let id = format!("options.{}", plugin.id);
        let mut open = self.part("button", &id, &label, vec![texts, chevron]);
        open.props.push((k.flex, dp(1.0)));
        let switch = self.switch(at, plugin.on);
        let mut toggle = self.part("switch", &plugin.id, &plugin.name, vec![switch]);
        toggle.props.extend(self.checked(plugin.on));
        self.still(
            "row",
            vec![(k.align, word("center"))],
            vec![open.marked(Mark::Open(at)), toggle.marked(Mark::Row(at))],
        )
    }

    /// The page with a row for each plugin.
    pub fn page(&self, header: &Header, plugins: &[Plugin]) -> Node {
        let rows = plugins.iter().enumerate();
        let rows = rows.map(|(at, p)| self.plugin(at, p)).collect();
        let sections = vec![self.section(Some("Plugins"), rows)];
        self.screen(header, TITLE, "phoecord.back", sections)
    }

    /// The page with the settings of one plugin, in their order; a choice has a group of its own.
    pub fn options(&self, header: &Header, plugin: &Plugin) -> Node {
        let mut sections =
            vec![self.label(&plugin.description, 14.0, self.palette.muted, Vec::new())];
        let mut rows = Vec::new();
        for (at, setting) in plugin.settings.iter().enumerate() {
            let id = format!("{}.{}", plugin.id, setting.key);
            let Setting { label, control, .. } = setting;
            match control {
                Control::Switch(on) => {
                    rows.push(self.switch_row(at, &id, label, self.texts(label, &[]), *on));
                }
                Control::Number { value, less, more } => {
                    rows.push(self.number(at, &id, label, value, [*less, *more]));
                }
                Control::Fixed { value, note } => {
                    let texts = self.texts(label, &[value, note]);
                    let padding = vec![(self.k.padding, Value::Rect([12.0; 4]))];
                    rows.push(self.still("row", padding, vec![texts]));
                }
                Control::Choice { options, chosen } => {
                    if !rows.is_empty() {
                        sections.push(self.section(None, std::mem::take(&mut rows)));
                    }
                    let options = options.iter().enumerate();
                    let options = options
                        .map(|(n, name)| self.option((at, n), &id, name, *chosen == Some(n)));
                    sections.push(self.section(Some(label), options.collect()));
                }
            }
        }
        if !rows.is_empty() {
            sections.push(self.section(None, rows));
        }
        self.screen(header, &plugin.name, "phoecord.options.back", sections)
    }

    /// One option of a choice, with a circle that is full when it is the chosen one.
    fn option(&self, (at, n): (usize, usize), id: &str, name: &str, chosen: bool) -> Node {
        let k = self.k;
        let mut circle = vec![
            (k.margin, Value::Rect([0.0, 0.0, 12.0, 0.0])),
            (k.width, dp(20.0)),
            (k.height, dp(20.0)),
            (k.radius, dp(10.0)),
            (k.border_width, dp(2.0)),
            (k.a11y_hidden, YES),
        ];
        circle.extend(self.circle(chosen));
        let circle = self.view("row", circle, Vec::new());
        let kids = vec![circle.marked(Mark::Circle(at, n)), self.texts(name, &[])];
        let mut row = self.row("button", &format!("{id}.{n}"), name, kids);
        row.props.extend(self.checked(chosen));
        row.marked(Mark::Option(at, n))
    }

    fn circle(&self, chosen: bool) -> Props<'static> {
        let (fill, border) = if chosen {
            (SWITCH_ON, SWITCH_ON)
        } else {
            (0, self.palette.muted)
        };
        vec![
            (self.k.background, Value::I64(fill)),
            (self.k.border_color, Value::I64(border)),
        ]
    }

    fn number(&self, at: usize, id: &str, label: &str, value: &str, may: [bool; 2]) -> Node {
        let k = self.k;
        let sign = |name: &str, sign: &str, may: bool, mark: Mark| {
            let props = vec![
                (k.width, dp(40.0)),
                (k.height, dp(40.0)),
                (k.radius, dp(20.0)),
                (k.background, Value::I64(self.palette.row)),
                (k.active_background, Value::I64(self.palette.row_active)),
                (k.align, word("center")),
                (k.justify, word("center")),
                (k.role, word("button")),
                (k.a11y_label, text(&format!("{name}, {label}"))),
                (
                    k.a11y_id,
                    text(&format!("phoecord.{id}.{}", name.to_lowercase())),
                ),
                (k.on, Value::List(vec![word("press")])),
            ];
            let color = self.sign_color(may);
            let sign = self.label(sign, 20.0, color, Vec::new()).marked(mark);
            self.view("row", props, vec![sign])
        };
        let less = sign("Less", "\u{2212}", may[0], Mark::LessSign(at)).marked(Mark::Less(at));
        let more = sign("More", "+", may[1], Mark::MoreSign(at)).marked(Mark::More(at));
        let value = self.label(value, 16.0, self.palette.text, Vec::new());
        let middle = vec![
            (k.width, dp(56.0)),
            (k.align, word("center")),
            (k.justify, word("center")),
        ];
        let middle = self.view("row", middle, vec![value.marked(Mark::Number(at))]);
        let props = vec![
            (k.padding, Value::Rect([12.0; 4])),
            (k.align, word("center")),
        ];
        let texts = self.texts(label, &[]);
        self.still("row", props, vec![texts, less, middle, more])
    }

    /// A button at the end of what is allowed is pale.
    fn sign_color(&self, may: bool) -> i64 {
        if may {
            self.palette.text
        } else {
            self.palette.muted & 0x00ff_ffff | 0x6000_0000
        }
    }

    /// All that changes on a page of [`Look::options`].
    pub fn state(&self, settings: &[Setting]) -> State {
        let k = self.k;
        let color = |may| vec![(k.color, Value::I64(self.sign_color(may)))];
        let mut state = State::new();
        for (at, setting) in settings.iter().enumerate() {
            match &setting.control {
                Control::Switch(on) => state.extend(self.switched(at, *on)),
                Control::Choice { options, chosen } => {
                    for n in 0..options.len() {
                        let chosen = *chosen == Some(n);
                        state.push((Mark::Option(at, n), self.checked(chosen)));
                        state.push((Mark::Circle(at, n), self.circle(chosen)));
                    }
                }
                Control::Number { value, less, more } => {
                    state.push((Mark::Number(at), vec![(k.text, text(value))]));
                    state.push((Mark::LessSign(at), color(*less)));
                    state.push((Mark::MoreSign(at), color(*more)));
                }
                Control::Fixed { .. } => {}
            }
        }
        state
    }

    /// A page of ours: `sections` that scroll under a header with an arrow and `title`.
    fn screen(
        &self,
        header: &Header,
        title: &str,
        back: &'static str,
        sections: Vec<Node>,
    ) -> Node {
        let k = self.k;
        let colors = self.palette;
        let height = header.height.clone().unwrap_or(dp(64.0));
        let padding = header
            .padding
            .clone()
            .unwrap_or(Value::Rect([6.0, 8.0, 6.0, 0.0]));

        // Under the header, which lies over the page.
        let space = self.column("stretch", vec![(k.height, height.clone())], Vec::new());
        let content = self.column(
            "start",
            vec![
                (k.padding, Value::Rect([16.0, 24.0, 16.0, 16.0])),
                (k.gap, dp(24.0)),
            ],
            sections,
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
                    (k.a11y_id, word(back)),
                    (k.hit_slop, dp(8.0)),
                    (k.on, Value::List(vec![word("press")])),
                ],
                vec![self.image(ICON_BACK, 24.0, colors.muted, [0.0; 4])],
            )
            .marked(Mark::Back);
        let name = self.label(
            title,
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
            vec![back, name],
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
                (k.pane_title, text(title)),
                (k.width, word("fill")),
                (k.height, word("fill")),
            ],
            vec![body],
        )
    }
}
