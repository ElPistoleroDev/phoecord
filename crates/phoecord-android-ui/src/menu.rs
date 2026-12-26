//! 5.4.3: entries of plugins at the end of the menu that a long press on a message opens.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! **Which message.** The menu does not say it. The press comes as `rowLongPress` on the chat's
//! list, with the place of the row (`index`) and the state of the list Java showed then (`epoch`).
//! So the lists are followed through every batch: which rows they hold, at which place the first
//! of them stands (`first`), and the numbers in the ids of what is inside a row
//! (`message.content:<number>`). A message counts as known only when the row is there, the state
//! is the same, and every such id in the row has the same number. After a batch that cannot be
//! read nothing is known until Discord draws a list anew, and after an operation 12 on a list
//! nothing of that one until Discord says all its rows again. **Without a known message there is no
//! entry**: a wrong one is worse.
//!
//! **What it looks like.** Our group is made of copies of a group of Discord's in the same menu:
//! its box, one row, the line between rows, and the corners of its first and last row.
//!
//! **Closing.** A press on a row of ours becomes the `dismiss` event Java sends when the user
//! closes the sheet. Rust then takes the menu away as always, and ours goes with it. We delete no
//! view of Rust's.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use memchr::memmem;

use crate::look::Drawn;
use crate::ops::{self, Edit, Op, Props, Value, find};
use crate::{BATCH, Log, Ranged, Rest, Splice, view_event};

/// Our views in menus are numbered from here, far above those of [`crate::Screens`].
pub(crate) const FIRST_ID: i32 = 0x6000_0000;
/// How long after the press the menu may come.
const SCENE: Duration = Duration::from_secs(3);
/// What the id of each row of the menu begins with.
const ROW: &str = "message.actions.";
/// Rows whose look ours take, the best first: plain ones, neither red nor with a switch.
const PLAIN: [&str; 8] = [
    "copy_text",
    "copy_link",
    "copy_id",
    "mark_unread",
    "reply",
    "forward",
    "pin",
    "mention",
];
const PUZZLE: &str = "res://ic_mana_puzzle_piece";
/// Views in one row of the menu, and in one of the chat, at most.
const MAX_ROW: usize = 40;
const MAX_CHAT_ROW: usize = 4000;
/// Views followed at most.
const MAX_VIEWS: usize = 50_000;

/// An entry of a plugin for one message.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub plugin: String,
    pub entry: String,
    /// Its work may take as long as the network does. For who runs it.
    pub waits: bool,
    /// In the user's language.
    pub label: String,
    pub channel: u64,
    /// Discord's row whose picture it takes, such as `delete`; else it has PhoeCord's.
    pub picture: Option<&'static str>,
}

/// What is asked of the plugins when a menu opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opened {
    pub message: u64,
    /// The menu lets the user edit the message, so it is their own.
    pub own: bool,
}

/// A press on an entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Chosen {
    pub offer: Offer,
    pub message: u64,
}

/// Each guest with what it shows, as in [`crate::Screens`].
#[derive(Default)]
pub struct Menus {
    /// Each long press gets a line with its place in the list, for the one who tests.
    tell: bool,
    names: Option<Names>,
    guests: HashMap<i64, Guest>,
    early: Guest,
    log: Log,
}

#[derive(Default)]
struct Guest {
    kids: HashMap<i32, Vec<i32>>,
    /// The number of the message in a view's id.
    messages: HashMap<i32, u64>,
    lists: HashMap<i32, List>,
    /// The last long press on a row: its message, or why it is not known.
    pressed: Option<(Result<u64, String>, Instant)>,
    menu: Option<Menu>,
    /// How many numbers from [`FIRST_ID`] on are used.
    used: i32,
    chosen: Vec<Chosen>,
}

/// `None`: the property holds something we do not understand.
struct List {
    /// The place of the first row it holds; 0 when it does not say.
    first: Option<i64>,
    /// `Some(None)`: it has none.
    epoch: Option<Option<i64>>,
    count: Option<i64>,
}

