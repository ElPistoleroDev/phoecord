//! `Host::rest` over the bridge (5.4.2): a plugin's request to Discord goes out as a
//! `Networking.request` of ours, and its `@http` answer is taken out before Rust sees it. Which
//! events may ask, and what happens when no answer comes:
//! `docs/phase-5/ai/android-plugins.md`, "Requests of our own to Discord".
//!
//! The rules of the desktop hold (`net_rules`). Frames, headers and the session are in memory
//! only; nothing here has a `Debug` that prints them, and no error quotes them.
//!
//! The lock of [`State`] is a leaf: no plugin, no Java and no other lock is called with it.

use crate::wire::{self, Frame, HEADER, Reader, Rewrite};
use crate::{Bridge, Names, request};
use phoecord_core::{FilePart, HostResponse, Val};
use phoecord_transport::account::token_user_id;
use phoecord_transport::host::Network;
use phoecord_transport::net_rules::{self, MAX_BODY, NetState, RestCall, TIMEOUT};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

/// What `rest` says where it cannot wait. Plugins know it by its start
/// (`phoecord_plugins::late::asks_later`).
pub const ONLY_A_TIMER: &str = "only a timer can wait for Discord's answer on Android";
const NO_FILES: &str = "files cannot be sent from a plugin on Android";
const NO_FETCH: &str = "other sites cannot be reached from a plugin on Android";
const NO_UPSTREAM: &str = "an upstream proxy is not supported on Android";
const NO_ROOM: &str = "the request is too long";
const GONE: &str = "Discord closed the window the request was for";
const NOT_TAKEN: &str = "Discord did not take the request";
const TIMED_OUT: &str = "the request timed out";
const FAILED: &str = "the request failed";
const WAITED_ENOUGH: &str = "this event has waited long enough for Discord";

/// How long all requests of one timer event may take together: the next plugin waits for it.
const EVENT_LIMIT: Duration = Duration::from_secs(30);

/// How long before the end of a held request or page its plugins stop waiting for Discord: time
/// for them to say that it did not work.
pub(crate) const MARGIN: Duration = Duration::from_secs(1);

/// Where our numbers start. They fit into 31 bits, which every number tag holds.
const FIRST_ID: u32 = 0x4000_0000;
const LAST_ID: u32 = 0x7fff_ffff;
/// Rust's newest number closer than this makes ours jump away.
const NEAR: u32 = 1 << 20;

/// Requests nobody waits for any more that are remembered per guest, the oldest forgotten first.
const MAX_OVER: usize = 256;
/// Accounts whose requests are remembered per guest.
const MAX_SHAPES: usize = 32;

/// Asks a guest for a turn, in which [`Bridge::take_ask`] is called; `false`: none will come.
pub type Turn = Box<dyn Fn(i64) -> bool>;

struct Waiter {
    turn: Turn,
    /// When the event that runs has waited [`EVENT_LIMIT`].
    until: Cell<Option<Instant>>,
    /// The held item the event is about ([`crate::later`]); without it, nobody wants the answer.
    held: RefCell<Option<Weak<()>>>,
}

thread_local! {
    /// Set on the one thread that may wait.
    static WAITER: RefCell<Option<Waiter>> = const { RefCell::new(None) };
}

/// From now on `rest` waits on this thread. It must be one of ours, and must hold no lock that
/// Discord's threads take while a plugin runs on it.
pub fn waits_here(turn: Turn) {
    let until = Cell::new(None);
    let held = RefCell::new(None);
    WAITER.with(|w| *w.borrow_mut() = Some(Waiter { turn, until, held }));
}

/// A request of a plugin's to another site, checked and ready to send as it is. No `Debug`: what it
/// asks for is private.
pub struct Call {
    pub method: &'static str,
    pub url: String,
    /// All there are but the length, names in lowercase.
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    /// From the connection to the last byte.
    pub timeout: Duration,
}

