//! PlatformIndicators' phone on the avatars of the member list, in every status (Discord 2.0.x,
//! Windows): a detour on the member list's row renderers.
//!
//! A renderer gets the row's item as its second argument, by value: a copy made for this call. One
//! of its flags is whether the member is on a phone, which the client sets for "online" only; the
//! avatar draws it in every status once `phoecord_sigs::locate::phone_mark` is patched. The detour
//! sets it before the renderer runs and never clears it. The offsets are read from the renderers'
//! code (`phoecord_sigs::locate::rows::row_phones`).
#![cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]

use phoecord_plugins::platform_indicators::{Indicator, Platform, Status};
use phoecord_sigs::locate::rows::RowPhone;

/// Whether a user is on a phone; asked on the UI thread, for every row.
pub type Know = Box<dyn Fn(u64) -> bool + Send + Sync>;

/// Whether `platforms` are a phone's, as Vencord's `colorMobileIndicator` has it: on a phone,
/// whatever the status, and not online on a desktop.
pub fn on_phone(platforms: &[Indicator]) -> bool {
    let at = |platform| platforms.iter().find(|i| i.platform == platform);
    at(Platform::Mobile).is_some()
        && at(Platform::Desktop).is_none_or(|desktop| desktop.status != Status::Online)
}

/// Sets the phone flag of the row item at `item` if its member is on one.
///
/// # Safety
/// `item` must be a row item of the build `at` was read from, writable and not shared.
unsafe fn mark(item: *mut u8, at: &RowPhone, know: impl FnOnce(u64) -> bool) {
    if item.is_null() {
        return;
    }
    // SAFETY: what the caller promises; the offsets are fields the renderer itself reads.
    unsafe {
        if know(item.add(at.user).cast::<u64>().read_unaligned()) {
            item.add(at.mobile).write(1);
        }
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub use install::prepare;

#[cfg(all(windows, target_arch = "x86_64"))]
mod install {
    use super::{Know, RowPhone, mark};
    use crate::hook::{HookError, HookSet};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Four registers and eight stack words, more than a renderer takes; the spare ones are the
    /// caller's own stack, passed on unread.
    type RowFn = unsafe extern "C-unwind" fn(
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
    ) -> usize;

    /// The most renderers hooked (Stable 2.0.101989 has three).
    const MAX: usize = 4;
    static ORIGINALS: [AtomicUsize; MAX] = [const { AtomicUsize::new(0) }; MAX];
    static AT: [OnceLock<RowPhone>; MAX] = [const { OnceLock::new() }; MAX];
    static KNOW: OnceLock<Know> = OnceLock::new();

    /// Prepares the detours over `rows` in the image at `base`; the caller installs the set.
    ///
    /// # Safety
    /// `rows` must be [`phoecord_sigs::locate::rows::row_phones`]'s answer for that image.
    pub unsafe fn prepare(
        set: &mut HookSet,
        base: usize,
        rows: &[RowPhone],
        know: Know,
    ) -> Result<(), HookError> {
        if KNOW.set(know).is_err() {
            return Ok(());
        }
        let detours: [RowFn; MAX] = [detour::<0>, detour::<1>, detour::<2>, detour::<3>];
        for (i, row) in rows.iter().take(MAX).enumerate() {
            let _ = AT[i].set(*row);
            let target = base + row.func;
            // SAFETY: what the caller promises; the detour has the target's ABI.
            let hook = unsafe { set.add(target as *const (), detours[i] as *const ()) }?;
            ORIGINALS[i].store(hook.original() as usize, Ordering::Release);
        }
        Ok(())
    }

    unsafe extern "C-unwind" fn detour<const I: usize>(
        a: usize,
        item: usize,
        c: usize,
        d: usize,
        e: usize,
        f: usize,
        g: usize,
        h: usize,
        i: usize,
        j: usize,
        k: usize,
        l: usize,
    ) -> usize {
        // A panic must not reach the client.
        let _ = std::panic::catch_unwind(|| {
            if let (Some(know), Some(at)) = (KNOW.get(), AT[I].get()) {
                // SAFETY: the renderer's own second argument, a copy made for this call.
                unsafe { mark(item as *mut u8, at, know) };
            }
        });
        // SAFETY: stored before the hook was enabled, so it is the trampoline.
        let original: RowFn = unsafe { std::mem::transmute(ORIGINALS[I].load(Ordering::Acquire)) };
        // SAFETY: the client's own arguments, unchanged.
        unsafe { original(a, item, c, d, e, f, g, h, i, j, k, l) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_is_set_for_a_phone_and_never_cleared() {
        let at = RowPhone {
            func: 0,
            user: 8,
            mobile: 0x12,
        };
        for (before, phone, after) in [(0, true, 1), (0, false, 0), (1, false, 1)] {
            let mut item = [0u8; 0x18];
            item[8..0x10].copy_from_slice(&9u64.to_le_bytes());
            item[0x12] = before;
            let mut want = item;
            want[0x12] = after;
            // SAFETY: the item holds every offset of `at`.
            unsafe {
                mark(item.as_mut_ptr(), &at, |user| {
                    assert_eq!(user, 9);
                    phone
                });
            }
            assert_eq!(item, want);
        }
    }

    #[test]
    fn a_phone_shows_in_every_status_but_not_beside_an_online_desktop() {
        let on = |platform, status| Indicator { platform, status };
        let phone = on(Platform::Mobile, Status::Idle);
        assert!(on_phone(&[phone]));
        assert!(on_phone(&[
            on(Platform::Desktop, Status::DoNotDisturb),
            phone
        ]));
        assert!(!on_phone(&[on(Platform::Desktop, Status::Online), phone]));
        assert!(!on_phone(&[on(Platform::Web, Status::Online)]));
    }
}
