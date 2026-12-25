//! The bar Phoenix shows over selected text in the message box, for FormattingBar.
//!
//! The bar's buttons are a list of one-byte tags, which one function makes: bold, italic,
//! underline, strikethrough, a divider, quote, code, spoiler. Another gives a tag's name, icon and
//! label. Two functions of `markup/src/editor.rs` do the work on the text with a table of the
//! marks around each kind (`**`, `*`, `__`, `~~`, `` ` ``, `||`): one says whether the selection
//! has the mark, one puts it on or takes it off. The table is what they are found by.

use crate::{
    Found,
    index::{Func, Index, Isa, Op, Step, Value},
};

const SOURCE: &str = "crates/markup/src/editor.rs";
/// The marks in the order of the tags.
const MARKS: [&str; 6] = ["**", "*", "__", "~~", "`", "||"];
/// The first four tags in one word, and the divider's.
const FIRST: u64 = 0x0302_0100;
const DIVIDER: u64 = 0xFE;
/// How far into the list's function the first tags are written.
const HEAD: usize = 40;
/// Most bytes of the function that says whether a mark is on.
const ACTIVE_SIZE: usize = 0x200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FormatBar {
    /// `fn(out: *mut Vec<u8>, more: bool)`: the bar's tags.
    pub list: usize,
    /// `fn(out, tag: u8)`: the name, the icon and the label of a button.
    pub label: usize,
    /// `fn(text, len, start, end, tag: u8) -> bool`: whether the selection has the mark.
    pub active: usize,
    /// `fn(out, text, len, start, end, tag: u8)`: the text with the mark put on or taken off.
    pub wrap: usize,
}

/// Locates [`FormatBar`].
pub fn format_bar(ix: &Index<'_>) -> Found<FormatBar> {
    if !matches!(ix.isa, Isa::X86_64 { .. }) {
        return Err("only x86-64 is supported".to_owned());
    }
    let list = ix
        .heads(HEAD, first_tags)
        .one("list of the formatting bar")?;
    let label = ix
        .literal(b"MARKDOWN_BOLD")
        .and(&ix.literal(b"MARKDOWN_STRIKETHROUGH"))
        .one("labels of the formatting bar")?;
    let source = ix.source(SOURCE);
    let mut tables: Vec<usize> = source
        .iter()
        .flat_map(|f| f.loads())
        .filter(|&at| is_marks(ix, at))
        .collect();
    tables.sort_unstable();
    tables.dedup();
    let table = crate::only(tables, "table of the marks")?;
    let users = ix.loaders(table..table + 1);
    let wrap = source.and(&users).one("mark put on")?;
    let called = wrap.calls();
    let active = users
        .filter(|f| {
            f.start != wrap.start
                && f.end - f.start <= ACTIVE_SIZE
                && f.calls().iter().any(|c| called.contains(c))
        })
        .one("mark checked")?;
    let found = FormatBar {
        list: list.start,
        label: label.start,
        active: active.start,
        wrap: wrap.start,
    };
    for at in [found.list, found.label, found.active, found.wrap] {
        crate::locate::entry_hookable(ix, at)?;
        super::floats::no_floats(ix, at)?;
        takes_six(ix, &ix.func(at)?)?;
    }
    Ok(found)
}

/// The hooks pass on six arguments at most.
fn takes_six(ix: &Index<'_>, func: &Func<'_>) -> Found<()> {
    match crate::locate::places(ix, func) {
        Some(n) if n > 6 => Err(format!("{func:?} takes {n} arguments")),
        _ => Ok(()),
    }
}

/// Whether `steps` write the tags of the first four buttons and the divider after them.
fn first_tags(steps: &[Step]) -> bool {
    let writes = |word: u64, bytes: u8| {
        steps.iter().find_map(|s| match s.op {
            Op::Store {
                value: Value::Imm(v),
                base,
                offset,
                size,
            } if v == word && size == bytes => Some((base, offset)),
            _ => None,
        })
    };
    match (writes(FIRST, 4), writes(DIVIDER, 1)) {
        (Some((a, at)), Some((b, next))) => a == b && next == at + 4,
        _ => false,
    }
}

/// Whether pointers to the six marks are at `at`.
fn is_marks(ix: &Index<'_>, at: usize) -> bool {
    MARKS.iter().enumerate().all(|(i, mark)| {
        ix.image
            .read_usize(at + 8 * i)
            .and_then(|p| ix.image.read(p, mark.len()))
            == Some(mark.as_bytes())
    })
}
