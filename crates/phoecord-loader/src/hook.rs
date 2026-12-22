//! Inline detours (`retour`), installed and removed with every other thread of the process
//! suspended.
//!
//! The same engine on Windows and on Linux (task 3.4.3). Under it, the detour that relocates the
//! target's first instructions into a trampoline within ±2 GB of it is `retour::RawDetour` on
//! Windows and [`crate::linux::detour::RawDetour`] on Linux (`retour` does not build for x86-64
//! Linux); holding the other threads still is `SuspendThread` and `GetThreadContext` here, a
//! signal handler that parks each thread on Linux ([`crate::linux::suspend`]).
//!
//! Creating a detour (trampoline allocation, instruction decoding) happens first, with the
//! process running. Only the final patch (`enable` / `disable`) runs inside the suspended window,
//! and nothing there logs. A suspended thread may hold a lock, the heap's above all, and whoever
//! waits for it in the window waits for ever. Linux and macOS therefore allocate nothing there.
//! Windows cannot: `retour` collects the patched pages' old protection into a `Vec`. So the
//! process heap is locked before the first thread is suspended and unlocked after the last one is
//! resumed, which leaves the patching thread as its only possible owner.
//! If a suspended thread's instruction pointer sits inside a function about to be patched, the
//! threads are resumed and the attempt is retried a few times instead of patching under it.

#[cfg(target_os = "linux")]
use crate::linux::detour::RawDetour;
#[cfg(target_os = "macos")]
use crate::macos::detour::RawDetour;
#[cfg(windows)]
use retour::RawDetour;
use std::{
    fmt,
    mem::ManuallyDrop,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
        },
        Memory::{GetProcessHeap, HeapLock, HeapUnlock},
        Threading::{
            GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread, SuspendThread,
            THREAD_GET_CONTEXT, THREAD_SUSPEND_RESUME,
        },
    },
};

#[derive(Debug)]
pub enum HookError {
    Detour(String),
    /// A patch that failed while the other threads were held: a fixed text, since nothing in
    /// that window may allocate (Linux).
    Patch(&'static str),
    /// Another thread kept executing inside a patch site; nothing was patched.
    Busy,
    /// A thread of the process could not be suspended.
    Suspend,
    /// Linux: a thread did not stop, and which (made once the others run again).
    Stuck(String),
}

impl fmt::Display for HookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HookError::Detour(e) => write!(f, "detour error: {e}"),
            HookError::Patch(e) => write!(f, "patch error: {e}"),
            HookError::Busy => f.write_str("a thread was executing inside the patch site"),
            HookError::Suspend => f.write_str("could not suspend all threads"),
            HookError::Stuck(why) => write!(f, "could not suspend all threads: {why}"),
        }
    }
}

impl std::error::Error for HookError {}

#[cfg(target_os = "linux")]
impl From<crate::linux::detour::DetourError> for HookError {
    fn from(e: crate::linux::detour::DetourError) -> Self {
        use crate::linux::detour::DetourError;
        match e {
            DetourError::Setup(s) => HookError::Detour(s),
            DetourError::Patch(s) => HookError::Patch(s),
        }
    }
}

#[cfg(target_os = "macos")]
impl From<crate::macos::detour::DetourError> for HookError {
    fn from(e: crate::macos::detour::DetourError) -> Self {
        use crate::macos::detour::DetourError;
        match e {
            DetourError::Setup(s) => HookError::Detour(s),
            DetourError::Patch(s) => HookError::Patch(s),
        }
    }
}

#[cfg(windows)]
impl From<retour::Error> for HookError {
    fn from(e: retour::Error) -> Self {
        HookError::Detour(e.to_string())
    }
}

/// Bytes at a patch site that must not be executing while it is rewritten. A 64-bit jump
/// sequence is at most 14 bytes; 16 leaves some slack.
const PATCH_SPAN: usize = 16;

/// Held around every call into `retour` and around every suspended window. `retour` takes a lock
/// of its own both to create and to patch a detour, so a thread suspended while creating or
/// dropping one would block the patching thread for ever; and two threads suspending "all other
/// threads" at once would suspend each other.
pub(crate) fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    // The lock guards no data, so a panic while it was held leaves nothing broken.
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One prepared detour.
pub struct Hook {
    raw: ManuallyDrop<RawDetour>,
    target: usize,
}

