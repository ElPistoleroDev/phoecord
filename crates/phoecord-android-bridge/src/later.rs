//! Requests and pages of the client's that wait for a plugin which has to ask Discord first
//! (5.4.2): `docs/phase-5/ai/android-plugins.md`, "Answered later".
//!
//! An item is put away on Discord's thread, its plugins run on the thread that may wait
//! ([`Bridge::run_held`]), and [`Bridge::take_ready`] says how it goes on. Whatever happens, each
//! item leaves this list once: as its plugins want it, unchanged when its time is up, or not at
//! all when its guest is gone.
//!
//! The lock is a leaf: nothing else is locked or called with it.

use crate::asks::MARGIN;
use crate::guests::Asked;
use crate::request::{self, Went};
use crate::wire::{Frame, HEADER};
use crate::{Bridge, Invoke};
use phoecord_core::{Val, route::query_pairs};
use phoecord_transport::{Effects, account};
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

/// How long the client's request or page is held at most, the wait in the queue included.
pub const LIMIT: Duration = Duration::from_secs(10);
/// Items of one guest held at once.
const MAX_HELD: usize = 16;
/// The biggest page held.
const MAX_PAGE: usize = 8 << 20;
/// Gateway events remembered for one page.
const MAX_SEEN: usize = 1000;
/// Messages on a page when the client names no number (Discord's default).
const DEFAULT_LIMIT: usize = 50;
/// The flag of a message only the user sees.
const EPHEMERAL: i64 = 64;

#[derive(Default)]
pub struct Later(Mutex<State>);

#[derive(Default)]
struct State {
    /// Whether a thread runs what is held.
    on: bool,
    limit: Option<Duration>,
    /// The number of the next item.
    key: u64,
    /// In the order they came.
    items: VecDeque<Item>,
    /// Events for a guest that came of requests Java did not take.
    failed: Vec<(i64, Vec<u8>)>,
    /// How many went on unchanged because their time was up.
    late: usize,
}

struct Item {
    key: u64,
    guest: i64,
    /// Rust's number of the request.
    id: u32,
    since: Instant,
    until: Instant,
    what: What,
    step: Step,
    /// Ends with the item, for the plugins that still run on it.
    alive: Arc<()>,
}

enum What {
    /// The frame of `Networking.request`.
    Request(Vec<u8>),
    Page(Page),
}

struct Page {
    /// The `@http` event.
    record: Vec<u8>,
    /// Later events with the same number.
    more: Vec<Vec<u8>>,
    asked: Asked,
    status: u16,
    /// Of whose messages it is.
    channel: Option<u64>,
    /// What the client got of that channel meanwhile.
    seen: Vec<Val>,
}

enum Step {
    Waiting,
    Running,
    /// `None`: it goes on as it came.
    Done(Option<Box<Outcome>>),
}

/// What the plugins made of an item.
enum Outcome {
    Request(Went),
    Page {
        /// The new body, if they changed it.
        body: Option<Val>,
        effects: Effects,
    },
}

enum Work {
    Request(Vec<u8>),
    Page(Vec<u8>, Asked, u16),
}

/// What of a guest's held items can go on.
#[derive(Debug, Default, PartialEq)]
pub struct Ready {
    /// Host events for Rust, in order; none may be lost.
    pub events: Vec<Vec<u8>>,
    /// Requests are there for [`Bridge::take_ask`].
    pub requests: bool,
}

impl Later {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether one more item of `guest` can be held.
    pub fn has_room(&self, guest: i64) -> bool {
        let state = self.lock();
        state.on && state.items.iter().filter(|i| i.guest == guest).count() < MAX_HELD
    }

    fn hold(&self, guest: i64, id: u32, what: What) {
        let mut state = self.lock();
        let since = Instant::now();
        let item = Item {
            key: state.key,
            guest,
            id,
            since,
            until: since + state.limit.unwrap_or(LIMIT),
            what,
            step: Step::Waiting,
            alive: Arc::default(),
        };
        state.key += 1;
        state.items.push_back(item);
    }

    pub fn hold_request(&self, guest: i64, id: u32, frame: &[u8]) {
        self.hold(guest, id, What::Request(frame.to_vec()));
    }

