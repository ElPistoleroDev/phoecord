//! NoServerEmojis (P.39): server emoji are left out of the composer's `:` autocomplete.
//!
//! Vencord (`src/plugins/noServerEmojis/index.ts`, GPL-3.0-or-later, Copyright (c) 2023
//! Vendicated and contributors) skips a server emoji while the client's emoji search folds its
//! matches. Phoenix builds the composer's autocomplete in native code, so the hook point is the
//! builder itself (`phoecord_sigs::locate::autocomplete`): after it returns a state with
//! suggestions, every emoji suggestion with an `id` (a custom, that is server, emoji; a Unicode
//! one has none) is taken out of the state's item list, and the kept ones close up in their
//! order. User, channel and other suggestions, the picker, reactions and typed `:name:` text are
//! left alone.
//!
//! The items taken out are moved past the list's new end, where the client's `Vec` never reads
//! or drops them: their few small strings are leaked, never freed twice.
//!
//! `shownEmojis` (Vencord's key and values): `onlyUnicode` (the default) installs the hook,
//! `all` leaves the client alone. `currentServer` would keep the channel's own server's emoji,
//! but the builder's suggestion carries no server and the composer's channel is not located
//! among the builder's arguments, so for now it leaves the client alone too and says so in the
//! log.
//!
//! `[plugins.no_server_emojis]`, read once when the loader starts.

/// The plugin's table in `config.toml`.
pub const ID: &str = "no_server_emojis";

/// The setting's key, Vencord's.
pub const SHOWN: &str = "shownEmojis";

/// Where the builder's state and its items keep what the hook reads and moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offsets {
    /// The state's `u32` tag at `+0` holds this when the autocomplete is closed.
    pub none: u32,
    /// The state's item list, a `Vec { cap, ptr, len }`.
    pub items: usize,
    /// One item's size.
    pub item_size: usize,
    /// The item's `kind` byte.
    pub kind: usize,
    /// The `kind` of an emoji suggestion.
    pub emoji: u8,
    /// The item's `id` tag, a `u32` that is 1 when the item has an id.
    pub id: usize,
}

/// Whether the item at `item` is a custom emoji suggestion.
///
/// # Safety
/// `item` points to `at.item_size` readable bytes of one item.
unsafe fn custom_emoji(item: *const u8, at: Offsets) -> bool {
    // SAFETY: the caller's contract; both fields lie within the item.
    let (kind, id) = unsafe {
        (
            item.add(at.kind).read(),
            item.add(at.id).cast::<u32>().read_unaligned(),
        )
    };
    kind == at.emoji && id == 1
}

/// Takes every custom emoji suggestion out of the item list of `state`, keeping the order of the
/// rest, and returns how many it took out. The ones taken out are swapped past the new length.
///
/// # Safety
/// `state` is an autocomplete state the client's builder just returned, and `at` its offsets
/// from the same build's locator.
pub unsafe fn drop_custom_emoji(state: *mut u8, at: Offsets) -> usize {
    if state.is_null() || at.item_size == 0 {
        return 0;
    }
    // SAFETY: the caller's contract: the tag at `+0` and the `Vec` lie within the state.
    let (tag, ptr, len) = unsafe {
        let vec = state.add(at.items).cast::<usize>();
        (
            state.cast::<u32>().read_unaligned(),
            vec.add(1).read_unaligned() as *mut u8,
            vec.add(2).read_unaligned(),
        )
    };
    if tag == at.none || ptr.is_null() || len == 0 {
        return 0;
    }
    let mut kept = 0;
    for read in 0..len {
        // SAFETY: `read < len`, so the item lies within the list's initialised part.
        let item = unsafe { ptr.add(read * at.item_size) };
        // SAFETY: `item` is a whole item.
        if unsafe { custom_emoji(item, at) } {
            continue;
        }
        if kept != read {
            // SAFETY: `kept < read < len`, two distinct whole items of the same list; a swap
            // keeps every item exactly once in the buffer.
            unsafe {
                std::ptr::swap_nonoverlapping(ptr.add(kept * at.item_size), item, at.item_size);
            }
        }
        kept += 1;
    }
    if kept != len {
        // SAFETY: the caller's contract; the items past `kept` stay allocated and are never
        // dropped.
        unsafe {
            state
                .add(at.items)
                .cast::<usize>()
                .add(2)
                .write_unaligned(kept);
        }
    }
    len - kept
}

/// What `shownEmojis` asks of the loader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Hide every server emoji (`onlyUnicode`, the default).
    OnlyUnicode,
    /// Keep the current server's (`currentServer`): not available yet, the client is left alone.
    CurrentServer,
    /// Keep them all (`all`): nothing to do.
    All,
}

