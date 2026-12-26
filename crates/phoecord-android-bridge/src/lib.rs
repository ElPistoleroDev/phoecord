//! Phase 5, 5.2.2. The bridge between Discord Phoenix's Rust and its Java on Android, as plain
//! bytes in and plain bytes out: `docs/phase-5/ai/android-361205.md`, "The bridge".
//!
//! Nothing here knows about JNI, threads or Android, so all of it is tested on a desktop.
//! `phoecord-loader-android` catches the calls, hands their bytes over and acts on the answer.

mod asks;
mod dex;
mod dispatch;
mod form;
mod gateway;
mod guests;
mod later;
mod menu;
mod names;
mod request;
mod search;
mod wire;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use guests::Guests;
use later::Later;
use phoecord_core::Val;
use phoecord_transport::{
    Effects, Engine, account,
    config::{self, Config},
};

pub use asks::{Asks, Call, Due, Fetch, Fetched, ONLY_A_TIMER, ToJava, Turn, waits_here};
pub use later::Ready;
pub use names::{Names, view_names};

/// What to do with one `GuestHost.invoke([B)[B` call.
#[derive(Debug, PartialEq)]
pub enum Invoke {
    /// Call Java with the frame as it came.
    Pass,
    /// Call Java with this frame instead.
    Replace(Vec<u8>),
    /// Do not call Java. `event` is one host event frame (kind 3, without the batch's length
    /// in front) that has to reach Rust later through `nativeDispatch`, never from inside
    /// this call.
    Answer { event: Vec<u8> },
    /// Do not call Java: a plugin has to wait for Discord first ([`Bridge::run_held`]). The
    /// request goes on through [`Bridge::take_ready`].
    Held,
}

/// How much of what plugins queued did not reach anybody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dropped {
    /// Payloads for the client: no gateway connection was known, or too many waited.
    pub locals: u64,
    /// Frames for Discord: this bridge has no way to send them yet.
    pub frames: u64,
}

/// The plugin engine behind the bridge.
pub struct Bridge {
    names: Names,
    engine: Engine,
    guests: Guests,
    asks: Arc<Asks>,
    later: Later,
    forms: search::Forms,
    lost_locals: AtomicU64,
    lost_frames: AtomicU64,
}

impl Bridge {
    /// Without a way for plugins to ask Discord.
    pub fn new(names: Names, engine: Engine) -> Self {
        Self::with_asks(names, engine, Arc::new(Asks::new(|_, _| false)))
    }

    /// `asks` is the network of `engine`'s host as well (`Shared::net`).
    pub fn with_asks(names: Names, engine: Engine, asks: Arc<Asks>) -> Self {
        asks.set_names(&names);
        Self {
            asks,
            names,
            engine,
            guests: Guests::default(),
            later: Later::default(),
            forms: search::Forms::default(),
            lost_locals: AtomicU64::new(0),
            lost_frames: AtomicU64::new(0),
        }
    }

