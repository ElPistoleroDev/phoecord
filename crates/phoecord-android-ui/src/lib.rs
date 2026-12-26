//! Phase 5, 5.4.1. PhoeCord's row in Discord's settings on Android and the page behind it, with a
//! switch for each plugin.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! Phoenix's Rust draws by batches of operations on numbered views ([`ops`]), and Java sends back
//! what happens to them. [`Screens::on_ops`] puts our row into the batch that draws the list of
//! settings, [`Screens::on_dispatch`] takes the events of our views out before Rust sees them,
//! and [`Screens::run`] gives the batches that open, change and close the page.
//!
//! Nothing here knows about JNI or threads of Android, so all of it is tested on a desktop.
//!
//! **What Rust believes.** It never learns of our views, so its lists of children lack them.
//! While our row stands in its list, or our page on its navigator, each change it makes to that
//! list is written anew with ours in it. When Rust goes to another page by itself, ours closes.
//!
//! **When in doubt, nothing is drawn**: a batch we cannot read, a table of names that does not
//! fit, Settings laid out another way. One line for the log says which.

mod keys;
mod look;
mod ops;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::thread::ThreadId;

use keys::Keys;
use look::{Built, Drawn, Header, Look, Mark, Palette, build};
use memchr::memmem;
use ops::{Op, Value};

/// Our views are numbered from here. Rust counts its own up from the bottom.
const FIRST_ID: i32 = 0x5000_0000;
/// The row every list of settings has: how we know the list.
const LOGOUT: &str = "settings.row.logout";
const NAVIGATOR: &str = "navigator";
/// Navigators remembered of one guest.
const MAX_NAVIGATORS: usize = 16;
/// The head of a `nativeDispatch` batch: a 4 and nothing else.
const BATCH: [u8; 16] = [4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// A plugin as the page shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Plugin {
    pub id: String,
    pub name: String,
    pub description: String,
    pub on: bool,
}

/// What a press on one of our views asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Open,
    Close,
    Switch { id: String, on: bool },
}

/// What is left of a `nativeDispatch` array.
#[derive(Debug, PartialEq)]
pub enum Rest {
    /// All of it.
    Same,
    /// This.
    Changed(Vec<u8>),
    /// Nothing: Rust need not be called.
    Nothing,
}

/// Each guest (one running Phoenix, by its `nativeDispatch` handle) with what it shows.
#[derive(Default)]
pub struct Screens {
    keys: Option<Keys>,
    guests: HashMap<i64, Guest>,
    /// One whose handle is not known yet: batches may come before its first dispatch.
    early: Guest,
    log: Log,
}

/// Lines for the log, each once.
#[derive(Default)]
struct Log {
    said: HashSet<String>,
    lines: Vec<String>,
}

impl Log {
    fn say(&mut self, line: String) {
        if self.said.insert(line.clone()) {
            self.lines.push(line);
        }
    }
}

#[derive(Default)]
struct Guest {
    /// The one its events come on.
    thread: Option<ThreadId>,
    /// Rust's own pages on each navigator; `None` when we have not seen them all come.
    navigators: BTreeMap<i32, Option<Vec<i32>>>,
    entry: Option<Entry>,
    /// Only while there is an entry.
    page: Option<Page>,
    jobs: VecDeque<Job>,
    /// How many numbers from [`FIRST_ID`] on are used.
    used: i32,
    /// Something was not understood: no new row, no page.
    off: bool,
}

/// Our row in the list of settings.
struct Entry {
    list: i32,
    /// The list without us, as Rust knows it.
    rust: Vec<i32>,
    /// The search box, which stays first.
    search: Option<i32>,
    built: Built,
    navigator: i32,
    header: Header,
    palette: Palette,
}

struct Page {
    navigator: i32,
    built: Built,
    /// Each plugin's id and the state its switch shows.
    rows: Vec<(String, bool)>,
}

/// A batch with some places changed and the rest as it stands.
struct Splice<'a> {
    batch: &'a [u8],
    done: usize,
    out: Vec<u8>,
}

