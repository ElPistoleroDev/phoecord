//! 5.4.3: writes down how Discord builds a screen, for what we want to put into it later: which
//! views a long press, a profile or the message box brings, with which properties, and where in
//! the tree. Off unless a system property asks for it. How it is used and what each line answers:
//! `docs/phase-5/ai/android-screens.md`.
//!
//! **It only looks.** Nothing here can change a batch.
//!
//! **What may be written.** Names of kinds, properties and events as Discord's program has them,
//! kinds of values, counts, colours of a list of our own, and of a few properties the words of
//! [`crate::words`]. Every other text is the word `text`. Whatever goes into a line is put there
//! by [`Recorder::shape`], [`Recorder::describe`], a count, or, for a batch that cannot be read,
//! [`ops::Unread`], which shows only bytes below 16; no value of Discord's is kept in
//! memory longer than the call that brought it, but for the numbers of views and colours.
//!
//! **How much.** Only what is drawn within [`SCENE`] after something was pressed, each tree once,
//! and at most [`MAX_LINES`] lines of [`MAX_LINE`] letters until Discord starts anew.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

use crate::ops::{self, Op, Props, Value};
use crate::words::{masked, program_name};
use crate::{BATCH, FIRST_ID, Ranged, view_event};

/// How long after an event what is drawn counts as its result.
const SCENE: Duration = Duration::from_secs(3);
const MAX_LINES: usize = 500;
const MAX_LINE: usize = 300;
const MAX_TREE: usize = 60;
/// Of a sheet: a menu or a profile, which is what we want to know.
const MAX_SHEET: usize = 200;
/// A view with many properties goes on in so many lines more.
const MAX_MORE: usize = 4;
/// Lines about changes of views there are already, for one event.
const MAX_UPDATES: usize = 12;
const MAX_VIEWS: usize = 20_000;
const MAX_GUESTS: usize = 4;
const MAX_KINDS: usize = 64;
const MAX_DEPTH: usize = 40;
/// Different colours counted, at most.
const MAX_COLORS: usize = 512;

/// Greys and signs of the desktop's dark theme, without their opacity. A colour of Discord's is
/// only compared with these, never written.
const COLORS: [u32; 8] = [
    0x12_1214, 0x1a_1a1e, 0x24_2429, 0x2c_2d32, 0xfb_fbfb, 0xab_acb2, 0x97_979f, 0x58_65f2,
];

/// Properties whose words are those of the program, so that they may be shown as far as the list
/// of words knows them.
const WORDY: [&str; 9] = [
    "accessibilityId",
    "align",
    "direction",
    "gravity",
    "height",
    "justify",
    "presentation",
    "role",
    "width",
];

/// A view that is on some screen.
struct Seen {
    /// Its kind, id and role, already fit for the log.
    label: String,
    parent: Option<i32>,
}

/// What is drawn after an event.
struct Scene {
    until: Instant,
    batches: usize,
    created: usize,
    updated: usize,
    /// Of the updated ones, those that got a colour.
    recolored: usize,
    deleted: usize,
    unread: usize,
    /// Lines about updates so far.
    updates: usize,
    focus: usize,
    scrolled: usize,
    animated: usize,
    colors: Colors,
}

#[derive(Default)]
struct Colors {
    values: usize,
    /// Of a colour property, but no number.
    other: usize,
    different: HashSet<u32>,
    ours: [usize; COLORS.len()],
    by_name: BTreeMap<String, usize>,
}

#[derive(Default)]
struct Screen {
    views: HashMap<i32, Seen>,
    scene: Option<Scene>,
}

#[derive(Default)]
struct Out {
    lines: Vec<String>,
    said: usize,
}

impl Out {
    /// As [`Out::say`], but a long line goes on in the next ones.
    fn say_all(&mut self, line: &str) {
        let mut rest = line;
        for part in 0..=MAX_MORE {
            let head = if part == 0 { "" } else { "  + " };
            let most = MAX_LINE - head.len();
            let cut = rest
                .get(..most)
                .filter(|_| part < MAX_MORE && rest.len() > most);
            // Not in the spaces in front.
            let cut = cut.and_then(|cut| cut.trim_end().rfind(' '));
            let cut = cut.filter(|at| !rest[..*at].trim().is_empty());
            let Some(at) = cut else {
                self.say(format!("{head}{rest}"));
                return;
            };
            self.say(format!("{head}{}", &rest[..at]));
            rest = &rest[at + 1..];
        }
    }

