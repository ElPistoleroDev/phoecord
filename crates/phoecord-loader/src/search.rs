//! One search of a client's exe at a time (the structural locators, seconds of every core), and
//! one ahead of time that keeps out of the way.
//!
//! `phoecord warm-client` searches a client before it is started: after a setup, for a downloaded
//! PhoeCord update, for a build Discord just installed. It says so with [`in_background`]: idle
//! priority and at most [`BACKGROUND_THREADS`] threads. A launch that comes meanwhile waits for
//! that search instead of starting its own ([`SearchLock::wait`]) and asks it to hurry: the search
//! then goes on with every core at normal priority.
//!
//! The lock is the open file `locators.lock` in PhoeCord's local folder: Windows lets go of it with
//! the process that held it, however that ended. On other systems nothing searches ahead of time
//! and there is no lock.

use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const LOCK_FILE: &str = "locators.lock";
/// There while a launch waits for a search in the background.
pub const HURRY_FILE: &str = "locators.hurry";

/// The most threads a search in the background uses.
pub const BACKGROUND_THREADS: usize = 2;

/// How long a start waits for another process's search before it runs its own.
pub const WAIT: Duration = Duration::from_secs(120);

/// How often a waiting process looks again, and a search in the background for one waiting.
const POLL: Duration = Duration::from_millis(100);

static BACKGROUND: AtomicBool = AtomicBool::new(false);

/// From here on this process searches in the background: idle priority, few threads. It stops
/// doing so when a launch waits for it.
pub fn in_background() {
    BACKGROUND.store(true, Ordering::Relaxed);
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    phoecord_sigs::limit_threads((cores / 4).clamp(1, BACKGROUND_THREADS));
    set_priority(true);
}

fn is_background() -> bool {
    BACKGROUND.load(Ordering::Relaxed)
}

/// Everything [`in_background`] held back is given.
fn hurry() {
    BACKGROUND.store(false, Ordering::Relaxed);
    phoecord_sigs::limit_threads(0);
    set_priority(false);
}

#[cfg(windows)]
fn set_priority(idle: bool) {
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, SetPriorityClass,
    };
    let class = if idle {
        IDLE_PRIORITY_CLASS
    } else {
        NORMAL_PRIORITY_CLASS
    };
    // SAFETY: the pseudo handle of this process is always valid, and the call takes no memory.
    unsafe { SetPriorityClass(GetCurrentProcess(), class) };
}

#[cfg(not(windows))]
fn set_priority(_: bool) {}

/// Held while this process searches; dropped, or ended with its process.
#[derive(Debug)]
pub struct SearchLock {
    #[cfg(windows)]
    _file: std::fs::File,
}

impl SearchLock {
    /// The lock in `dir`; `None` while another process holds it.
    #[cfg(windows)]
    fn take(dir: &Path) -> io::Result<Option<SearchLock>> {
        std::fs::create_dir_all(dir)?;
        Ok(alone(&dir.join(LOCK_FILE))?.map(|file| SearchLock { _file: file }))
    }

    #[cfg(not(windows))]
    fn take(_: &Path) -> io::Result<Option<SearchLock>> {
        Ok(Some(SearchLock {}))
    }

    /// The lock in `dir`, waited for at most `limit`. `None`: it cannot be had, and the caller
    /// searches without it, as a start must not fail over it.
    pub fn wait(dir: &Path, limit: Duration) -> Option<SearchLock> {
        let began = Instant::now();
        let mut asked = false;
        let hurry = dir.join(HURRY_FILE);
        loop {
            let lock = SearchLock::take(dir);
            if !matches!(lock, Ok(None)) || began.elapsed() >= limit {
                if asked {
                    let _ = std::fs::remove_file(&hurry);
                }
                return lock.ok().flatten();
            }
            // Asked for on every look: the search clears a mark of an earlier start as it begins.
            if !is_background() {
                asked = true;
                let _ = std::fs::write(&hurry, b"");
            }
            std::thread::sleep(POLL);
        }
    }

    /// Runs `search`; one in the background speeds up as soon as another process waits for it.
    pub fn run<T>(self, dir: &Path, search: impl FnOnce() -> T) -> T {
        if !is_background() {
            return search();
        }
        let mark = dir.join(HURRY_FILE);
        let _ = std::fs::remove_file(&mark);
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let watch = std::thread::Builder::new().spawn_scoped(scope, || {
                while !done.load(Ordering::Relaxed) {
                    if mark.exists() {
                        hurry();
                        break;
                    }
                    std::thread::park_timeout(POLL);
                }
            });
            let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(search));
            done.store(true, Ordering::Relaxed);
            if let Ok(watch) = watch {
                watch.thread().unpark();
            }
            found.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        })
    }
}

/// `file` opened for this process alone; `None` while another one has it open.
#[cfg(windows)]
fn alone(file: &Path) -> io::Result<Option<std::fs::File>> {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARING_VIOLATION: i32 = 32;
    match std::fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(file)
    {
        Ok(f) => Ok(Some(f)),
        Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Puts `bytes` at `path` through a temporary file, so a process that ends meanwhile leaves the
/// old file, never half a new one. Two processes doing so at once: one of them fails.
pub(crate) fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let mut options = std::fs::File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    let mut file = options.open(&tmp)?;
    file.write_all(bytes)?;
    drop(file);
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_replaced_whole_and_a_left_over_temporary_one_is_no_trouble() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("in").join("locators.json");
        write_whole(&file, b"one").unwrap();
        // What a process that was ended while it wrote leaves.
        std::fs::write(file.with_extension("json.tmp"), b"half of someth").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"one");
        write_whole(&file, b"two").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        assert!(!file.with_extension("json.tmp").exists());
    }

    #[cfg(windows)]
    #[test]
    fn one_search_at_a_time_and_the_files_of_an_ended_one_block_nobody() {
        let t = tempfile::tempdir().unwrap();
        // A search that was ended: both files are there, nobody has them open.
        std::fs::write(t.path().join(LOCK_FILE), b"").unwrap();
        std::fs::write(t.path().join(HURRY_FILE), b"").unwrap();
        let short = Duration::from_millis(250);
        let lock = SearchLock::wait(t.path(), short).expect("free");
        assert!(SearchLock::wait(t.path(), short).is_none(), "held");
        assert!(
            !t.path().join(HURRY_FILE).exists(),
            "the mark goes with the one who waited"
        );
        drop(lock);
        assert!(SearchLock::wait(t.path(), short).is_some());
    }
}
