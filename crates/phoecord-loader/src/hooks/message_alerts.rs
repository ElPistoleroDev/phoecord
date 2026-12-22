//! Message alerts, toast and sound, for an account outside Phoenix's access experiment (#1096).
//!
//! `hooks::access_gate` carries such an account past the "No Access" screen, but the client also
//! keeps its message alerts back: before anything else about an alert it asks the access module
//! whether alerts are held (`phoecord_sigs::locate::alert_hold`) and drops them silently while
//! the answer is not 0. This detour asks the client's own function, so its answer can be logged,
//! and tells the caller 0. The user's settings, mutes and focus are checked after it as always.
//! macOS and Linux do their part of this in `entry.rs::patch_access` (`access_enforced`).
//!
//! Follows `[phoenix] access_gate`: `false` leaves the hook out. Not installed on a gate-only
//! start, which runs no structural locators. Not seen live yet.

/// What the client's own function answered, for `loader.log`.
fn answer_line(answer: u8) -> String {
    let what = match answer {
        0 => "this account's alerts are not held back; missing ones have another cause",
        1 => {
            "this account's access is not known yet, the client would hold its alerts back; \
              let through"
        }
        2 => {
            "this account has no access of its own, the client would hold its alerts back; \
              let through"
        }
        _ => "an answer PhoeCord does not know; let through",
    };
    format!("message_alerts: the client answers {answer}: {what}")
}

/// Marks `answer` as seen in `seen` (a bit per answer, the last for all from 7 up); whether it is
/// new.
fn first_time(seen: &std::sync::atomic::AtomicU8, answer: u8) -> bool {
    let bit = 1u8 << answer.min(7);
    seen.fetch_or(bit, std::sync::atomic::Ordering::Relaxed) & bit == 0
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub use detour::prepare;

#[cfg(all(windows, target_arch = "x86_64"))]
mod detour {
    use super::{answer_line, first_time};
    use crate::hook::{HookError, HookSet};
    use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

    /// `fn(client: &Client) -> u8`.
    type Hold = unsafe extern "C-unwind" fn(usize) -> u8;

    static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
    static SEEN: AtomicU8 = AtomicU8::new(0);

    unsafe extern "C-unwind" fn entry(client: usize) -> u8 {
        let original = ORIGINAL.load(Ordering::Acquire);
        if original != 0 {
            // SAFETY: `original` is the relocated entry of the function this detour stands in
            // for, called with the argument its caller gave.
            let answer = unsafe { std::mem::transmute::<usize, Hold>(original)(client) };
            // Each answer once, so at most a few lines a run.
            if first_time(&SEEN, answer) {
                crate::log::Logger::from_env().log(&answer_line(answer));
            }
        }
        0
    }

    /// Adds the detour on `hold` to `set`. Not installed until the set is.
    ///
    /// # Safety
    /// `hold` must be the entry of the access module's "are alerts held?" (Win64: `rcx` the
    /// client, the answer in `al`), as the structural locator finds it in this image.
    pub unsafe fn prepare(set: &mut HookSet, hold: usize) -> Result<(), HookError> {
        // SAFETY: forwarded from the caller's contract.
        let hook = unsafe { set.add(hold as *const (), entry as *const ()) }?;
        ORIGINAL.store(hook.original() as usize, Ordering::Release);
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_held_alert_goes_through() {
            #[inline(never)]
            unsafe extern "C-unwind" fn held(client: usize) -> u8 {
                std::hint::black_box(if client == 7 { 2 } else { 1 })
            }
            let held = std::hint::black_box(held as Hold);
            let mut set = HookSet::new();
            // SAFETY: `held` has the hold's signature and is only called on this thread.
            unsafe {
                assert_eq!(held(7), 2);
                set.install_new(|set| prepare(set, held as usize)).unwrap();
                assert_eq!(held(7), 0);
                assert_eq!(SEEN.load(Ordering::Relaxed), 1 << 2);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_answer_is_new_once() {
        let seen = std::sync::atomic::AtomicU8::new(0);
        assert!(first_time(&seen, 0));
        assert!(first_time(&seen, 2));
        assert!(!first_time(&seen, 2));
        assert!(first_time(&seen, 200));
        assert!(!first_time(&seen, 255));
    }

    #[test]
    fn the_line_says_what_the_answer_means() {
        assert!(answer_line(0).contains("another cause"));
        assert!(answer_line(2).contains("no access of its own"));
        assert!(!answer_line(2).contains("  "));
    }
}
