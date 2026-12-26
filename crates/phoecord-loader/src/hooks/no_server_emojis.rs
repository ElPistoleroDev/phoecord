//! NoServerEmojis (P.39): server emoji are left out of the chat's `:` emoji autocomplete; and
//! FavoriteEmojiFirst: the favourite ones come first in it. One hook serves both.
//!
//! Vencord (`src/plugins/noServerEmojis/index.ts`, GPL-3.0-or-later, Copyright (c) 2023
//! Vendicated and contributors) skips a server emoji while the client's emoji search folds its
//! matches. Phoenix searches emoji in native code and hands the matches, a `Vec` of mention
//! suggestions, to a collect step that turns them into the autocomplete's suggestions
//! (`phoecord_sigs::locate::autocomplete`). The hook runs just before that step: the matches
//! with an emoji id (a custom, that is server, emoji; a Unicode one has none) that the setting
//! does not keep are taken out of the step's `vec::IntoIter`, and the kept ones close up in
//! their order. The builder then makes
//! its list, the section boundaries and the selected row from the shorter list, so none of them
//! points past its end. User, channel and other suggestions, the picker, reactions and typed
//! `:name:` text are left alone.
//!
//! The matches taken out are moved past the iterator's new end, where neither the step nor the
//! iterator's drop reads them: their few small strings are leaked, never freed twice.
//!
//! `shownEmojis` (Vencord's key and values): `onlyUnicode` (the default) installs the hook,
//! `all` leaves the client alone, `currentServer` keeps the emoji of the server the channel on
//! screen is in (none in a DM). A match carries no server, only a section label, so the plugin's
//! model says whose an emoji is (`phoecord_plugins::no_server_emojis::Emojis`) and the typing
//! indicator which server is on screen (`hooks::typing::shown_guild`). Until a channel was drawn
//! every emoji stays.
//!
//! FavoriteEmojiFirst ([`raise_favorites`]) moves the matches that are favourites
//! (`crate::favorites_fetch`) to the front, each group in the client's order. A custom emoji is
//! told by its id, a Unicode one by its name in the match. Only what the search found is sorted.
//!
//! `[plugins.no_server_emojis]` and `[plugins.favorite_emoji_first]`, read once when the loader
//! starts.

use super::abi::Memory;
use std::collections::HashSet;
use std::mem::MaybeUninit;

pub use phoecord_plugins::no_server_emojis::{SHOWN, Shown};

/// The plugin's table in `config.toml`. Written out: the site's build reads it here.
pub const ID: &str = "no_server_emojis";

/// Where the collect step's iterator and its matches keep what the hook reads and moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offsets {
    /// The iterator's read cursor, a pointer to the next match.
    pub ptr: usize,
    /// The iterator's end pointer.
    pub end: usize,
    /// One match's size.
    pub item_size: usize,
    /// The match's `kind` byte.
    pub kind: usize,
    /// The `kind` of an emoji match.
    pub emoji: u8,
    /// The match's `id` tag, a byte whose low bit is set when the match has an id; the id itself
    /// is the word after it.
    pub id: usize,
}

/// The id of the custom emoji the match at `item` is; `None` for any other match.
///
/// # Safety
/// `item` points to `at.item_size` readable bytes of one match.
unsafe fn custom_emoji(item: *const u8, at: Offsets) -> Option<u64> {
    // SAFETY: the caller's contract; both bytes lie within the match.
    let (kind, id) = unsafe { (item.add(at.kind).read(), item.add(at.id).read()) };
    // SAFETY: as above; the locator checked that the word after the tag lies within the match too.
    (kind == at.emoji && id & 1 == 1)
        .then(|| unsafe { item.add(at.id + 8).cast::<u64>().read_unaligned() })
}

/// The matches the iterator at `iter` has left: the first one and how many. `None` when there are
/// none or the iterator does not look like one.
///
/// # Safety
/// As [`drop_custom_emoji`].
unsafe fn matches_left(iter: *mut u8, at: Offsets) -> Option<(*mut u8, usize)> {
    if iter.is_null() || at.item_size == 0 {
        return None;
    }
    // SAFETY: the caller's contract: both pointers lie within the iterator.
    let (ptr, end) = unsafe {
        (
            iter.add(at.ptr).cast::<*mut u8>().read_unaligned(),
            iter.add(at.end).cast::<usize>().read_unaligned(),
        )
    };
    let bytes = end.checked_sub(ptr as usize)?;
    if ptr.is_null() || bytes == 0 || !bytes.is_multiple_of(at.item_size) {
        return None;
    }
    Some((ptr, bytes / at.item_size))
}

