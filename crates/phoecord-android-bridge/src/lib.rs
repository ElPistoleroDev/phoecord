//! Phase 5, 5.2.2. The bridge between Discord Phoenix's Rust and its Java on Android, as plain
//! bytes in and plain bytes out: `docs/phase-5/ai/android-361205.md`, "The bridge".
//!
//! Nothing here knows about JNI, threads or Android, so all of it is tested on a desktop.
//! `phoecord-loader-android` catches the calls, hands their bytes over and acts on the answer.

mod dex;
mod names;
mod request;
mod wire;

use std::time::Instant;

use phoecord_transport::Engine;

pub use names::Names;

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
}

/// The plugin engine behind the bridge.
pub struct Bridge {
    names: Names,
    engine: Engine,
}

impl Bridge {
    pub fn new(names: Names, engine: Engine) -> Self {
        Self { names, engine }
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
    pub fn on_invoke(&self, _guest: Option<i64>, frame: &[u8]) -> Invoke {
        request::on_invoke(&self.names, &self.engine, frame).unwrap_or(Invoke::Pass)
    }

    /// Java to Rust: a `nativeDispatch` batch, to be sent as the bytes returned instead, or as it
    /// came for `None`. Events that plugins add because of it are in those bytes already.
    pub fn on_dispatch(&self, _guest: i64, _batch: &[u8]) -> Option<Vec<u8>> {
        None
    }

    /// The host event frames waiting for `guest` outside any batch, each once, in order; for
    /// [`with_events`].
    pub fn take_events(&self, _guest: i64) -> Vec<Vec<u8>> {
        Vec::new()
    }

    /// When [`Bridge::fire_timers`] has something to do; it may change with every call above.
    pub fn next_timer(&self) -> Option<Instant> {
        None
    }

    /// Runs the plugins' timers due at `now`; the guests that have events to take afterwards.
    pub fn fire_timers(&self, _now: Instant) -> Vec<i64> {
        Vec::new()
    }

    /// The guest is destroyed, and its number may be given to another.
    pub fn closed(&self, _guest: i64) {}
}

/// A `nativeDispatch` batch (kind 4) with `events` put behind the records it already has;
/// an empty `batch` gives a batch of `events` alone. `None`: `batch` is not one we understand,
/// and the events have to wait for another.
pub fn with_events(batch: &[u8], events: &[Vec<u8>]) -> Option<Vec<u8>> {
    wire::append_to_batch(batch, events)
}
