//! 5.4.3: the recorder that writes down how Discord builds its screens
//! (`phoecord_android_ui::Recorder`), between the bridge and the log. It is for us, not for
//! users: on only when this was typed at a computer before Discord started,
//!
//! ```text
//! adb shell setprop debug.phoecord.record_screens 1
//! ```
//!
//! which needs no root and is gone when the phone starts anew. It gets what passes and gives
//! nothing back, so that no mistake in it can change what Discord draws.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use phoecord_android_ui::Recorder;

use crate::log;

/// What the property says: `None` when it is not set, cannot be read or is empty.
#[cfg(target_os = "android")]
pub fn asked() -> Option<bool> {
    const PROPERTY: &std::ffi::CStr = c"debug.phoecord.record_screens";
    let mut value = [0u8; libc::PROP_VALUE_MAX as usize];
    // SAFETY: the name ends with a NUL, and the system writes at most PROP_VALUE_MAX bytes, the
    // NUL among them.
    let len = unsafe { libc::__system_property_get(PROPERTY.as_ptr(), value.as_mut_ptr().cast()) };
    said(value.get(..usize::try_from(len).ok()?)?)
}

/// On for "1" and nothing else.
fn said(value: &[u8]) -> Option<bool> {
    (!value.is_empty()).then_some(value == b"1")
}

#[derive(Default)]
pub struct Watch {
    /// Read at every call on the bridge, so that a user's Discord pays one look at it.
    on: AtomicBool,
    recorder: Mutex<Option<Recorder>>,
}

impl Watch {
    pub fn start(&self, names: &[String]) {
        let mut recorder = Recorder::new(names);
        let lines = recorder.take_log();
        *self.recorder.lock().unwrap_or_else(PoisonError::into_inner) = Some(recorder);
        self.on.store(true, Ordering::Release);
        write(&lines);
    }

    /// Whether it was started and is still there.
    pub fn started(&self) -> bool {
        self.on.load(Ordering::Acquire)
    }

    /// Shows the recorder something, if there is one. After a panic there is none any more.
    pub fn see(&self, show: impl FnOnce(&mut Recorder)) {
        if !self.on.load(Ordering::Acquire) {
            return;
        }
        let seen = catch_unwind(AssertUnwindSafe(|| {
            let mut place = self.recorder.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(recorder) = place.as_mut() else {
                return Vec::new();
            };
            show(recorder);
            let lines = recorder.take_log();
            if recorder.finished() {
                self.on.store(false, Ordering::Release);
                *place = None;
            }
            lines
        }));
        match seen {
            Ok(lines) => write(&lines),
            Err(_) => {
                if self.on.swap(false, Ordering::AcqRel) {
                    log::line("screens: the recorder panicked and is off");
                }
            }
        }
    }
}

fn write(lines: &[String]) {
    for line in lines {
        log::line(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_one_switches_it_on_and_nothing_is_no_answer() {
        assert_eq!(said(b"1"), Some(true));
        assert_eq!(said(b""), None);
        for other in ["0", "true", "11", " 1", "1 ", "on"] {
            assert_eq!(said(other.as_bytes()), Some(false), "{other}");
        }
    }

    #[test]
    fn a_panic_is_the_end_of_it_and_goes_no_further() {
        let watch = Watch::default();
        let mut seen = 0;
        watch.see(|_| seen += 1);
        assert!(seen == 0 && !watch.started(), "off at first");
        watch.start(&["press".into()]);
        watch.see(|_| seen += 1);
        watch.see(|_| panic!("as the test wants"));
        watch.see(|_| seen += 1);
        assert!(seen == 1 && !watch.started());
    }
}
