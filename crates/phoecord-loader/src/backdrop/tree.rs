//! The client's own lower composition tree, on Windows.
//!
//! Windows gives a window two DirectComposition trees and refuses a second target for either
//! (`DCOMPOSITION_ERROR_WINDOW_ALREADY_COMPOSED`). Discord 2.0.102170 and later take both: the
//! upper one shows GPUI's frame, the lower one holds a plain surface of the window's colour (the
//! backdrop) and over it the visual its web pages go into. A picture of ours has to stand
//! between those two, and nothing can be asked for a window's tree afterwards, so it is noted
//! while the client makes it.
//!
//! What is watched is Windows' documented interface, not the client's code or GPUI's renderer:
//!
//! 1. [`early_install`] swaps the client's import of `DCompositionCreateDevice3` before its code
//!    runs. Nothing else happens until the client makes a composition device.
//! 2. The first `IDCompositionDesktopDevice` it gets has the slots of `CreateTargetForHwnd`,
//!    `IDCompositionTarget::SetRoot` and `IDCompositionVisual::AddVisual` swapped in `dcomp.dll`'s
//!    tables ([`watch`]). Each hook makes the client's own call with its own arguments first and
//!    returns its result; the rest is bookkeeping.
//! 3. Between `CreateTargetForHwnd(window, topmost = false)` and that target's `SetRoot`, on that
//!    thread, the visuals added are noted. The last one on top of the root is where the web pages
//!    go: [`Lower::put`] places a visual right under it.
//!
//! A client that leaves the lower tree free (older ones) has no [`Lower`], and
//! [`super::layer`] takes the tree itself. Should the client want it after that, [`take`] is
//! given up on the spot and the client's call made again: its web pages go first.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::DirectComposition::{
    IDCompositionDesktopDevice, IDCompositionDevice, IDCompositionDevice2, IDCompositionTarget,
    IDCompositionVisual,
};
use windows::core::{BOOL, GUID, HRESULT, Interface};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;

/// `DCOMPOSITION_ERROR_WINDOW_ALREADY_COMPOSED`.
pub const ALREADY_COMPOSED: HRESULT = HRESULT(0x8898_0800_u32 as i32);

type Raw = *mut std::ffi::c_void;
type CreateDevice3 = unsafe extern "system" fn(Raw, *const GUID, *mut Raw) -> HRESULT;
type CreateTarget = unsafe extern "system" fn(Raw, HWND, BOOL, *mut Raw) -> HRESULT;
type SetRoot = unsafe extern "system" fn(Raw, Raw) -> HRESULT;
type AddVisual = unsafe extern "system" fn(Raw, Raw, BOOL, Raw) -> HRESULT;

/// A function pointer in a table that is swapped for one of ours.
struct Slot {
    at: AtomicUsize,
    original: AtomicUsize,
}

impl Slot {
    const fn new() -> Slot {
        Slot {
            at: AtomicUsize::new(0),
            original: AtomicUsize::new(0),
        }
    }

    /// Puts `hook` into the slot at `at`.
    ///
    /// # Safety
    /// `at` is a pointer-sized slot of a table in a module that stays loaded, filled in, and
    /// `hook` has the signature of the function it holds.
    unsafe fn swap(&self, at: usize, hook: usize) -> bool {
        // SAFETY: a filled in slot (caller's contract).
        let original = unsafe { AtomicUsize::from_ptr(at as *mut usize) }.load(Ordering::SeqCst);
        // Libraries are above 4 GB: anything less is an import Windows has not filled in.
        if original <= u32::MAX as usize || original == hook {
            return false;
        }
        // Before the slot: the hook may be called at once.
        self.original.store(original, Ordering::SeqCst);
        // SAFETY: as above.
        let done = unsafe { write(at, original, hook) };
        if done {
            self.at.store(at, Ordering::SeqCst);
        }
        done
    }

    /// Gives the slot back what it held; one another hook has taken since is left alone.
    fn restore(&self, hook: usize) {
        let at = self.at.swap(0, Ordering::SeqCst);
        if at != 0 {
            // SAFETY: the slot `swap` wrote, in a module that stays loaded.
            unsafe { write(at, hook, self.original.load(Ordering::SeqCst)) };
        }
    }
}

