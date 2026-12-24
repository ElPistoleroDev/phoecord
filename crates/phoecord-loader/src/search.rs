//! One search of a client's exe at a time (the structural locators, seconds of every core), and
//! one ahead of time that keeps out of the way.
//!
//! `phoecord warm-client` searches a client before it is started: after a setup, for a downloaded
//! PhoeCord update, for a build Discord just installed. It says so with [`in_background`]: idle
//! priority and at most [`BACKGROUND_THREADS`] threads. A launch that comes meanwhile waits for
//! that search instead of starting its own ([`SearchLock::wait`]) and asks it to hurry: the search
//! then goes on with every core at normal priority. On battery, behind a full-screen program or
//! with little free memory it does not start at all ([`put_off`]).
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
pub const WAIT: Duration = Duration::from_secs(40);

/// How often a waiting process looks again, and a search in the background for one waiting.
const POLL: Duration = Duration::from_millis(100);

/// What `phoecord warm-client` exits with when it put its search off ([`put_off`]).
pub const PUT_OFF_EXIT: i32 = 75;

/// Free memory a search in the background leaves alone: it reads an exe of over 500 MB whole.
#[cfg(any(windows, test))]
const FREE_MEMORY: u64 = 2 << 30;

/// What decides whether a search ahead of time may start now.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug)]
struct Pc {
    on_battery: bool,
    /// A game, a film or a presentation is in front.
    full_screen: bool,
    /// Physical memory, in bytes.
    free_memory: u64,
}

#[cfg(any(windows, test))]
impl Pc {
    fn needed(self) -> Option<&'static str> {
        if self.on_battery {
            Some("the PC runs on battery")
        } else if self.full_screen {
            Some("a full-screen program is in front")
        } else if self.free_memory < FREE_MEMORY {
            Some("less than 2 GB of memory is free")
        } else {
            None
        }
    }

    /// What Windows does not tell counts as no obstacle.
    #[cfg(windows)]
    fn now() -> Pc {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        use windows_sys::Win32::UI::Shell::{
            QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
            SHQueryUserNotificationState,
        };
        /// `ACLineStatus` without mains power; 255 is unknown.
        const OFFLINE: u8 = 0;
        // SAFETY: plain integers, for which all zeros is a value.
        let mut power: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        // SAFETY: the pointer is to a live struct of the type the call fills.
        let on_battery =
            unsafe { GetSystemPowerStatus(&mut power) } != 0 && power.ACLineStatus == OFFLINE;
        let mut state = 0;
        // SAFETY: the pointer is to a live integer of the type the call fills.
        let full_screen = unsafe { SHQueryUserNotificationState(&mut state) } >= 0
            && matches!(
                state,
                QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
            );
        // SAFETY: plain integers, for which all zeros is a value.
        let mut memory: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        memory.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        // SAFETY: the pointer is to a live struct whose length field is set, as the call asks for.
        let told = unsafe { GlobalMemoryStatusEx(&mut memory) } != 0;
        Pc {
            on_battery,
            full_screen,
            free_memory: if told { memory.ullAvailPhys } else { u64::MAX },
        }
    }
}

/// Why a search ahead of time should not start now, as someone needs the PC; `None`: it may.
#[must_use]
pub fn put_off() -> Option<&'static str> {
    #[cfg(windows)]
    return Pc::now().needed();
    #[cfg(not(windows))]
    None
}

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

/// Puts `bytes` at `path` ([`change_whole`]).
pub(crate) fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    change_whole(path, |_| Ok(bytes.to_vec()))
}

/// Puts what `change` makes of the file at `path` (`None`: there is none) in its place, through a
/// temporary file, so a process that ends meanwhile leaves the old file, never half a new one. On
/// Windows two processes doing so at once take turns, and neither loses what the other wrote.
pub(crate) fn change_whole(
    path: &Path,
    change: impl Fn(Option<&[u8]>) -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let began = Instant::now();
    loop {
        match change_once(path, &change) {
            Err(e) if in_use(&e) && began.elapsed() < Duration::from_secs(1) => {
                std::thread::sleep(Duration::from_millis(10));
            }
            done => return done,
        }
    }
}

fn change_once(
    path: &Path,
    change: &impl Fn(Option<&[u8]>) -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("json.tmp");
    let mut options = std::fs::File::options();
    options.write(true).create(true).truncate(true);
    // Until it has its final name nobody else can write it; it may be read and renamed.
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
        let share = FILE_SHARE_READ | FILE_SHARE_DELETE;
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, share);
    }
    let mut file = options.open(&tmp)?;
    let old = std::fs::read(path).ok();
    file.write_all(&change(old.as_deref())?)?;
    std::fs::rename(&tmp, path)
}

/// Another process has the file open: a sharing violation, or access denied for a rename.
fn in_use(e: &io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32))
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
    fn changes_at_the_same_time_are_all_kept() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("locators.json");
        std::thread::scope(|s| {
            for n in 0..4u8 {
                let file = &file;
                s.spawn(move || {
                    for _ in 0..10 {
                        change_whole(file, |old| {
                            let mut all = old.unwrap_or_default().to_vec();
                            all.push(n);
                            Ok(all)
                        })
                        .unwrap();
                    }
                });
            }
        });
        let all = std::fs::read(&file).unwrap();
        for n in 0..4u8 {
            assert_eq!(all.iter().filter(|b| **b == n).count(), 10);
        }
    }

    #[test]
    fn a_search_ahead_of_time_is_put_off_while_the_pc_is_needed() {
        let idle = Pc {
            on_battery: false,
            full_screen: false,
            free_memory: 8 << 30,
        };
        assert_eq!(idle.needed(), None);
        for pc in [
            Pc {
                on_battery: true,
                ..idle
            },
            Pc {
                full_screen: true,
                ..idle
            },
            Pc {
                free_memory: (2 << 30) - 1,
                ..idle
            },
        ] {
            assert!(pc.needed().is_some(), "{pc:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn this_pc_can_be_asked() {
        assert!(Pc::now().free_memory > 0);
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
