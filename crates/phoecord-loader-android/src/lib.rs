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
mod imp {
    use std::ffi::{c_char, c_int, c_void};
    use std::sync::OnceLock;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Where the "I loaded" mark goes. Not the app's real private directory (reaching that
    /// needs a JNI `Context`, which nothing here has yet): `adb shell run-as com.discord cat
    /// files/...` can still read it, because this process owns it.
    const LOG_PATH: &str = "/data/data/com.discord/files/phoecord_loader.log";

    /// Runs when the dynamic linker loads this library, before `libapp.so`'s own code: an ELF
    /// `.init_array` entry, the same mechanism `ctor`-style crates use, written out by hand so
    /// this crate needs nothing beyond `libc`.
    #[used]
    #[unsafe(link_section = ".init_array")]
    static INIT: extern "C" fn() = on_load;

    extern "C" fn on_load() {
        // A constructor must never unwind into the dynamic linker: catch_unwind turns a panic
        // in mark_alive into a quiet no-op instead of aborting Discord's own startup.
        let _ = std::panic::catch_unwind(mark_alive);
    }

    fn mark_alive() {
        use std::io::Write as _;
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        // Errors (missing dir, no permission on this build) are swallowed on purpose: a loader
        // that cannot log must still let Discord start normally.
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(LOG_PATH)
        {
            let _ = writeln!(
                file,
                "{since_epoch} phoecord loader: alive, pid {}",
                std::process::id()
            );
        }
    }

    /// `libapp.so`'s only import from the `liblog.so` it thinks it still has.
    ///
    /// # Safety
    /// Called by Discord's own code with whatever `tag`/`text` pointers Android logging always
    /// takes (non-null, NUL-terminated, valid for the call's duration); forwarded unchanged.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn __android_log_write(
        prio: c_int,
        tag: *const c_char,
        text: *const c_char,
    ) -> c_int {
        match real_log_write() {
            // SAFETY: real_log_write only returns a pointer it got from dlsym on the system
            // liblog.so's own __android_log_write, and tag/text carry the caller's contract
            // above.
            Some(f) => unsafe { f(prio, tag, text) },
            None => 0,
        }
    }

    type LogWrite = unsafe extern "C" fn(c_int, *const c_char, *const c_char) -> c_int;

    /// The system `liblog.so`'s real `__android_log_write`, found once by name (this library
    /// having taken the `liblog.so` *name* in `libapp.so`'s needed list, not the library
    /// itself).
    fn real_log_write() -> Option<LogWrite> {
        static REAL: OnceLock<Option<LogWrite>> = OnceLock::new();
        *REAL.get_or_init(|| {
            // SAFETY: "liblog.so" and "__android_log_write" are fixed, NUL-terminated C
            // literals; dlopen/dlsym's return values are checked for null before use.
            unsafe {
                let handle = libc::dlopen(c"liblog.so".as_ptr(), libc::RTLD_NOW);
                if handle.is_null() {
                    return None;
                }
                let sym = libc::dlsym(handle, c"__android_log_write".as_ptr());
                if sym.is_null() {
                    None
                } else {
                    Some(std::mem::transmute::<*mut c_void, LogWrite>(sym))
                }
            }
        })
    }
}