    fn say(&mut self, mut line: String) {
        if self.said >= MAX_LINES {
            return;
        }
        self.said += 1;
        if self.said == MAX_LINES {
            line = "the limit is reached, nothing more until Discord is started again".into();
        }
        if line.len() > MAX_LINE {
            // All of it is ASCII, but a panic here must not hang on that.
            let end = (0..=MAX_LINE).rev().find(|at| line.is_char_boundary(*at));
            line.truncate(end.unwrap_or(0));
            line.push_str("...");
        }
        self.lines.push(format!("screens: {line}"));
    }
}

pub struct Recorder {
    /// The app's table: the number of a property or event is its place.
    names: Vec<String>,
    /// The kinds of views seen, of those that look like a name of the program.
    kinds: HashSet<String>,
    guests: HashMap<i64, Screen>,
    /// As in [`crate::Screens`]: what is drawn before the guest's number is known.
    early: Screen,
    /// Each tree written, by its lines, with its number.
    trees: HashMap<Vec<String>, usize>,
    /// Lines that are worth saying once.
    once: HashSet<String>,
    /// Views that were pressed or told us something, with the event.
    events: HashSet<String>,
    unread: ops::Unread,
    out: Out,
}

impl Recorder {
    /// `table`: the names of properties and events, as for [`crate::Screens::set_names`].
    pub fn new(table: &[String]) -> Recorder {
        let mut recorder = Recorder {
            names: (table.iter())
                .map(|name| program_name(name).to_string())
                .collect(),
            kinds: HashSet::new(),
            guests: HashMap::new(),
            early: Screen::default(),
            trees: HashMap::new(),
            once: HashSet::new(),
            events: HashSet::new(),
            unread: ops::Unread::default(),
            out: Out::default(),
        };
        let count = recorder.names.len();
        recorder
            .out
            .say(format!("recording, {count} names of properties and events"));
        recorder.vocabulary();
        recorder
    }