/// An open menu with a group of ours.
struct Menu {
    sheet: i32,
    /// What holds the groups.
    groups: i32,
    /// Our group and all in it.
    root: i32,
    ids: Vec<i32>,
    /// The rows, in the order of `offers`.
    rows: Vec<i32>,
    offers: Vec<Offer>,
    message: u64,
    pressed: bool,
    /// A batch was not read since: it may be closed.
    lost: bool,
}

/// Which corners of a view a property rounds.
#[derive(Clone, Copy, PartialEq)]
enum Corner {
    All,
    Top,
    Bottom,
}

/// The numbers of the names used here.
struct Names {
    a11y_id: u16,
    a11y_label: Option<u16>,
    dismiss: u16,
    epoch: u16,
    first: u16,
    index: u16,
    on: u16,
    press: u16,
    row_long_press: u16,
    /// How many rows the whole chat has.
    count: Option<u16>,
    text: u16,
    uri: u16,
    /// Other events with which a menu could open: the last long press is not theirs.
    others: Vec<u16>,
    corners: HashMap<u16, Corner>,
}

impl Names {
    fn from_table(table: &[String]) -> Result<Names, String> {
        let mut wrong = Vec::new();
        let number = |name: &str| {
            let mut at = table.iter().enumerate().filter(|(_, n)| *n == name);
            match (at.next().map(|(i, _)| u16::try_from(i)), at.next()) {
                (Some(Ok(number)), None) => Some(number),
                _ => None,
            }
        };
        let mut need = |name: &'static str| {
            let found = number(name);
            if found.is_none() {
                wrong.push(name);
            }
            found.unwrap_or_default()
        };
        let mut names = Names {
            a11y_id: need("accessibilityId"),
            a11y_label: None,
            dismiss: need("dismiss"),
            epoch: need("epoch"),
            first: need("first"),
            index: need("index"),
            on: need("on"),
            press: need("press"),
            row_long_press: need("rowLongPress"),
            text: need("text"),
            uri: need("uri"),
            count: None,
            others: Vec::new(),
            corners: HashMap::new(),
        };
        if !wrong.is_empty() {
            return Err(format!("not once in the table: {}", wrong.join(", ")));
        }
        names.a11y_label = number("accessibilityLabel");
        names.count = number("count");
        let others = [
            "press",
            "longPress",
            "rowPress",
            "rowDoubleTap",
            "accessibilityAction",
            "rowAccessibilityAction",
        ];
        names.others = others.into_iter().filter_map(number).collect();
        for (at, name) in table.iter().enumerate() {
            let rest = name.strip_prefix("radius");
            let corner = match rest.or_else(|| name.strip_prefix("activeRadius")) {
                Some("") => Corner::All,
                Some("TopLeft" | "TopRight") => Corner::Top,
                Some("BottomLeft" | "BottomRight") => Corner::Bottom,
                _ => continue,
            };
            names
                .corners
                .extend(u16::try_from(at).map(|at| (at, corner)));
        }
        Ok(names)
    }

    fn listens(&self, props: &Props<'_>, event: &str) -> bool {
        matches!(find(props, self.on), Some(Value::List(events))
            if events.iter().any(|e| e.str() == Some(event)))
    }
}

/// The number in `message.<part>:<number>`, for the parts that are of the message itself.
fn message_of(id: &str) -> Option<u64> {
    let (part, number) = id.strip_prefix("message.")?.split_once(':')?;
    let known = ["content", "author", "avatar", "timestamp"].contains(&part);
    let digits = number.bytes().all(|b| b.is_ascii_digit());
    if known && digits {
        number.parse().ok()
    } else {
        None
    }
}

impl Menus {
    /// As [`crate::Screens::set_names`]. Until it is given nothing is done.
    pub fn set_names(&mut self, table: &[String]) -> Result<(), String> {
        self.names = Some(Names::from_table(table)?);
        Ok(())
    }

    /// From now on each long press on a row is told in the log, by places and counts only.
    pub fn tell(&mut self) {
        self.tell = true;
    }

