//! A right press on a `Div` PhoeCord built, through GPUI's mouse-down listeners.
//!
//! A GPUI click listener is called for a left press that went down and up on the `Div`; a right
//! press never reaches it. The `Interactivity` keeps a `Vec` of mouse-down listeners beside the
//! click listeners (`press_mouse_down_listeners` in the structural locators, the one the account
//! panel overlay and the media buttons already write into), and GPUI calls them for every button
//! with the `MouseDownEvent` as its argument: the button is the byte at `0x10` (`2` left, `3`
//! right). This module installs one such listener on a `Div` whose mouse-down list is empty; a
//! right press stops at it (the client's own context menu does not open) and goes to the routed
//! click handler under the key the `Div` was given.
//!
//! The listener carries only that key: the box the client sees is the key word and the vtable,
//! so the client frees nothing. The `Div`'s hitbox is checked (`Hitbox::is_hovered`) as the media
//! buttons do, since the listener itself sits on the `Div` and not on its hitbox.

use super::click;
use super::element::Builders;

/// GPUI's `DispatchPhase::Bubble`.
const BUBBLE: u8 = 0;
/// In a `MouseDownEvent`: the button.
const EVENT_BUTTON: usize = 0x10;
const RIGHT: u8 = 3;
/// One listener: the data pointer, then the vtable.
const LISTENER: usize = 16;
/// An empty `Vec`: no capacity, a dangling pointer of the element's alignment, no length.
const EMPTY: [usize; 3] = [0, 8, 0];

/// What writing a mouse-down listener needs of the client.
#[derive(Clone, Copy)]
pub struct Press {
    /// `Interactivity` offset of the mouse-down listeners.
    pub listeners: usize,
    /// `Hitbox::is_hovered(&Hitbox, &Window) -> bool`.
    pub hovered: super::account_profile::Hovered,
    /// `App` offset of `propagate_event`.
    pub propagate_event: usize,
}

/// A right press on a `Div` built by [`super::kit_draw::KitDraw`]: the routed key is `base` plus
/// the `Div`'s click key.
#[derive(Clone, Copy)]
pub struct Secondary {
    pub base: usize,
    pub press: Press,
}

type Listener = unsafe extern "C-unwind" fn(usize, usize, u8, usize, usize, usize);

#[repr(C)]
struct VTable {
    drop_in_place: usize,
    size: usize,
    align: usize,
    call_once: Listener,
    call_mut: Listener,
    call: Listener,
}

static VTABLE: VTable = VTable {
    drop_in_place: 0,
    size: 0,
    align: 1,
    call_once: on_press,
    call_mut: on_press,
    call: on_press,
};

static PRESS: std::sync::OnceLock<Press> = std::sync::OnceLock::new();

/// Makes `press` the client functions the listener uses. Set once before the first draw.
pub fn set_press(press: Press) {
    let _ = PRESS.set(press);
}

/// # Safety
/// The client calls this through [`VTABLE`] only, with its own arguments to a mouse-down
/// listener, on its UI thread.
unsafe extern "C-unwind" fn on_press(
    key: usize,
    event: usize,
    phase: u8,
    hitbox: usize,
    window: usize,
    app: usize,
) {
    // Nothing may unwind into the client's event dispatch.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Some(press) = PRESS.get() else {
            return;
        };
        if phase != BUBBLE || event == 0 {
            return;
        }
        // SAFETY: `event` is the client's `&MouseDownEvent`; `hovered` gets the listener's own
        // hitbox and window.
        let right = unsafe {
            (event as *const u8).add(EVENT_BUTTON).read() == RIGHT
                && (press.hovered)(hitbox, window)
        };
        if !right {
            return;
        }
        // SAFETY: `propagate_event` is a `bool` of the listener's `App`: the right press ends
        // here, not in the client's context menu.
        unsafe { ((app + press.propagate_event) as *mut u8).write(0) };
        click::dispatch_routed(key, window, app);
    }));
}

/// Gives the `Div` at `div` the right-press listener of `key`; `false`, leaving it as it was,
/// when it has one already, the client lacks the click functions, or the client has no memory.
///
/// # Safety
/// `div` must be a `Div` `div()` has just made on the client's UI thread; the listener is written
/// into its interactivity before the `Div` becomes an element.
pub unsafe fn attach(builders: &Builders, div: usize, key: usize) -> bool {
    let (Some(styling), Some(clicks)) = (builders.styling, builders.clicks) else {
        return false;
    };
    let Some(press) = PRESS.get() else {
        return false;
    };
    // SAFETY: the caller's contract. The list is inside the interactivity; an empty one owns
    // nothing, and the buffer is the client's allocation of one listener, which it frees.
    unsafe {
        let list = ((styling.interactivity)(div) + press.listeners) as *mut [usize; 3];
        if list.read() != EMPTY {
            return false;
        }
        let buffer = (clicks.alloc)(LISTENER, 8) as *mut [usize; 2];
        if buffer.is_null() {
            return false;
        }
        buffer.write([key, (&raw const VTABLE) as usize]);
        list.write([1, buffer as usize, 1]);
    }
    true
}