    /// Lines for the log since the last call.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.out.lines)
    }

    /// Nothing will be written any more.
    pub fn finished(&self) -> bool {
        self.out.said >= MAX_LINES
    }

    /// The names that tell about typing, pressing and sheets: the first thing to know about a
    /// build, before anything is pressed.
    fn vocabulary(&mut self) {
        const PARTS: [&str; 14] = [
            "press", "change", "text", "input", "key", "focus", "blur", "select", "submit",
            "cursor", "sheet", "menu", "present", "color",
        ];
        let telling = |name: &&String| {
            let name = name.to_ascii_lowercase();
            PARTS.iter().any(|part| name.contains(part))
        };
        let names: Vec<String> = self.names.iter().filter(telling).cloned().collect();
        for some in names.chunks(12) {
            self.out.say(format!("names: {}", some.join(" ")));
        }
    }

    fn name(&self, key: u16) -> &str {
        self.names.get(usize::from(key)).map_or("?", String::as_str)
    }

    fn screen(&mut self, guest: Option<i64>) -> Option<&mut Screen> {
        let Some(id) = guest else {
            return Some(&mut self.early);
        };
        if !self.guests.contains_key(&id) {
            if self.guests.len() >= MAX_GUESTS {
                return None;
            }
            let early = std::mem::take(&mut self.early);
            self.guests.insert(id, early);
        }
        self.guests.get_mut(&id)
    }

    /// The guest is destroyed.
    pub fn closed(&mut self, guest: i64) {
        self.guests.remove(&guest);
    }

    /// A batch of drawing operations as Rust sends it.
    pub fn on_ops(&mut self, guest: Option<i64>, batch: &[u8], now: Instant) {
        if self.finished() {
            return;
        }
        let Some(screen) = self.screen(guest) else {
            return;
        };
        let mut screen = std::mem::take(screen);
        self.end_old(&mut screen, now);
        match ops::decode(batch) {
            Some(ops) => {
                if let Some(scene) = &mut screen.scene {
                    scene.count(batch, &ops, &self.names);
                }
                let roots = self.follow(&mut screen, &ops);
                self.named(&screen, &ops);
                if screen.scene.is_some() {
                    self.updates(&mut screen, &ops);
                    self.trees(&screen, &ops, &roots);
                }
            }
            None => {
                if let Some(scene) = &mut screen.scene {
                    scene.unread += 1;
                }
                // Here every batch is read, so this sees more of them than the settings page.
                if let Some(stops) = self.unread.line(batch) {
                    self.out.say(format!("not understood: {stops}"));
                }
            }
        }
        if let Some(place) = self.screen(guest) {
            *place = screen;
        }
    }

    /// What Java passes to `nativeDispatch`.
    pub fn on_dispatch(&mut self, guest: i64, frame: &[u8], now: Instant) {
        if self.finished() {
            return;
        }
        let Some(screen) = self.screen(Some(guest)) else {
            return;
        };
        let mut screen = std::mem::take(screen);
        self.end_old(&mut screen, now);
        match frame.strip_prefix(&BATCH) {
            None => self.event(&mut screen, frame, now),
            Some(mut rest) => {
                while let Some((len, after)) = rest.split_first_chunk() {
                    let len = u32::from_le_bytes(*len) as usize;
                    let Some((record, after)) = after.split_at_checked(len) else {
                        break;
                    };
                    self.event(&mut screen, record, now);
                    rest = after;
                }
            }
        }
        if let Some(place) = self.screen(Some(guest)) {
            *place = screen;
        }
    }

    /// Something happened to a view.
    fn event(&mut self, screen: &mut Screen, frame: &[u8], now: Instant) {
        let Some((view, event, payload)) = view_event(frame) else {
            return;
        };
        if view >= FIRST_ID {
            return;
        }
        let name = self.name(event);
        let press = name.to_ascii_lowercase().contains("press");
        let label = (screen.views.get(&view)).map_or("a view not seen", |seen| &seen.label);
        let line = format!("event {name} on {label}, with {}", self.shape(&payload, 0));
        let new = self.events.len() < MAX_VIEWS && self.events.insert(line.clone());
        // A list tells that it scrolls all the time; only the first of such events counts.
        if !press && !new {
            return;
        }
        if !press && screen.scene.is_some() {
            // It belongs to what was pressed a moment ago.
            self.out.say(line);
            return;
        }
        if let Some(scene) = screen.scene.take() {
            scene.end(&mut self.out);
        }
        self.out.say(line);
        let under = self.above(screen, view);
        self.out.say(format!("  it is in {under}"));
        screen.scene = Some(Scene::new(now + SCENE));
    }

    fn end_old(&mut self, screen: &mut Screen, now: Instant) {
        if let Some(scene) = screen.scene.take_if(|scene| scene.until <= now) {
            scene.end(&mut self.out);
        }
    }

    /// Keeps `screen` as Rust draws it, and gives the new views that no other new one holds.
    fn follow(&mut self, screen: &mut Screen, ops: &[Ranged<'_>]) -> Vec<i32> {
        let mut new = Vec::new();
        let mut held = HashSet::new();
        for (_, op) in ops {
            match op {
                Op::Create { id, kind, props } => {
                    if screen.views.len() >= MAX_VIEWS && !screen.views.contains_key(id) {
                        self.say_once("too many views, some are not seen".into());
                        continue;
                    }
                    if self.kinds.len() < MAX_KINDS && program_name(kind) == *kind {
                        self.kinds.insert(kind.to_string());
                    }
                    let label = self.label(kind, props);
                    let parent = None;
                    screen.views.insert(*id, Seen { label, parent });
                    new.push(*id);
                }
                Op::Children { id, ids } => {
                    held.extend(ids.iter().map(|kid| (*kid, *id)));
                    adopt(screen, *id, ids);
                }
                Op::ChildEdits { id, edits } => {
                    for edit in edits {
                        held.extend(edit.ins.iter().map(|kid| (*kid, *id)));
                        adopt(screen, *id, &edit.ins);
                    }
                }
                Op::Delete { ids } => {
                    for id in ids {
                        screen.views.remove(id);
                    }
                }
                // In `named`.
                Op::Named { .. } | Op::Update { .. } | Op::Other => {}
            }
        }
        let created: HashSet<i32> = new.iter().copied().collect();
        let inside: HashSet<i32> = (held.iter())
            .filter(|(_, parent)| created.contains(parent))
            .map(|(kid, _)| *kid)
            .collect();
        new.retain(|id| !inside.contains(id) && screen.views.contains_key(id));
        new
    }

    /// What there is to know about operation 12: on which kind of view it comes, and whether the
    /// views it names are the children that were put into it just before.
    fn named(&mut self, screen: &Screen, ops: &[Ranged<'_>]) {
        let mut put: HashMap<i32, Vec<i32>> = HashMap::new();
        for (_, op) in ops {
            match op {
                Op::ChildEdits { id, edits } => {
                    let new = edits.iter().flat_map(|edit| edit.ins.iter().copied());
                    put.insert(*id, new.collect());
                }
                Op::Named { id, ids } => {
                    let label =
                        (screen.views.get(id)).map_or("a view not seen", |seen| &seen.label);
                    let new = put.get(id).map_or(&[][..], Vec::as_slice);
                    let what = if new == ids.as_slice() {
                        "all the children just put in"
                    } else if new.starts_with(ids) {
                        "the first of the children just put in"
                    } else if ids.iter().all(|id| new.contains(id)) {
                        "some of the children just put in"
                    } else {
                        "other views"
                    };
                    self.say_once(format!("operation 12 on {label}: {what}"));
                }
                _ => {}
            }
        }
    }

    /// Which properties change on views that are there already.
    fn updates(&mut self, screen: &mut Screen, ops: &[Ranged<'_>]) {
        for (_, op) in ops {
            let Op::Update { id, props } = op else {
                continue;
            };
            let label = (screen.views.get(id)).map_or("a view not seen", |seen| &seen.label);
            let line = format!("change of {label}: {}", self.props(props));
            let Some(scene) = &mut screen.scene else {
                return;
            };
            if scene.updates < MAX_UPDATES && self.once.insert(line.clone()) {
                scene.updates += 1;
                self.out.say(line);
            }
        }
    }

    /// Writes the trees that begin at `roots`, each only once.
    fn trees(&mut self, screen: &Screen, ops: &[Ranged<'_>], roots: &[i32]) {
        if roots.is_empty() {
            return;
        }
        let mut drawn = Drawn::default();
        for (_, op) in ops {
            match op {
                Op::Create { id, kind, props } => {
                    drawn.creates.insert(*id, (kind, props));
                }
                Op::Children { id, ids } => {
                    drawn.kids.insert(*id, ids.clone());
                }
                Op::ChildEdits { id, edits } => {
                    let new = edits.iter().flat_map(|edit| edit.ins.iter().copied());
                    drawn.kids.entry(*id).or_default().extend(new);
                }
                _ => {}
            }
        }
        for root in roots {
            let mut lines = self.describe(&mut drawn, *root, 0);
            let under = self.above(screen, *root);
            let views = drawn.done.len();
            drawn.done.clear();
            if let Some(number) = self.trees.get(&lines) {
                let line = format!("tree {number} again, in {under}");
                self.say_once(line);
                continue;
            }
            let number = self.trees.len() + 1;
            self.trees.insert(lines.clone(), number);
            self.out
                .say(format!("tree {number}: {views} views, in {under}"));
            let sheet = lines
                .iter()
                .any(|line| line.trim_start().starts_with("sheet"));
            let most = if sheet { MAX_SHEET } else { MAX_TREE };
            let more = lines.len().saturating_sub(most);
            lines.truncate(most);
            for line in lines {
                self.out.say_all(&line);
            }
            if more > 0 {
                self.out.say(format!("  and {more} lines more"));
            }
        }
    }

    /// The new view `id` and all in it, a line for each; neighbours that look the same are one.
    fn describe(&self, drawn: &mut Drawn<'_, '_>, id: i32, depth: usize) -> Vec<String> {
        let Some((kind, props)) = drawn.creates.get(&id).copied() else {
            // Moved here from another place.
            return vec![format!("{}(a view from before)", "  ".repeat(depth + 1))];
        };
        // A tree does not come back to itself; a broken batch may.
        if depth > MAX_DEPTH || !drawn.done.insert(id) {
            return Vec::new();
        }
        let label = self.label(kind, props);
        let head = format!("{}{label}: {}", "  ".repeat(depth + 1), self.props(props));
        let mut lines = vec![head];
        let mut last: Option<(Vec<String>, usize)> = None;
        let end = |last: Option<(Vec<String>, usize)>, lines: &mut Vec<String>| {
            let Some((kid, times)) = last else { return };
            lines.extend(kid);
            if times > 1 {
                let indent = "  ".repeat(depth + 2);
                lines.push(format!("{indent}({} more like it)", times - 1));
            }
        };
        for kid in drawn.kids.get(&id).cloned().unwrap_or_default() {
            let kid = self.describe(drawn, kid, depth + 1);
            match &mut last {
                Some((same, times)) if *same == kid => *times += 1,
                _ => end(last.replace((kid, 1)), &mut lines),
            }
        }
        end(last, &mut lines);
        lines
    }

    /// The kind of a view with its id and role, as far as they may be shown.
    fn label(&self, kind: &str, props: &Props<'_>) -> String {
        let known = self.kinds.contains(kind);
        let mut label = String::from(if known { kind } else { "?" });
        for wanted in ["accessibilityId", "role"] {
            let value = (props.iter()).find(|(key, _)| self.name(*key) == wanted);
            if let Some(shown) = value.and_then(|(_, value)| masked(value.str()?)) {
                label.push(' ');
                label.push_str(&shown);
            }
        }
        label
    }

    /// The names of properties, each with what it holds.
    fn props(&self, props: &Props<'_>) -> String {
        let one = |(key, value): &(u16, Value<'_>)| {
            let name = self.name(*key);
            let shown = match value {
                Value::Str(text) if WORDY.contains(&name) => masked(text),
                // A picture of the app's own. Any other address is somebody's.
                Value::Str(text) if name == "uri" => {
                    let picture = text.strip_prefix("res://").and_then(masked);
                    picture.map(|picture| format!("res:{picture}"))
                }
                Value::List(events) if name == "on" => Some(self.listens(events)),
                _ => None,
            };
            match shown {
                Some(shown) => format!("{name}={shown}"),
                None => format!("{name}:{}", self.shape(value, 0)),
            }
        };
        props.iter().map(one).collect::<Vec<_>>().join(" ")
    }

    /// The events a view wants to hear of, those the table knows.
    fn listens(&self, events: &[Value<'_>]) -> String {
        let known = |event: &Value<'_>| {
            let event = event.str()?;
            self.names.iter().find(|name| *name == event).cloned()
        };
        let names = (events.iter()).map(|event| known(event).unwrap_or_else(|| "?".into()));
        format!("[{}]", names.collect::<Vec<_>>().join(" "))
    }

    /// What kind of value it is; nothing of the value itself.
    fn shape(&self, value: &Value<'_>, depth: usize) -> String {
        match value {
            Value::Null => "nothing".into(),
            Value::Bool(_) => "bool".into(),
            Value::I32(_) => "int".into(),
            Value::I64(_) => "long".into(),
            Value::F64(_) => "float".into(),
            Value::Str(_) => "text".into(),
            Value::Rect(_) => "rect".into(),
            Value::Other => "other".into(),
            Value::List(_) | Value::Record(_) if depth >= 3 => "deeper".into(),
            // Of a list the first item, not how many: that could be a number of people.
            Value::List(items) => match items.first() {
                Some(item) => format!("list({})", self.shape(item, depth + 1)),
                None => "list".into(),
            },
            Value::Record(fields) => {
                let field = |(key, value): &(u16, Value<'_>)| {
                    format!("{}:{}", self.name(*key), self.shape(value, depth + 1))
                };
                let fields: Vec<String> = fields.iter().take(12).map(field).collect();
                format!("{{{}}}", fields.join(" "))
            }
        }
    }

    /// What holds the view `id`, from the nearest to the last.
    fn above(&self, screen: &Screen, id: i32) -> String {
        let mut found: Vec<&str> = Vec::new();
        let mut at = screen.views.get(&id).and_then(|seen| seen.parent);
        while let Some(id) = at {
            let seen = screen.views.get(&id);
            found.push(seen.map_or("a view not seen", |seen| &seen.label));
            if found.len() == 10 {
                found.push("...");
                break;
            }
            at = seen.and_then(|seen| seen.parent);
        }
        if found.is_empty() {
            return "nothing we saw".into();
        }
        found.join(" < ")
    }

    fn say_once(&mut self, line: String) {
        if self.once.insert(line.clone()) {
            self.out.say(line);
        }
    }
}

/// What a batch creates, and who holds whom in it.
#[derive(Default)]
struct Drawn<'o, 'a> {
    creates: HashMap<i32, (&'a str, &'o Props<'a>)>,
    kids: HashMap<i32, Vec<i32>>,
    /// Those already described.
    done: HashSet<i32>,
}

fn adopt(screen: &mut Screen, parent: i32, kids: &[i32]) {
    for kid in kids {
        if let Some(seen) = screen.views.get_mut(kid) {
            seen.parent = Some(parent);
        }
    }
}

fn is_color(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["color", "background", "tint"]
        .iter()
        .any(|end| name.ends_with(end))
}

impl Scene {
    fn new(until: Instant) -> Scene {
        Scene {
            until,
            batches: 0,
            created: 0,
            updated: 0,
            recolored: 0,
            deleted: 0,
            unread: 0,
            updates: 0,
            focus: 0,
            scrolled: 0,
            animated: 0,
            colors: Colors::default(),
        }
    }

    fn count(&mut self, batch: &[u8], ops: &[Ranged<'_>], names: &[String]) {
        self.batches += 1;
        for (range, op) in ops {
            match op {
                Op::Create { props, .. } => {
                    self.created += 1;
                    self.colors.add(props, names);
                }
                Op::Update { props, .. } => {
                    self.updated += 1;
                    self.recolored += usize::from(self.colors.add(props, names));
                }
                Op::Delete { ids } => self.deleted += ids.len(),
                // The numbers are those of `ops.rs`.
                Op::Other => match batch.get(range.start) {
                    Some(6) => self.focus += 1,
                    Some(7) => self.scrolled += 1,
                    Some(9) => self.animated += 1,
                    _ => {}
                },
                Op::Children { .. } | Op::ChildEdits { .. } | Op::Named { .. } => {}
            }
        }
    }

    fn end(self, out: &mut Out) {
        out.say(format!(
            "after it: {} batches ({} not understood), {} views made, {} changed ({} in colour), \
             {} deleted; focus {}, scrolling {}, animations {}",
            self.batches,
            self.unread,
            self.created,
            self.updated,
            self.recolored,
            self.deleted,
            self.focus,
            self.scrolled,
            self.animated,
        ));
        self.colors.say(out);
    }
}

impl Colors {
    /// Whether there is a colour among `props`.
    fn add(&mut self, props: &Props<'_>, names: &[String]) -> bool {
        let before = self.values + self.other;
        for (key, value) in props {
            let name = names.get(usize::from(*key));
            let Some(name) = name.filter(|name| is_color(name)) else {
                continue;
            };
            let Some(argb) = value.int() else {
                self.other += usize::from(*value != Value::Null);
                continue;
            };
            let rgb = (argb & 0xff_ffff) as u32;
            self.values += 1;
            *self.by_name.entry(name.clone()).or_default() += 1;
            if self.different.len() < MAX_COLORS {
                self.different.insert(rgb);
            }
            if let Some(at) = COLORS.iter().position(|ours| *ours == rgb) {
                self.ours[at] += 1;
            }
        }
        self.values + self.other > before
    }

    fn say(&self, out: &mut Out) {
        if self.values + self.other == 0 {
            return;
        }
        let ours = COLORS.iter().zip(self.ours).filter(|(_, times)| *times > 0);
        let ours: Vec<String> = ours
            .map(|(rgb, times)| format!("#{rgb:06x} x{times}"))
            .collect();
        let names = self.by_name.iter();
        let names: Vec<String> = names.map(|(name, n)| format!("{name} {n}")).collect();
        out.say(format!(
            "colours: {} numbers, {} different, {} not numbers; of the desktop's: {}",
            self.values,
            self.different.len(),
            self.other,
            if ours.is_empty() {
                "none".into()
            } else {
                ours.join(", ")
            },
        ));
        out.say(format!("colours by property: {}", names.join(", ")));
    }
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;