    /// Lines for the log since the last call.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log.lines)
    }

    /// The last batch of [`Menus::on_ops`] did not reach Java, which got Rust's own instead.
    pub fn failed(&mut self, guest: i64) {
        if let Some(guest) = self.guests.get_mut(&guest) {
            guest.menu = None;
        }
    }

    /// The guest is destroyed, and its number may be given to another.
    pub fn closed(&mut self, guest: i64) {
        self.guests.remove(&guest);
    }

    /// What was pressed since the last call.
    pub fn take_chosen(&mut self, guest: i64) -> Vec<Chosen> {
        let guest = self.guests.get_mut(&guest);
        guest.map_or_else(Vec::new, |g| std::mem::take(&mut g.chosen))
    }

    /// A batch from Rust: the one to send instead, or `None` to send it as it came. `active`:
    /// some plugin has entries for messages. `offers` gives those for the message whose menu this
    /// batch opens.
    pub fn on_ops(
        &mut self,
        guest: Option<i64>,
        batch: &[u8],
        now: Instant,
        active: bool,
        offers: impl FnOnce(Opened) -> Vec<Offer>,
    ) -> Option<Vec<u8>> {
        let names = self.names.as_ref()?;
        let g = match guest {
            None => &mut self.early,
            Some(id) => (self.guests.entry(id)).or_insert_with(|| std::mem::take(&mut self.early)),
        };
        if !active {
            g.forget();
            // One that is open still has to go with Rust's.
            g.menu.as_ref()?;
        }
        let Some(ops) = ops::decode(batch) else {
            // The lists may have changed in it, and an open menu may be gone.
            g.forget();
            if let Some(menu) = &mut g.menu {
                menu.lost = true;
            }
            return None;
        };
        if active {
            g.follow(names, &ops);
        }
        let mut splice = Splice {
            batch,
            done: 0,
            out: Vec::new(),
        };
        g.keep(&ops, &mut splice);
        if active && memmem::find(batch, ROW.as_bytes()).is_some() {
            g.open(names, &ops, now, offers, &mut splice, &mut self.log);
        }
        splice.finish()
    }

    /// What Java passes to `nativeDispatch`, before anybody else sees it. What was pressed waits
    /// for [`Menus::take_chosen`].
    pub fn on_dispatch(&mut self, guest: i64, frame: &[u8], now: Instant, active: bool) -> Rest {
        let Some(names) = &self.names else {
            return Rest::Same;
        };
        let g = (self.guests.entry(guest)).or_insert_with(|| std::mem::take(&mut self.early));
        // Nothing of ours was ever drawn, and nobody asks for the message.
        if !active && g.used == 0 {
            return Rest::Same;
        }
        let Some(mut rest) = frame.strip_prefix(&BATCH) else {
            // An event may come alone too.
            if self.tell && active {
                self.log.lines.extend(g.told(names, frame));
            }
            return match g.event(names, frame, now, active) {
                Event::Rusts => Rest::Same,
                Event::Ours => Rest::Nothing,
                Event::Instead(event) => Rest::Changed(event),
            };
        };
        if self.tell && active {
            let mut left = rest;
            while let Some((record, after)) = left
                .split_first_chunk()
                .and_then(|(len, after)| after.split_at_checked(u32::from_le_bytes(*len) as usize))
            {
                self.log.lines.extend(g.told(names, record));
                left = after;
            }
        }
        let mut kept = BATCH.to_vec();
        let mut changed = false;
        while !rest.is_empty() {
            let len = rest.first_chunk().map(|n| u32::from_le_bytes(*n) as usize);
            let end = len.and_then(|n| n.checked_add(4));
            let Some((record, after)) = end.and_then(|end| rest.split_at_checked(end)) else {
                g.chosen.clear();
                g.pressed = None;
                return Rest::Same;
            };
            match g.event(names, &record[4..], now, active) {
                Event::Rusts => kept.extend_from_slice(record),
                Event::Ours => changed = true,
                Event::Instead(event) => {
                    changed = true;
                    // Shorter than the press it stands for, or as long.
                    kept.extend_from_slice(&(event.len() as u32).to_le_bytes());
                    kept.extend(event);
                }
            }
            rest = after;
        }
        match (changed, kept.len() > BATCH.len()) {
            (false, _) => Rest::Same,
            (true, true) => Rest::Changed(kept),
            (true, false) => Rest::Nothing,
        }
    }
}

