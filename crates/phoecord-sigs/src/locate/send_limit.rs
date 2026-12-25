//! The check a message's length goes through when you press Enter, for SplitLargeMessages.
//!
//! Phoenix has one function for the longest message an account may send, 4000 with Nitro and 2000
//! without: it asks for the feature and picks between two constants. The counter, the editor of
//! sent messages, the forum and the message box all call it. The message box does so from
//! `compose` (`expressions/src/compose.rs`), which makes the message to send of the typed text
//! and answers "too long" instead when the text is over; the client then opens its window about
//! it and sends nothing. The loader notes the text `compose` is given and answers a higher limit
//! inside it alone.

use crate::{
    Found,
    index::{Index, Isa, Op, Step},
};

const SOURCE: &str = "crates/expressions/src/compose.rs";
const PLAIN: u64 = 2000;
const NITRO: u64 = 4000;
/// Most bytes and first steps of the limit's function.
const SIZE: usize = 0x40;
const HEAD: usize = 12;
/// Where `compose` takes the text, and the most arguments the loader's hook passes on.
const TEXT: usize = 3;
pub const ARGS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SendLimit {
    /// `fn(ctx) -> usize`: the longest message in UTF-16 units.
    pub limit: usize,
    /// `fn(out, _, _, text: *const u8, len: usize, uploads: bool, ..)`: the message to send.
    pub compose: usize,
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
    for at in [limit.start, compose.start] {
        crate::locate::entry_hookable(ix, at)?;
        super::floats::no_floats(ix, at)?;
    }
    Ok(SendLimit {
        limit: limit.start,
        compose: compose.start,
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
