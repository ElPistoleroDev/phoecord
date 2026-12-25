//! What the user drags Discord's own volume sliders to, at once (VolumeBooster's menu entries).
//!
//! The client uploads a moved slider about half a minute later, which is when the plugin hears of
//! it, so "Volume: 100%" would stand over a slider at 120. The client's two setters, of a person's
//! and of a stream's volume, are the functions that hold the two clamps VolumeBooster raises
//! ([`crate::found::VolumeSite::UserClamp`], `StreamClamp`): `fn(&client, context, user id,
//! volume)`, the volume an `f32` in the client's own measure. A detour notes the last two arguments
//! and runs the original with all four. Without it the entries only follow later.

// Elsewhere nothing notes a volume: the labels are the plugin's.
#![cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// Volumes set in this process and not heard of from the plugin yet.
#[derive(Default)]
struct Live(HashMap<(bool, u64), Set>);

/// The plugin's percent and how many volumes were typed by then.
type Said = (u32, u32);

struct Set {
    volume: f32,
    /// What the plugin said when this was first shown.
    said: Option<Said>,
}

/// The most volumes noted; past it the notes start over.
const MOST: usize = 1000;

impl Live {
    fn note(&mut self, stream: bool, user: u64, volume: f32) {
        if self.0.len() >= MOST {
            self.0.clear();
        }
        let set = self
            .0
            .entry((stream, user))
            .or_insert(Set { volume, said: None });
        set.volume = volume;
    }

    /// The slider's percent for `user`, given the plugin's: what was dragged here, until the
    /// plugin says something new.
    fn percent(&mut self, stream: bool, user: u64, plugin: Said) -> u32 {
        let key = (stream, user);
        let Some(set) = self.0.get_mut(&key) else {
            return plugin.0;
        };
        if *set.said.get_or_insert(plugin) != plugin {
            self.0.remove(&key);
            return plugin.0;
        }
        phoecord_plugins::volume_booster::exact::slider(set.volume).round() as u32
    }
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Live) -> T) -> T {
    let mut live = LIVE.lock().unwrap_or_else(PoisonError::into_inner);
    f(live.get_or_insert_default())
}

/// [`Live::percent`] of the process.
pub fn percent(stream: bool, user: u64, plugin: (u32, u32)) -> u32 {
    with(|live| live.percent(stream, user, plugin))
}