impl Drop for Hook {
    fn drop(&mut self) {
        let _serial = serial();
        // SAFETY: `raw` is dropped here only, and not used afterwards.
        unsafe { ManuallyDrop::drop(&mut self.raw) };
    }
}

impl Hook {
    /// Entry of the relocated original function; call it from the detour to run the real code.
    pub fn original(&self) -> *const () {
        std::ptr::from_ref(self.raw.trampoline())
    }

    pub fn is_enabled(&self) -> bool {
        self.raw.is_enabled()
    }

    /// # Safety
    /// Every other thread must be suspended and none may execute inside the patch site.
    unsafe fn set_enabled(&self, on: bool) -> Result<(), HookError> {
        // SAFETY: forwarded from the caller's contract.
        unsafe {
            if on {
                self.raw.enable()
            } else {
                self.raw.disable()
            }
            .map_err(HookError::from)
        }
    }
}

/// The lock of the process heap (the one Rust allocates from), held by this thread until drop.
/// The lock is recursive: this thread goes on allocating, the others wait.
#[cfg(windows)]
struct HeapHeld(HANDLE);

#[cfg(windows)]
impl HeapHeld {
    fn take() -> Option<HeapHeld> {
        // SAFETY: the process heap's handle lives as long as the process; a successful lock is
        // released once, by `drop`, on this thread (the handle keeps the type off other threads).
        unsafe {
            let heap = GetProcessHeap();
            (HeapLock(heap) != 0).then(|| HeapHeld(heap))
        }
    }
}

#[cfg(windows)]
impl Drop for HeapHeld {
    fn drop(&mut self) {
        // SAFETY: this thread locked the heap in `take`.
        unsafe { HeapUnlock(self.0) };
    }
}

/// All suspended threads of this process except the caller, resumed on drop.
#[cfg(windows)]
struct Suspended {
    handles: Vec<HANDLE>,
    /// Dropped after `Suspended::drop` has resumed the threads.
    _heap: HeapHeld,
}

#[cfg(windows)]
impl Suspended {
    fn thread_ids() -> Option<Vec<u32>> {
        // SAFETY: plain Win32 calls; the snapshot handle is closed below and `entry.dwSize` is set
        // as the API requires.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snap == INVALID_HANDLE_VALUE {
                return None;
            }
            let (pid, me) = (GetCurrentProcessId(), GetCurrentThreadId());
            let mut entry: THREADENTRY32 = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
            let mut ids = Vec::new();
            let mut ok = Thread32First(snap, &mut entry) != 0;
            while ok {
                if entry.th32OwnerProcessID == pid && entry.th32ThreadID != me {
                    ids.push(entry.th32ThreadID);
                }
                ok = Thread32Next(snap, &mut entry) != 0;
            }
            CloseHandle(snap);
            Some(ids)
        }
    }

    /// Suspends every other thread, with the process heap locked first ([`HeapHeld`]).
    fn all_other_threads() -> Result<Suspended, HookError> {
        let ids = Self::thread_ids().ok_or(HookError::Suspend)?;
        let mut open: Vec<HANDLE> = Vec::with_capacity(ids.len());
        for id in ids {
            // SAFETY: plain Win32 call; a null result (thread already gone) is skipped.
            let h = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT, 0, id) };
            if !h.is_null() {
                open.push(h);
            }
        }
        let mut guard = Suspended {
            handles: Vec::with_capacity(open.len()),
            _heap: HeapHeld::take().ok_or(HookError::Suspend)?,
        };
        for h in open {
            // SAFETY: `h` is a thread handle we own. A thread that exited between the snapshot
            // and now fails with u32::MAX and is simply closed.
            if unsafe { SuspendThread(h) } == u32::MAX {
                // SAFETY: closing the handle we opened.
                unsafe { CloseHandle(h) };
            } else {
                guard.handles.push(h);
            }
        }
        Ok(guard)
    }

    /// True if any suspended thread is executing within `PATCH_SPAN` bytes after one of `sites`.
    #[cfg(target_arch = "x86_64")]
    fn any_inside(&self, sites: &[usize]) -> bool {
        use windows_sys::Win32::System::Diagnostics::Debug::{
            CONTEXT, CONTEXT_CONTROL_AMD64, GetThreadContext,
        };
        self.handles.iter().any(|&h| {
            // SAFETY: CONTEXT is plain data; `ContextFlags` is set before the call, and `h` is a
            // suspended thread handle opened with THREAD_GET_CONTEXT.
            let rip = unsafe {
                // GetThreadContext requires a 16-byte aligned CONTEXT (fails with 998 otherwise).
                #[repr(align(16))]
                struct Aligned(CONTEXT);
                let mut ctx: Aligned = std::mem::zeroed();
                ctx.0.ContextFlags = CONTEXT_CONTROL_AMD64;
                if GetThreadContext(h, &mut ctx.0) == 0 {
                    return true; // cannot tell: assume the worst
                }
                ctx.0.Rip as usize
            };
            sites.iter().any(|&s| rip >= s && rip < s + PATCH_SPAN)
        })
    }

    #[cfg(not(target_arch = "x86_64"))]
    fn any_inside(&self, _sites: &[usize]) -> bool {
        false
    }
}

