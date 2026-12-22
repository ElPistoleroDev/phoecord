//! The message hover bar's builder, wrapper and native button builder (P.96).
//!
//! On Phoenix 2.0.x the hover bar is a Phoenix node row built by
//! `build(state, row, animate) -> Node` (the function that calls the "hover-bar-more" button
//! builder). It appends native buttons with `append(row, button)` and wraps the row with
//! `wrap(content, opacity) -> Node`, which gives the container the element id `"hover-bar"`.
//! The native button builder takes `(context, key, key_len, icon, label, action, ...)` and returns
//! a node handle.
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
    /// Constructor and both name setters used by the wrapper, only on the verified
    /// Win64 node ABI. Never treat a Phoenix node as a GPUI Div.
    #[serde(default)]
    pub mount: Option<[usize; 3]>,
    /// Keyed GPUI component constructor, consuming node push and node fallback boxer.
    #[serde(default)]
    pub component: Option<[usize; 3]>,
    /// `fn(state, row, animate) -> Node`: the hover bar builder.
    pub build: usize,
    /// `fn(content, opacity) -> Node`: wraps the content row in the `"hover-bar"` container.
    pub wrap: usize,
    /// `fn(context, key, key_len, icon, label, action, ..) -> Node`: one native button.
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

    let mount = node_mount(ix, build, wrap, append, set_id);
    Ok(HoverBar {
        mount,
        component: mount.and_then(|m| component_mount(ix, append, m[1])),
        build,
        wrap,
        button,
        interactivity,
        append,
        message_id,
        icon,
    })
}

/// Match both branches of the Win64 action builder. The loaded message is
/// captured by the native action context. The opacity is the second wrap
/// argument. append consumes two node handles and returns the unique owner.
fn node_mount(
    ix: &Index<'_>,
    build: usize,
    wrap: usize,
    append: usize,
    set_id: usize,
) -> Option<[usize; 3]> {
    let calls = ix.func(wrap).ok()?.calls();
    let [new, name, test, ..] = calls.as_slice() else {
        return None;
    };
    if *test != set_id || *name == set_id || !calls.contains(&append) {
        return None;
    }
    let body = |address| {
        let f = ix.func(address).ok()?;
        ix.image.read(address, f.size())
    };
    let has = |bytes: &[u8], pat: &[u8]| bytes.windows(pat.len()).any(|w| w == pat);
    let load = &[0x48, 0x8b, 0x79, 0x58][..]; // mov rdi,[rcx+58h]
    let branch = ix
        .func(wrap)
        .ok()?
        .callers()
        .iter()
        .find(|f| f.start != build)?
        .start;
    let push = *ix.func(append).ok()?.calls().get(1)?;
    let inner = body(push)?;
    (has(body(build)?.get(..80)?, load)
        && has(body(branch)?.get(..64)?, &[0x48, 0x8b, 0x41, 0x58])
        && ix.func(build).ok()?.calls().contains(&branch)
        && has(body(wrap)?.get(..50)?, &[0x0f, 0x28, 0xf1])
        // Stable stores ptr/len directly. Canary stores a tagged static string.
        && ((has(body(set_id)?, &[0x48, 0x89, 0x78, 0x70]) && has(body(set_id)?, &[0x48,0x89,0x70,0x78]))
            || (has(body(set_id)?, &[0xc6,0x45,0xc8,0x18]) && has(body(set_id)?, &[0x4c,0x89,0x45,0xd8]) && has(body(set_id)?, &[0x48,0x83,0xc1,0x60])))
        && has(body(*name)?, &[0x80, 0xa0, 0xfc, 0, 0, 0, 0xfb])
        && has(inner, &[0x48, 0x8d, 0xbe, 0xb0, 0, 0, 0])
        && has(inner, &[0x48, 0x8b, 0x81, 0xd0, 0, 0, 0])
        && has(inner, &[0x49, 0xc1, 0xe0, 5]))
    .then_some([*new, *name, *test])
}