/// What a site answered.
pub struct Fetched {
    pub status: u16,
    /// Names in lowercase.
    pub headers: Vec<(String, String)>,
    /// At most [`MAX_BODY`] bytes.
    pub body: Vec<u8>,
}

/// Sends a [`Call`] and waits for the answer. Follows no redirects, adds no headers and keeps no
/// cookies.
pub type Fetch = Box<dyn Fn(Call) -> Result<Fetched, String> + Send + Sync>;

/// The requests of plugins, from the call of `rest` to the answer.
pub struct Asks {
    net: NetState,
    names: OnceLock<Names>,
    /// Which timers (plugin, tag) run where `rest` can wait.
    asks: fn(&str, &str) -> bool,
    state: Mutex<State>,
    changed: Condvar,
    /// For one request, and for all of one event.
    limits: (Duration, Duration),
    /// The way to other sites, if there is one.
    fetch: Option<Fetch>,
}

#[derive(Default)]
struct State {
    guests: HashMap<i64, Guest>,
    /// Our newest number.
    id: u32,
    /// Counts the client's requests up.
    clock: u64,
}

#[derive(Default)]
struct Guest {
    /// The number of Rust's newest request.
    newest: u32,
    shapes: Vec<Shape>,
    asks: VecDeque<Ask>,
    /// The client's own requests that were held for a plugin and go on now (`later.rs`).
    released: VecDeque<(u32, Vec<u8>)>,
}

/// A request for Java.
#[derive(Debug, PartialEq)]
pub struct ToJava {
    pub id: u32,
    pub frame: Vec<u8>,
    /// It is Rust's own, which waits for an answer; else a plugin's.
    pub rusts: bool,
}

/// What the client's requests of one account look like beside the parts we know.
struct Shape {
    account: Option<u64>,
    /// When it was seen last, by [`State::clock`].
    seen: u64,
    /// Of the newest request without a body, and with one.
    looks: [Option<Look>; 2],
}

#[derive(Clone)]
struct Look {
    /// The header without the length of the arguments.
    head: [u8; HEADER - 4],
    fields: Vec<(u16, Vec<u8>)>,
}

struct Ask {
    id: u32,
    step: Step,
}

enum Step {
    /// The frame, not given to Java yet.
    Queued(Vec<u8>),
    Sent,
    Answered(Answer),
    Failed(&'static str),
    /// Nobody waits any more; whether its answer has come.
    Over(bool),
}

struct Answer {
    status: u16,
    /// Names in lowercase.
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

/// One of the client's own requests to Discord's API.
pub struct Seen<'a> {
    pub guest: i64,
    pub host: &'a str,
    /// Path and query.
    pub path: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    /// The fields of its arguments beside the four we write ourselves.
    pub others: &'a [(u16, &'a [u8])],
    pub frame: &'a [u8],
    /// `Some(true)`: it has a JSON body, `Some(false)`: none. Others are no model for ours.
    pub json: Option<bool>,
}

impl State {
    fn ask(&mut self, guest: i64, id: u32) -> Option<&mut Ask> {
        let asks = &mut self.guests.get_mut(&guest)?.asks;
        asks.iter_mut().find(|a| a.id == id)
    }

    /// A number Rust is far from and none of ours has.
    fn next_id(&mut self, guest: i64) -> u32 {
        loop {
            let next = self.id.wrapping_add(1);
            self.id = if (1..=LAST_ID).contains(&next) {
                next
            } else {
                1
            };
            let newest = self.guests.get(&guest).map_or(0, |g| g.newest);
            if self.id.abs_diff(newest) < NEAR {
                self.id = (self.id ^ FIRST_ID).max(1);
            }
            let id = self.id;
            if self.ask(guest, id).is_none() {
                return id;
            }
        }
    }

