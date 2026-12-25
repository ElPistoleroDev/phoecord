//! Phase 5, 5.2.2. The bridge between Discord Phoenix's Rust and its Java on Android, as plain
//! bytes in and plain bytes out: `docs/phase-5/ai/android-361205.md`, "The bridge".
//!
//! Nothing here knows about JNI, threads or Android, so all of it is tested on a desktop.
//! `phoecord-loader-android` catches the calls, hands their bytes over and acts on the answer.

mod dex;
mod names;
mod request;
mod wire;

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

    /// Rust to Java. Anything not understood passes unchanged.
    pub fn on_invoke(&self, frame: &[u8]) -> Invoke {
        request::on_invoke(&self.names, &self.engine, frame).unwrap_or(Invoke::Pass)
    }
}

/// A `nativeDispatch` batch (kind 4) with `events` put behind the records it already has;
/// an empty `batch` gives a batch of `events` alone. `None`: `batch` is not one we understand,
/// and the events have to wait for another.
pub fn with_events(batch: &[u8], events: &[Vec<u8>]) -> Option<Vec<u8>> {
    wire::append_to_batch(batch, events)
}
