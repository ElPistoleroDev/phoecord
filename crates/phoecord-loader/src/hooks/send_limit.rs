//! SplitLargeMessages: a text over your limit gets through the message box's own length check.
//!
//! When you press Enter, Phoenix makes the message with `compose` and that asks for the longest
//! message the account may send (`phoecord_sigs::locate::send_limit`). Over it the client opens
//! its "Your message is too long" window and sends nothing. What was made is checked twice more
//! where it is sent, and a message over the limit is dropped there without a word, its text with
//! it. Four detours change that alone: the ones on `compose` and on the two functions the sender
//! checks with (`expand`, `sent`) note the text for as long as they run, the one on the limit answers a high one inside them,
//! when the text fits in as many messages as the plugin may make of it. A text that does not fit
//! gets the client's own window as before, and stays in the message box. The counter, edits and
//! forum posts ask for the limit outside them and get the true one. A build where one of the
//! four is not found gets none of them.
//!
//! The message then leaves with its whole text, and the plugin cuts it on the way
//! (`phoecord_plugins::split_large_messages`).
//!
//! x86-64, Windows and Linux. `[plugins.split_large_messages]`, off by default: `enabled` is read
//! when the client starts, and it and `maxParts` again after each edit of the settings page.

use phoecord_plugins::character_counter::limit_for;
use phoecord_plugins::fake_nitro_view::shared_view;
use phoecord_plugins::split_large_messages::{self as split, SETTING_MAX};
use phoecord_transport::config::Config;
use std::sync::atomic::{AtomicUsize, Ordering};

/// SplitLargeMessages' table in `config.toml`.
pub const ID: &str = split::PLUGIN_ID;

/// What the message box is told instead: more than any text the plugin may split. The client
/// counts the text with its emoji and mentions written out, which is longer than what is typed.
#[cfg_attr(not(all(native_hooks, target_arch = "x86_64")), allow(dead_code))]
const HIGH: usize = 1_000_000;
/// The longest text looked at, in bytes.
#[cfg_attr(not(all(native_hooks, target_arch = "x86_64")), allow(dead_code))]
const MAX_TEXT: usize = 1 << 20;

/// The most messages of one text; 0 with the plugin off.
static MAX_PARTS: AtomicUsize = AtomicUsize::new(0);

/// Takes the settings of `config`: at start and after an edit on the settings page.
pub fn apply(config: &Config) {
    MAX_PARTS.store(allowed(config), Ordering::Relaxed);
}

/// The most messages `config` allows one text; 0 with the plugin off.
fn allowed(config: &Config) -> usize {
    if config.is_enabled(ID) {
        let set = config.plugins.get(ID).and_then(|t| t.get(SETTING_MAX));
        split::max_parts(set.and_then(|v| v.as_integer().or(v.as_float().map(|f| f as i64))))
    } else {
        0
    }
}

/// How many messages `text` becomes when the client's limit is `limit`; `None` with the plugin
/// off, and when it is more than allowed. The tier FakeNitro remembers comes before the client's
/// answer, which is then the faked one.
pub fn parts(text: &str, limit: usize) -> Option<usize> {
    let view = shared_view();
    let real = crate::hooks::shown_account::among(&view.accounts())
        .and_then(|account| view.real_premium(account))
        .map(|t| limit_for(Some(t)));
    fits(
        text,
        real.unwrap_or(limit),
        MAX_PARTS.load(Ordering::Relaxed),
    )
}

fn fits(text: &str, limit: usize, max: usize) -> Option<usize> {
    (max > 0)
        .then(|| split::parts_of(text, limit, max))
        .flatten()
}

#[cfg(all(native_hooks, target_arch = "x86_64"))]
pub use install::prepare_configured;

