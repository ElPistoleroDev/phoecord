//! FormattingBar: a code block button in the client's bar over selected text, and which of its
//! buttons are shown.
//!
//! Four detours on the functions the bar is made of (`phoecord_sigs::locate::format_bar`), so the
//! drawing, the click, the selection and undo stay the client's:
//!
//! - the list of the buttons' tags leaves out those switched off and gets one more, which the
//!   client does not use ([`CODE_BLOCK`]);
//! - the name, icon and label of that tag;
//! - whether the selection is a code block, which lights the button;
//! - the text with the code block put on or taken off, in a string made by the client's own
//!   allocator, as the client frees it.
//!
//! The client's functions look a tag up in a table without a check, so the button is there only
//! when all four are hooked, and only after the shapes of what they write were seen to be the
//! ones known here ([`install`]). Without them the settings still pick the client's own buttons.
//!
//! x86-64, Windows and Linux. `[plugins.formatting_bar]`, off by default: `enabled` is read when
//! the client starts, and it and the buttons again after each edit of the settings page.

use phoecord_plugins::formatting_bar::{self, BUTTONS};
use phoecord_transport::config::Config;
use std::sync::atomic::{AtomicU32, Ordering};

/// FormattingBar's table in `config.toml`.
pub const ID: &str = formatting_bar::PLUGIN_ID;

/// The buttons shown, a bit for each of [`BUTTONS`], and [`ON`]; 0 with the plugin off.
static SHOWN: AtomicU32 = AtomicU32::new(0);
const ON: u32 = 1 << 31;

/// Takes the settings of `config`: at start and after an edit on the settings page.
pub fn apply(config: &Config) {
    let table = config.plugins.get(ID);
    let shown = |key: &str| {
        table
            .and_then(|t| t.get(key))
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    };
    let bits = if config.is_enabled(ID) {
        BUTTONS
            .iter()
            .enumerate()
            .filter(|(_, b)| shown(b.key))
            .fold(ON, |bits, (i, _)| bits | 1 << i)
    } else {
        0
    };
    SHOWN.store(bits, Ordering::Relaxed);
}

/// What the bar shows in place of the client's `tags`; `None` for the client's own.
#[cfg_attr(not(all(native_hooks, target_arch = "x86_64")), allow(dead_code))]
fn arranged(tags: &[u8], block: bool) -> Option<Vec<u8>> {
    let bits = SHOWN.load(Ordering::Relaxed);
    if bits & ON == 0 {
        return None;
    }
    formatting_bar::arrange(tags, block, |tag| {
        BUTTONS
            .iter()
            .position(|b| b.tag == tag)
            .is_none_or(|i| bits & (1 << i) != 0)
    })
}

#[cfg(all(native_hooks, target_arch = "x86_64"))]
pub use install::prepare_configured;

#[cfg(all(native_hooks, target_arch = "x86_64"))]
mod install {
    use super::ID;
    use crate::hook::{HookError, HookSet};
    use crate::hooks::element::{SharedString, intern};
    use crate::log::Logger;
    use phoecord_plugins::formatting_bar::{CODE, CODE_BLOCK, is_block, toggle_block};
    use phoecord_sigs::locate::format_bar::FormatBar;
    use phoecord_transport::config::Config;
    use std::panic::{self, AssertUnwindSafe};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// `list(out, more) -> out`.
    type ListFn = unsafe extern "C-unwind" fn(*mut Bytes, usize) -> usize;
    /// `label(out, tag) -> out`.
    type LabelFn = unsafe extern "C-unwind" fn(*mut Label, usize) -> usize;
    /// `active(text, len, start, end, tag) -> bool`.
    type ActiveFn = unsafe extern "C-unwind" fn(usize, usize, usize, usize, usize) -> usize;
    /// `wrap(out, text, len, start, end, tag) -> out`.
    type WrapFn =
        unsafe extern "C-unwind" fn(*mut Wrapped, usize, usize, usize, usize, usize) -> usize;
    /// `__rust_alloc(size, align)`.
    type AllocFn = unsafe extern "C" fn(usize, usize) -> *mut u8;