    /// Whether a page this long can be held.
    pub fn is_page(record: &[u8]) -> bool {
        record.len() <= MAX_PAGE
    }

    pub fn hold_page(&self, guest: i64, id: u32, record: &[u8], asked: Asked, status: u16) {
        let page = Page {
            record: record.to_vec(),
            more: Vec::new(),
            channel: account::place_of_route(&asked.route).0,
            asked,
            status,
            seen: Vec::new(),
        };
        self.hold(guest, id, What::Page(page));
    }

    /// Puts `record` behind the held page with its number; `false`: there is none.
    pub fn follows(&self, guest: i64, id: u32, record: &[u8]) -> bool {
        let mut state = self.lock();
        let mut items = state.items.iter_mut();
        let page = items.find_map(|item| match &mut item.what {
            What::Page(page) if (item.guest, item.id) == (guest, id) => Some(page),
            _ => None,
        });
        page.map(|page| page.more.push(record.to_vec())).is_some()
    }

    /// The client gets `payload`: held pages of its channel have to know.
    pub fn note(&self, guest: i64, payload: &Val) {
        let mut state = self.lock();
        if state.items.is_empty() {
            return;
        }
        let messages = [
            "MESSAGE_CREATE",
            "MESSAGE_UPDATE",
            "MESSAGE_DELETE",
            "MESSAGE_DELETE_BULK",
        ];
        if !(payload.str_at(&["t"])).is_some_and(|name| messages.contains(&name)) {
            return;
        }
        let Some(channel) = payload.id_at(&["d", "channel_id"]) else {
            return;
        };
        for item in state.items.iter_mut().filter(|i| i.guest == guest) {
            if let What::Page(page) = &mut item.what
                && page.channel == Some(channel)
                && page.seen.len() < MAX_SEEN
            {
                page.seen.push(payload.clone());
            }
        }
    }

    /// Rust makes a new request with this number: it waits for the old one no more.
    pub fn given_up(&self, guest: i64, id: u32) {
        let mut state = self.lock();
        state.items.retain(|i| (i.guest, i.id) != (guest, id));
    }

    pub fn closed(&self, guest: i64) {
        let mut state = self.lock();
        state.items.retain(|i| i.guest != guest);
        state.failed.retain(|(g, _)| *g != guest);
    }

    /// An event for `guest` that came of nothing held here.
    pub fn failed(&self, guest: i64, event: Vec<u8>) {
        self.lock().failed.push((guest, event));
    }

    /// Since when the oldest item waits for its plugins.
    pub fn waits_since(&self) -> Option<Instant> {
        let state = self.lock();
        let mut items = state.items.iter();
        items
            .find(|i| matches!(i.step, Step::Waiting))
            .map(|i| i.since)
    }

    /// When the time of an item is up.
    pub fn next_limit(&self) -> Option<Instant> {
        let state = self.lock();
        let open = state.items.iter();
        let open = open.filter(|i| !matches!(i.step, Step::Done(_)));
        open.map(|i| i.until).min()
    }

    /// Lets go of the items whose time is up at `now`.
    pub fn expire(&self, now: Instant) {
        let mut state = self.lock();
        let mut late = 0;
        for item in &mut state.items {
            if item.until <= now && !matches!(item.step, Step::Done(_)) {
                item.step = Step::Done(None);
                late += 1;
            }
        }
        state.late += late;
    }

    /// The next item for the thread that may wait: its key, guest, time limit and life.
    fn start(&self) -> Option<(u64, i64, Instant, Weak<()>, Work)> {
        let mut state = self.lock();
        let mut items = state.items.iter_mut();
        let item = items.find(|i| matches!(i.step, Step::Waiting))?;
        item.step = Step::Running;
        let work = match &item.what {
            What::Request(frame) => Work::Request(frame.clone()),
            What::Page(page) => Work::Page(page.record.clone(), page.asked.clone(), page.status),
        };
        let alive = Arc::downgrade(&item.alive);
        Some((item.key, item.guest, item.until, alive, work))
    }

