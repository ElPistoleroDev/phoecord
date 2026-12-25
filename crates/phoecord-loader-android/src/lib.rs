//! Phase 5, 5.1.3. `phoecord-android-patcher` renames one `DT_NEEDED` entry of Discord's
//! `libapp.so` from `liblog.so` to this library's own name (`libpcl.so`, see its `[lib]` name),
//! and adds this library's file next to it. The dynamic linker then loads it in `libapp.so`'s
//! place: its constructor runs before any of Discord's own code, as `android-facts.md` expects.
//!
//! It does two things only, to keep the trial small enough to read in one sitting:
//! - marks that it is alive, in a log file, so a real phone (5.1.4) can show the loader ran;
//! - stands in for `liblog.so` itself, forwarding the one symbol `libapp.so` imports from it
//!   (`__android_log_write`) to the system library, so Discord's own logging still works.
//!
//! Nothing here hooks the bridge or starts the engine yet: that is for Stage 5.2, once a phone
//! confirms this loads at all.

// Used by the bridge hooks, which come next.
#[cfg(test)]
mod counts;
#[cfg(test)]
mod guests;
#[cfg(test)]
mod image;

// `.init_array` is an ELF mechanism: on any other target (a developer's own machine running
// `cargo check --workspace`, say) there is nothing sound to build here at all.
#[cfg(target_os = "android")]
mod log;

#[cfg(target_os = "android")]
mod imp {
    /// Runs when the dynamic linker loads this library, before `libapp.so`'s own code: an ELF
    /// `.init_array` entry, the same mechanism `ctor`-style crates use, written out by hand so
    /// this crate needs nothing beyond `libc`.
    #[used]
    #[unsafe(link_section = ".init_array")]
    static INIT: extern "C" fn() = on_load;

    extern "C" fn on_load() {
        // A constructor must never unwind into the dynamic linker.
        let _ = std::panic::catch_unwind(|| {
            crate::log::line(&format!("alive, pid {}", std::process::id()));
        });
    }
}
