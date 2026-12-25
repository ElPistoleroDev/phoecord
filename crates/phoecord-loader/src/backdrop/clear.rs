//! What Discord's frame starts from.
//!
//! Discord's window is an opaque one to GPUI, which clears each of its frames to opaque white, so
//! a translucent panel shows white and nothing that lies under the frame. While [`super::layer`]
//! shows its picture there, the frame is drawn as that of a transparent window instead, cleared to
//! nothing: the one argument that says so is changed on the way in
//! (`phoecord_sigs::locate::frame_draw`). The window itself stays as Discord made it.

use crate::hook::{HookError, HookSet};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// GPUI's `WindowBackgroundAppearance::Opaque` and `Transparent`.
const OPAQUE: u8 = 0;
const TRANSPARENT: u8 = 1;

/// `draw(out, renderer, scene, background) -> out`, Win64.
type DrawFn = unsafe extern "C-unwind" fn(usize, usize, usize, u8) -> usize;

static DRAW: OnceLock<DrawFn> = OnceLock::new();
/// The layer covers every window.
static SHOWN: AtomicBool = AtomicBool::new(false);

/// Prepares the detour over the frame drawing at `target`.
///
/// # Safety
/// `target` is the function the structural locator found in this image.
pub unsafe fn prepare(set: &mut HookSet, target: usize) -> Result<(), HookError> {
    // SAFETY: the caller's contract; `draw` has the signature and ABI of what it replaces.
    let hook = unsafe { set.add(target as *const (), draw as DrawFn as *const ()) }?;
    // SAFETY: the trampoline runs the original with its signature.
    let original = unsafe { std::mem::transmute::<*const (), DrawFn>(hook.original()) };
    // A second `prepare` keeps the first: the hook set holds one detour per target.
    let _ = DRAW.set(original);
    Ok(())
}

/// Whether a frame can be drawn so that what is under it shows.
pub fn ready() -> bool {
    DRAW.get().is_some()
}

/// The layer's picture covers the windows, or no longer does: from the next frame on.
pub fn shown(shown: bool) {
    SHOWN.store(shown, Ordering::Release);
}

/// The background a frame is drawn with when the client asks for `asked`.
fn background(asked: u8, shown: bool) -> u8 {
    if shown && asked == OPAQUE {
        TRANSPARENT
    } else {
        asked
    }
}

unsafe extern "C-unwind" fn draw(out: usize, renderer: usize, scene: usize, asked: u8) -> usize {
    let Some(original) = DRAW.get() else {
        // Not reachable: the detour is enabled after the original is known.
        return out;
    };
    // SAFETY: the client's own call with its arguments; the last is a value of the same enum.
    unsafe {
        original(
            out,
            renderer,
            scene,
            background(asked, SHOWN.load(Ordering::Acquire)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_opaque_frame_over_the_layer_is_changed() {
        assert_eq!(background(OPAQUE, true), TRANSPARENT);
        assert_eq!(background(OPAQUE, false), OPAQUE);
        for other in 1..5 {
            assert_eq!(background(other, true), other);
        }
    }
}
