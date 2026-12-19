//! The message hover bar's builder, wrapper and native button builder (P.96).
//!
//! On Phoenix 2.0.x the hover bar is a `Div` row built by
//! `build(state, row, animate) -> Div` (the function that calls the "hover-bar-more" button
//! builder). It appends native buttons with `append(row, button)` and wraps the row with
//! `wrap(content, opacity) -> Div`, which gives the container the element id `"hover-bar"`.
//! The native button builder takes `(context, key, key_len, icon, label, action, ...)` and returns
//! the button `Div`.
//!
//! The locator anchors on the exact string literals `"hover-bar"` and `"hover-bar-more"`; the
//! rest is read from the call graph of those two functions. It runs on x86-64 only (the locator
//! uses the System V argument and call shapes of the builds it was written on).

use crate::{
    Found,
    index::{Index, Op},
    one,
};

/// The container's element id, the exact literal (not `hover-bar-more` or `hover-bar-reply`).
const HOVER_BAR: &[u8] = b"hover-bar";
/// The More button's element id, unique to its builder.
const HOVER_BAR_MORE: &[u8] = b"hover-bar-more";
/// The icon index of `icons/Language.svg` on 2.0.101652 (used when the icon table is unreadable).
const LANGUAGE_ICON: u32 = 0x178;
/// The message id offset in the hover bar's row state, when the button builder's pair of 32-bit
/// loads cannot be decoded.
const FALLBACK_MESSAGE_ID: usize = 0x6b0;

/// Where the hover bar is built and how to add a native button to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HoverBar {
    /// `fn(state, row, animate) -> Div`: the hover bar builder.
    pub build: usize,
    /// `fn(content, opacity) -> Div`: wraps the content row in the `"hover-bar"` container.
    pub wrap: usize,
    /// `fn(context, key, key_len, icon, label, action, ..) -> Div`: one native button.
    pub button: usize,
    /// `fn(inner: *mut Div) -> *mut Interactivity`: the hover bar `Div`'s interactivity getter.
    pub interactivity: usize,
    /// `fn(row: *mut Div, child: *mut Div) -> *mut Div`: appends a button to the row.
    pub append: usize,
    /// The message id's offset in the row state (`u64`).
    pub message_id: usize,
    /// The icon index for the Translate/Language glyph.
    pub icon: u32,
}

/// Locates the hover bar's builder, wrapper, native button builder and append helper.
pub fn hover_bar(ix: &Index<'_>) -> Found<HoverBar> {
    let more_lit = one("hover bar more literal", &ix.literal_bases(HOVER_BAR_MORE))?;
    let more = ix
        .flat_loaders(more_lit..more_lit + 1)
        .one("hover bar more builder")?
        .start;

    // The container id is the `hover-bar` literal that is not a button id (`hover-bar-more`,
    // `hover-bar-reply`), loaded by a function whose caller also calls the More builder.
    let mut wraps = Vec::new();
    for base in ix.literal_bases(HOVER_BAR) {
        let exact = ix
            .image
            .read(base, HOVER_BAR.len() + 1)
            .is_some_and(|bytes| {
                bytes[..HOVER_BAR.len()] == *HOVER_BAR && bytes[HOVER_BAR.len()] != b'-'
            });
        if !exact {
            continue;
        }
        for loader in ix.flat_loaders(base..base + 1) {
            let called_from_build = loader.callers().iter().any(|caller| {
                ix.func(caller.start)
                    .is_ok_and(|f| f.calls().contains(&more))
            });
            if called_from_build {
                wraps.push(loader.start);
            }
        }
    }
    let wrap = one("hover bar wrap", &wraps)?;

    let wrap_func = ix.func(wrap)?;
    let more_func = ix.func(more)?;
    let wrap_calls = wrap_func.calls();
    let more_calls = more_func.calls_at();

    // The builder is the caller of `wrap` that calls the More button builder.
    let build = wrap_func
        .callers()
        .filter(|caller| {
            ix.func(caller.start)
                .is_ok_and(|f| f.calls().contains(&more))
        })
        .one("hover bar build")?
        .start;

    // The More builder calls the i18n lookup, the native button builder, `Div::id` and `append`.
    // Only the native button builder is not also called by `wrap`.
    let button = one(
        "hover bar button",
        &more_calls
            .iter()
            .map(|&(_, callee)| callee)
            .filter(|callee| !wrap_calls.contains(callee))
            .collect::<Vec<_>>(),
    )?;

    // The last call of the More builder (and of `wrap`) is `append(row, child)`.
    let append = more_calls
        .last()
        .map(|&(_, callee)| callee)
        .ok_or("the More builder calls nothing")?;

    // `Div::id` is the call right after the native button builder in the More builder.
    let button_pos = more_calls
        .iter()
        .position(|&(_, callee)| callee == button)
        .ok_or("the native button call is missing")?;
    let set_id = more_calls
        .get(button_pos + 1)
        .map(|&(_, callee)| callee)
        .ok_or("the Div::id call is missing")?;
    let set_id_calls = ix.func(set_id)?.calls();
    // `Div::id` first makes the Arc unique, then asks for the interactivity.
    let interactivity = set_id_calls
        .get(1)
        .copied()
        .ok_or("Div::id calls too few functions")?;

    // The native button builder reads the message id as a `u64` from two adjacent 32-bit loads of
    // the row. The only adjacent pair of 32-bit offsets in it is that id.
    let button_func = ix.func(button)?;
    let mut offsets = Vec::new();
    for step in button_func.steps() {
        if let Op::Load {
            offset, size: 4, ..
        } = step.op
            && offset >= 0
        {
            offsets.push(offset as usize);
        }
    }
    let mut pairs: Vec<_> = offsets
        .iter()
        .copied()
        .filter(|&offset| offsets.contains(&(offset + 4)))
        .collect();
    pairs.sort_unstable();
    pairs.dedup();
    let message_id = match pairs.as_slice() {
        [only] => *only,
        _ => FALLBACK_MESSAGE_ID,
    };

    // The native button builder takes the same icon ids as the menu icons: the index of the
    // icon's name in the sorted `icons/*.svg` table. Read it from the build so a changed table
    // does not shift the glyph; `LANGUAGE_ICON` is the fallback.
    let icon = crate::locate::menu::icon_names(ix.image)
        .ok()
        .and_then(|names| {
            names
                .binary_search_by(|probe| probe.as_str().cmp("Language"))
                .ok()
        })
        .and_then(|at| u32::try_from(at).ok())
        .unwrap_or(LANGUAGE_ICON);

    Ok(HoverBar {
        build,
        wrap,
        button,
        interactivity,
        append,
        message_id,
        icon,
    })
}