impl Shown {
    /// The setting's value; anything unknown is the default.
    #[must_use]
    pub fn parse(value: Option<&str>) -> Shown {
        match value {
            Some("currentServer") => Shown::CurrentServer,
            Some("all") => Shown::All,
            _ => Shown::OnlyUnicode,
        }
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub use install::prepare;

#[cfg(all(windows, target_arch = "x86_64"))]
mod install {
    use super::Offsets;
    use crate::hook::{HookError, HookSet};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// The builder: twelve integer-class words, the return slot first, which it returns.
    type BuildFn = unsafe extern "C" fn(
        *mut u8,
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
    ) -> *mut u8;

    static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
    static OFFSETS: OnceLock<Offsets> = OnceLock::new();

    #[allow(clippy::too_many_arguments)]
    extern "C" fn build(
        out: *mut u8,
        a1: usize,
        a2: usize,
        a3: usize,
        a4: usize,
        a5: usize,
        a6: usize,
        a7: usize,
        a8: usize,
        a9: usize,
        a10: usize,
        a11: usize,
    ) -> *mut u8 {
        // SAFETY: stored by `prepare` before the hook was installed; the original is run with
        // Phoenix's own arguments.
        let built = unsafe {
            let original: BuildFn = std::mem::transmute(ORIGINAL.load(Ordering::Acquire));
            original(out, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11)
        };
        let _ = std::panic::catch_unwind(|| {
            if let Some(&at) = OFFSETS.get() {
                // SAFETY: the original just wrote its state to `out`.
                unsafe { super::drop_custom_emoji(out, at) };
            }
        });
        built
    }

    /// Prepares the detour over the autocomplete builder at `target`.
    ///
    /// # Safety
    /// `target` must be the entry of the composer's autocomplete builder and `at` its offsets,
    /// both from the structural locator, with enough relocatable bytes at its start.
    pub unsafe fn prepare(set: &mut HookSet, target: usize, at: Offsets) -> Result<(), HookError> {
        let _ = OFFSETS.set(at);
        // SAFETY: forwarded from the caller's contract; `build` takes and passes on all twelve
        // words the locator checked the builder reads.
        let hook = unsafe { set.add(target as *const (), build as BuildFn as *const ()) }?;
        ORIGINAL.store(hook.original() as usize, Ordering::Release);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: usize = 8;
    const AT: Offsets = Offsets {
        none: 7,
        items: 8,
        item_size: SIZE,
        kind: 4,
        emoji: 2,
        id: 0,
    };
    const USER: u8 = 0;

    /// An item: id tag, three padding bytes' worth of tag, kind, then a marker to tell items apart.
    fn item(id: bool, kind: u8, mark: u8) -> [u8; SIZE] {
        [u8::from(id), 0, 0, 0, kind, mark, 0, 0]
    }

    /// Runs the filter over a state with `tag` holding `items`; returns what it took out and the
    /// list's marks up to its new length, then the whole buffer's marks.
    fn run(tag: u32, items: &[[u8; SIZE]]) -> (usize, Vec<u8>, Vec<u8>) {
        let mut buffer = items.concat();
        let mut state = [0u8; 32];
        state[..4].copy_from_slice(&tag.to_le_bytes());
        let words = [items.len(), buffer.as_mut_ptr() as usize, items.len()];
        for (n, word) in words.iter().enumerate() {
            state[AT.items + n * 8..AT.items + n * 8 + 8].copy_from_slice(&word.to_le_bytes());
        }
        // SAFETY: `state` holds a list of `items.len()` whole items laid out as `AT` says.
        let taken = unsafe { drop_custom_emoji(state.as_mut_ptr(), AT) };
        let len = usize::from_le_bytes(state[24..32].try_into().unwrap());
        let marks = |n: usize| {
            buffer
                .chunks(SIZE)
                .take(n)
                .map(|i| i[5])
                .collect::<Vec<_>>()
        };
        (taken, marks(len), marks(items.len()))
    }

    #[test]
    fn custom_emoji_go_and_the_rest_keep_their_order() {
        let (taken, kept, all) = run(
            0,
            &[
                item(false, AT.emoji, 1),
                item(true, AT.emoji, 2),
                item(false, AT.emoji, 3),
                item(true, AT.emoji, 4),
                item(false, AT.emoji, 5),
            ],
        );
        assert_eq!(taken, 2);
        assert_eq!(kept, [1, 3, 5]);
        // Every item is still in the buffer once: nothing is lost or doubled.
        let mut all = all;
        all.sort_unstable();
        assert_eq!(all, [1, 2, 3, 4, 5]);
    }

    #[test]
    fn users_and_unicode_emoji_stay() {
        let (taken, kept, _) = run(0, &[item(true, USER, 1), item(false, AT.emoji, 2)]);
        assert_eq!((taken, kept), (0, vec![1, 2]));
    }

    #[test]
    fn a_list_of_only_server_emoji_ends_empty() {
        let (taken, kept, _) = run(0, &[item(true, AT.emoji, 1), item(true, AT.emoji, 2)]);
        assert_eq!((taken, kept), (2, vec![]));
    }

    #[test]
    fn a_closed_autocomplete_is_left_alone() {
        let (taken, kept, _) = run(AT.none, &[item(true, AT.emoji, 1)]);
        assert_eq!((taken, kept), (0, vec![1]));
    }

    #[test]
    fn a_null_state_is_left_alone() {
        // SAFETY: a null state is refused before any read.
        assert_eq!(unsafe { drop_custom_emoji(std::ptr::null_mut(), AT) }, 0);
    }

    #[test]
    fn the_setting_reads_vencords_values() {
        assert_eq!(Shown::parse(None), Shown::OnlyUnicode);
        assert_eq!(Shown::parse(Some("onlyUnicode")), Shown::OnlyUnicode);
        assert_eq!(Shown::parse(Some("currentServer")), Shown::CurrentServer);
        assert_eq!(Shown::parse(Some("all")), Shown::All);
    }
}