enum Event {
    Rusts,
    /// Of a view of ours: Rust must not see it.
    Ours,
    /// Rust gets this one in its place.
    Instead(Vec<u8>),
}

impl Guest {
    /// Of the chat nothing is known any more.
    fn forget(&mut self) {
        self.kids.clear();
        self.messages.clear();
        self.lists.clear();
        self.pressed = None;
    }

    /// Keeps the lists and the numbers of messages as Rust draws them.
    fn follow(&mut self, names: &Names, ops: &[Ranged<'_>]) {
        for (_, op) in ops {
            match op {
                Op::Create { id, kind, props } => {
                    self.gone(*id);
                    self.kids.insert(*id, Vec::new());
                    if *kind == "list" {
                        let (first, epoch) = (Some(0), Some(None));
                        self.lists.insert(
                            *id,
                            List {
                                first,
                                epoch,
                                count: None,
                            },
                        );
                    }
                    self.props(names, *id, props);
                }
                Op::Update { id, props } => self.props(names, *id, props),
                Op::Children { id, ids } => {
                    self.kids.insert(*id, ids.clone());
                }
                Op::ChildEdits { id, edits } => self.edit(*id, edits),
                Op::Delete { ids } => ids.iter().for_each(|id| self.gone(*id)),
                // It may move children, so they are unknown until Rust says all of them.
                Op::Named { id, .. } => {
                    self.kids.remove(id);
                }
                Op::Other => {}
            }
        }
        if self.kids.len() > MAX_VIEWS {
            self.forget();
        }
    }

    fn edit(&mut self, id: i32, edits: &[Edit]) {
        // Of a view that was made before we knew anything they say too little.
        let old = self.kids.get(&id);
        match old.and_then(|old| ops::edited(old, edits)) {
            Some(new) => self.kids.insert(id, new),
            None => self.kids.remove(&id),
        };
    }

    fn gone(&mut self, id: i32) {
        self.kids.remove(&id);
        self.messages.remove(&id);
        self.lists.remove(&id);
    }

    fn props(&mut self, names: &Names, id: i32, props: &Props<'_>) {
        if let Some(value) = find(props, names.a11y_id) {
            match value.str().and_then(message_of) {
                Some(message) => self.messages.insert(id, message),
                None => self.messages.remove(&id),
            };
        }
        let Some(list) = self.lists.get_mut(&id) else {
            return;
        };
        if let Some(first) = find(props, names.first) {
            let unset = *first == Value::Null;
            list.first = if unset { Some(0) } else { first.int() };
        }
        if let Some(count) = names.count.and_then(|key| find(props, key)) {
            list.count = count.int();
        }
        if let Some(epoch) = find(props, names.epoch) {
            let unset = *epoch == Value::Null;
            list.epoch = if unset {
                Some(None)
            } else {
                epoch.int().map(Some)
            };
        }
    }

    /// Where a long press was in the list: numbers of rows, nothing of what they show.
    fn told(&self, names: &Names, frame: &[u8]) -> Option<String> {
        let (view, event, payload) = view_event(frame)?;
        if event != names.row_long_press {
            return None;
        }
        let number = |key| payload.field(key).and_then(Value::int);
        let (index, epoch) = (number(names.index), number(names.epoch));
        let rows = self.kids.get(&view).map(Vec::len);
        let list = self.lists.get(&view);
        let list = list.map(|list| (list.first, list.count, list.epoch));
        let found = match self.message_at(names, view, &payload) {
            Ok(_) => "its message is known".into(),
            Err(why) => why,
        };
        Some(format!(
            "message menu: long press at index {index:?}, epoch {epoch:?}; the list has {rows:?} \
             rows here, (first, count, epoch) {list:?}; {found}"
        ))
    }

    /// The message of the row that was pressed, or why it is not known.
    fn message_at(&self, names: &Names, list: i32, place: &Value<'_>) -> Result<u64, String> {
        let known = self.lists.get(&list).zip(self.kids.get(&list));
        let (list, rows) =
            known.ok_or("the list was not seen from its beginning, or operation 12 was on it")?;
        let index = place.field(names.index).and_then(Value::int);
        let index = index.ok_or("the press has no place in the list")?;
        let shown = match place.field(names.epoch) {
            None | Some(Value::Null) => None,
            Some(epoch) => Some(
                epoch
                    .int()
                    .ok_or("the press has an odd state of the list")?,
            ),
        };
        match (list.epoch, shown) {
            (Some(ours), shown) if ours == shown => {}
            (Some(None), Some(_)) => return Err("the list does not name its state".into()),
            _ => return Err("the list has changed since the press".into()),
        }
        let first = list
            .first
            .ok_or("the place of the first row is not a number")?;
        let row = index
            .checked_sub(first)
            .and_then(|at| usize::try_from(at).ok());
        let row = row.and_then(|at| rows.get(at));
        let row = *row.ok_or("the row is not among those of the list")?;
        let (mut below, mut at, mut message) = (vec![row], 0, None);
        while let Some(id) = below.get(at) {
            if let Some(found) = self.messages.get(id)
                && message.replace(*found).is_some_and(|other| other != *found)
            {
                return Err("the row has ids of two messages".into());
            }
            let kids = self.kids.get(id);
            below.extend(kids.ok_or("a part of the row is not known")?);
            if below.len() > MAX_CHAT_ROW {
                return Err("the row is too large".into());
            }
            at += 1;
        }
        message.ok_or_else(|| "the row has no id of a message".into())
    }

    fn event(&mut self, names: &Names, frame: &[u8], now: Instant, active: bool) -> Event {
        let Some((view, event, payload)) = view_event(frame) else {
            return Event::Rusts;
        };
        if view >= FIRST_ID {
            return self.ours(names, frame, view, event);
        }
        if active && event == names.row_long_press {
            self.pressed = Some((self.message_at(names, view, &payload), now));
        } else if names.others.contains(&event) {
            self.pressed = None;
        }
        Event::Rusts
    }

    /// An event of a view of ours.
    fn ours(&mut self, names: &Names, frame: &[u8], view: i32, event: u16) -> Event {
        let menu = self.menu.as_mut().filter(|menu| !menu.pressed);
        let Some(menu) = menu.filter(|_| event == names.press) else {
            return Event::Ours;
        };
        let row = menu.rows.iter().position(|row| *row == view);
        let Some(offer) = row.and_then(|row| menu.offers.get(row)) else {
            return Event::Ours;
        };
        // A second press comes while the menu closes.
        menu.pressed = true;
        self.chosen.push(Chosen {
            offer: offer.clone(),
            message: menu.message,
        });
        // The head of the press, then the sheet, `dismiss` and an empty record.
        let mut dismiss = frame[..6].to_vec();
        dismiss.extend_from_slice(&menu.sheet.to_le_bytes());
        dismiss.extend_from_slice(&names.dismiss.to_le_bytes());
        dismiss.extend_from_slice(&[8, 0, 0, 0, 0]);
        Event::Instead(dismiss)
    }

    /// Keeps our group where it is while Rust changes the open menu, and lets it go with it.
    fn keep(&mut self, ops: &[Ranged<'_>], splice: &mut Splice<'_>) {
        for (range, op) in ops {
            let Some(menu) = &self.menu else { return };
            match op {
                // Edits are counted from the front, and we stand last: they need no change.
                Op::Children { id, ids } if *id == menu.groups => {
                    let ids = ids.iter().copied().chain([menu.root]).collect();
                    splice.put(range.start, range.end, &[Op::Children { id: *id, ids }]);
                }
                Op::Delete { ids } if ids.contains(&menu.groups) || ids.contains(&menu.sheet) => {
                    let ids = ids.iter().chain(&menu.ids).copied().collect();
                    splice.put(range.start, range.end, &[Op::Delete { ids }]);
                    self.menu = None;
                }
                // The number is used again: the menu went in a batch that was not read.
                Op::Create { id, .. } if *id == menu.groups || *id == menu.sheet => {
                    self.menu = None;
                }
                _ => {}
            }
        }
    }

    /// Puts a group of ours into the menu this batch draws, if it draws one.
    fn open(
        &mut self,
        names: &Names,
        ops: &[Ranged<'_>],
        now: Instant,
        offers: impl FnOnce(Opened) -> Vec<Offer>,
        splice: &mut Splice<'_>,
        log: &mut Log,
    ) {
        let drawn = Drawn::new(ops.iter().map(|(_, op)| op));
        let row = |name: &str| {
            drawn.creates.keys().copied().find(|id| {
                let id = drawn.prop(*id, names.a11y_id).and_then(Value::str);
                id.and_then(|id| id.strip_prefix(ROW)) == Some(name)
            })
        };
        // Any of the rows: this is a menu. Other batches only change one that is there.
        if !PLAIN.iter().any(|name| row(name).is_some()) {
            return;
        }
        let mut no = |why: &str| log.say(format!("message menu: {why}, no entries of plugins"));
        let message = match self.pressed.take() {
            Some((Ok(message), at)) if now.saturating_duration_since(at) <= SCENE => message,
            Some((Err(why), _)) => return no(&format!("the message is not known, {why}")),
            Some(_) => return no("it came too long after the press"),
            None => return no("it was opened without a long press on a row"),
        };
        let own = row("edit").is_some();
        let offers = offers(Opened { message, own });
        if offers.is_empty() {
            return;
        }
        if self.menu.as_ref().is_some_and(|menu| !menu.lost) {
            return no("another one is open");
        }
        if drawn.creates.keys().any(|id| *id >= FIRST_ID) {
            return no("Discord uses our numbers");
        }
        let look = match Look::find(names, &drawn, PLAIN.iter().filter_map(|name| row(name))) {
            Ok(look) => look,
            Err(why) => return no(why),
        };
        if (ops.iter()).any(|(_, op)| matches!(op, Op::Named { id, .. } if *id == look.groups)) {
            return no("its groups are not known");
        }
        // The last word on the groups of this menu, behind which ours come.
        let last = ops.iter().rev().find(
            |(_, op)| matches!(op, Op::Children { id, .. } | Op::ChildEdits { id, .. } if *id == look.groups),
        );
        let (Some((range, op)), Some(groups)) = (last, drawn.kids.get(&look.groups)) else {
            return no("its groups are not known");
        };
        let mut copy = Copy {
            names,
            drawn: &drawn,
            next: FIRST_ID.saturating_add(self.used),
            ops: Vec::new(),
            ids: Vec::new(),
        };
        let pictures: Vec<&str> = (offers.iter())
            .map(|offer| {
                let like = offer.picture.and_then(row);
                like.and_then(|id| picture(names, &drawn, id))
                    .unwrap_or(PUZZLE)
            })
            .collect();
        let Some((root, rows)) = copy.group(&look, &offers, &pictures) else {
            return no("its rows cannot be copied");
        };
        let mut put = copy.ops;
        let ids = groups.iter().copied().chain([root]).collect();
        put.push(Op::Children {
            id: look.groups,
            ids,
        });
        let from = match op {
            Op::Children { .. } => range.start,
            _ => range.end,
        };
        splice.put(from, range.end, &put);
        self.used = copy.next - FIRST_ID;
        log.say("message menu: entries of plugins are in it".into());
        self.menu = Some(Menu {
            sheet: look.sheet,
            groups: look.groups,
            root,
            ids: copy.ids,
            rows,
            offers,
            message,
            pressed: false,
            lost: false,
        });
    }
}

/// What of the menu ours is made of.
struct Look {
    sheet: i32,
    groups: i32,
    group: i32,
    /// The row that is copied, the first and the last of its group, and what stands between two.
    row: i32,
    ends: [i32; 2],
    line: Option<i32>,
}

impl Look {
    /// From the first of `rows` that is like we know them, or what is wrong with the first.
    fn find(
        names: &Names,
        drawn: &Drawn<'_, '_>,
        rows: impl Iterator<Item = i32>,
    ) -> Result<Look, &'static str> {
        let mut why = None;
        for row in rows {
            match Look::of(names, drawn, row) {
                Ok(look) => return Ok(look),
                Err(e) => _ = why.get_or_insert(e),
            }
        }
        Err(why.unwrap_or("it has no row we know"))
    }

    fn of(names: &Names, drawn: &Drawn<'_, '_>, row: i32) -> Result<Look, &'static str> {
        let above = |id: i32| {
            let id = drawn.parents.get(&id).copied();
            id.filter(|id| drawn.creates.contains_key(id))
        };
        let props = |id: i32| drawn.creates.get(&id).map(|(_, props)| *props);
        let is_row = |id: i32| {
            let name = drawn.prop(id, names.a11y_id).and_then(Value::str);
            name.is_some_and(|name| name.starts_with(ROW))
                && props(id).is_some_and(|props| names.listens(props, "press"))
        };
        let group = above(row).ok_or("a row is in no group")?;
        let groups = above(group).ok_or("a group is in nothing")?;
        let kids = drawn.kids.get(&group).ok_or("a group is empty")?;
        let round = props(group)
            .is_some_and(|props| props.iter().any(|(key, _)| names.corners.contains_key(key)));
        if !round {
            return Err("a group has no round corners");
        }
        let lines = !kids.iter().all(|kid| is_row(*kid));
        let step = 1 + usize::from(lines);
        // A row at each end, and two at least.
        let ends = kids.len() > step && (kids.len() - 1) % step == 0;
        let fits = |(at, kid): (usize, &i32)| is_row(*kid) == (at % step == 0);
        if !ends || !kids.iter().enumerate().all(fits) {
            return Err("a group is not rows with one line between two");
        }
        let (Some(first), Some(last)) = (kids.first(), kids.last()) else {
            return Err("a group is empty");
        };
        // One text to put ours into, and one picture.
        let below = drawn.below(row);
        let texts = below.iter().filter(|id| is_text(names, drawn, **id));
        let pictures = below.iter().filter(|id| is_picture(names, drawn, **id));
        if below.len() > MAX_ROW || texts.count() != 1 || pictures.count() != 1 {
            return Err("a row is not one picture and one text");
        }
        let mut sheet = above(groups);
        // No tree is this high; the limit is for a batch that says otherwise.
        for _ in 0..64 {
            let Some(id) = sheet else { break };
            if drawn
                .creates
                .get(&id)
                .is_some_and(|(kind, _)| *kind == "sheet")
            {
                break;
            }
            sheet = above(id);
        }
        let sheet = sheet.ok_or("it is in no sheet")?;
        if !props(sheet).is_some_and(|props| names.listens(props, "dismiss")) {
            return Err("its sheet does not listen to dismiss");
        }
        Ok(Look {
            sheet,
            groups,
            group,
            row,
            ends: [*first, *last],
            line: lines.then(|| kids[1]),
        })
    }
}

/// The picture of Discord's row `id`.
fn picture<'o>(names: &Names, drawn: &Drawn<'o, '_>, id: i32) -> Option<&'o str> {
    let below = drawn.below(id);
    let id = below.into_iter().find(|id| is_picture(names, drawn, *id))?;
    find(drawn.creates.get(&id)?.1, names.uri)?.str()
}

fn is_text(names: &Names, drawn: &Drawn<'_, '_>, id: i32) -> bool {
    let kind = drawn.creates.get(&id).map(|(kind, _)| *kind);
    let text = drawn.prop(id, names.text).and_then(Value::str);
    kind == Some("text") && text.is_some()
}

fn is_picture(names: &Names, drawn: &Drawn<'_, '_>, id: i32) -> bool {
    let kind = drawn.creates.get(&id).map(|(kind, _)| *kind);
    let uri = drawn.prop(id, names.uri).and_then(Value::str);
    kind == Some("image") && uri.is_some_and(|uri| uri.starts_with("res://"))
}

/// Whether it can be written again. An animation's program cannot: without it a view stands still.
fn writable(value: &Value<'_>) -> bool {
    match value {
        Value::Other => false,
        Value::List(items) => items.iter().all(writable),
        Value::Record(fields) => fields.iter().all(|(_, value)| writable(value)),
        _ => true,
    }
}

/// Makes our views, children first.
struct Copy<'n, 'd, 'o, 'a> {
    names: &'n Names,
    drawn: &'d Drawn<'o, 'a>,
    next: i32,
    ops: Vec<Op<'a>>,
    ids: Vec<i32>,
}

impl<'a> Copy<'_, '_, '_, 'a> {
    fn make(&mut self, kind: &'a str, props: Props<'a>, kids: Vec<i32>) -> i32 {
        let id = self.next;
        self.next += 1;
        self.ids.push(id);
        self.ops.push(Op::Create { id, kind, props });
        if !kids.is_empty() {
            self.ops.push(Op::Children { id, ids: kids });
        }
        id
    }