    /// The plugins are done with item `key`. Too late, it is gone or let go already.
    fn finish(&self, key: u64, outcome: Option<Outcome>) {
        let mut state = self.lock();
        let item = state.items.iter_mut().find(|i| i.key == key);
        if let Some(item) = item.filter(|i| matches!(i.step, Step::Running)) {
            item.step = Step::Done(outcome.map(Box::new));
        }
    }

    /// The guests something can go on for.
    pub fn ready(&self) -> Vec<i64> {
        let state = self.lock();
        let done = state.items.iter();
        let done = done.filter(|i| matches!(i.step, Step::Done(_)));
        let failed = state.failed.iter().map(|(guest, _)| *guest);
        done.map(|i| i.guest).chain(failed).collect()
    }

    fn take_done(&self, guest: i64) -> Vec<Item> {
        let mut state = self.lock();
        let (done, open) = std::mem::take(&mut state.items)
            .into_iter()
            .partition(|i: &Item| i.guest == guest && matches!(i.step, Step::Done(_)));
        state.items = open;
        let done: VecDeque<Item> = done;
        done.into()
    }

    fn take_failed(&self, guest: i64) -> Vec<Vec<u8>> {
        let mut state = self.lock();
        let (own, others) = std::mem::take(&mut state.failed)
            .into_iter()
            .partition(|(g, _)| *g == guest);
        state.failed = others;
        let own: Vec<(i64, Vec<u8>)> = own;
        own.into_iter().map(|(_, event)| event).collect()
    }
}

impl Page {
    /// The page as Rust gets it now, and the gateway events to repeat behind it.
    fn go_on(&mut self, body: Option<Val>) -> (Vec<u8>, Vec<Val>) {
        let is = |event: &Val, name| event.str_at(&["t"]) == Some(name);
        let (created, repeated): (Vec<Val>, Vec<Val>) = std::mem::take(&mut self.seen)
            .into_iter()
            .partition(|event| is(event, "MESSAGE_CREATE"));
        let query = self.asked.query.as_deref().map(query_pairs);
        let query = query.unwrap_or_default();
        let given = |key: &str| query.iter().find(|(k, _)| k == key).map(|(_, v)| v);
        let newest = ["before", "after", "around"]
            .iter()
            .all(|key| given(key).is_none());
        let limit = given("limit").and_then(|n| n.parse().ok());

        let as_it_came = |record: &[u8]| {
            let frame = Frame::parse(record)?;
            serde_json::from_slice::<Val>(frame.body).ok()
        };
        let changed = if newest && !created.is_empty() {
            let page = body.or_else(|| as_it_came(&self.record));
            page.map(|mut page| {
                add(&mut page, &created, limit.unwrap_or(DEFAULT_LIMIT));
                page
            })
        } else {
            body
        };
        let record = changed.and_then(|page| {
            let args = Frame::parse(&self.record)?.args.len();
            let body = serde_json::to_vec(&page).ok()?;
            Some([&self.record[..HEADER + args], &body].concat())
        });
        let record = record.unwrap_or_else(|| std::mem::take(&mut self.record));
        (record, repeated)
    }
}

/// Puts messages that came meanwhile on the newest page, which has the newest first.
fn add(page: &mut Val, created: &[Val], limit: usize) {
    let Some(page) = page.as_list_mut() else {
        return;
    };
    let most = limit.max(page.len());
    for message in created.iter().filter_map(|event| event.get("d")) {
        let Some(id) = message.id_at(&["id"]) else {
            continue;
        };
        let flags = message.get("flags").and_then(Val::as_i64).unwrap_or(0);
        let known = page.iter().any(|m| m.id_at(&["id"]) == Some(id));
        if known || flags & EPHEMERAL != 0 {
            continue;
        }
        let older = page.iter().position(|m| m.id_at(&["id"]) < Some(id));
        page.insert(older.unwrap_or(page.len()), message.clone());
    }
    page.truncate(most);
}

impl Bridge {
    /// From now on requests and pages are held where a plugin has to wait: a thread runs
    /// [`Bridge::run_held`] and [`Bridge::fire_timers`].
    pub fn may_hold(&self) {
        self.later.lock().on = true;
    }