#[cfg(windows)]
impl Drop for Suspended {
    fn drop(&mut self) {
        for &h in &self.handles {
            // SAFETY: `h` is a suspended thread handle we own.
            unsafe {
                ResumeThread(h);
                CloseHandle(h);
            }
        }
    }
}

/// Runs `patch` with the other threads suspended and none of them inside `sites`.
pub(crate) fn while_suspended<R>(
    sites: &[usize],
    patch: impl FnOnce() -> R,
) -> Result<R, HookError> {
    // Taken before the first thread is suspended, released after the last one is resumed.
    let _serial = serial();
    // Linux: a round a thread did not answer is tried again after a growing pause (a thread in an
    // uninterruptible wait answers once it is out).
    let mut stuck = 0u32;
    for _ in 0..20 {
        let guard = match Suspended::all_other_threads() {
            Ok(g) => g,
            Err(HookError::Stuck(_)) if stuck < 6 => {
                stuck += 1;
                std::thread::sleep(std::time::Duration::from_millis(20u64 << stuck));
                continue;
            }
            Err(e) => return Err(e),
        };
        if guard.any_inside(sites) {
            drop(guard);
            // Gives the busy thread time to leave.
            std::thread::sleep(std::time::Duration::from_millis(1));
            continue;
        }
        let r = patch();
        drop(guard);
        return Ok(r);
    }
    Err(HookError::Busy)
}

/// Linux: the other threads parked in a signal handler ([`crate::linux::suspend`]), released on
/// drop.
#[cfg(target_os = "linux")]
struct Suspended(crate::linux::suspend::Suspended);

#[cfg(target_os = "linux")]
impl Suspended {
    fn all_other_threads() -> Result<Suspended, HookError> {
        crate::linux::suspend::Suspended::all_other_threads().map(Suspended)
    }

    fn any_inside(&self, sites: &[usize]) -> bool {
        self.0.any_inside(sites, PATCH_SPAN)
    }
}

/// macOS: the other threads held by Mach's `thread_suspend` ([`crate::macos::suspend`]), resumed
/// on drop.
#[cfg(target_os = "macos")]
struct Suspended(crate::macos::suspend::Suspended);

#[cfg(target_os = "macos")]
impl Suspended {
    fn all_other_threads() -> Result<Suspended, HookError> {
        crate::macos::suspend::Suspended::all_other_threads()
            .map(Suspended)
            .ok_or(HookError::Suspend)
    }

    fn any_inside(&self, sites: &[usize]) -> bool {
        self.0.any_inside(sites, PATCH_SPAN)
    }
}

/// A set of detours installed and removed together.
#[derive(Default)]
pub struct HookSet {
    hooks: Vec<Arc<Hook>>,
}

impl HookSet {
    pub fn new() -> HookSet {
        HookSet::default()
    }