    /// The kind of `id` and its properties without its name and what cannot be written.
    fn plain(&self, id: i32) -> Option<(&'a str, Props<'a>)> {
        let (kind, props) = self.drawn.creates.get(&id)?;
        let keep = |(key, value): &&(u16, Value<'a>)| {
            *key != self.names.a11y_id && Some(*key) != self.names.a11y_label && writable(value)
        };
        Some((kind, props.iter().filter(keep).cloned().collect()))
    }

    /// `id` and all in it, with `label` as its text and `picture` as its picture.
    fn copy(&mut self, id: i32, label: &str, picture: &str) -> Option<i32> {
        let (kind, mut props) = self.plain(id)?;
        for (key, value) in &mut props {
            if *key == self.names.text && is_text(self.names, self.drawn, id) {
                *value = Value::Str(label.to_string().into());
            }
            if *key == self.names.uri && is_picture(self.names, self.drawn, id) {
                *value = Value::Str(picture.to_string().into());
            }
        }
        let mut kids = Vec::new();
        for kid in self.drawn.kids.get(&id).into_iter().flatten() {
            kids.push(self.copy(*kid, label, picture)?);
        }
        Some(self.make(kind, props, kids))
    }

    /// The corners `id` has at its top or bottom.
    fn corners(&self, id: i32, of: Corner) -> Props<'a> {
        let props = self.drawn.creates.get(&id).map(|(_, props)| props.iter());
        let corner = |(key, _): &&(u16, Value<'a>)| self.names.corners.get(key) == Some(&of);
        props
            .into_iter()
            .flatten()
            .filter(corner)
            .cloned()
            .collect()
    }

