//! 5.2.3: after two starts in a row that crashed or hung, the plugins are switched off, so that
//! one that breaks Discord cannot keep the user out of the chat where `/phoecord toggle` is typed.
//!
//! Nobody watches the app from outside here, so each start asks Android how the last one ended
//! (`ActivityManager.getHistoricalProcessExitReasons`, Android 11 and later). Only a crash or a
//! hang that Android saw counts: an app swiped away or closed for memory proves nothing. On
//! Android 9 and 10 there is nobody to ask, and nothing is ever switched off.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

/// Bad starts in a row before the plugins go off.
const LIMIT: usize = 2;
/// A process that lived longer had a good start, however it ended.
const STEADY: Duration = Duration::from_secs(75);
/// How old a bad start may be and still count.
const KEEP: Duration = Duration::from_secs(3 * 24 * 60 * 60);

// `ApplicationExitInfo.REASON_*`.
const CRASH: i32 = 4;
const CRASH_NATIVE: i32 = 5;
const ANR: i32 = 6;

/// How one process of the app ended, as Android tells it. Times are milliseconds since 1970.
#[derive(Clone, Copy, Debug)]
pub struct Exit {
    pub pid: i32,
    pub reason: i32,
    pub at: u64,
}

/// Writes this start into `file` and says whether the plugins have to go off for it. A file that
/// is missing or cannot be read counts as no bad start.
pub fn begin(file: &Path, pid: i32, now: u64, exits: &[Exit]) -> anyhow::Result<bool> {
    let last: Value = std::fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let mut bad: Vec<u64> = last["bad"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect();
    if let (Some(last_pid), Some(began)) = (last["pid"].as_i64(), last["at"].as_u64()) {
        // A pid is used again, but never for a process that ended before it began.
        let end = exits
            .iter()
            .filter(|e| i64::from(e.pid) == last_pid && e.at >= began)
            .min_by_key(|e| e.at);
        if let Some(end) = end {
            if u128::from(end.at - began) > STEADY.as_millis() {
                bad.clear();
            } else if matches!(end.reason, CRASH | CRASH_NATIVE | ANR) {
                bad.push(began);
            }
        }
    }
    bad.retain(|&at| u128::from(now.saturating_sub(at)) <= KEEP.as_millis());
    let off = bad.len() >= LIMIT;
    if off {
        bad.clear();
    }
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let state = json!({"pid": pid, "at": now, "bad": bad});
    phoecord_core::atomic::write(file, state.to_string().as_bytes())?;
    Ok(off)
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: i32 = 10;

    struct Starts {
        file: std::path::PathBuf,
        now: u64,
        pid: i32,
        exits: Vec<Exit>,
    }

    impl Starts {
        fn new(name: &str) -> Starts {
            let name = format!("phoecord-starts-{name}-{}", std::process::id());
            let file = std::env::temp_dir().join(name).join("starts.json");
            let _ = std::fs::remove_dir_all(file.parent().unwrap());
            Starts {
                file,
                now: 1_000_000_000,
                pid: 100,
                exits: Vec::new(),
            }
        }

        /// A start that ends after `lived` seconds; whether the plugins went off for it.
        fn start(&mut self, reason: i32, lived: u64) -> bool {
            self.pid += 1;
            let off = begin(&self.file, self.pid, self.now, &self.exits).unwrap();
            self.now += lived * 1000;
            self.exits.push(Exit {
                pid: self.pid,
                reason,
                at: self.now,
            });
            self.now += 1000;
            off
        }
    }

    #[test]
    fn two_crashes_in_a_row_switch_off_once() {
        let mut s = Starts::new("two");
        assert!(!s.start(CRASH_NATIVE, 3));
        assert!(!s.start(ANR, 20));
        assert!(s.start(USER, 3));
        assert!(!s.start(USER, 3), "the count starts again");
    }

    #[test]
    fn a_good_start_between_clears_and_a_closed_app_does_not_count() {
        let mut s = Starts::new("good");
        s.start(CRASH, 3);
        s.start(CRASH, 600);
        s.start(CRASH, 3);
        assert!(!s.start(USER, 3), "a long run between them");
        s.start(USER, 3);
        s.start(CRASH, 3);
        assert!(s.start(USER, 3), "a quick close leaves the count as it was");
    }

    #[test]
    fn old_crashes_unknown_ends_and_reused_pids_do_not_count() {
        let mut s = Starts::new("old");
        s.start(CRASH, 3);
        s.now += KEEP.as_millis() as u64;
        s.start(CRASH, 3);
        assert!(!s.start(USER, 3));

        let mut s = Starts::new("unknown");
        for _ in 0..4 {
            s.start(CRASH, 3);
            s.exits.clear();
        }
        let before = Exit {
            pid: s.pid + 1,
            reason: CRASH,
            at: 5,
        };
        s.exits.push(before);
        s.start(USER, 3);
        s.exits.retain(|e| e.at == 5);
        assert!(!s.start(USER, 3));
    }

    #[test]
    fn a_broken_file_is_replaced() {
        let mut s = Starts::new("broken");
        std::fs::create_dir_all(s.file.parent().unwrap()).unwrap();
        std::fs::write(&s.file, b"{").unwrap();
        assert!(!s.start(CRASH, 3));
        assert!(!s.start(CRASH, 3));
        assert!(s.start(CRASH, 3));
    }
}