    /// Prepares a detour from `target` to `detour` (not active until [`install_all`]). The
    /// returned handle gives access to the original through [`Hook::original`].
    ///
    /// # Safety
    /// `target` must be the entry of a function with enough relocatable bytes at its start, and
    /// `detour` must be a function with the same signature and ABI.
    ///
    /// [`install_all`]: HookSet::install_all
    pub unsafe fn add(
        &mut self,
        target: *const (),
        detour: *const (),
    ) -> Result<Arc<Hook>, HookError> {
        let raw = {
            let _serial = serial();
            // SAFETY: forwarded from the caller's contract.
            unsafe { RawDetour::new(target, detour) }?
        };
        let hook = Arc::new(Hook {
            raw: ManuallyDrop::new(raw),
            target: target as usize,
        });
        self.hooks.push(hook.clone());
        Ok(hook)
    }

    pub fn len(&self) -> usize {
        self.hooks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hooks.is_empty()
    }

    fn set_all(&self, on: bool) -> Result<(), HookError> {
        let sites: Vec<usize> = self
            .hooks
            .iter()
            .filter(|h| h.is_enabled() != on)
            .map(|h| h.target)
            .collect();
        if sites.is_empty() {
            return Ok(());
        }
        while_suspended(&sites, || {
            for h in self.hooks.iter().filter(|h| h.is_enabled() != on) {
                // SAFETY: other threads are suspended and none is inside a patch site.
                unsafe { h.set_enabled(on)? };
            }
            Ok::<(), HookError>(())
        })?
    }

    /// Activates every hook.
    pub fn install_all(&self) -> Result<(), HookError> {
        self.set_all(true)
    }

    /// Restores the original code of every hook.
    pub fn uninstall_all(&self) -> Result<(), HookError> {
        self.set_all(false)
    }

    /// Takes out the hooks added after the set held `len`, so a caller whose install failed half
    /// way leaves the set as it found it: the ones already enabled are disabled first, then all
    /// of them are dropped. On an error they stay in the set (a detour that may still be
    /// active is never dropped).
    pub fn roll_back(&mut self, len: usize) -> Result<(), HookError> {
        if len >= self.hooks.len() {
            return Ok(());
        }
        let added = &self.hooks[len..];
        let sites: Vec<usize> = added
            .iter()
            .filter(|h| h.is_enabled())
            .map(|h| h.target)
            .collect();
        if !sites.is_empty() {
            while_suspended(&sites, || {
                for h in added.iter().filter(|h| h.is_enabled()) {
                    // SAFETY: other threads are suspended and none is inside a patch site.
                    unsafe { h.set_enabled(false)? };
                }
                Ok::<(), HookError>(())
            })??;
        }
        self.hooks.truncate(len);
        Ok(())
    }
}