impl Splice<'_> {
    /// `ops` in place of the bytes `from..to`; calls come in the batch's order.
    fn put(&mut self, from: usize, to: usize, ops: &[Op<'_>]) {
        self.out.extend_from_slice(&self.batch[self.done..from]);
        for op in ops {
            ops::put(&mut self.out, op);
        }
        self.done = to;
    }

    /// `None`: nothing was put.
    fn finish(mut self) -> Option<Vec<u8>> {
        if self.out.is_empty() {
            return None;
        }
        self.out.extend_from_slice(&self.batch[self.done..]);
        Some(self.out)
    }
}

impl Screens {
    /// The app's table of view properties and events, the number of each being its place. Until
    /// it is given nothing is drawn.
    pub fn set_names(&mut self, table: &[String]) -> Result<(), String> {
        self.keys = Some(Keys::from_table(table)?);
        Ok(())
    }

    /// Every name [`Screens::set_names`] looks for.
    pub fn wanted_names() -> impl Iterator<Item = &'static str> {
        Keys::names()
    }

    /// Lines for the log since the last call.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log.lines)
    }

    /// `None`: a guest whose handle nobody knows yet.
    fn guest(&mut self, guest: Option<i64>) -> &mut Guest {
        match guest {
            None => &mut self.early,
            Some(id) => self
                .guests
                .entry(id)
                .or_insert_with(|| std::mem::take(&mut self.early)),
        }
    }

    /// A batch of operations from Rust, on the thread Rust sends it on: the batch to send
    /// instead, or `None` to send it as it came.
    pub fn on_ops(&mut self, guest: Option<i64>, batch: &[u8]) -> Option<Vec<u8>> {
        // Not `self.guest`: the names and the log are needed beside it.
        self.guest(guest);
        let g = match guest {
            None => &mut self.early,
            Some(id) => self.guests.get_mut(&id)?,
        };
        let (keys, log) = (self.keys.as_ref(), &mut self.log);
        let ours = g.entry.is_some() || g.page.is_some();
        let settings = keys.filter(|_| memmem::find(batch, LOGOUT.as_bytes()).is_some());
        let navigator = memmem::find(batch, NAVIGATOR.as_bytes()).is_some()
            || (g.navigators.keys()).any(|&id| ops::may_change_children(batch, id));
        // Most batches end here, unread.
        if !ours && settings.is_none() && !navigator {
            return None;
        }
        if ours && g.thread != Some(std::thread::current().id()) {
            // Ours could cross with it on the way to Java.
            log.say("settings page: Discord draws from a second thread, no page any more".into());
            g.off = true;
        }
        let Some(ops) = ops::decode(batch) else {
            log.say("settings page: a batch of drawing operations cannot be read".into());
            // What it did to the lists we follow is not known. The way back from our page is kept.
            let under = g.page.as_ref().map(|page| page.navigator);
            for (id, pages) in &mut g.navigators {
                if Some(*id) != under {
                    *pages = None;
                }
            }
            g.off |= ours || settings.is_some();
            return None;
        };
        let mut fresh = Vec::new();
        let mut dead = Vec::new();
        if let Some(keys) = settings
            && let Some((entry, creates)) = g.find(keys, &ops, log)
        {
            dead.extend(
                g.entry
                    .take()
                    .map(|old| old.built.ids)
                    .into_iter()
                    .flatten(),
            );
            g.entry = Some(entry);
            fresh = creates;
        }
        g.rewrite(keys, batch, &ops, fresh, dead, log)
    }

    /// What Java passes to `nativeDispatch` for `guest`, on the guest's own thread. The jobs of
    /// the events taken out wait for [`Screens::next_job`].
    pub fn on_dispatch(&mut self, guest: i64, frame: &[u8]) -> Rest {
        self.guest(Some(guest));
        let Some(g) = self.guests.get_mut(&guest) else {
            return Rest::Same;
        };
        g.thread = Some(std::thread::current().id());
        let Some(keys) = &self.keys else {
            return Rest::Same;
        };
        if g.entry.is_none() && g.page.is_none() {
            return Rest::Same;
        }
        let Some(records) = frame.strip_prefix(&BATCH) else {
            // An event may come alone too.
            return if g.take_event(keys, frame) {
                Rest::Nothing
            } else {
                Rest::Same
            };
        };
        let mut kept = BATCH.to_vec();
        let (mut rest, mut taken) = (records, false);
        while !rest.is_empty() {
            let len = rest.first_chunk().map(|n| u32::from_le_bytes(*n) as usize);
            let end = len.and_then(|n| n.checked_add(4));
            let Some((record, after)) = end.and_then(|end| rest.split_at_checked(end)) else {
                // The jobs of a batch that breaks off are not wanted either.
                g.jobs.clear();
                return Rest::Same;
            };
            if g.take_event(keys, &record[4..]) {
                taken = true;
            } else {
                kept.extend_from_slice(record);
            }
            rest = after;
        }
        match (taken, kept.len() > BATCH.len()) {
            (false, _) => Rest::Same,
            (true, true) => Rest::Changed(kept),
            (true, false) => Rest::Nothing,
        }
    }

    /// The next job of `guest`, taken out.
    pub fn next_job(&mut self, guest: i64) -> Option<Job> {
        self.guests.get_mut(&guest)?.jobs.pop_front()
    }

    pub fn has_job(&self, guest: i64) -> bool {
        self.guests.get(&guest).is_some_and(|g| !g.jobs.is_empty())
    }

    /// The batch that does `job`, with the plugins as they are now. It has to be sent before Rust
    /// sends another; when it cannot be, [`Screens::failed`] has to know.
    pub fn run(&mut self, guest: i64, job: &Job, plugins: &[Plugin]) -> Option<Vec<u8>> {
        let (keys, g) = (self.keys.as_ref()?, self.guests.get_mut(&guest)?);
        let mut ops = Vec::new();
        match job {
            Job::Open => g.open(keys, plugins, &mut ops, &mut self.log),
            Job::Close => {
                if let Some(page) = g
                    .page
                    .take_if(|p| g.navigators.get(&p.navigator).is_some_and(Option::is_some))
                {
                    ops.extend(g.back_to_rust(keys, &page));
                    ops.push(Op::Delete {
                        ids: page.built.ids,
                    });
                }
            }
            Job::Switch { .. } if g.off => {}
            Job::Switch { .. } => g.show(keys, plugins, &mut ops),
        }
        (!ops.is_empty()).then(|| ops::encode(&ops))
    }

    /// The last batch of [`Screens::run`] did not reach Java: what is on the screen is not known.
    pub fn failed(&mut self, guest: i64) {
        if let Some(g) = self.guests.get_mut(&guest) {
            g.page = None;
            g.jobs.clear();
            g.off = true;
        }
        self.log
            .say("settings page: Java did not take our drawing, no page any more".into());
    }

    /// The guest is destroyed, and its number may be given to another.
    pub fn closed(&mut self, guest: i64) {
        self.guests.remove(&guest);
    }
}