// Compare both data flows, rather than treating a test id on a container as a
// GPUI ElementId. On these Win64 clients append stores a tag-0 node handle.
// Only the component push stores the boxed tag-10 element with its renderer.
fn component_mount(ix: &Index<'_>, append: usize, name: usize) -> Option<[usize; 3]> {
    let path = super::favorite_media::backend_component(ix).ok()?;
    let body = |address| {
        let f = ix.func(address).ok()?;
        ix.image.read(address, f.size())
    };
    let has = |bytes: &[u8], pat: &[u8]| bytes.windows(pat.len()).any(|w| w == pat);
    let common = ix.func(append).ok()?.calls();
    let push = ix.func(path.push).ok()?.calls();
    let bytes = body(path.push)?;
    if common.len() != 2
        || push.get(2..)? != common
        || bytes.len() != 168
        || !has(bytes, &[0x41, 0xb8, 0x68, 1, 0, 0])
        || !has(bytes, &[0xc7, 0x02, 10, 0, 0, 0, 0x48, 0x89, 0x72, 8])
    {
        return None;
    }
    let keyed = body(path.keyed)?;
    let calls = ix.func(path.keyed).ok()?.calls();
    let key = *ix.func(name).ok()?.calls().first()?;
    let render = ix.image.read_usize(path.vtable + 40)?;
    if keyed.len() != 137
        || calls.len() != 2
        || calls[0] != key
        || !has(keyed, &[0x48, 0x8b, 0x55, 0x48])
        || !has(keyed, &[0x48, 0x89, 0x4e, 8, 0x48, 0x89, 0x7e, 0x10])
        || !has(keyed, &[0x48, 0x89, 0x86, 0x60, 1, 0, 0])
        || !has(
            body(render)?.get(..128)?,
            &[0x48, 0x8b, 0x82, 0xd8, 4, 0, 0],
        )
    {
        return None;
    }
    // The last normal render call before temporary cleanup returns the erased
    // element via an output pointer. Follow the actual tail jump (the padding
    // between adjacent functions differs between Stable and Canary).
    let calls = ix.func(render).ok()?.calls();
    let thunk = *calls.get(calls.len().checked_sub(3)?)?;
    let jump = ix.image.read(thunk, 5)?;
    if jump[0] != 0xe9 {
        return None;
    }
    let convert =
        (thunk + 5).checked_add_signed(i32::from_le_bytes(jump[1..].try_into().ok()?) as isize)?;
    if !returns_element(body(convert)?) {
        return None;
    }
    // Win64 duplicates the fallback converters across codegen units. They
    // must all resolve to ONE node boxer. Do not select an arbitrary copy.
    let mut boxers = Vec::new();
    for caller in ix.func(key).ok()?.callers() {
        let Ok(f) = ix.func(caller.start) else {
            continue;
        };
        if f.size() != 241 {
            continue;
        }
        let calls = f.calls();
        let [key_fn, boxer, _] = calls.as_slice() else {
            continue;
        };
        if *key_fn != key {
            continue;
        }
        let b = body(*boxer)?;
        if b.len() == 98
            && has(b, &[0xb9, 8, 0, 0, 0, 0xba, 8, 0, 0, 0])
            && has(
                b,
                &[
                    0x48, 0x89, 0x38, 0x48, 0x89, 0x46, 8, 0x48, 0xc7, 6, 5, 0, 0, 0,
                ],
            )
        {
            boxers.push(*boxer);
        }
    }
    boxers.sort_unstable();
    boxers.dedup();
    let [boxer] = boxers.as_slice() else {
        return None;
    };
    Some([path.keyed, path.push, *boxer])
}

// An AnyElement return initializes four words, including the final zero
// following the dynamic element's vtable. Only inspect the normal path.
fn returns_element(code: &[u8]) -> bool {
    use iced_x86::{Decoder, Mnemonic, OpKind, Register};
    let mut out = Register::None;
    let mut fields = 0;
    for ins in Decoder::new(64, code, 0) {
        if ins.mnemonic() == Mnemonic::Ret {
            return fields == 15;
        }
        if ins.mnemonic() != Mnemonic::Mov {
            continue;
        }
        if out == Register::None
            && ins.op0_kind() == OpKind::Register
            && ins.op1_register() == Register::RCX
        {
            out = ins.op0_register();
        }
        if out != Register::None
            && ins.op0_kind() == OpKind::Memory
            && ins.memory_base() == out
            && ins.memory_index() == Register::None
        {
            let at = ins.memory_displacement64();
            if at <= 24 && at.is_multiple_of(8) {
                fields |= 1 << (at / 8);
            }
        }
    }
    false
}