/// The hooks of this process, so that unloading the DLL can remove them.
pub fn global() -> &'static Mutex<HookSet> {
    static SET: OnceLock<Mutex<HookSet>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HookSet::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[inline(never)]
    extern "C" fn target(x: i32) -> i32 {
        std::hint::black_box(x) * 2 + 1
    }

    extern "C" fn replacement(x: i32) -> i32 {
        std::hint::black_box(x) * 2 + 1000
    }

    /// A no-op style hook (calls through to the original) installs and uninstalls 100 times.
    #[test]
    fn install_uninstall_100_times() {
        let mut set = HookSet::new();
        // SAFETY: `target` and `replacement` share the signature `extern "C" fn(i32) -> i32`.
        let d = unsafe {
            set.add(
                target as extern "C" fn(i32) -> i32 as *const (),
                replacement as extern "C" fn(i32) -> i32 as *const (),
            )
        }
        .unwrap();
        for _ in 0..100 {
            set.install_all().unwrap();
            assert_eq!(target(3), 1006); // detour active
            // SAFETY: the trampoline is the relocated original with the same signature.
            let orig: extern "C" fn(i32) -> i32 = unsafe { std::mem::transmute(d.original()) };
            assert_eq!(orig(3), 7);
            set.uninstall_all().unwrap();
            assert_eq!(target(3), 7); // restored
        }
    }

    #[inline(never)]
    extern "C" fn kept(x: i32) -> i32 {
        std::hint::black_box(x) + 10
    }

    #[inline(never)]
    extern "C" fn rolled(x: i32) -> i32 {
        std::hint::black_box(x) + 20
    }

    extern "C" fn plus_1000(x: i32) -> i32 {
        std::hint::black_box(x) + 1000
    }

    /// A failed install takes out only what it added, enabled or not; the rest stays as it was.
    #[test]
    fn roll_back_takes_out_only_the_hooks_added_after() {
        let f = |f: extern "C" fn(i32) -> i32| f as *const ();
        let mut set = HookSet::new();
        // SAFETY: all three functions share the signature `extern "C" fn(i32) -> i32`.
        unsafe { set.add(f(kept), f(plus_1000)) }.unwrap();
        set.install_all().unwrap();
        let before = set.len();
        // SAFETY: as above.
        unsafe { set.add(f(rolled), f(plus_1000)) }.unwrap();
        set.install_all().unwrap();
        assert_eq!(rolled(1), 1001);
        set.roll_back(before).unwrap();
        assert_eq!(set.len(), before);
        assert_eq!(rolled(1), 21, "the rolled back detour is gone");
        assert_eq!(kept(1), 1001, "the earlier one stays installed");
        // Added and never installed: taken out the same way.
        // SAFETY: as above.
        unsafe { set.add(f(rolled), f(plus_1000)) }.unwrap();
        set.roll_back(before).unwrap();
        assert_eq!(set.len(), before);
        set.roll_back(before + 5).unwrap();
        set.uninstall_all().unwrap();
        assert_eq!(kept(1), 11);
    }

    #[inline(never)]
    extern "C" fn busy(x: i32) -> i32 {
        std::hint::black_box(x).wrapping_mul(3)
    }

    extern "C" fn busy_detour(x: i32) -> i32 {
        std::hint::black_box(x).wrapping_mul(3).wrapping_add(1)
    }

    /// Threads keep calling the target while it is hooked and unhooked: each call sees the whole
    /// original or the whole detour, never a half-written jump.
    #[test]
    fn hooking_under_busy_threads() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let f = |f: extern "C" fn(i32) -> i32| f as *const ();
        let stop = Arc::new(AtomicBool::new(false));
        let callers: Vec<_> = (0..3)
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    let mut calls = 0u64;
                    while !stop.load(Ordering::Relaxed) {
                        let r = busy(7);
                        assert!(r == 21 || r == 22, "a call returned {r}");
                        calls += 1;
                    }
                    calls
                })
            })
            .collect();
        let mut set = HookSet::new();
        // SAFETY: both functions share the signature `extern "C" fn(i32) -> i32`.
        unsafe { set.add(f(busy), f(busy_detour)) }.unwrap();
        for _ in 0..50 {
            set.install_all().unwrap();
            assert_eq!(busy(7), 22);
            set.uninstall_all().unwrap();
            assert_eq!(busy(7), 21);
        }
        stop.store(true, Ordering::Relaxed);
        for c in callers {
            assert!(c.join().unwrap() > 0);
        }
    }

    /// `retour` allocates inside the window (module docs), so the heap must be usable there while
    /// other threads allocate. Blocks of this size take the heap's lock; without
    /// [`HeapHeld`] this test never ends.
    #[cfg(windows)]
    #[test]
    fn the_suspended_window_may_use_the_heap() {
        use std::hint::black_box;
        use std::sync::atomic::{AtomicBool, Ordering};
        const BLOCK: usize = 64 * 1024;
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            for _ in 0..2 {
                s.spawn(|| {
                    while !stop.load(Ordering::Relaxed) {
                        drop(black_box(Vec::<u8>::with_capacity(BLOCK)));
                    }
                });
            }
            for _ in 0..100 {
                while_suspended(&[], || drop(black_box(Vec::<u8>::with_capacity(BLOCK)))).unwrap();
            }
            stop.store(true, Ordering::Relaxed);
        });
    }

    #[test]
    fn empty_set_is_a_no_op() {
        let set = HookSet::new();
        assert!(set.is_empty());
        set.install_all().unwrap();
        set.uninstall_all().unwrap();
    }
}
