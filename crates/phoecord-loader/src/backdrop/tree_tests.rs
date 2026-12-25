//! The order of a tree's visuals, and Windows' own composition: a lower tree made the way
//! Discord 2.0.102170 makes its own, in hidden windows of the test's own.

use super::*;
use windows::Win32::Graphics::DirectComposition::DCompositionCreateDevice3;
use windows::core::Result as Com;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, WS_EX_NOREDIRECTIONBITMAP, WS_POPUP,
};

fn raw(n: usize) -> Raw {
    n as Raw
}

fn added(parent: usize, child: usize, above: bool, reference: usize) -> Added {
    Added {
        parent: raw(parent),
        child: raw(child),
        above,
        reference: raw(reference),
    }
}

#[test]
fn the_topmost_visual_is_found_by_addvisuals_rules() {
    // As the client does it: the backdrop, the pages over it. The backdrop has a child too.
    let client = [
        added(1, 2, false, 0),
        added(2, 9, false, 0),
        added(1, 3, true, 2),
    ];
    assert_eq!(topmost(raw(1), &client), Some(raw(3)));
    // The other way round, and "above" none, which is the bottom.
    let turned = [
        added(1, 3, false, 0),
        added(1, 2, false, 3),
        added(1, 4, true, 0),
    ];
    assert_eq!(topmost(raw(1), &turned), Some(raw(3)));
    assert_eq!(topmost(raw(1), &[]), None);
}

pub(crate) struct Window(pub isize);

impl Window {
    pub(crate) fn hidden() -> Window {
        let class: Vec<u16> = "Static\0".encode_utf16().collect();
        let null = std::ptr::null_mut();
        // SAFETY: a hidden window of a class of Windows' own.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                0,
                0,
                64,
                64,
                null,
                null,
                null,
                null,
            )
        };
        assert!(!hwnd.is_null());
        Window(hwnd as isize)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: this thread's own window.
        unsafe { DestroyWindow(self.0 as _) };
    }
}

/// The client's composition device, made through this program's own import, which
/// `early_install` hooks as it does the client's.
pub(crate) fn client_device() -> IDCompositionDesktopDevice {
    // The tests run side by side; the client loads the DLL once. The first device is made under
    // the lock too: it puts the other hooks in.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    early_install();
    assert_ne!(CREATE_DEVICE.at.load(Ordering::SeqCst), 0, "the import");
    // SAFETY: a plain call; a device without a renderer makes trees.
    unsafe { DCompositionCreateDevice3(None) }.unwrap()
}

/// The target, the root, the pages' visual and the backdrop.
type ClientTree = (
    IDCompositionTarget,
    IDCompositionVisual,
    IDCompositionVisual,
    IDCompositionVisual,
);

/// A lower tree as the client makes it: the backdrop, and over it the visual for its pages.
/// Returns what the client keeps.
pub(crate) fn client_tree(device: &IDCompositionDesktopDevice, hwnd: isize) -> Com<ClientTree> {
    // SAFETY: plain calls on live objects.
    unsafe {
        let target = device.CreateTargetForHwnd(HWND(hwnd as Raw), false)?;
        let root: IDCompositionVisual = device.CreateVisual()?.cast()?;
        let pages: IDCompositionVisual = device.CreateVisual()?.cast()?;
        let backdrop: IDCompositionVisual = device.CreateVisual()?.cast()?;
        root.AddVisual(&backdrop, false, None)?;
        root.AddVisual(&pages, true, &backdrop)?;
        target.SetRoot(&root)?;
        device.Commit()?;
        Ok((target, root, pages, backdrop))
    }
}

#[test]
fn the_clients_lower_tree_is_noted_and_takes_a_visual_under_its_pages() {
    let device = client_device();
    let window = Window::hidden();
    assert!(of(window.0).is_none());
    // The upper tree is none of our business.
    // SAFETY: plain calls on live objects.
    let _upper = unsafe {
        let upper = device
            .CreateTargetForHwnd(HWND(window.0 as Raw), true)
            .unwrap();
        upper.SetRoot(&device.CreateVisual().unwrap()).unwrap();
        upper
    };
    assert!(of(window.0).is_none());

    let (target, root, pages, backdrop) = client_tree(&device, window.0).unwrap();
    let lower = of(window.0).unwrap();
    assert_eq!(lower.root.as_raw(), root.as_raw());
    assert_eq!(lower.top.as_ref().unwrap().as_raw(), pages.as_raw());
    // SAFETY: plain calls on live objects.
    unsafe {
        let ours: IDCompositionVisual = lower.device().CreateVisual().unwrap().cast().unwrap();
        lower.put(&ours).unwrap();
        lower.device().Commit().unwrap();
        lower.remove(&ours);
        lower.device().Commit().unwrap();
    }

    // The client drops the tree and makes another, while the old one is still held here.
    drop((target, root, pages, backdrop));
    let _again = client_tree(&device, window.0).unwrap();
    assert_ne!(of(window.0).unwrap().id, lower.id);
}

#[test]
fn a_free_tree_is_ours_until_the_client_wants_it() {
    let client = client_device();
    let window = Window::hidden();
    // SAFETY: plain calls on live objects.
    let (ours, root) = unsafe {
        let ours: IDCompositionDevice =
            windows::Win32::Graphics::DirectComposition::DCompositionCreateDevice(None).unwrap();
        let root = ours.CreateVisual().unwrap();
        (ours, root)
    };
    take(&ours, window.0, &root).unwrap();
    assert!(is_own(window.0) && of(window.0).is_none());
    // The error Discord's own tree gave.
    let twice = take(&ours, window.0, &root).unwrap_err();
    assert_eq!(twice.code(), ALREADY_COMPOSED);

    let _tree = client_tree(&client, window.0).unwrap();
    assert!(!is_own(window.0) && of(window.0).is_some());
    assert!(!give_up(window.0));
    // With the client's in place there is no free one.
    assert!(take(&ours, window.0, &root).is_err());
}
