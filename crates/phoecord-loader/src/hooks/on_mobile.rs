//! PlatformIndicators' phone in the DM list, on the Friends page and wherever else the client asks
//! whether a user is on one (Discord 2.0.x, Windows): a detour on that one function of its own
//! (`phoecord_sigs::locate::phone_mark::on_mobile`).
//!
//! The client says yes only for a user who is "online"; Vencord's `colorMobileIndicator` shows the
//! phone in every status. So a no is asked again of the presences PhoeCord keeps
//! ([`super::row_phone::on_phone`]); a yes is never taken back. The avatar then draws the phone in
//! the status' colour once `phoecord_sigs::locate::phone_mark::any_status` is patched.

use super::row_phone::Know;
use crate::hook::{HookError, HookSet};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// `is_on_mobile(state, user id) -> bool`.
type OnMobileFn = unsafe extern "C-unwind" fn(usize, u64) -> bool;
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static KNOW: OnceLock<Know> = OnceLock::new();

/// Prepares the detour over the client's function at `target`; the caller installs the set.
///
/// # Safety
/// `target` must be [`phoecord_sigs::locate::phone_mark::on_mobile`]'s answer in this process.
pub unsafe fn prepare(set: &mut HookSet, target: usize, know: Know) -> Result<(), HookError> {
    if KNOW.set(know).is_err() {
        return Err(HookError::Detour(
            "the phone check is hooked already".into(),
        ));
    }
    // SAFETY: what the caller promises; the detour has the target's ABI.
    let hook = unsafe { set.add(target as *const (), detour as *const ()) }?;
    ORIGINAL.store(hook.original() as usize, Ordering::Release);
    Ok(())
}

/// `mark_shape(out, size, status, phone, typing)`: the last four are bytes.
type MarkShapeFn = unsafe extern "C-unwind" fn(usize, usize, usize, usize, usize) -> usize;

static MARK_SHAPE: AtomicUsize = AtomicUsize::new(0);

/// Prepares the detour that has the second avatar's mark drawn as a phone in every status; the
/// caller installs the set.
///
/// # Safety
/// `target` must be [`phoecord_sigs::locate::phone_mark::mark_shape`]'s answer in this process.
pub unsafe fn prepare_shape(set: &mut HookSet, target: usize) -> Result<(), HookError> {
    // SAFETY: what the caller promises; the detour has the target's ABI.
    let hook = unsafe { set.add(target as *const (), shape_detour as *const ()) }?;
    MARK_SHAPE.store(hook.original() as usize, Ordering::Release);
    Ok(())
}

/// `mark_at_rest(out, status, size, phone)`: the status and the phone are bytes.
type MarkAtRestFn = unsafe extern "C-unwind" fn(usize, usize, f32, usize) -> usize;

static MARK_AT_REST: AtomicUsize = AtomicUsize::new(0);

/// [`prepare_shape`] for the mark at rest, which is how a mark is drawn nearly all the time.
///
/// # Safety
/// `target` must be [`phoecord_sigs::locate::phone_mark::mark_at_rest`]'s answer in this process.
pub unsafe fn prepare_at_rest(set: &mut HookSet, target: usize) -> Result<(), HookError> {
    // SAFETY: what the caller promises; the detour has the target's ABI.
    let hook = unsafe { set.add(target as *const (), at_rest_detour as *const ()) }?;
    MARK_AT_REST.store(hook.original() as usize, Ordering::Release);
    Ok(())
}

unsafe extern "C-unwind" fn at_rest_detour(
    out: usize,
    status: usize,
    size: f32,
    phone: usize,
) -> usize {
    // SAFETY: stored before the hook was enabled, so it is the trampoline; the client's own
    // arguments but for a status the client itself passes.
    unsafe {
        std::mem::transmute::<usize, MarkAtRestFn>(MARK_AT_REST.load(Ordering::Acquire))(
            out,
            shape_status(status, phone),
            size,
            phone,
        )
    }
}

/// The status whose outline is wanted: the client draws a phone for "online" (0) only. The colour
/// is the caller's, by the real status.
fn shape_status(status: usize, phone: usize) -> usize {
    if phone & 0xFF == 0 { status } else { 0 }
}

unsafe extern "C-unwind" fn shape_detour(
    out: usize,
    size: usize,
    status: usize,
    phone: usize,
    typing: usize,
) -> usize {
    // SAFETY: stored before the hook was enabled, so it is the trampoline; the client's own
    // arguments but for a status the client itself passes.
    unsafe {
        std::mem::transmute::<usize, MarkShapeFn>(MARK_SHAPE.load(Ordering::Acquire))(
            out,
            size,
            shape_status(status, phone),
            phone,
            typing,
        )
    }
}

unsafe extern "C-unwind" fn detour(state: usize, user: u64) -> bool {
    // SAFETY: stored before the hook was enabled, so it is the trampoline; the client's own
    // arguments, unchanged.
    let own = unsafe {
        std::mem::transmute::<usize, OnMobileFn>(ORIGINAL.load(Ordering::Acquire))(state, user)
    };
    // A panic must not reach the client.
    own || std::panic::catch_unwind(|| KNOW.get().is_some_and(|know| know(user))).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::shape_status;

    #[test]
    fn only_a_phone_takes_the_outline_of_online() {
        assert_eq!(shape_status(2, 1), 0);
        assert_eq!(shape_status(1, 0), 1);
        // Only the low byte is the flag.
        assert_eq!(shape_status(2, 0x100), 2);
    }
}
