//! CallTimer's hover card (task P.25) in Discord's new channel list. The rows there are made of
//! nodes, not GPUI elements, so [`crate::hooks::voice_user_row`] has nothing to draw over. Each
//! row's last child is a GPUI view though, as large as the row: the layer that takes its clicks
//! (`phoecord_sigs::table::voice_over`). `render(out, self, window, cx)` leaves an element in
//! `out`, and the card goes over that one. The row's user is in `self`.
//!
//! The layer keeps the row's whole size and all it listens to: it is moved, as it is, into a `div`
//! of that size, and the card takes no clicks. A build where the layer is not found keeps the
//! classic list's card.

use crate::hooks::abi::Memory;

/// The user whose row the layer at `view` lies on, their id `at` bytes into it.
pub fn row_user(mem: &impl Memory, view: usize, at: usize) -> Option<u64> {
    if view == 0 {
        return None;
    }
    let id = mem.word(view.checked_add(at)?)? as u64;
    (id != 0).then_some(id)
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub use hook::prepare;

#[cfg(all(windows, target_arch = "x86_64"))]
mod hook {
    use super::row_user;
    use crate::hook::{HookError, HookSet};
    use crate::hooks::ProcessMemory;
    use crate::hooks::voice_user_card::{Card, List};
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// `render(out, self, window, cx) -> out`.
    pub(super) type RenderFn = unsafe extern "C-unwind" fn(usize, usize, usize, usize) -> usize;

    /// The card and where the layer keeps the user's id.
    pub(super) static CARD: OnceLock<(Card, usize)> = OnceLock::new();
    pub(super) static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

    /// Prepares the detour on the layer's render at `target`; the caller installs the set.
    ///
    /// # Safety
    /// `target` must be the render `phoecord_sigs::table::voice_over` found, which keeps the user's
    /// id `user_at` bytes into its second argument.
    pub unsafe fn prepare(
        set: &mut HookSet,
        target: usize,
        user_at: usize,
        card: Card,
    ) -> Result<(), HookError> {
        if CARD.set((card, user_at)).is_err() {
            return Err(HookError::Detour("already prepared".into()));
        }
        // SAFETY: forwarded from the caller's contract; `render` has the ABI of the function it
        // covers and passes its arguments on as they came.
        let hook = unsafe { set.add(target as *const (), render as RenderFn as *const ()) }?;
        ORIGINAL.store(hook.original() as usize, Ordering::Release);
        Ok(())
    }

    pub(super) unsafe extern "C-unwind" fn render(
        out: usize,
        view: usize,
        window: usize,
        cx: usize,
    ) -> usize {
        let card = CARD.get();
        // Before the call: one of the client's callers gives the view away with it.
        let user = card.and_then(|(_, at)| row_user(&ProcessMemory, view, *at));
        // SAFETY: the trampoline stored before install, called with the client's own arguments.
        let returned = unsafe {
            let original: RenderFn = std::mem::transmute(ORIGINAL.load(Ordering::Acquire));
            original(out, view, window, cx)
        };
        if let Some((card, _)) = card {
            // SAFETY: the original has just written the layer's element to `out`, on this thread.
            let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
                card.draw(List::New, user, out)
            }));
        }
        returned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::ProcessMemory;

    const USER: u64 = 1_315_719_335_662_190_733;
    const USER_AT: usize = 0x70;

    /// A view of `0x88` bytes, as the client's.
    fn view(user: u64) -> [u64; 0x11] {
        let mut words = [0x11; 0x11];
        words[USER_AT / 8] = user;
        words
    }

    #[test]
    fn the_user_is_read_from_the_view() {
        let of = |v: &[u64; 0x11]| row_user(&ProcessMemory, v.as_ptr() as usize, USER_AT);
        assert_eq!(of(&view(USER)), Some(USER));
        assert_eq!(of(&view(0)), None);
        for unread in [0, usize::MAX] {
            assert_eq!(
                row_user(&ProcessMemory, unread, USER_AT),
                None,
                "{unread:#x}"
            );
        }
    }

    /// The plugin hears `user` join a voice channel.
    #[cfg(all(windows, target_arch = "x86_64"))]
    fn joins(user: u64) {
        use phoecord_core::{Event, Plugin, Val};
        use phoecord_plugins::call_timer::{CallTimer, shared_call};

        /// The least host the plugin needs.
        struct Host;
        impl phoecord_core::Host for Host {
            fn setting(&self, _: &str) -> Option<Val> {
                None
            }
            fn kv_get(&self, _: &str) -> Option<Val> {
                None
            }
            fn kv_set(&mut self, _: &str, _: Val) {}
            fn self_id(&self) -> Option<u64> {
                None
            }
            fn notify(&mut self, _: &str, _: &str) {}
            fn log(&mut self, _: &str) {}
            fn emit_send(&mut self, _: i64, _: Val) {}
            fn guild_emojis(&self, _: u64) -> Vec<u64> {
                Vec::new()
            }
            fn channel_guild(&self, _: u64) -> Option<u64> {
                None
            }
        }

        let mut payload = Val::from_json(serde_json::json!({
            "op": 0,
            "t": "VOICE_STATE_UPDATE",
            "d": {"user_id": user.to_string(), "channel_id": "42", "guild_id": "7"},
        }));
        CallTimer::with_call(shared_call()).on_event(
            &mut Host,
            Event::Dispatch {
                name: "VOICE_STATE_UPDATE",
                payload: &mut payload,
                extra: &mut Vec::new(),
            },
        );
    }

    /// The detour over a stand-in render: the arguments and the result pass through, and only the
    /// layer of a user the plugin has a time for gets the card, in a `div` as large as the layer.
    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn the_card_goes_over_the_layer_of_a_user_with_a_time() {
        use crate::hooks::element::stand_in;
        use crate::hooks::voice_user_card::Card;
        use crate::ui::call_timer::Format;
        use std::sync::atomic::Ordering;
        use std::sync::{Arc, Mutex};

        const LAYER: [u64; 4] = [0x11, 0x22, 0x33, 0];

        unsafe extern "C-unwind" fn original(
            out: usize,
            view: usize,
            window: usize,
            cx: usize,
        ) -> usize {
            assert_eq!((window, cx), (0x20, 0x30));
            // SAFETY: the test's own buffers. The view is spent by the render, as by the client's.
            unsafe {
                *(out as *mut [u64; 4]) = LAYER;
                *((view + USER_AT) as *mut u64) = 0;
            }
            out
        }

        // A user of this test only: the call's model is the process's.
        let user = 990_000_000_000_000_011;
        joins(user);
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = lines.clone();
        let log: crate::hooks::guard::LogFn =
            Arc::new(move |l| sink.lock().unwrap().push(l.into()));
        // SAFETY: the stand-in builders.
        let card = unsafe { Card::new(stand_in::BUILDERS, Format::Stopwatch, false, log) };
        assert!(hook::CARD.set((card, USER_AT)).is_ok());
        hook::ORIGINAL.store(original as *const () as usize, Ordering::Release);

        let call = |user: u64| {
            let mut view = view(user);
            let mut out = [0u64; 4];
            let at = (&raw mut out) as usize;
            stand_in::take();
            stand_in::take_looks();
            // SAFETY: the stand-ins above take these arguments.
            let returned = unsafe { hook::render(at, view.as_mut_ptr() as usize, 0x20, 0x30) };
            assert_eq!(returned, at);
            (out, stand_in::take())
        };
        let (out, calls) = call(user);
        assert_ne!(out, LAYER);
        // The `div` around the layer is as large as the layer's slot: its share of it is all.
        let looks = stand_in::take_looks();
        let whole = looks
            .iter()
            .find(|l| l.group.is_some())
            .map(|l| (l.layout.width.1, l.layout.height.1));
        assert_eq!(whole, Some((1.0, 1.0)));
        assert!(
            calls
                .iter()
                .any(|c| matches!(c, stand_in::Call::Text { text, .. } if text == ":"))
        );
        for other in [0, user + 1] {
            let (out, calls) = call(other);
            assert_eq!(out, LAYER, "as the client drew it");
            assert!(calls.is_empty());
        }
        let drawing = "call timer: drawing a hover card in the new channel list";
        let lines = lines.lock().unwrap();
        assert_eq!(lines.iter().filter(|l| *l == drawing).count(), 1);
    }
}
