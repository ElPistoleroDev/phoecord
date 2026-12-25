//! The check a message's length goes through when you press Enter, for SplitLargeMessages.
//!
//! Phoenix has one function for the longest message an account may send, 4000 with Nitro and 2000
//! without: it asks for the feature and picks between two constants. The counter, the editor of
//! sent messages, the forum and the message box all call it. The message box does so from
//! `compose` (`expressions/src/compose.rs`), which makes the message to send of the typed text
//! and answers "too long" instead when the text is over; the client then opens its window about
//! it and sends nothing. What `compose` made is checked twice more where it is sent
//! (`ops/messages.rs`, through `ops/premium.rs`): when its text is written out again, by the
//! function `compose` itself has for that, and as it is. Over the limit there, the message is
//! dropped without a word and its text is gone. The loader notes the text the three are given and
//! answers a higher limit inside them alone.

use crate::{
    Found,
    index::{Index, Isa, Op, Step},
};

const SOURCE: &str = "crates/expressions/src/compose.rs";
const CHECK: &str = "crates/client/src/ops/premium.rs";
const SENDERS: &str = "crates/client/src/ops/messages.rs";
const PLAIN: u64 = 2000;
const NITRO: u64 = 4000;
/// Most bytes and first steps of the limit's function.
const SIZE: usize = 0x40;
const HEAD: usize = 12;
/// Where `compose` takes the text, and the most arguments the loader's hook passes on.
const TEXT: usize = 3;
pub const ARGS: usize = 12;
/// Where the check of a sent message takes the text; its length follows, and nothing after it.
const SENT_TEXT: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SendLimit {
    /// `fn(ctx) -> usize`: the longest message in UTF-16 units.
    pub limit: usize,
    /// `fn(out, _, _, text: *const u8, len: usize, uploads: bool, ..)`: the message to send.
    pub compose: usize,
    /// `fn(out, _, channel, text: *const u8, len: usize)`: the text with its emoji and mentions
    /// written out, or that it is too long. `compose` and the sender call it.
    pub expand: usize,
    /// `fn(out, _, text: *const u8, len: usize)`: whether a composed message may be sent.
    pub sent: usize,
}

/// Locates [`SendLimit`].
pub fn send_limit(ix: &Index<'_>) -> Found<SendLimit> {
    if !matches!(ix.isa, Isa::X86_64 { .. }) {
        return Err("only x86-64 is supported".to_owned());
    }
    let limit = ix
        .heads(HEAD, picks_limit)
        .filter(|f| f.end - f.start <= SIZE && picks_limit(&f.flat_steps()))
        .one("longest message")?;
    let compose = ix
        .source(SOURCE)
        .and(&limit.callers())
        .filter(|f| crate::locate::places(ix, f).is_some_and(|n| n > TEXT + 1))
        .one("composed message")?;
    let args = crate::locate::places(ix, &compose).unwrap_or(0);
    if args > ARGS {
        return Err(format!("{compose:?} takes {args} arguments"));
    }
    // It asks for the limit itself, or through the small function that also counts the text.
    let mut asks: Vec<usize> = limit.callers().iter().map(|f| f.start).collect();
    asks.push(limit.start);
    let mut called = compose.calls();
    called.retain(|c| *c != compose.start && !asks.contains(c));
    called.sort_unstable();
    called.dedup();
    let expand = ix
        .funcs(called)
        .filter(|f| f.calls().iter().any(|c| asks.contains(c)))
        .filter(|f| f.callers().iter().any(|by| by.start != compose.start))
        .one("text written out")?;
    crate::locate::passes_on(ix, &expand)?;
    if crate::locate::places(ix, &expand).is_some_and(|n| n <= TEXT) {
        return Err(format!("{expand:?} takes no text"));
    }
    let senders = ix.source(SENDERS);
    let sent = ix
        .source(CHECK)
        .filter(|f| f.calls().iter().any(|c| asks.contains(c)))
        .filter(|f| !f.callers().and(&senders).is_empty())
        .one("check of a sent message")?;
    let takes = |arg| crate::locate::kept(ix, &sent, arg, HEAD);
    if !takes(SENT_TEXT) || !takes(SENT_TEXT + 1) {
        return Err(format!("{sent:?} takes no text"));
    }
    if crate::locate::places(ix, &sent).is_some_and(|n| n > SENT_TEXT + 2) {
        return Err(format!("{sent:?} takes more than a text"));
    }
    for at in [limit.start, compose.start, expand.start, sent.start] {
        crate::locate::entry_hookable(ix, at)?;
        super::floats::no_floats(ix, at)?;
    }
    Ok(SendLimit {
        limit: limit.start,
        compose: compose.start,
        expand: expand.start,
        sent: sent.start,
    })
}

/// Whether `steps` ask something and hold both limits.
fn picks_limit(steps: &[Step]) -> bool {
    let holds = |n| {
        steps
            .iter()
            .any(|s| matches!(s.op, Op::Imm { value, .. } if value == n))
    };
    holds(PLAIN) && holds(NITRO) && steps.iter().any(|s| matches!(s.op, Op::Call(_)))
}