    /// The guest that sent something as `account` last, and what its requests look like.
    fn shape(&self, account: Option<u64>) -> Option<(i64, &Shape)> {
        let all = self.guests.iter();
        let all = all.flat_map(|(guest, g)| g.shapes.iter().map(|s| (*guest, s)));
        all.filter(|(_, s)| s.account == account)
            .max_by_key(|(_, s)| s.seen)
    }
}

impl Guest {
    /// Nobody waits for `id` any more.
    fn end(&mut self, id: u32) {
        let Some(at) = self.asks.iter().position(|a| a.id == id) else {
            return;
        };
        match self.asks[at].step {
            // It never went out: there is no answer to look for.
            Step::Queued(_) => {
                self.asks.remove(at);
                return;
            }
            Step::Sent => self.asks[at].step = Step::Over(false),
            Step::Answered(_) => self.asks[at].step = Step::Over(true),
            Step::Failed(_) => {
                self.asks.remove(at);
                return;
            }
            Step::Over(_) => {}
        }
        let over = |a: &Ask| matches!(a.step, Step::Over(_));
        if self.asks.iter().filter(|a| over(a)).count() > MAX_OVER
            && let Some(oldest) = self.asks.iter().position(over)
        {
            self.asks.remove(oldest);
        }
    }
}

impl Asks {
    /// `asks`: which timers (plugin, tag) may call `rest`. They run apart from the others
    /// ([`Bridge::fire_asking`]).
    pub fn new(asks: fn(&str, &str) -> bool) -> Asks {
        Asks {
            net: NetState::default(),
            names: OnceLock::new(),
            asks,
            state: Mutex::new(State {
                id: FIRST_ID,
                ..State::default()
            }),
            changed: Condvar::new(),
            limits: (TIMEOUT, EVENT_LIMIT),
            fetch: None,
        }
    }

    /// Lets plugins reach the sites they name (`Host::fetch`), where they may wait.
    pub fn with_fetch(mut self, fetch: Fetch) -> Asks {
        self.fetch = Some(fetch);
        self
    }

    /// Until when a call made now may wait on this thread.
    fn wait_until(&self, now: Instant) -> Result<Instant, String> {
        let event = WAITER.with(|w| w.borrow().as_ref().and_then(|w| w.until.get()));
        let until = event.map_or(now + self.limits.0, |event| event.min(now + self.limits.0));
        if until <= now {
            return Err(WAITED_ENOUGH.into());
        }
        Ok(until)
    }

    /// With other time limits, for one request and for one event.
    #[cfg(test)]
    pub fn with_limits(mut self, one: Duration, event: Duration) -> Asks {
        self.limits = (one, event);
        self
    }

    pub(crate) fn set_names(&self, names: &Names) {
        let _ = self.names.set(names.clone());
    }