    pub fn names(&self) -> &Names {
        &self.names
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Whether [`Bridge::on_invoke`] looks at a frame with these first 16 bytes at all, so that
    /// a caller need not copy the others.
    pub fn wants(&self, header: &[u8]) -> bool {
        wire::called(header) == Some((self.names.networking, self.names.request))
    }

    /// Rust to Java, from the guest (one running Phoenix, by its `nativeDispatch` handle) if it
    /// is known. Anything not understood passes unchanged. What plugins queued for Rust on the
    /// way is in [`Bridge::take_events`] afterwards.
    pub fn on_invoke(&self, guest: Option<i64>, frame: &[u8]) -> Invoke {
        request::on_invoke(self, guest, frame).unwrap_or(Invoke::Pass)
    }

    /// Java to Rust: a `nativeDispatch` batch, to be sent as the bytes returned instead, or as it
    /// came for `None`. Events that plugins add because of it are in those bytes already. No bytes
    /// at all: everything in it is held ([`Bridge::take_ready`]).
    ///
    /// The events of [`Bridge::take_events`] and the answers of [`Invoke::Answer`] must not come
    /// here: plugins would take their own work for Discord's.
    pub fn on_dispatch(&self, guest: i64, batch: &[u8]) -> Option<Vec<u8>> {
        let from = self.holds();
        let new = dispatch::on_dispatch(self, guest, batch);
        if new.is_none() && self.holds() != from {
            self.unhold(guest, from);
        }
        new
    }

    /// The host event frames waiting for `guest` outside any batch, each once, in order; for
    /// [`with_events`].
    pub fn take_events(&self, guest: i64) -> Vec<Vec<u8>> {
        let queued = self.guests.take_queue(guest).into_iter();
        queued
            .filter_map(|(account, local)| self.event_for(guest, account, local))
            .collect()
    }

    /// When [`Bridge::fire_timers`] has something to do; it may change with every call above.
    pub fn next_timer(&self) -> Option<Instant> {
        let timers = &self.engine.shared.timers;
        let timer = timers.next_due_of(|plugin, tag| !self.asks.asks(plugin, tag));
        timer.into_iter().chain(self.later.next_limit()).min()
    }

    /// Runs the plugins' timers due at `now`, but for those of [`Bridge::next_asking`], and lets go
    /// of what was held too long; the guests that have something to take afterwards.
    pub fn fire_timers(&self, now: Instant) -> Vec<i64> {
        let timers = &self.engine.shared.timers;
        for timer in timers.take_due_of(now, |plugin, tag| !self.asks.asks(plugin, tag)) {
            self.fire(timer);
        }
        self.later.expire(now);
        let mut guests = self.guests.waiting();
        guests.extend(self.later.ready());
        guests.sort_unstable();
        guests.dedup();
        guests
    }

    /// Runs one timer and queues what it says.
    fn fire(&self, (account, plugin, tag): Due) {
        let effects = self.engine.fire_timer_as(account, &plugin, &tag);
        self.lose_frames(effects.frames.len());
        for local in effects.locals {
            // A timer set by a gateway event has no account: the channel tells it.
            let account = effects.account.or_else(|| self.account_of(&local));
            let guest = self.guests.of(account);
            let lost = guest.map_or(1, |g| self.guests.queue(g, account, local));
            self.lose_locals(lost);
        }
    }

    /// Switches a plugin, at once and for later starts. After an error it is as it was.
    pub fn switch(&self, id: &str, on: bool) -> Result<(), String> {
        self.engine.shared.persist_enabled(id, on)?;
        self.follow_config();
        Ok(())
    }

    /// Gives a plugin's setting a value, at once and for later starts, as the desktop's settings
    /// tab does. Whether the plugin has such a setting is the caller's to know. After an error it
    /// is as it was.
    pub fn set(&self, id: &str, key: &str, value: &Val) -> Result<(), String> {
        let value = config::toml_of(value).ok_or("not a value a setting can have")?;
        self.engine.shared.persist(|config| {
            let set = config.set_plugin_setting(id, key, value);
            set.map_err(|e| format!("{e:#}"))
        })?;
        self.follow_config();
        Ok(())
    }

    /// The guest is destroyed, and its number may be given to another.
    pub fn closed(&self, guest: i64) {
        // First what is held, or a plugin that runs on it asks by another guest.
        self.later.closed(guest);
        self.guests.closed(guest);
        self.asks.closed(guest);
    }

    /// What was dropped so far, for the log.
    pub fn dropped(&self) -> Dropped {
        Dropped {
            locals: self.lost_locals.load(Ordering::Relaxed),
            frames: self.lost_frames.load(Ordering::Relaxed),
        }
    }

    /// What some requests of the app look like, not told yet, for the log: names, no values.
    pub fn take_forms(&self) -> Vec<String> {
        self.forms.take()
    }

    /// The account that surely has the channel or server `local` is about.
    fn account_of(&self, local: &Val) -> Option<u64> {
        let (channel, guild) = account::place_of(local.str_at(&["t"])?, local.get("d")?);
        self.engine.account_of_place(channel, guild)
    }

    /// What a request queued waits for the guest it came from.
    fn keep(&self, guest: Option<i64>, effects: Effects) {
        self.lose_frames(effects.frames.len());
        for local in effects.locals {
            let lost = guest.map_or(1, |g| self.guests.queue(g, effects.account, local));
            self.lose_locals(lost);
        }
    }

    /// `local` as an event on the connection of `account`.
    fn event_for(&self, guest: i64, account: Option<u64>, local: Val) -> Option<Vec<u8>> {
        let Some(args) = self.guests.socket(guest, account) else {
            self.lose_locals(1);
            return None;
        };
        self.later.note(guest, &local);
        gateway::event_of(self, &args, local)
    }

    /// Runs the plugins that `config.toml` says are on, after a command may have changed it.
    fn follow_config(&self) {
        let path = &self.engine.shared.config_path;
        if path.is_file()
            && let Ok(config) = Config::load(path)
        {
            self.engine.apply(config);
        }
    }

    fn lose_locals(&self, n: usize) {
        self.lost_locals.fetch_add(n as u64, Ordering::Relaxed);
    }

    fn lose_frames(&self, n: usize) {
        self.lost_frames.fetch_add(n as u64, Ordering::Relaxed);
    }
}

/// A `nativeDispatch` batch (kind 4) with `events` put behind the records it already has;
/// an empty `batch` gives a batch of `events` alone. `None`: `batch` is not one we understand,
/// and the events have to wait for another.
pub fn with_events(batch: &[u8], events: &[Vec<u8>]) -> Option<Vec<u8>> {
    wire::append_to_batch(batch, events)
}

#[cfg(test)]
mod tests;