/// Whether `code`, the start of a function, keeps its fourth argument as an `f32`: a
/// `movaps xmm?, xmm3` within it.
fn takes_a_volume(code: &[u8]) -> bool {
    code.windows(3)
        .any(|w| w[..2] == [0x0F, 0x28] && w[2] & 0xC7 == 0xC3)
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub use install::{prepare, setter_of};

#[cfg(all(windows, target_arch = "x86_64"))]
mod install {
    use crate::hook::{HookError, HookSet};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use windows_sys::Win32::System::Diagnostics::Debug::RtlLookupFunctionEntry;

    /// The context is a byte; its register is handed on whole.
    type Setter = unsafe extern "C" fn(usize, usize, u64, f32);

    static ORIGINALS: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

    fn run(stream: bool, client: usize, context: usize, user: u64, volume: f32) {
        // A panic must not unwind into the client.
        let _ = std::panic::catch_unwind(|| {
            if volume.is_finite() {
                super::with(|live| live.note(stream, user, volume.max(0.0)));
            }
        });
        let original = ORIGINALS[usize::from(stream)].load(Ordering::Acquire);
        if original != 0 {
            // SAFETY: `original` is the trampoline `prepare` stored before the detour went in; it
            // runs the setter with the client's own arguments.
            unsafe {
                let original: Setter = std::mem::transmute(original);
                original(client, context, user, volume);
            }
        }
    }

    extern "C" fn user_setter(client: usize, context: usize, user: u64, volume: f32) {
        run(false, client, context, user, volume);
    }

    extern "C" fn stream_setter(client: usize, context: usize, user: u64, volume: f32) {
        run(true, client, context, user, volume);
    }

    /// The setter around the clamp at `clamp`: its start by the image's unwind table, checked to
    /// take a volume. `None` when it is not as expected.
    ///
    /// # Safety
    /// `clamp` is in the client's code, mapped and readable.
    pub unsafe fn setter_of(clamp: usize) -> Option<usize> {
        /// Bytes of the start that are looked at, and how far into a setter the clamp may be.
        const START: usize = 0x60;
        const REACH: usize = 0x400;
        const CHAINED: u8 = 4;
        let mut base = 0u64;
        // SAFETY: a lookup in the loaded modules' function tables, with no history table.
        let entry =
            unsafe { RtlLookupFunctionEntry(clamp as u64, &mut base, std::ptr::null_mut()) };
        if entry.is_null() {
            return None;
        }
        // SAFETY: a non-null result is the module's `RUNTIME_FUNCTION` for `clamp`; its unwind
        // info, whose first byte holds the version and the flags, is in the same image.
        let (begin, flags) = unsafe {
            let info = base as usize + (*entry).Anonymous.UnwindInfoAddress as usize;
            let begin = base as usize + (*entry).BeginAddress as usize;
            (begin, *(info as *const u8) >> 3)
        };
        // A part of a function that was split off has its real start elsewhere.
        if flags & CHAINED != 0 || !(START..REACH).contains(&(clamp - begin)) {
            return None;
        }
        // SAFETY: `begin..clamp` is code of that function.
        let start = unsafe { std::slice::from_raw_parts(begin as *const u8, START) };
        super::takes_a_volume(start).then_some(begin)
    }

    /// Prepares the detours over the setters of a person's and of a stream's volume.
    ///
    /// # Safety
    /// Both are entries of the functions [`setter_of`] found around the two clamps.
    pub unsafe fn prepare(set: &mut HookSet, user: usize, stream: usize) -> Result<(), HookError> {
        let detours = [
            (user, user_setter as Setter as *const ()),
            (stream, stream_setter as Setter as *const ()),
        ];
        for (slot, (target, detour)) in detours.into_iter().enumerate() {
            // SAFETY: forwarded; each detour takes the setter's arguments and runs the original.
            let hook = unsafe { set.add(target as *const (), detour) }?;
            ORIGINALS[slot].store(hook.original() as usize, Ordering::Release);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_volume_shows_until_the_plugin_says_something_new() {
        let mut live = Live::default();
        assert_eq!(live.percent(false, 7, (80, 0)), 80);
        live.note(false, 7, 141.254);
        assert_eq!(live.percent(false, 7, (80, 0)), 150);
        // Dragged on while the menu is open.
        live.note(false, 7, 100.0);
        assert_eq!(live.percent(false, 7, (80, 0)), 100);
        assert_eq!(
            live.percent(true, 7, (60, 0)),
            60,
            "the stream's is its own"
        );
        assert_eq!(live.percent(false, 8, (60, 0)), 60);
        // The upload, or a typed volume.
        assert_eq!(live.percent(false, 7, (137, 0)), 137);
        assert_eq!(live.percent(false, 7, (80, 0)), 80, "and it is forgotten");
        // Typed: the number it was before the drag.
        live.note(false, 7, 100.0);
        assert_eq!(live.percent(false, 7, (80, 0)), 100);
        assert_eq!(live.percent(false, 7, (80, 1)), 80);
    }

    #[test]
    fn a_setter_keeps_its_fourth_argument() {
        // movaps xmm6, xmm3; and one that takes another register.
        assert!(takes_a_volume(&[0x55, 0x0F, 0x28, 0xF3, 0x4C]));
        assert!(!takes_a_volume(&[0x55, 0x0F, 0x28, 0xF2, 0x4C]));
        assert!(!takes_a_volume(&[0x0F, 0x29, 0xF3]));
    }
}