    pub(crate) fn asks(&self, plugin: &str, tag: &str) -> bool {
        (self.asks)(plugin, tag)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// An event starts on the thread that may wait.
    pub(crate) fn event_starts(&self) {
        self.event_ends(Instant::now() + self.limits.1, None);
    }

    /// The event that runs on the thread that may wait does so until then at most.
    pub(crate) fn event_ends(&self, until: Instant, held: Option<Weak<()>>) {
        WAITER.with(|w| {
            if let Some(waiter) = &*w.borrow() {
                waiter.until.set(Some(until));
                *waiter.held.borrow_mut() = held;
            }
        });
    }

    /// Rust makes a request with this number. `true`: a request of ours that is still open has
    /// it, so Rust's must not go out.
    pub(crate) fn is_taken(&self, guest: i64, id: u32) -> bool {
        let mut state = self.lock();
        let guest = state.guests.entry(guest).or_default();
        guest.newest = id;
        let Some(at) = guest.asks.iter().position(|a| a.id == id) else {
            return false;
        };
        if matches!(guest.asks[at].step, Step::Over(true)) {
            guest.asks.remove(at);
            return false;
        }
        true
    }

    /// Learns the session and the look of a request from one of the client's own.
    pub(crate) fn observe(&self, seen: &Seen<'_>) {
        let header = |name: &str| {
            let found = seen
                .headers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name));
            let text = net_rules::header_text(found?.1.as_bytes())?;
            Some(text.to_string())
        };
        if !self.net.sessions.observe(seen.host, seen.path, &header) {
            return;
        }
        let Some(json) = seen.json else { return };
        let Some(head) = seen.frame.first_chunk() else {
            return;
        };
        let account = header("authorization").as_deref().and_then(token_user_id);
        let mut state = self.lock();
        state.clock += 1;
        let clock = state.clock;
        let shapes = &mut state.guests.entry(seen.guest).or_default().shapes;
        let at = shapes.iter().position(|s| s.account == account);
        let at = at.unwrap_or_else(|| {
            if shapes.len() >= MAX_SHAPES {
                shapes.remove(0);
            }
            shapes.push(Shape {
                account,
                seen: 0,
                looks: [None, None],
            });
            shapes.len() - 1
        });
        shapes[at].seen = clock;
        let fields = seen.others.iter().map(|(f, v)| (*f, v.to_vec())).collect();
        shapes[at].looks[usize::from(json)] = Some(Look {
            head: *head,
            fields,
        });
    }

    /// Puts the request into the list: the guest it is for, and its number.
    fn queue(&self, call: &RestCall, body: Option<&[u8]>) -> Result<(i64, u32), String> {
        let names = self.names.get().ok_or(NOT_TAKEN)?;
        let mut headers: Vec<(&str, &str)> = vec![("authorization", &call.authorization)];
        headers.extend(call.headers.iter().map(|(n, v)| (*n, v.as_str())));
        if body.is_some() {
            headers.push(("content-type", "application/json"));
        }
        let headers = wire::header_list(&headers).ok_or(NO_ROOM)?;
        let url = wire::string(&format!("https://{}{}", call.host, call.path)).ok_or(NO_ROOM)?;
        let method = wire::string(call.method).ok_or(NO_ROOM)?;

        let mut state = self.lock();
        // Under the lock: until the item is gone, so is no guest ([`Bridge::closed`]).
        still_wanted()?;
        let (guest, shape) = state
            .shape(token_user_id(&call.authorization))
            .ok_or(net_rules::NOT_SIGNED_IN)?;
        let [without, with] = &shape.looks;
        let look = if body.is_some() {
            with.as_ref().or(without.as_ref())
        } else {
            without.as_ref().or(with.as_ref())
        };
        let look = look.cloned().ok_or(net_rules::NOT_SIGNED_IN)?;
        let id = state.next_id(guest);
        let number = wire::number_value(id.into());
        let mut fields: Vec<(u16, &[u8])> = vec![
            (names.id, &number),
            (names.method, &method),
            (names.url, &url),
            (names.headers, &headers),
        ];
        fields.extend(look.fields.iter().map(|(f, v)| (*f, v.as_slice())));
        let args = wire::record_of(&fields);
        let len = i32::try_from(args.len()).map_err(|_| NO_ROOM)?;
        let body = body.unwrap_or_default();
        let frame = [&look.head[..], &len.to_le_bytes(), &args, body].concat();
        let asks = &mut state.guests.entry(guest).or_default().asks;
        asks.push_back(Ask {
            id,
            step: Step::Queued(frame),
        });
        Ok((guest, id))
    }

    /// Takes a request that has not gone out off the list.
    fn withdraw(&self, guest: i64, id: u32) -> bool {
        let mut state = self.lock();
        let queued = state
            .ask(guest, id)
            .is_some_and(|a| matches!(a.step, Step::Queued(_)));
        if queued && let Some(guest) = state.guests.get_mut(&guest) {
            guest.end(id);
        }
        queued
    }

    /// Sleeps until the answer is there, the request has failed or `until` has come.
    fn wait(&self, guest: i64, id: u32, until: Instant) -> Result<Answer, String> {
        let mut state = self.lock();
        loop {
            let Some(ask) = state.ask(guest, id) else {
                return Err(GONE.into());
            };
            let result = match &mut ask.step {
                Step::Answered(answer) => Some(Ok(Answer {
                    status: answer.status,
                    headers: std::mem::take(&mut answer.headers),
                    body: std::mem::take(&mut answer.body),
                })),
                Step::Failed(why) => Some(Err((*why).to_string())),
                _ => None,
            };
            let now = Instant::now();
            let result = result.or_else(|| (now >= until).then(|| Err(TIMED_OUT.into())));
            if let Some(result) = result {
                if let Some(guest) = state.guests.get_mut(&guest) {
                    guest.end(id);
                }
                return result;
            }
            state = self
                .changed
                .wait_timeout(state, until - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// The next request for `guest` that Java has not got, which counts as sent from now on.
    pub(crate) fn take(&self, guest: i64) -> Option<ToJava> {
        let mut state = self.lock();
        let guest = state.guests.get_mut(&guest)?;
        if let Some((id, frame)) = guest.released.pop_front() {
            let rusts = true;
            return Some(ToJava { id, frame, rusts });
        }
        guest.asks.iter_mut().find_map(|ask| {
            let Step::Queued(frame) = &mut ask.step else {
                return None;
            };
            let frame = std::mem::take(frame);
            ask.step = Step::Sent;
            Some(ToJava {
                id: ask.id,
                frame,
                rusts: false,
            })
        })
    }

    /// Request `id` of the client's goes on to Java, unless its guest is gone.
    pub(crate) fn release(&self, guest: i64, id: u32, frame: Vec<u8>) {
        if let Some(guest) = self.lock().guests.get_mut(&guest) {
            guest.released.push_back((id, frame));
        }
    }

    pub(crate) fn has_queued(&self, guest: i64) -> bool {
        let state = self.lock();
        let queued = |a: &Ask| matches!(a.step, Step::Queued(_));
        let guest = state.guests.get(&guest);
        guest.is_some_and(|g| !g.released.is_empty() || g.asks.iter().any(queued))
    }

    /// Java did not take request `id`: no answer will come.
    pub(crate) fn not_taken(&self, guest: i64, id: u32) {
        let mut state = self.lock();
        if let Some(guest) = state.guests.get_mut(&guest)
            && let Some(at) = guest.asks.iter().position(|a| a.id == id)
        {
            match guest.asks[at].step {
                // The time was up while Java was called.
                Step::Over(_) => drop(guest.asks.remove(at)),
                _ => guest.asks[at].step = Step::Failed(NOT_TAKEN),
            }
        }
        drop(state);
        self.changed.notify_all();
    }

    /// The guest is destroyed: whoever waits for it is told.
    pub(crate) fn closed(&self, guest: i64) {
        self.lock().guests.remove(&guest);
        self.changed.notify_all();
    }

    /// Keeps the answers to requests of ours in a batch, and gives the batch without them: with no
    /// bytes at all when nothing else is in it. `None`: there are none in it.
    pub(crate) fn take_answers(&self, names: &Names, guest: i64, batch: &[u8]) -> Option<Vec<u8>> {
        if self.lock().guests.get(&guest)?.asks.is_empty() {
            return None;
        }
        let mut rest = Rewrite::new(batch);
        let (mut from, mut others) = (HEADER, false);
        for record in wire::records(batch)? {
            let to = from + 4 + record.len();
            if self.is_answer(names, guest, record) {
                rest.cut(from, to)?;
            } else {
                others = true;
            }
            from = to;
        }
        let rest = rest.finish()?;
        self.changed.notify_all();
        Some(if others { rest } else { Vec::new() })
    }

    /// Whether `record` is an `@http` event for a request of ours, which is then noted.
    fn is_answer(&self, names: &Names, guest: i64, record: &[u8]) -> bool {
        let read = || {
            let frame = Frame::parse(record).filter(|_| wire::event(record) == Some(names.http))?;
            let (mut id, mut status, mut headers) = (None, None, None);
            // What was read before something unknown still counts: the number comes first.
            let _ = Reader(frame.args).record(|field, value| {
                if field == names.id {
                    id = Some(value.number_u32()?);
                } else if field == names.status {
                    status = Some(value.number_u32()?);
                } else if field == names.headers {
                    let mut list = value.clone();
                    value.skip()?;
                    headers = list.headers();
                } else {
                    value.skip()?;
                }
                Some(())
            });
            Some((id?, status, headers.unwrap_or_default(), frame.body))
        };
        let Some((id, status, headers, body)) = read() else {
            return false;
        };
        let mut state = self.lock();
        let Some(ask) = state.ask(guest, id) else {
            return false;
        };
        // An event without a status is not the answer yet.
        let Some(status) = status else { return true };
        match ask.step {
            Step::Queued(_) | Step::Sent => {
                ask.step = match u16::try_from(status) {
                    Ok(status @ 100..) if body.len() <= MAX_BODY => Step::Answered(Answer {
                        status,
                        headers: headers
                            .iter()
                            .map(|(n, v)| (n.to_ascii_lowercase(), v.to_string()))
                            .collect(),
                        body: body.to_vec(),
                    }),
                    Ok(100..) => Step::Failed("the response is too large"),
                    // A request that failed has status 0.
                    _ => Step::Failed(FAILED),
                };
            }
            Step::Over(_) => ask.step = Step::Over(true),
            Step::Answered(_) | Step::Failed(_) => {}
        }
        true
    }
}

/// Whether the event that runs here still has somebody who waits for it. A request for a guest that
/// is gone would go out by another one of the same account.
fn still_wanted() -> Result<(), String> {
    let gone = |w: &Waiter| {
        let held = w.held.borrow();
        held.as_ref().is_some_and(|item| item.strong_count() == 0)
    };
    match WAITER.with(|w| w.borrow().as_ref().is_some_and(gone)) {
        true => Err(GONE.into()),
        false => Ok(()),
    }
}

fn no_upstream(upstream: Option<&str>) -> Result<(), String> {
    match upstream {
        Some(u) if !u.trim().is_empty() => Err(NO_UPSTREAM.into()),
        _ => Ok(()),
    }
}

impl Network for Asks {
    fn discord_locale(&self, user: Option<u64>) -> Option<String> {
        self.net.sessions.discord_locale(user)
    }

    fn signed_in(&self) -> bool {
        self.net.sessions.signed_in()
    }

    fn refusal(&self) -> Option<&'static str> {
        WAITER
            .with(|w| w.borrow().is_none())
            .then_some(ONLY_A_TIMER)
    }

    fn rest(
        &self,
        account: Option<u64>,
        method: &str,
        route: &str,
        body: Option<&Val>,
        upstream: Option<&str>,
    ) -> Result<HostResponse, String> {
        if let Some(why) = self.refusal() {
            return Err(why.into());
        }
        no_upstream(upstream)?;
        let until = self.wait_until(Instant::now())?;
        let body = net_rules::encode_body(body)?;
        let call = self.net.begin_rest(account, method, route)?;
        let (guest, id) = self.queue(&call, body.as_deref())?;
        let turn = WAITER.with(|w| w.borrow().as_ref().is_some_and(|w| (w.turn)(guest)));
        // Without a turn some other one may have taken it along already.
        if !turn && self.withdraw(guest, id) {
            return Err(NOT_TAKEN.into());
        }
        let answer = self.wait(guest, id, until)?;
        let header = |name: &str| {
            let found = answer.headers.iter().find(|(n, _)| n == name);
            found.map(|(_, v)| v.clone())
        };
        self.net
            .end_rest(&call, answer.status, &header, &answer.body);
        Ok(net_rules::response(answer.status, &header, &answer.body))
    }

    fn rest_files(
        &self,
        _: Option<u64>,
        _: &str,
        _: &str,
        _: Option<&Val>,
        _: &[FilePart],
        _: Option<&str>,
    ) -> Result<HostResponse, String> {
        Err(NO_FILES.into())
    }

    fn fetch(
        &self,
        allowed: &[String],
        method: &str,
        url: &str,
        body: Option<&Val>,
        upstream: Option<&str>,
    ) -> Result<HostResponse, String> {
        self.fetch_with(allowed, method, url, &[], body, upstream)
    }

    fn fetch_with(
        &self,
        allowed: &[String],
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&Val>,
        upstream: Option<&str>,
    ) -> Result<HostResponse, String> {
        let fetch = self.fetch.as_ref().ok_or(NO_FETCH)?;
        if let Some(why) = self.refusal() {
            return Err(why.into());
        }
        no_upstream(upstream)?;
        still_wanted()?;
        let method = net_rules::check_method(method)?;
        let target = net_rules::fetch_target(allowed, url)?;
        let mut headers = net_rules::fetch_headers(headers)?;
        let body = net_rules::encode_body(body)?;
        if body.is_some() {
            headers.push(("content-type".into(), "application/json".into()));
        }
        let now = Instant::now();
        let got = fetch(Call {
            method,
            url: format!("https://{}{}", target.host, target.path),
            headers,
            body,
            timeout: self.wait_until(now)? - now,
        })?;
        let header = |name: &str| {
            let found = got.headers.iter().find(|(n, _)| n == name);
            found.map(|(_, v)| v.clone())
        };
        Ok(net_rules::response(got.status, &header, &got.body))
    }
}

/// A due timer: account, plugin and tag.
pub type Due = (Option<u64>, String, String);

impl Bridge {
    /// First of all with a batch for [`Bridge::on_dispatch`]: takes out the answers to requests of
    /// plugins. The batch to go on with, empty when nothing is left of it; `None`: as it came.
    pub fn take_answers(&self, guest: i64, batch: &[u8]) -> Option<Vec<u8>> {
        self.asks.take_answers(&self.names, guest, batch)
    }

    /// Whether [`Bridge::take_ask`] has something for `guest`.
    pub fn has_asks(&self, guest: i64) -> bool {
        self.asks.has_queued(guest)
    }

    /// A request of a plugin's, or one of the client's that was held, for `GuestHost.invoke` of
    /// `guest`: on the thread Rust calls it on, and outside any call of Rust's.
    pub fn take_ask(&self, guest: i64) -> Option<ToJava> {
        self.asks.take(guest)
    }

    /// Java did not take this request of [`Bridge::take_ask`]. If it is Rust's own, Rust hears of a
    /// failed connection: [`Bridge::take_ready`] has the event.
    pub fn ask_failed(&self, guest: i64, id: u32, rusts: bool) {
        if !rusts {
            self.asks.not_taken(guest, id);
        } else if let Some(event) = request::failed(&self.names, id) {
            self.later.failed(guest, event);
        }
    }

    /// When a timer is due whose plugin may ask Discord, or since when something is held for
    /// [`Bridge::run_held`].
    pub fn next_asking(&self) -> Option<Instant> {
        let timers = &self.engine.shared.timers;
        let timer = timers.next_due_of(|plugin, tag| self.asks.asks(plugin, tag));
        timer.into_iter().chain(self.later.waits_since()).min()
    }

    /// The timers due at `now` for [`Bridge::fire_asking`], one after the other.
    pub fn take_asking(&self, now: Instant) -> Vec<Due> {
        let timers = &self.engine.shared.timers;
        timers.take_due_of(now, |plugin, tag| self.asks.asks(plugin, tag))
    }

    /// Runs one timer on the thread that has called [`waits_here`]. It may take as long as
    /// Discord's answers do. The guests that have events to take afterwards.
    pub fn fire_asking(&self, timer: Due) -> Vec<i64> {
        self.asks.event_starts();
        self.fire(timer);
        self.guests.waiting()
    }
}