    /// A copy of the menu's row, with the corners its place in our group asks for.
    fn row(
        &mut self,
        look: &Look,
        offer: &Offer,
        picture: &str,
        [first, last]: [bool; 2],
    ) -> Option<i32> {
        let mut kids = Vec::new();
        for kid in self.drawn.kids.get(&look.row).into_iter().flatten() {
            kids.push(self.copy(*kid, &offer.label, picture)?);
        }
        let (kind, mut props) = self.plain(look.row)?;
        props.retain(|(key, _)| !self.names.corners.contains_key(key));
        if first {
            props.extend(self.corners(look.ends[0], Corner::Top));
        }
        if last {
            props.extend(self.corners(look.ends[1], Corner::Bottom));
        }
        let id = format!("phoecord.message.{}", offer.entry);
        props.push((self.names.a11y_id, Value::Str(id.into())));
        let label = Value::Str(offer.label.clone().into());
        props.extend(self.names.a11y_label.map(|key| (key, label)));
        Some(self.make(kind, props, kids))
    }

    /// Our group with a row for each offer, and the rows.
    fn group(
        &mut self,
        look: &Look,
        offers: &[Offer],
        pictures: &[&str],
    ) -> Option<(i32, Vec<i32>)> {
        let (mut kids, mut rows) = (Vec::new(), Vec::new());
        for (at, (offer, picture)) in offers.iter().zip(pictures).enumerate() {
            if at > 0
                && let Some(line) = look.line
            {
                kids.push(self.copy(line, "", "")?);
            }
            let ends = [at == 0, at + 1 == offers.len()];
            let row = self.row(look, offer, picture, ends)?;
            kids.push(row);
            rows.push(row);
        }
        let (kind, props) = self.plain(look.group)?;
        Some((self.make(kind, props, kids), rows))
    }
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