/// `00 00 00 00 01 01`, the view, the event, and what it says.
fn view_event(frame: &[u8]) -> Option<(i32, u16, Value<'_>)> {
    let [0, _, _, _, 1, 1, rest @ ..] = frame else {
        return None;
    };
    let (view, rest) = rest.split_first_chunk()?;
    let (event, payload) = rest.split_first_chunk()?;
    let payload = ops::value(payload).unwrap_or(Value::Null);
    Some((
        i32::from_le_bytes(*view),
        u16::from_le_bytes(*event),
        payload,
    ))
}

/// Follows Rust's own changes of its navigators.
fn follow(navigators: &mut BTreeMap<i32, Option<Vec<i32>>>, op: &Op<'_>) {
    match op {
        Op::Create { id, kind, .. } if *kind == NAVIGATOR => {
            navigators.insert(*id, Some(Vec::new()));
            // Those that went away in batches nobody read. The first is the app's own.
            if navigators.len() > MAX_NAVIGATORS
                && let Some(old) = navigators.keys().nth(1).copied()
            {
                navigators.remove(&old);
            }
        }
        Op::Children { id, ids } => {
            if let Some(pages) = navigators.get_mut(id) {
                *pages = Some(ids.clone());
            }
        }
        Op::ChildEdits { id, edits } => {
            if let Some(pages) = navigators.get_mut(id) {
                *pages = pages.as_ref().and_then(|old| ops::edited(old, edits));
            }
        }
        Op::Delete { ids } => navigators.retain(|id, _| !ids.contains(id)),
        _ => {}
    }
}

