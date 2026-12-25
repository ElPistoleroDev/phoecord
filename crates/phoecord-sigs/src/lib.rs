//! Structural locators: Phoenix's functions, vtables and field offsets found from code flow
//! (strings, call graph, constants, field offsets) instead of one build's bytes.
//!
//! [`index::Index`] decodes every function of an [`image::Image`] once and builds sorted call and
//! address-load reference tables; the [`locate`] modules ask it questions. An image is either a
//! file read from disk (feature `file`, [`file::BinaryFile`]) or, in the loader, a view the caller
//! builds over its own mapped sections. Nothing in this crate reads memory it was not handed as a
//! slice, so it has no `unsafe`.
//!
//! Third-party code (EUPL-1.2): see LICENSES/. `phoecord sigs <exe>` runs every desktop locator on a file.

pub mod android_events;
pub mod arm64;
#[cfg(desktop_locators)]
pub mod check;
#[cfg(feature = "file")]
pub mod file;
pub mod image;
pub mod index;
pub mod ios;
#[cfg(desktop_locators)]
pub mod layout;
pub mod locate;
#[cfg(desktop_locators)]
pub mod media_gain;
#[cfg(desktop_locators)]
pub mod mic_block;
pub mod pattern;
pub mod registry;
pub mod sorted;
#[cfg(desktop_locators)]
pub mod soundshare;
#[cfg(desktop_locators)]
pub mod table;
#[cfg(desktop_locators)]
pub mod targets;
#[cfg(desktop_locators)]
pub mod x86;

/// The most threads one search may use, 0 for one per core.
static THREADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Keeps every search of this process to `most` threads, for one that runs in the background; 0
/// lifts the limit, also for a search that is under way.
pub fn limit_threads(most: usize) {
    THREADS.store(most, std::sync::atomic::Ordering::Relaxed);
}

/// How many threads a search splits its work over.
pub(crate) fn threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    match THREADS.load(std::sync::atomic::Ordering::Relaxed) {
        0 => cores,
        most => cores.min(most),
    }
}

/// `one` and `two` at once, or one after the other where there is no second thread.
#[cfg(desktop_locators)]
pub(crate) fn both<A: Send, B>(one: impl FnOnce() -> A + Send, two: impl FnOnce() -> B) -> (A, B) {
    if threads() <= 1 {
        return (one(), two());
    }
    std::thread::scope(|scope| {
        let one = scope.spawn(one);
        let two = two();
        let one = one
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        (one, two)
    })
}

/// What a locator found, or why this build does not match it.
pub type Found<T> = Result<T, String>;

/// A hash of the locators' and decoders' sources, so what a locator found on
/// a build is only reused by the code that found it.
pub const SOURCE: &str = env!("PHOECORD_SIGS_SOURCE");

/// The only match, or how many there were.
fn one<T: Copy>(what: &str, found: &[T]) -> Found<T> {
    match found {
        [only] => Ok(*only),
        _ => Err(format!("{what} matched {} times", found.len())),
    }
}

/// The one distinct value in `found`, or how many there were.
#[cfg(desktop_locators)]
fn only<T: Copy + Ord>(mut found: Vec<T>, what: &str) -> Found<T> {
    found.sort_unstable();
    found.dedup();
    one(what, &found)
}

/// `flag_override: Option<_>` in the store state, as the byte offsets of its
/// tag and value.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct StaffField {
    pub tag: usize,
    pub value: usize,
}

/// Offset of the handler pointer in a gateway registry entry `{name ptr, name
/// len, handler}`.
pub const GATEWAY_HANDLER_FIELD: usize = 2 * size_of::<usize>();