/// The favourite emoji: custom ones by id, Unicode ones by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Favorites {
    ids: HashSet<u64>,
    names: HashSet<String>,
}

impl Favorites {
    /// From the account's settings: an id's digits or a name.
    pub fn new(emojis: &[String]) -> Favorites {
        let mut out = Favorites::default();
        for emoji in emojis {
            match emoji.parse() {
                Ok(id) => {
                    out.ids.insert(id);
                }
                Err(_) => {
                    let name = emoji.trim_matches(':');
                    if !name.is_empty() {
                        out.names.insert(name.to_string());
                    }
                }
            }
        }
        out
    }

    /// Whether a match, its bytes in `item`, is one of them.
    fn has(&self, mem: &impl Memory, item: &[u8], at: Offsets) -> bool {
        if item.get(at.kind) != Some(&at.emoji) {
            return false;
        }
        if item.get(at.id).is_some_and(|tag| tag & 1 == 1) {
            return word(item, at.id + 8).is_some_and(|id| self.ids.contains(&(id as u64)));
        }
        !self.names.is_empty() && (0..item.len()).step_by(8).any(|o| self.named(mem, item, o))
    }

    /// Whether the word at `o` of a match starts a text that is one of the names: a short text
    /// inline after its length, or an address followed by its length.
    fn named(&self, mem: &impl Memory, item: &[u8], o: usize) -> bool {
        let known = |text: &[u8]| std::str::from_utf8(text).is_ok_and(|t| self.names.contains(t));
        let inline = item[o] as usize;
        if (1..=23).contains(&inline)
            && let Some(text) = item.get(o + 1..o + 1 + inline)
            && known(text)
        {
            return true;
        }
        let (Some(ptr), Some(len)) = (word(item, o), word(item, o + 8)) else {
            return false;
        };
        if ptr < 0x1_0000 || !self.names.iter().any(|name| name.len() == len) {
            return false;
        }
        let mut text = vec![0; len];
        mem.read(ptr, &mut text) && known(&text)
    }
}

fn word(item: &[u8], at: usize) -> Option<usize> {
    let bytes = item.get(at..at + 8)?;
    Some(u64::from_le_bytes(bytes.try_into().ok()?) as usize)
}

/// Moves the matches that are `favorites` before the others the iterator at `iter` has left, both
/// in the order they had, and returns how many there are. A list with anything but emoji in it is
/// left alone.
///
/// # Safety
/// As [`drop_custom_emoji`].
pub unsafe fn raise_favorites(
    mem: &impl Memory,
    iter: *mut u8,
    at: Offsets,
    favorites: &Favorites,
) -> usize {
    // SAFETY: the caller's contract.
    let Some((ptr, len)) = (unsafe { matches_left(iter, at) }) else {
        return 0;
    };
    let mut item = vec![0u8; at.item_size];
    let mut wanted = Vec::with_capacity(len);
    for n in 0..len {
        // A match has padding, so its bytes are read as memory, not as a slice of `u8`.
        if !mem.read(ptr as usize + n * at.item_size, &mut item)
            || item.get(at.kind) != Some(&at.emoji)
        {
            return 0;
        }
        wanted.push(favorites.has(mem, &item, at));
    }
    // SAFETY: the matches lie in one buffer the step owns and has not read yet; `MaybeUninit`
    // takes their padding.
    let all = unsafe {
        std::slice::from_raw_parts_mut(ptr.cast::<MaybeUninit<u8>>(), len * at.item_size)
    };
    let mut front = 0;
    for n in (0..len).filter(|&n| wanted[n]) {
        // A rotation keeps every match exactly once in the buffer.
        all[front * at.item_size..(n + 1) * at.item_size].rotate_right(at.item_size);
        front += 1;
    }
    front
}