fn index_op(keys: &Keys, navigator: i32, index: usize) -> Op<'static> {
    Op::Update {
        id: navigator,
        props: vec![(
            keys.index,
            Value::I32(i32::try_from(index).unwrap_or(i32::MAX)),
        )],
    }
}

type Ranged<'a> = (std::ops::Range<usize>, Op<'a>);

impl Guest {
    fn pages(&self, navigator: i32) -> Option<&Vec<i32>> {
        self.navigators.get(&navigator)?.as_ref()
    }

    fn build(&mut self, node: look::Node, ops: &mut Vec<Op<'static>>) -> Built {
        let mut next = FIRST_ID.saturating_add(self.used);
        let built = build(node, &mut next, ops);
        self.used = next - FIRST_ID;
        built
    }

    /// The list of settings this batch draws, with a row for it and the operations that make the
    /// row. `None`: there is none, or nothing may be drawn on it.
    fn find(
        &mut self,
        keys: &Keys,
        ops: &[Ranged<'_>],
        log: &mut Log,
    ) -> Option<(Entry, Vec<Op<'static>>)> {
        let drawn = Drawn::new(ops.iter().map(|(_, op)| op));
        let logout = *drawn.creates.keys().find(|id| {
            let name = drawn.prop(**id, keys.a11y_id);
            name.and_then(Value::str) == Some(LOGOUT)
        })?;
        let mut no = |why: String| {
            log.say(format!("settings page: {why}, no PhoeCord in Settings"));
            None
        };
        if self.off {
            return no("something was not understood before".into());
        }
        if self.thread != Some(std::thread::current().id()) {
            return no("Settings are not drawn on the thread the events come on".into());
        }
        if drawn.creates.keys().any(|id| *id >= FIRST_ID) {
            return no("Discord uses our numbers".into());
        }
        if let Some(name) = keys.misfit(ops.iter().map(|(_, op)| op)) {
            return no(format!("the property {name} holds something else"));
        }
        // The row stands in a group, the group in a section, the section in the list.
        let above = |id: i32| drawn.parents.get(&id).copied();
        let list = above(logout).and_then(above).and_then(above);
        let list = list.filter(|list| drawn.creates.contains_key(list));
        let Some((list, rust)) = list.and_then(|l| Some((l, drawn.kids.get(&l)?.clone()))) else {
            return no("the list of settings is laid out another way".into());
        };
        // Only part of such a list is drawn, and its rows go by number.
        if drawn.prop(list, keys.first).is_some() {
            return no("the list of settings is a virtual one".into());
        }

        let mut navigators = self.navigators.clone();
        for (_, op) in ops {
            follow(&mut navigators, op);
        }
        let mut navigator = None;
        let mut at = Some(list);
        // No tree is this high; the limit is for a batch that says otherwise.
        for _ in 0..64 {
            let Some(id) = at else { break };
            if navigators.contains_key(&id) {
                navigator = Some(id);
                break;
            }
            let is_page = [keys.presentation, keys.uikit_push]
                .iter()
                .any(|key| drawn.prop(id, *key).is_some());
            at = above(id);
            if is_page {
                navigator = at;
                break;
            }
        }
        // A list drawn anew may come without its navigator.
        let old = self.entry.as_ref();
        let Some(navigator) = navigator.or(old.map(|e| e.navigator)) else {
            return no("Settings are on no navigator we know".into());
        };
        if let std::collections::btree_map::Entry::Vacant(unseen) = navigators.entry(navigator) {
            // Made before we were here: all its pages are in this batch, or they are not known.
            let pages = drawn.kids.get(&navigator).cloned();
            unseen.insert(pages.clone());
            self.navigators.insert(navigator, pages);
        }
        if navigators.get(&navigator).is_none_or(Option::is_none) {
            return no("the pages under Settings are not known".into());
        }
        let header = drawn
            .header(keys, list)
            .or_else(|| old.map(|e| e.header.clone()))
            .unwrap_or_default();
        let palette = drawn.palette(keys, list, logout);
        let search = rust.first().copied();
        let search = search.filter(|id| drawn.creates.get(id).is_some_and(|c| c.0 == "stack"));

        let mut creates = Vec::new();
        let look = Look { k: keys, palette };
        let built = self.build(look.entry(), &mut creates);
        log.say("settings page: PhoeCord is in Settings".into());
        let entry = Entry {
            list,
            rust,
            search,
            built,
            navigator,
            header,
            palette,
        };
        Some((entry, creates))
    }

    /// The batch with our views where they belong. `fresh`: the operations that make a new row,
    /// before the list gets it. `dead`: views of ours to delete.
    fn rewrite(
        &mut self,
        keys: Option<&Keys>,
        batch: &[u8],
        ops: &[Ranged<'_>],
        mut fresh: Vec<Op<'static>>,
        mut dead: Vec<i32>,
        log: &mut Log,
    ) -> Option<Vec<u8>> {
        let mut splice = Splice {
            batch,
            done: 0,
            out: Vec::new(),
        };
        for (range, op) in ops {
            let page_on = self.page.as_ref().map(|page| page.navigator);
            match op {
                Op::Children { id, .. } | Op::ChildEdits { id, .. }
                    if self.entry.as_ref().is_some_and(|e| e.list == *id) =>
                {
                    self.list_changed(op, range, &mut fresh, &mut splice, log);
                }
                Op::Children { id, .. } | Op::ChildEdits { id, .. } if page_on == Some(*id) => {
                    let before = self.pages(*id).cloned();
                    follow(&mut self.navigators, op);
                    let now = self.pages(*id).cloned();
                    let same = now == before;
                    let Some(mut ids) = now else {
                        log.say("settings page: the pages under ours are not known".into());
                        self.off = true;
                        continue;
                    };
                    if let Some(page) = self.page.take_if(|_| !same) {
                        dead.extend(page.built.ids);
                    }
                    ids.extend(self.page.as_ref().map(|page| page.built.root));
                    splice.put(range.start, range.end, &[Op::Children { id: *id, ids }]);
                    continue;
                }
                Op::Update { id, props } if page_on == Some(*id) => {
                    let index = keys.and_then(|k| ops::find(props, k.index)?.int());
                    let count = self.pages(*id).map_or(0, Vec::len);
                    if let (Some(index), Some(keys)) = (index, keys) {
                        if usize::try_from(index).is_ok_and(|i| i + 1 == count) {
                            // Rust says again where it is; we are one further.
                            splice.put(range.end, range.end, &[index_op(keys, *id, count)]);
                        } else if let Some(page) = self.page.take() {
                            splice.put(range.start, range.start, &self.back_to_rust(keys, &page));
                            dead.extend(page.built.ids);
                        }
                    }
                }
                Op::Delete { ids } => {
                    let entry = self.entry.take_if(|e| ids.contains(&e.list));
                    let page = self.page.take_if(|p| ids.contains(&p.navigator));
                    let gone = entry.map(|e| e.built).into_iter();
                    let gone = gone.chain(page.map(|p| p.built));
                    let gone: Vec<i32> = gone.flat_map(|built| built.ids).collect();
                    if !gone.is_empty() {
                        let ids = ids.iter().copied().chain(gone).collect();
                        splice.put(range.start, range.end, &[Op::Delete { ids }]);
                    }
                }
                _ => {}
            }
            follow(&mut self.navigators, op);
        }
        let end = batch.len();
        // Without Settings there is nothing our page belongs to.
        if let (Some(keys), None) = (keys, &self.entry)
            && let Some(page) = self.page.take()
        {
            splice.put(end, end, &self.back_to_rust(keys, &page));
            dead.extend(page.built.ids);
        }
        if !dead.is_empty() {
            splice.put(end, end, &[Op::Delete { ids: dead }]);
        }
        splice.finish()
    }

    fn list_changed(
        &mut self,
        op: &Op<'_>,
        range: &std::ops::Range<usize>,
        fresh: &mut Vec<Op<'static>>,
        splice: &mut Splice<'_>,
        log: &mut Log,
    ) {
        let Some(entry) = &mut self.entry else { return };
        let ids = match op {
            Op::Children { ids, .. } => Some(ids.clone()),
            Op::ChildEdits { edits, .. } => ops::edited(&entry.rust, edits),
            _ => None,
        };
        let Some(mut ids) = ids else {
            log.say("settings page: a change of the list of settings does not fit it".into());
            self.off = true;
            return;
        };
        entry.rust.clone_from(&ids);
        let at = usize::from(entry.search.is_some() && ids.first().copied() == entry.search);
        ids.insert(at, entry.built.root);
        let mut put = std::mem::take(fresh);
        put.push(Op::Children {
            id: entry.list,
            ids,
        });
        splice.put(range.start, range.end, &put);
    }

    /// Takes the page off its navigator. Its views are still there afterwards.
    fn back_to_rust(&self, keys: &Keys, page: &Page) -> Vec<Op<'static>> {
        let id = page.navigator;
        let Some(ids) = self.pages(id).cloned() else {
            return Vec::new();
        };
        let index = ids.len().saturating_sub(1);
        vec![Op::Children { id, ids }, index_op(keys, id, index)]
    }

    /// Whether `frame` is an event of a view of ours, which Rust must not see.
    fn take_event(&mut self, keys: &Keys, frame: &[u8]) -> bool {
        let Some((view, event, payload)) = view_event(frame) else {
            return false;
        };
        if view >= FIRST_ID {
            if event == keys.press {
                let job = self.pressed(view);
                self.jobs.extend(job);
            }
            return true;
        }
        let on = self.page.as_ref().map(|page| page.navigator);
        if on != Some(view) || event != keys.navigate {
            return false;
        }
        // The user went back by a gesture. Our page is one behind Rust's last.
        let count = self.pages(view).map_or(0, Vec::len);
        let index = payload.field(keys.index).and_then(Value::int);
        let index = index.and_then(|i| usize::try_from(i).ok());
        let index = index.unwrap_or(count.saturating_sub(1));
        if index < count {
            self.jobs.push_back(Job::Close);
        }
        // Further back than one page: that part is Rust's.
        index + 1 >= count
    }

    fn pressed(&self, view: i32) -> Option<Job> {
        let built = [
            self.entry.as_ref().map(|e| &e.built),
            self.page.as_ref().map(|p| &p.built),
        ];
        let mark = built.into_iter().flatten().find_map(|b| b.mark_of(view))?;
        Some(match mark {
            Mark::Entry => Job::Open,
            Mark::Back => Job::Close,
            Mark::Row(at) | Mark::Track(at) | Mark::Knob(at) => {
                let (id, on) = self.page.as_ref()?.rows.get(at)?;
                Job::Switch {
                    id: id.clone(),
                    on: !on,
                }
            }
        })
    }

    fn open(&mut self, keys: &Keys, plugins: &[Plugin], ops: &mut Vec<Op<'static>>, log: &mut Log) {
        if self.off || self.page.is_some() {
            return;
        }
        let Some(entry) = &self.entry else { return };
        let navigator = entry.navigator;
        let Some(mut ids) = self.pages(navigator).cloned() else {
            log.say("settings page: the pages under Settings are not known any more".into());
            return;
        };
        let look = Look {
            k: keys,
            palette: entry.palette,
        };
        let node = look.page(&entry.header, plugins);
        let built = self.build(node, ops);
        let index = ids.len();
        ids.push(built.root);
        ops.push(Op::Children { id: navigator, ids });
        ops.push(index_op(keys, navigator, index));
        self.page = Some(Page {
            navigator,
            built,
            rows: plugins.iter().map(|p| (p.id.clone(), p.on)).collect(),
        });
    }

    /// Moves the switches that are not where `plugins` says.
    fn show(&mut self, keys: &Keys, plugins: &[Plugin], ops: &mut Vec<Op<'static>>) {
        let (Some(entry), Some(page)) = (&self.entry, &mut self.page) else {
            return;
        };
        let look = Look {
            k: keys,
            palette: entry.palette,
        };
        for (at, (id, shown)) in page.rows.iter_mut().enumerate() {
            let Some(plugin) = plugins.iter().find(|p| p.id == *id && p.on != *shown) else {
                continue;
            };
            *shown = plugin.on;
            let parts = [
                (Mark::Row(at), look.checked(plugin.on)),
                (Mark::Track(at), look.track(plugin.on)),
                (Mark::Knob(at), look.knob(plugin.on)),
            ];
            for (mark, props) in parts {
                let id = page.built.id_of(mark);
                ops.extend(id.map(|id| Op::Update { id, props }));
            }
        }
    }
}

#[cfg(test)]
mod tests;