#[cfg(all(native_hooks, target_arch = "x86_64"))]
mod install {
    use super::{HIGH, ID, MAX_TEXT};
    use crate::hook::HookSet;
    use crate::log::Logger;
    use phoecord_transport::config::Config;
    use std::cell::Cell;
    use std::panic::{self, AssertUnwindSafe};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// `limit(ctx)`; a few more words go along.
    type LimitFn = unsafe extern "C-unwind" fn(usize, usize, usize, usize) -> usize;
    /// `compose(out, _, _, text, len, uploads, ..)`: the locator refuses one that takes more
    /// than these.
    type ComposeFn = unsafe extern "C-unwind" fn(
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

    /// `expand(out, _, channel, text, len, ..)`: as above, eight.
    type ExpandFn = unsafe extern "C-unwind" fn(
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
    ) -> usize;
    /// `sent(out, _, text, len)`: the locator refuses one that takes more.
    type SentFn = unsafe extern "C-unwind" fn(usize, usize, usize, usize) -> usize;

    static LIMIT: AtomicUsize = AtomicUsize::new(0);
    static EXPAND: AtomicUsize = AtomicUsize::new(0);
    static SENT: AtomicUsize = AtomicUsize::new(0);
    static COMPOSE: AtomicUsize = AtomicUsize::new(0);
    static LOGGED: AtomicBool = AtomicBool::new(false);

    thread_local! {
        /// The text `compose`, `expand` or `sent` was given, while it runs.
        static TEXT: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
    }

    /// Puts what was noted before back, on a panic of the client's too.
    struct Noted(Option<(usize, usize)>);

    impl Noted {
        /// Notes `text` until this is dropped.
        fn text(text: usize, len: usize) -> Noted {
            Noted(
                TEXT.try_with(|t| t.replace(Some((text, len))))
                    .unwrap_or(None),
            )
        }
    }

    impl Drop for Noted {
        fn drop(&mut self) {
            let _ = TEXT.try_with(|t| t.set(self.0));
        }
    }

    /// Prepares the detours in `set` when `config` switches the plugin on, from the structural
    /// `send_limit` layout of the client at `base`, and takes the settings. Logs why not; returns
    /// what to log once the set is installed.
    ///
    /// # Safety
    /// `base` must be the load address of the image the structural locators ran on.
    pub unsafe fn prepare_configured(
        log: &Logger,
        set: &mut HookSet,
        base: usize,
        config: &Config,
    ) -> Option<String> {
        if !config.is_enabled(ID) || crate::hooks::skip::skipped("send_limit") {
            return None;
        }
        let off = |why: &str| {
            log.log(&format!(
                "{ID}: off, the client refuses long texts itself ({why})"
            ));
            None
        };
        let found = match crate::structural::layouts().map(|l| &l.send_limit) {
            Some(Ok(found)) => *found,
            Some(Err(e)) => return off(e),
            None => return off("no structural locators on this build"),
        };
        super::apply(config);
        let before = set.len();
        // SAFETY: the unique matches of their locator in this image, which checked how many
        // arguments they take.
        let hooks = unsafe {
            set.add(
                (base + found.limit) as *const (),
                limit as LimitFn as *const (),
            )
            .and_then(|limit| {
                let compose = set.add(
                    (base + found.compose) as *const (),
                    compose as ComposeFn as *const (),
                )?;
                let expand = set.add(
                    (base + found.expand) as *const (),
                    expand as ExpandFn as *const (),
                )?;
                let sent = set.add(
                    (base + found.sent) as *const (),
                    sent as SentFn as *const (),
                )?;
                Ok((limit, compose, expand, sent))
            })
        };
        match hooks {
            Ok((limit, compose, expand, sent)) => {
                LIMIT.store(limit.original() as usize, Ordering::Release);
                COMPOSE.store(compose.original() as usize, Ordering::Release);
                EXPAND.store(expand.original() as usize, Ordering::Release);
                SENT.store(sent.original() as usize, Ordering::Release);
                Some(format!(
                    "{ID}: on (limit rva {:#x}, compose rva {:#x}, expand rva {:#x}, \
                     sent rva {:#x})",
                    found.limit, found.compose, found.expand, found.sent
                ))
            }
            Err(e) => {
                let _ = set.roll_back(before);
                off(&e.to_string())
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe extern "C-unwind" fn compose(
        out: usize,
        a1: usize,
        a2: usize,
        text: usize,
        len: usize,
        a5: usize,
        a6: usize,
        a7: usize,
        a8: usize,
        a9: usize,
        a10: usize,
        a11: usize,
    ) -> usize {
        let _noted = Noted::text(text, len);
        // SAFETY: stored by `prepare_configured` before the hook was installed; the client's own
        // argument words, those past its own read from the caller's frame and ignored.
        unsafe {
            let original: ComposeFn = std::mem::transmute(COMPOSE.load(Ordering::Acquire));
            original(out, a1, a2, text, len, a5, a6, a7, a8, a9, a10, a11)
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe extern "C-unwind" fn expand(
        out: usize,
        a1: usize,
        a2: usize,
        text: usize,
        len: usize,
        a5: usize,
        a6: usize,
        a7: usize,
    ) -> usize {
        let _noted = Noted::text(text, len);
        // SAFETY: as above.
        unsafe {
            let original: ExpandFn = std::mem::transmute(EXPAND.load(Ordering::Acquire));
            original(out, a1, a2, text, len, a5, a6, a7)
        }
    }

    unsafe extern "C-unwind" fn sent(out: usize, a1: usize, text: usize, len: usize) -> usize {
        let _noted = Noted::text(text, len);
        // SAFETY: as above.
        unsafe {
            let original: SentFn = std::mem::transmute(SENT.load(Ordering::Acquire));
            original(out, a1, text, len)
        }
    }

    unsafe extern "C-unwind" fn limit(ctx: usize, a1: usize, a2: usize, a3: usize) -> usize {
        // SAFETY: as above.
        let own = unsafe {
            let original: LimitFn = std::mem::transmute(LIMIT.load(Ordering::Acquire));
            original(ctx, a1, a2, a3)
        };
        let Some((text, len)) = TEXT.try_with(Cell::get).ok().flatten() else {
            return own;
        };
        if text == 0 || len <= own || len > MAX_TEXT {
            // Bytes are never fewer than what is counted; a text written out longer than typed
            // still fits in two messages or gets the client's window.
            return own;
        }
        // Nothing may unwind into the client; without an answer its own limit stands.
        let parts = panic::catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: the text `compose`, `expand` or `sent` was given, borrowed until it returns; this
            // runs inside it, on its thread.
            let bytes = unsafe { std::slice::from_raw_parts(text as *const u8, len) };
            super::parts(std::str::from_utf8(bytes).ok()?, own)
        }));
        let Ok(Some(parts)) = parts else {
            return own;
        };
        if parts > 1 && !LOGGED.swap(true, Ordering::Relaxed) {
            Logger::from_env().log(&format!(
                "{ID}: a text over the limit is let through ({parts} messages)"
            ));
        }
        HIGH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without the process's settings, which other tests set at the same time.
    #[test]
    fn a_text_is_let_through_when_it_fits_in_the_messages_allowed() {
        let long = "word ".repeat(1000);
        let fits = |config: &str, text: &str, limit| {
            fits(text, limit, allowed(&toml::from_str(config).unwrap()))
        };
        let off = "[plugins.split_large_messages]\nmaxParts = 5";
        assert_eq!(fits(off, &long, 2000), None, "off");
        let on = "[plugins.split_large_messages]\nenabled = true";
        assert_eq!(fits(on, &long, 2000), Some(3));
        assert_eq!(fits(on, &long, 4000), Some(2));
        assert_eq!(fits(on, "hi", 2000), Some(1));
        let two = "[plugins.split_large_messages]\nenabled = true\nmaxParts = 2";
        assert_eq!(fits(two, &long, 2000), None, "too many");
        let switched_off = "[plugins.split_large_messages]\nenabled = false";
        assert_eq!(fits(switched_off, &long, 2000), None);
    }
}