    /// With another time limit.
    #[cfg(test)]
    pub fn hold_for(&self, limit: Duration) {
        self.later.lock().limit = Some(limit);
    }

    /// Runs the plugins on the next held item, on the thread that has called
    /// [`waits_here`](crate::waits_here); it takes as long as Discord's answers do. The guest that
    /// has something to take afterwards; `None`: nothing is held.
    pub fn run_held(&self) -> Option<i64> {
        let (key, guest, until, alive, work) = self.later.start()?;
        self.asks.event_ends(until - MARGIN, Some(alive));
        let outcome = catch_unwind(AssertUnwindSafe(|| match work {
            Work::Request(frame) => request::run_held(self, &frame).map(Outcome::Request),
            Work::Page(record, asked, status) => {
                let mut body: Val = serde_json::from_slice(Frame::parse(&record)?.body).ok()?;
                let (changed, effects) = request::run_answer(self, &asked, status, &mut body);
                let body = changed.then_some(body);
                Some(Outcome::Page { body, effects })
            }
        }));
        self.later.finish(key, outcome.unwrap_or(None));
        Some(guest)
    }

    /// The held items of `guest` that can go on, each once. What plugins queued before is in
    /// [`Bridge::take_events`] and goes first. The caller keeps other calls of the bridge's away
    /// until it has put this away: gateway events that pass a page are remembered up to here.
    pub fn take_ready(&self, guest: i64) -> Ready {
        let mut ready = Ready::default();
        for item in self.later.take_done(guest) {
            let Step::Done(outcome) = item.step else {
                continue;
            };
            match (item.what, outcome.map(|outcome| *outcome)) {
                (What::Request(_), Some(Outcome::Request(went)))
                    if matches!(went.invoke, Invoke::Answer { .. }) =>
                {
                    self.guests.request(guest, item.id, went.account, None);
                    self.say(guest, went.effects, &mut ready.events);
                    if went.command {
                        self.follow_config();
                    }
                    if let Invoke::Answer { event } = went.invoke {
                        ready.events.push(event);
                    }
                }
                (What::Request(mut frame), outcome) => {
                    let (mut account, mut asked) = (None, None);
                    if let Some(Outcome::Request(went)) = outcome {
                        (account, asked) = (went.account, went.asked);
                        self.say(guest, went.effects, &mut ready.events);
                        if let Invoke::Replace(new) = went.invoke {
                            frame = new;
                        }
                    }
                    self.guests.request(guest, item.id, account, asked);
                    self.asks.release(guest, item.id, frame);
                    ready.requests = true;
                }
                (What::Page(mut page), outcome) => {
                    let (body, effects) = match outcome {
                        Some(Outcome::Page { body, effects }) => (body, effects),
                        _ => (None, Effects::default()),
                    };
                    let (record, repeated) = page.go_on(body);
                    ready.events.push(record);
                    ready.events.append(&mut page.more);
                    self.say(guest, effects, &mut ready.events);
                    let again = repeated.into_iter();
                    let again =
                        again.filter_map(|event| self.event_for(guest, page.asked.account, event));
                    ready.events.extend(again);
                }
            }
        }
        ready.events.append(&mut self.later.take_failed(guest));
        ready
    }

    /// What plugins said while an item was held, as events.
    fn say(&self, guest: i64, effects: Effects, events: &mut Vec<Vec<u8>>) {
        self.lose_frames(effects.frames.len());
        let locals = effects.locals.into_iter();
        events.extend(locals.filter_map(|local| self.event_for(guest, effects.account, local)));
    }

    /// The number the next item gets, for [`Bridge::unhold`]; the difference of two is how many
    /// were held between them.
    pub fn holds(&self) -> u64 {
        self.later.lock().key
    }

    /// Forgets the items of `guest` held since `from`: the batch they were cut from goes on as it
    /// came.
    pub fn unhold(&self, guest: i64, from: u64) {
        let mut state = self.later.lock();
        state.items.retain(|i| i.guest != guest || i.key < from);
    }

    /// How many items went on unchanged since the last call, because their time was up.
    pub fn take_late(&self) -> usize {
        std::mem::take(&mut self.later.lock().late)
    }
}