/// Takes the custom emoji matches `keep` refuses by their id out of what the iterator at `iter`
/// has left, keeping the order of the rest, and returns how many it took out. The ones taken out
/// are swapped past the iterator's new end.
///
/// # Safety
/// `iter` is the `vec::IntoIter` the collect step was just handed, and `at` its offsets from
/// the same build's locator.
pub unsafe fn drop_custom_emoji(iter: *mut u8, at: Offsets, keep: impl Fn(u64) -> bool) -> usize {
    if at.item_size < at.id.saturating_add(16) {
        return 0;
    }
    // SAFETY: the caller's contract.
    let Some((ptr, len)) = (unsafe { matches_left(iter, at) }) else {
        return 0;
    };
    let mut kept = 0;
    for read in 0..len {
        // SAFETY: `read < len`, so the match lies within what the iterator has left.
        let item = unsafe { ptr.add(read * at.item_size) };
        // SAFETY: `item` is a whole match.
        if unsafe { custom_emoji(item, at) }.is_some_and(|id| !keep(id)) {
            continue;
        }
        if kept != read {
            // SAFETY: `kept < read < len`, two distinct whole matches of the same buffer; a
            // swap keeps every match exactly once in it.
            unsafe {
                std::ptr::swap_nonoverlapping(ptr.add(kept * at.item_size), item, at.item_size);
            }
        }
        kept += 1;
    }
    if kept != len {
        // SAFETY: the caller's contract; the matches past the new end stay allocated and are
        // never read or dropped, and the buffer is freed by its capacity, not its end.
        unsafe {
            iter.add(at.end)
                .cast::<usize>()
                .write_unaligned(ptr as usize + kept * at.item_size);
        }
    }
    len - kept
}

/// Which of the two plugins the hook runs for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// NoServerEmojis, with what it keeps.
    pub hide: Option<Shown>,
    /// FavoriteEmojiFirst.
    pub favorites: bool,
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub use install::prepare;