    /// The client's `Vec<u8>` or `String`.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Bytes {
        cap: usize,
        ptr: *mut u8,
        len: usize,
    }

    /// A button's name, icon and label.
    #[repr(C)]
    struct Label {
        name: *const u8,
        name_len: usize,
        icon: u16,
        label: SharedString,
    }

    /// A changed text and what is selected in it; `None` is [`NOTHING`] in place of the capacity.
    #[repr(C)]
    struct Wrapped {
        text: Bytes,
        start: usize,
        end: usize,
    }

    const NOTHING: usize = usize::MAX;
    /// The form of a [`SharedString`] that owns memory.
    const OWNED: u8 = 0x19;
    /// The client's name of the inline code button.
    const CODE_NAME: &[u8] = b"inline-code";
    const NAME: &str = "code-block";
    /// The code block's icon, the first of these the client has.
    const ICONS: [&str; 3] = ["CodeBlock", "Embed", "Code"];
    /// The most tags a list has.
    const TAGS: usize = 32;

    static LIST: AtomicUsize = AtomicUsize::new(0);
    static LABEL: AtomicUsize = AtomicUsize::new(0);
    static ACTIVE: AtomicUsize = AtomicUsize::new(0);
    static WRAP: AtomicUsize = AtomicUsize::new(0);
    /// What the code block's button needs; not set, there is none.
    static BLOCK: OnceLock<Block> = OnceLock::new();
    /// Whether the client's functions write what is known here, seen once, as the bar is first
    /// made.
    static KNOWN: OnceLock<bool> = OnceLock::new();

    struct Block {
        alloc: usize,
        /// `None`: the inline code's icon stays.
        icon: Option<u16>,
    }

    /// Prepares the detours in `set` when `config` switches the plugin on, from the structural
    /// `format_bar` layout of the client at `base`, and takes the settings. `alloc` is the
    /// address of the client's `__rust_alloc`. Logs why not; returns what to log once the set is
    /// installed.
    ///
    /// # Safety
    /// `base` must be the load address of the image the structural locators ran on, and `alloc`
    /// its allocator.
    pub unsafe fn prepare_configured(
        log: &Logger,
        set: &mut HookSet,
        base: usize,
        config: &Config,
        alloc: Result<usize, String>,
    ) -> Option<String> {
        if !config.is_enabled(ID) || crate::hooks::skip::skipped("format_bar") {
            return None;
        }
        let off = |why: &str| {
            log.log(&format!("{ID}: off ({why})"));
            None
        };
        let layouts = crate::structural::layouts();
        let found = match layouts.map(|l| &l.format_bar) {
            Some(Ok(found)) => *found,
            Some(Err(e)) => return off(e),
            None => return off("no structural locators on this build"),
        };
        super::apply(config);
        // SAFETY: forwarded from the caller's contract.
        if let Err(e) = unsafe { add(set, base + found.list, list as ListFn as *const (), &LIST) } {
            return off(&e.to_string());
        }
        let before = set.len();
        let block = alloc.and_then(|alloc| {
            // SAFETY: as above.
            unsafe { block_hooks(set, base, &found) }.map_err(|e| e.to_string())?;
            Ok(alloc)
        });
        Some(match block {
            Ok(alloc) => {
                let icons = layouts.and_then(|l| l.menu_icon.as_ref().ok());
                let icon = icons.and_then(|i| ICONS.iter().find_map(|name| i.id(name)));
                let _ = BLOCK.set(Block { alloc, icon });
                format!("{ID}: on, with a code block button (icon {icon:?}, {found:x?})")
            }
            Err(e) => {
                let _ = set.roll_back(before);
                format!(
                    "{ID}: on, without the code block button ({e}; list rva {:#x})",
                    found.list
                )
            }
        })
    }

    /// Hooks what a code block's tag goes through.
    ///
    /// # Safety
    /// As [`prepare_configured`].
    unsafe fn block_hooks(
        set: &mut HookSet,
        base: usize,
        found: &FormatBar,
    ) -> Result<(), HookError> {
        // SAFETY: the unique matches of their locator, which checked their arguments.
        unsafe {
            add(
                set,
                base + found.label,
                label as LabelFn as *const (),
                &LABEL,
            )?;
            add(
                set,
                base + found.active,
                active as ActiveFn as *const (),
                &ACTIVE,
            )?;
            add(set, base + found.wrap, wrap as WrapFn as *const (), &WRAP)
        }
    }

    /// # Safety
    /// `target` must be a function `detour` stands in for.
    unsafe fn add(
        set: &mut HookSet,
        target: usize,
        detour: *const (),
        original: &AtomicUsize,
    ) -> Result<(), HookError> {
        // SAFETY: forwarded from the caller's contract.
        let hook = unsafe { set.add(target as *const (), detour) }?;
        original.store(hook.original() as usize, Ordering::Release);
        Ok(())
    }

    /// # Safety
    /// As the client's own call, with a tag of the client's.
    unsafe fn own_label(out: *mut Label, tag: usize) -> usize {
        // SAFETY: stored before the hook was installed.
        unsafe {
            let original: LabelFn = std::mem::transmute(LABEL.load(Ordering::Acquire));
            original(out, tag)
        }
    }

    /// # Safety
    /// As the client's own call, with a tag of the client's.
    unsafe fn own_wrap(
        out: *mut Wrapped,
        text: usize,
        len: usize,
        start: usize,
        end: usize,
        tag: usize,
    ) -> usize {
        // SAFETY: stored before the hook was installed.
        unsafe {
            let original: WrapFn = std::mem::transmute(WRAP.load(Ordering::Acquire));
            original(out, text, len, start, end, tag)
        }
    }

    /// Whether the client's functions write what [`Label`] and [`Wrapped`] say, tried once with
    /// the inline code's tag on a text of our own. What they made is not freed: a few bytes.
    fn known() -> bool {
        *KNOWN.get_or_init(|| {
            // Room for more than is expected, zeroed: what is not written reads as nothing.
            let mut room = [0usize; 32];
            let out = room.as_mut_ptr();
            let text = "ab";
            // SAFETY: the client's functions with arguments they take, and `room` is larger than
            // what they write (the button's 0x30 bytes, the text's 0x28).
            let wrapped = unsafe {
                own_wrap(out.cast(), text.as_ptr() as usize, 2, 1, 2, CODE.into());
                let w = &*out.cast::<Wrapped>();
                (w.text.len == 4 && w.text.cap >= 4 && w.text.cap < 0x1000 && !w.text.ptr.is_null())
                    && std::slice::from_raw_parts(w.text.ptr, 4) == b"a`b`"
                    && (w.start, w.end) == (2, 3)
            };
            room = [0; 32];
            let out = room.as_mut_ptr();
            // SAFETY: as above.
            let labelled = unsafe {
                own_label(out.cast(), CODE.into());
                is_code(&*out.cast::<Label>())
            };
            let known = wrapped && labelled;
            if !known {
                Logger::from_env().log(&format!(
                    "{ID}: no code block button (the client's functions write something else: text {wrapped}, button {labelled})"
                ));
            }
            known
        })
    }

    /// Whether this is the inline code's button.
    ///
    /// # Safety
    /// The words must have been written by the client's function, or be zero.
    unsafe fn is_code(l: &Label) -> bool {
        l.name_len == CODE_NAME.len()
            && !l.name.is_null()
            // SAFETY: a name of that length, a literal of the client's.
            && unsafe { std::slice::from_raw_parts(l.name, l.name_len) } == CODE_NAME
    }

    unsafe extern "C-unwind" fn list(out: *mut Bytes, more: usize) -> usize {
        // SAFETY: stored before the hook was installed; the client's own arguments.
        let made = unsafe {
            let original: ListFn = std::mem::transmute(LIST.load(Ordering::Acquire));
            original(out, more)
        };
        let _ = panic::catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: the original just wrote its vector there.
            let tags = unsafe { &mut *out };
            if tags.len == 0 || tags.len > TAGS || tags.cap < tags.len || tags.cap > 0x1000 {
                return;
            }
            // SAFETY: a vector's first `len` bytes.
            let own = unsafe { std::slice::from_raw_parts(tags.ptr, tags.len) };
            let block = BLOCK.get().is_some() && known();
            let Some(new) = super::arranged(own, block) else {
                return;
            };
            // Only into the room there is: the vector is the client's to grow.
            if new.len() <= tags.cap {
                // SAFETY: within the vector's capacity, from memory of our own.
                unsafe { std::ptr::copy_nonoverlapping(new.as_ptr(), tags.ptr, new.len()) };
                tags.len = new.len();
            }
        }));
        made
    }

    unsafe extern "C-unwind" fn label(out: *mut Label, tag: usize) -> usize {
        if tag as u8 != CODE_BLOCK {
            // SAFETY: the client's own arguments.
            return unsafe { own_label(out, tag) };
        }
        // SAFETY: the client's room for a button, filled with inline code's first.
        let made = unsafe { own_label(out, CODE.into()) };
        let _ = panic::catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: the original just wrote it.
            let button = unsafe { &mut *out };
            // SAFETY: as above.
            if !unsafe { is_code(button) } {
                return;
            }
            button.name = NAME.as_ptr();
            button.name_len = NAME.len();
            if let Some(icon) = BLOCK.get().and_then(|b| b.icon) {
                button.icon = icon;
            }
            // SAFETY: the label's first byte says its form.
            let form = unsafe { (&raw const button.label).cast::<u8>().read() };
            // A label that owns memory would never be freed.
            if form != OWNED
                && let Some(engine) = crate::start::engine()
                && let Some(text) = intern(&engine.plugin_text(ID, "formatting-bar-code-block"))
            {
                button.label = SharedString::of(text);
            }
        }));
        made
    }

    /// The client's text.
    ///
    /// # Safety
    /// `text` must point to `len` readable bytes that stay as they are for `'a`.
    unsafe fn text_of<'a>(text: usize, len: usize) -> Option<&'a str> {
        if text == 0 || len == 0 {
            return Some("");
        }
        // SAFETY: the caller's contract.
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(text as *const u8, len) }).ok()
    }

    unsafe extern "C-unwind" fn active(
        text: usize,
        len: usize,
        start: usize,
        end: usize,
        tag: usize,
    ) -> usize {
        if tag as u8 != CODE_BLOCK {
            // SAFETY: stored before the hook was installed; the client's own arguments.
            return unsafe {
                let original: ActiveFn = std::mem::transmute(ACTIVE.load(Ordering::Acquire));
                original(text, len, start, end, tag)
            };
        }
        let on = panic::catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: the client's text, borrowed for this call.
            unsafe { text_of(text, len) }.is_some_and(|t| is_block(t, start, end))
        }));
        usize::from(on.unwrap_or(false))
    }

    unsafe extern "C-unwind" fn wrap(
        out: *mut Wrapped,
        text: usize,
        len: usize,
        start: usize,
        end: usize,
        tag: usize,
    ) -> usize {
        if tag as u8 != CODE_BLOCK {
            // SAFETY: the client's own arguments.
            return unsafe { own_wrap(out, text, len, start, end, tag) };
        }
        let made = panic::catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: the client's text, borrowed for this call.
            let own = unsafe { text_of(text, len) }.filter(|t| !t.is_empty())?;
            let (new, start, end) = toggle_block(own, start, end)?;
            let text = copied(&new)?;
            Some(Wrapped { text, start, end })
        }));
        let made = made.ok().flatten().unwrap_or(Wrapped {
            text: Bytes {
                cap: NOTHING,
                ptr: std::ptr::null_mut(),
                len: 0,
            },
            start: 0,
            end: 0,
        });
        // SAFETY: the client's room for the answer; `known` saw its shape.
        unsafe { out.write(made) };
        out as usize
    }

    /// `text` in a string of the client's.
    fn copied(text: &str) -> Option<Bytes> {
        let block = BLOCK.get()?;
        let len = text.len();
        if len == 0 {
            return Some(Bytes {
                cap: 0,
                ptr: std::ptr::dangling_mut(),
                len,
            });
        }
        // SAFETY: the client's allocator, found by its locator; a size that is not 0.
        let ptr = unsafe {
            let alloc: AllocFn = std::mem::transmute(block.alloc);
            alloc(len, 1)
        };
        if ptr.is_null() {
            return None;
        }
        // SAFETY: `len` bytes just allocated.
        unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), ptr, len) };
        Some(Bytes { cap: len, ptr, len })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoecord_plugins::formatting_bar::{CODE, CODE_BLOCK, DIVIDER};

    /// The one test that sets the process's settings.
    #[test]
    fn the_settings_pick_the_buttons() {
        let apply = |text: &str| apply(&toml::from_str(text).unwrap());
        let own = [0, 1, DIVIDER, 0xFF, CODE, 5];
        apply("[plugins.formatting_bar]\nbold = false");
        assert_eq!(arranged(&own, true), None, "off");
        apply("[plugins.formatting_bar]\nenabled = true");
        assert_eq!(
            arranged(&own, true),
            Some(vec![0, 1, DIVIDER, 0xFF, CODE, CODE_BLOCK, 5])
        );
        assert_eq!(arranged(&own, false), None);
        apply("[plugins.formatting_bar]\nenabled = true\nbold = false\ncodeBlock = false");
        assert_eq!(arranged(&own, true), Some(vec![1, DIVIDER, 0xFF, CODE, 5]));
    }
}
