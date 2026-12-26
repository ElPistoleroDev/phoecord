//! Phase 5: the loader inside Discord Phoenix on Android. `phoecord-android-patcher` renames one
//! `DT_NEEDED` entry of Discord's `libapp.so` from `liblog.so` to this library's own name
//! (`libpcl.so`, see its `[lib]` name) and adds this library's file next to it. The dynamic linker
//! then loads it in `libapp.so`'s place, and its constructor runs before any of Discord's own
//! code there (5.1.3).
//!
//! From the constructor a thread of ours builds the plugin engine ([`start`]) and, only when
//! everything is ready, puts it on the bridge between Phoenix's Rust and its Java ([`hooks`] and
//! [`calls`], 5.2.2). Until then, and for good if any step fails, nothing of Discord's is touched.
//!
//! This library also stands in for `liblog.so`, forwarding the one symbol `libapp.so` imports from
//! it to the system's ([`log`]).

// `.init_array`, ART and `/proc` exist on Android only: anywhere else there is nothing to build
// but the parts that need none of them, for their tests.
#[cfg(any(target_os = "android", test))]
mod alarm;
#[cfg(any(target_os = "android", test))]
mod calls;
#[cfg(any(target_os = "android", test))]
mod colors;
#[cfg(any(target_os = "android", test))]
mod counts;
#[cfg(any(target_os = "android", test))]
mod engine;
#[cfg(any(target_os = "android", test))]
mod entries;
#[cfg(any(target_os = "android", test))]
mod env;
#[cfg(test)]
mod fake_vm;
#[cfg(any(target_os = "android", test))]
mod fetch;
#[cfg(any(target_os = "android", test))]
mod guests;
#[cfg(any(target_os = "android", test))]
mod hide;
#[cfg(any(target_os = "android", test))]
mod image;
#[cfg(target_os = "android")]
mod log;
/// The tests' log: there is no logcat, and no system log to forward to.
#[cfg(all(test, not(target_os = "android")))]
mod log {
    pub fn line(_text: &str) {}
}

#[cfg(any(target_os = "android", test))]
mod notices;
#[cfg(any(target_os = "android", test))]
mod options;

#[cfg(target_os = "android")]
mod hooks;
#[cfg(target_os = "android")]
mod jvm;
#[cfg(target_os = "android")]
mod start;
#[cfg(any(target_os = "android", test))]
mod starts;
#[cfg(any(target_os = "android", test))]
mod watch;