#[cfg(all(windows, target_arch = "x86_64"))]
mod install {
    use super::{Offsets, Shown, Wanted};
    use crate::hook::{HookError, HookSet};
    use crate::hooks::typing::shown_guild;
    use crate::log::Logger;
    use phoecord_plugins::no_server_emojis::{Emojis, shared_emojis};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, OnceLock};

    /// The collect step: the output slot, then the matches' `vec::IntoIter`.
    type CollectFn = unsafe extern "C" fn(*mut u8, *mut u8) -> *mut u8;

    static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
    static WORK: OnceLock<Work> = OnceLock::new();

    struct Work {
        at: Offsets,
        wanted: Wanted,
        emojis: Arc<Emojis>,
    }

    impl Work {
        fn keeps(&self, shown: Shown, emoji: u64) -> bool {
            match shown {
                Shown::OnlyUnicode => false,
                Shown::CurrentServer => {
                    shown_guild().is_none_or(|server| self.emojis.kept(emoji, server))
                }
                Shown::All => true,
            }
        }
    }

    /// How many lists had a line in the log.
    static LOGGED: AtomicUsize = AtomicUsize::new(0);
    const LOG_LISTS: usize = 5;

    /// # Safety
    /// As [`super::drop_custom_emoji`].
    unsafe fn favorites_first(iter: *mut u8, at: Offsets) {
        crate::favorites_fetch::want();
        let Some(favorites) = crate::favorites_fetch::known() else {
            return;
        };
        // SAFETY: the caller's contract.
        let raised =
            unsafe { super::raise_favorites(&crate::hooks::ProcessMemory, iter, at, &favorites) };
        if raised > 0 && LOGGED.fetch_add(1, Ordering::Relaxed) < LOG_LISTS {
            Logger::from_env().log(&format!(
                "favorite_emoji_first: {raised} favourite(s) put first in the emoji autocomplete"
            ));
        }
    }

    extern "C" fn collect(out: *mut u8, iter: *mut u8) -> *mut u8 {
        let _ = std::panic::catch_unwind(|| {
            let Some(work) = WORK.get() else {
                return;
            };
            if let Some(shown) = work.wanted.hide {
                // SAFETY: Phoenix just handed the step its iterator, not yet read.
                unsafe { super::drop_custom_emoji(iter, work.at, |id| work.keeps(shown, id)) };
            }
            if work.wanted.favorites {
                // SAFETY: as above; the filter left a whole iterator.
                unsafe { favorites_first(iter, work.at) };
            }
        });
        // SAFETY: stored by `prepare` before the hook was installed; the original is run with
        // Phoenix's own arguments.
        unsafe {
            let original: CollectFn = std::mem::transmute(ORIGINAL.load(Ordering::Acquire));
            original(out, iter)
        }
    }

    /// Prepares the detour over the emoji collect step at `target`.
    ///
    /// # Safety
    /// `target` must be the entry of the chat autocomplete's emoji collect step and `at` its
    /// offsets, both from the structural locator, with enough relocatable bytes at its start.
    pub unsafe fn prepare(
        set: &mut HookSet,
        target: usize,
        at: Offsets,
        wanted: Wanted,
    ) -> Result<(), HookError> {
        let emojis = shared_emojis();
        let _ = WORK.set(Work { at, wanted, emojis });
        // SAFETY: forwarded from the caller's contract; `collect` takes and passes on both
        // arguments the step reads.
        let hook = unsafe { set.add(target as *const (), collect as CollectFn as *const ()) }?;
        ORIGINAL.store(hook.original() as usize, Ordering::Release);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: usize = 24;
    const AT: Offsets = Offsets {
        ptr: 8,
        end: 24,
        item_size: SIZE,
        kind: 4,
        emoji: 5,
        id: 8,
    };
    const USER: u8 = 0;

    /// A match: its kind and a marker to tell matches apart, the id's tag and the id, 100 more
    /// than the marker.
    fn item(id: bool, kind: u8, mark: u8) -> [u8; SIZE] {
        let mut out = [0; SIZE];
        (out[4], out[5], out[8]) = (kind, mark, u8::from(id));
        out[16..].copy_from_slice(&(100 + u64::from(mark)).to_le_bytes());
        out
    }

    /// [`run_keeping`] no custom emoji.
    fn run(from: usize, items: &[[u8; SIZE]]) -> (usize, Vec<u8>, Vec<u8>) {
        run_keeping(from, items, |_| false)
    }

    /// Runs the filter over an iterator with `items` left from index `from` of the buffer;
    /// returns what it took out, the marks left to read, then the whole buffer's marks.
    fn run_keeping(
        from: usize,
        items: &[[u8; SIZE]],
        keep: impl Fn(u64) -> bool,
    ) -> (usize, Vec<u8>, Vec<u8>) {
        let mut buffer = items.concat();
        let base = buffer.as_mut_ptr() as usize;
        let mut iter = [0u8; 32];
        let words = [
            base,
            base + from * SIZE,
            items.len(),
            base + items.len() * SIZE,
        ];
        for (n, word) in words.iter().enumerate() {
            iter[n * 8..n * 8 + 8].copy_from_slice(&word.to_le_bytes());
        }
        // SAFETY: `iter` holds a cursor and end over whole matches laid out as `AT` says.
        let taken = unsafe { drop_custom_emoji(iter.as_mut_ptr(), AT, keep) };
        let word = |at: usize| usize::from_le_bytes(iter[at..at + 8].try_into().unwrap());
        let left = (word(AT.end) - word(AT.ptr)) / SIZE;
        let marks = |skip: usize, n: usize| {
            buffer
                .chunks(SIZE)
                .skip(skip)
                .take(n)
                .map(|i| i[5])
                .collect::<Vec<_>>()
        };
        (taken, marks(from, left), marks(0, items.len()))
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
        // Every match is still in the buffer once: nothing is lost or doubled.
        let mut all = all;
        all.sort_unstable();
        assert_eq!(all, [1, 2, 3, 4, 5]);
    }

    #[test]
    fn the_custom_emoji_to_keep_stay_in_their_place() {
        let items = [
            item(true, AT.emoji, 1),
            item(false, AT.emoji, 2),
            item(true, AT.emoji, 3),
            item(true, AT.emoji, 4),
        ];
        let (taken, kept, _) = run_keeping(0, &items, |id| id == 103);
        assert_eq!((taken, kept), (2, vec![2, 3]));
        assert_eq!(run_keeping(0, &items, |_| true).1, [1, 2, 3, 4]);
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
    fn matches_already_read_are_left_alone() {
        let (taken, kept, all) = run(
            1,
            &[
                item(true, AT.emoji, 1),
                item(true, AT.emoji, 2),
                item(false, AT.emoji, 3),
            ],
        );
        assert_eq!((taken, kept), (1, vec![3]));
        assert_eq!(all[0], 1);
    }

    #[test]
    fn a_null_or_torn_iterator_is_left_alone() {
        // SAFETY: a null iterator is refused before any read.
        let none = unsafe { drop_custom_emoji(std::ptr::null_mut(), AT, |_| false) };
        assert_eq!(none, 0);
        // An end that is not a whole number of matches past the cursor.
        let mut buffer = item(true, AT.emoji, 1);
        let base = buffer.as_mut_ptr() as usize;
        let mut iter = [0u8; 32];
        iter[8..16].copy_from_slice(&base.to_le_bytes());
        iter[24..32].copy_from_slice(&(base + 3).to_le_bytes());
        // SAFETY: the end is refused before any match is read.
        let torn = unsafe { drop_custom_emoji(iter.as_mut_ptr(), AT, |_| false) };
        assert_eq!(torn, 0);
    }

    /// This process's own memory, for the matches a test made.
    struct Own;

    impl Memory for Own {
        fn read(&self, addr: usize, buf: &mut [u8]) -> bool {
            // SAFETY: the tests hand in addresses of live buffers of their own.
            unsafe {
                std::ptr::copy_nonoverlapping(addr as *const u8, buf.as_mut_ptr(), buf.len());
            }
            true
        }
    }

    /// Runs the sort over matches of 40 bytes: an id (tag, then value), kind at 16, a mark at 17,
    /// a name's address and length at 24.
    fn sorted(items: &[(Option<u64>, u8, &'static str)], favorites: &[&str]) -> (usize, Vec<u8>) {
        const AT: Offsets = Offsets {
            ptr: 8,
            end: 24,
            item_size: 40,
            kind: 16,
            emoji: 5,
            id: 0,
        };
        let mut buffer = Vec::new();
        for (mark, (id, kind, name)) in items.iter().enumerate() {
            let mut one = [0u8; 40];
            one[0] = u8::from(id.is_some());
            one[8..16].copy_from_slice(&id.unwrap_or(0).to_le_bytes());
            one[16] = *kind;
            one[17] = mark as u8;
            one[24..32].copy_from_slice(&(name.as_ptr() as u64).to_le_bytes());
            one[32..].copy_from_slice(&(name.len() as u64).to_le_bytes());
            buffer.extend(one);
        }
        let base = buffer.as_mut_ptr() as usize;
        let mut iter = [0u8; 32];
        iter[8..16].copy_from_slice(&base.to_le_bytes());
        iter[24..].copy_from_slice(&(base + buffer.len()).to_le_bytes());
        let favorites: Vec<String> = favorites.iter().map(|f| f.to_string()).collect();
        // SAFETY: `iter` holds a cursor and end over whole matches laid out as `AT` says.
        let raised =
            unsafe { raise_favorites(&Own, iter.as_mut_ptr(), AT, &Favorites::new(&favorites)) };
        (raised, buffer.chunks(40).map(|i| i[17]).collect())
    }

    #[test]
    fn favourites_come_first_and_both_groups_keep_their_order() {
        let list = [
            (None, 5, "red_car"),
            (Some(11), 5, "really"),
            (None, 5, "relaxed"),
            (Some(22), 5, "rekt"),
            (None, 5, "recycle"),
        ];
        assert_eq!(
            sorted(&list, &["22", ":relaxed:", "11"]),
            (3, vec![1, 2, 3, 0, 4])
        );
        // A custom emoji is told by its id, never by its name.
        assert_eq!(sorted(&list, &["really"]), (0, vec![0, 1, 2, 3, 4]));
        assert_eq!(sorted(&list, &[]), (0, vec![0, 1, 2, 3, 4]));
    }

    #[test]
    fn a_list_with_other_suggestions_is_left_alone() {
        let list = [(Some(7), 0, "user"), (Some(11), 5, "really")];
        assert_eq!(sorted(&list, &["11"]), (0, vec![0, 1]));
    }

    #[test]
    fn a_name_inside_the_match_counts_too() {
        let mut item = [0u8; 40];
        item[16] = 5;
        item[24] = 4;
        item[25..29].copy_from_slice(b"fire");
        let at = Offsets { kind: 16, ..AT };
        let has = |name: &str| Favorites::new(&[name.to_string()]).has(&Own, &item, at);
        assert!(has("fire"));
        assert!(!has("fir"));
    }
}