/// Swaps the slot at `at` from `old` to `new`; `false` when it holds something else or cannot be
/// written.
///
/// # Safety
/// As [`Slot::swap`].
unsafe fn write(at: usize, old: usize, new: usize) -> bool {
    let mut before = 0;
    // SAFETY: one aligned pointer of a mapped image (caller's contract), written atomically while
    // its page is writable: a thread that calls through it reads the old or the new one.
    unsafe {
        if VirtualProtect(at as *const _, 8, PAGE_READWRITE, &mut before) == 0 {
            return false;
        }
        let done = AtomicUsize::from_ptr(at as *mut usize)
            .compare_exchange(old, new, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok();
        let mut ignored = 0;
        VirtualProtect(at as *const _, 8, before, &mut ignored);
        done
    }
}

static CREATE_DEVICE: Slot = Slot::new();
static CREATE_TARGET: Slot = Slot::new();
static SET_ROOT: Slot = Slot::new();
static ADD_VISUAL: Slot = Slot::new();

/// The lower tree of one window of the client.
#[derive(Clone)]
pub struct Lower {
    /// Another number when the client has made the tree anew.
    pub id: u64,
    device: IDCompositionDevice2,
    root: IDCompositionVisual,
    /// The topmost visual under the root when the tree was made.
    top: Option<IDCompositionVisual>,
}

// SAFETY: DirectComposition's objects are free-threaded: they belong to no apartment, and Windows
// locks the device for every call on it or on what it made.
unsafe impl Send for Lower {}

impl Lower {
    pub fn device(&self) -> &IDCompositionDevice2 {
        &self.device
    }

    /// Puts `visual` over the client's backdrop and under its web pages.
    pub fn put(&self, visual: &IDCompositionVisual) -> windows::core::Result<()> {
        // SAFETY: plain calls on live objects of one device. Without a reference visual,
        // "above" none is under all.
        unsafe {
            match &self.top {
                Some(top) => self.root.AddVisual(visual, false, top),
                None => self.root.AddVisual(visual, true, None),
            }
        }
    }

    pub fn remove(&self, visual: &IDCompositionVisual) {
        // SAFETY: a plain call on live objects; a tree the client has dropped only fails it.
        let _ = unsafe { self.root.RemoveVisual(visual) };
    }
}

/// A lower tree of ours: the client did not want it.
struct Own {
    hwnd: isize,
    device: IDCompositionDevice,
    target: IDCompositionTarget,
}

// SAFETY: as for `Lower`.
unsafe impl Send for Own {}

#[derive(Default)]
struct Trees {
    client: Vec<(isize, Lower)>,
    own: Vec<Own>,
}

static TREES: Mutex<Trees> = Mutex::new(Trees {
    client: Vec::new(),
    own: Vec::new(),
});

/// Never held over a call that can come back into a hook.
fn trees() -> MutexGuard<'static, Trees> {
    TREES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The client's lower tree of `hwnd`, if it has made one.
pub fn of(hwnd: isize) -> Option<Lower> {
    let trees = trees();
    let (_, lower) = trees.client.iter().find(|(h, _)| *h == hwnd)?;
    Some(lower.clone())
}

/// Takes the free lower tree of `hwnd` for `root`.
pub fn take(
    device: &IDCompositionDevice,
    hwnd: isize,
    root: &IDCompositionVisual,
) -> windows::core::Result<()> {
    // SAFETY: plain calls on live objects; a window that is gone by now is an error.
    let target = unsafe {
        let target = device.CreateTargetForHwnd(HWND(hwnd as Raw), false)?;
        target.SetRoot(root)?;
        target
    };
    trees().own.push(Own {
        hwnd,
        device: device.clone(),
        target,
    });
    Ok(())
}

/// Whether the lower tree of `hwnd` is ours.
pub fn is_own(hwnd: isize) -> bool {
    trees().own.iter().any(|own| own.hwnd == hwnd)
}

/// Gives up the tree [`take`] took; `false` when there is none.
pub fn give_up(hwnd: isize) -> bool {
    let own = {
        let mut trees = trees();
        let at = trees.own.iter().position(|own| own.hwnd == hwnd);
        at.map(|at| trees.own.swap_remove(at))
    };
    let Some(own) = own else {
        return false;
    };
    // SAFETY: plain calls on live objects; the window may be gone, which only fails them. The
    // window's tree is free once the target is released, at the end of this function.
    unsafe {
        let _ = own.target.SetRoot(None);
        let _ = own.device.Commit();
    }
    true
}

/// A lower tree the client is making on this thread. The pointers are only compared, or used
/// while the client itself still holds what they point to.
struct Making {
    hwnd: isize,
    device: Raw,
    target: Raw,
    added: Vec<Added>,
}

/// One `AddVisual`.
struct Added {
    parent: Raw,
    child: Raw,
    above: bool,
    reference: Raw,
}

thread_local! {
    static MAKING: RefCell<Option<Making>> = const { RefCell::new(None) };
}

/// The topmost child of `root` after `added`, by the rules of `AddVisual`: with no reference,
/// "above" is under all the others and "below" over all of them.
fn topmost(root: Raw, added: &[Added]) -> Option<Raw> {
    let mut children: Vec<Raw> = Vec::new();
    for a in added.iter().filter(|a| a.parent == root) {
        let at = match children.iter().position(|c| *c == a.reference) {
            Some(at) => at + usize::from(a.above),
            None if a.above => 0,
            None => children.len(),
        };
        children.insert(at, a.child);
    }
    children.pop()
}

/// Bookkeeping never unwinds into the client.
fn quietly(f: impl FnOnce()) {
    let _ = catch_unwind(AssertUnwindSafe(f));
}

unsafe extern "system" fn create_device(
    rendering: Raw,
    iid: *const GUID,
    device: *mut Raw,
) -> HRESULT {
    // SAFETY: the import's own function (set before the slot was) with the client's arguments.
    let done = unsafe {
        let original = CREATE_DEVICE.original.load(Ordering::SeqCst);
        std::mem::transmute::<usize, CreateDevice3>(original)(rendering, iid, device)
    };
    quietly(|| {
        // SAFETY: the call succeeded with these pointers, so they are what Windows' contract
        // says: a device of the interface asked for, which the client holds.
        unsafe {
            if done.is_ok()
                && *iid == IDCompositionDesktopDevice::IID
                && let Some(device) = IDCompositionDesktopDevice::from_raw_borrowed(&*device)
            {
                watch(device);
            }
        }
    });
    done
}

unsafe extern "system" fn create_target(
    device: Raw,
    hwnd: HWND,
    topmost: BOOL,
    target: *mut Raw,
) -> HRESULT {
    // SAFETY: Windows' own function with the client's arguments.
    let call = || unsafe {
        let original = CREATE_TARGET.original.load(Ordering::SeqCst);
        std::mem::transmute::<usize, CreateTarget>(original)(device, hwnd, topmost, target)
    };
    let mut done = call();
    quietly(|| {
        let window = hwnd.0 as isize;
        MAKING.with_borrow_mut(|making| *making = None);
        if topmost.as_bool() {
            return;
        }
        if done == ALREADY_COMPOSED && give_up(window) {
            done = call();
        }
        if done.is_ok() {
            // SAFETY: the call succeeded, so the target is written and the client holds it. Its
            // table is `dcomp.dll`'s, and the slot is that of `SetRoot`.
            let target = unsafe {
                let target = *target;
                if SET_ROOT.at.load(Ordering::SeqCst) == 0
                    && let Some(target) = IDCompositionTarget::from_raw_borrowed(&target)
                {
                    SET_ROOT.swap(
                        (&raw const target.vtable().SetRoot) as usize,
                        set_root as *const () as usize,
                    );
                }
                target
            };
            MAKING.with_borrow_mut(|making| {
                *making = Some(Making {
                    hwnd: window,
                    device,
                    target,
                    added: Vec::new(),
                });
            });
        }
    });
    done
}

unsafe extern "system" fn add_visual(
    parent: Raw,
    child: Raw,
    above: BOOL,
    reference: Raw,
) -> HRESULT {
    // SAFETY: Windows' own function with the caller's arguments.
    let done = unsafe {
        let original = ADD_VISUAL.original.load(Ordering::SeqCst);
        std::mem::transmute::<usize, AddVisual>(original)(parent, child, above, reference)
    };
    if done.is_ok() {
        quietly(|| {
            MAKING.with_borrow_mut(|making| {
                if let Some(making) = making {
                    making.added.push(Added {
                        parent,
                        child,
                        above: above.as_bool(),
                        reference,
                    });
                }
            });
        });
    }
    done
}

unsafe extern "system" fn set_root(target: Raw, root: Raw) -> HRESULT {
    // SAFETY: Windows' own function with the caller's arguments.
    let done = unsafe {
        let original = SET_ROOT.original.load(Ordering::SeqCst);
        std::mem::transmute::<usize, SetRoot>(original)(target, root)
    };
    if done.is_ok() && !root.is_null() {
        quietly(|| {
            let made = MAKING.with_borrow_mut(|m| m.take_if(|m| m.target == target));
            if let Some(made) = made {
                note(&made, root);
            }
        });
    }
    done
}

/// Remembers a finished lower tree.
fn note(made: &Making, root: Raw) {
    static MADE: AtomicU64 = AtomicU64::new(1);
    let top = topmost(root, &made.added);
    // SAFETY: the client has just called with `root` and holds it; a visual added to it is held
    // by it; the device made the target the client has just used. Each is counted once more here.
    let lower = unsafe {
        let device = IDCompositionDevice2::from_raw_borrowed(&made.device);
        let (Some(device), Some(root)) = (device, IDCompositionVisual::from_raw_borrowed(&root))
        else {
            return;
        };
        Lower {
            id: MADE.fetch_add(1, Ordering::Relaxed),
            device: device.clone(),
            root: root.clone(),
            top: top.and_then(|top| IDCompositionVisual::from_raw_borrowed(&top).cloned()),
        }
    };
    let old: Vec<_> = {
        let mut trees = trees();
        // SAFETY: takes any handle value.
        let gone = |h: isize| h == made.hwnd || unsafe { IsWindow(h as _) } == 0;
        let old = trees.client.extract_if(.., |(h, _)| gone(*h)).collect();
        trees.client.push((made.hwnd, lower));
        old
    };
    drop(old);
}

/// Hooks the three calls a lower tree is made with, once per process, in the tables `device` and
/// what it makes use. All of `dcomp.dll`'s devices of this kind share them.
fn watch(device: &IDCompositionDesktopDevice) {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    // SAFETY: a new visual of a live device; what is swapped are the slots of those very methods
    // in tables of `dcomp.dll`, which the client imports and which stays loaded.
    unsafe {
        let Ok(visual) = device.CreateVisual() else {
            return;
        };
        let Ok(visual) = visual.cast::<IDCompositionVisual>() else {
            return;
        };
        ADD_VISUAL.swap(
            (&raw const visual.vtable().AddVisual) as usize,
            add_visual as *const () as usize,
        );
        CREATE_TARGET.swap(
            (&raw const device.vtable().CreateTargetForHwnd) as usize,
            create_target as *const () as usize,
        );
    }
}

/// Hooks the client's import of `DCompositionCreateDevice3`; from `DllMain`, so nothing here
/// loads a library or logs. A client without that import makes no lower trees this module knows.
pub fn early_install() {
    if crate::safe_mode::client().is_some() {
        return;
    }
    quietly(|| {
        // SAFETY: a null module name returns the host exe's base, mapped for the life of the
        // process; its first page holds the PE headers and `SizeOfImage` bytes are mapped. The
        // slot is the import of that very function, found by name.
        unsafe {
            let base = GetModuleHandleW(std::ptr::null()) as *const u8;
            if base.is_null() {
                return;
            }
            let headers = std::slice::from_raw_parts(base, 0x1000);
            let Ok(size) = crate::pe::Pe::image_size(headers) else {
                return;
            };
            let image = std::slice::from_raw_parts(base, size);
            let import = "DCompositionCreateDevice3";
            if let Some(rva) = crate::iat::import_slot(image, "dcomp.dll", import) {
                let at = base as usize + rva as usize;
                CREATE_DEVICE.swap(at, create_device as *const () as usize);
            }
        }
    });
}

/// Puts everything back (this DLL is being unloaded).
pub fn uninstall() {
    CREATE_DEVICE.restore(create_device as *const () as usize);
    CREATE_TARGET.restore(create_target as *const () as usize);
    SET_ROOT.restore(set_root as *const () as usize);
    ADD_VISUAL.restore(add_visual as *const () as usize);
}

#[cfg(test)]
#[path = "tree_tests.rs"]
pub(super) mod tests;
