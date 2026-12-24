//! What RoleColorEverywhere's `memberList` hooks (P.57): the builder of a role group's header in
//! the member list on Discord 2.0.x, where the list is a tree of UI nodes. Read on Stable
//! 2.0.101321 (offline):
//!
//! - **the item builder** turns one list item into its host element and formats the host's id:
//!   `member-group-host-{}-{}` for a group, `member-placeholder-host-{}-{}` for a placeholder and
//!   `member-row-host-{}-{}` for a member. It is the one function loading the group template;
//! - **the header builder** is the callee the group branch calls with the group's key
//!   (the first two arguments: a pointer to the role's id in decimal and its length) and its member count
//!   (the fourth). It formats the header's accessibility label (`CHANNEL_MEMBERS_A11Y_LABEL`,
//!   `{title}, {count, plural, one {# member} other {# members}}`), and reads the header text's
//!   colour from the client's palette (`channels-default`) while it builds, into a stack slot it
//!   hands to the style call: so the colour is captured at build time.
//!
//! Linux builds it the same way: the item builder calls the header builder through the GOT with the
//! key in the first two arguments and the count in the fourth, which are System V's registers there,
//! and six more words on the stack, twelve arguments in all as on Windows. Read on 2.0.101989 to
//! 2.0.102198 (offline).
//!
//! All addresses are image addresses; [`crate::targets::Targets`] turns them into RVAs.

use crate::{
    Found,
    index::{Func, Index, Isa, Op},
    locate::stack_arity,
};

/// The group template the item builder formats the host's id with.
const GROUP_HOST: &[u8] = b"member-group-host-{}-{}";
/// The header's label key, loaded by the header builder.
const LABEL: &[u8] = b"CHANNEL_MEMBERS_A11Y_LABEL";

/// How many call sites the theme lookup has at least (it is called wherever a view reads a colour:
/// 5234 on 2.0.101321).
const THEME_CALLERS: usize = 500;

/// Where the palette keeps `channels-default`, the header text's colour: four bytes a colour at
/// the token's index in the palette (`phoecord-loader`'s `theme::tokens`, index 127). The
/// builder reads it with a 4-byte load at this offset from the palette's base.
pub const CHANNELS_DEFAULT_AT: isize = 0x1fc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MemberHeader {
    /// The list item builder.
    pub items: usize,
    /// `header(first, second, item_tail, count, ..stack) -> element`: the role group's header.
    pub builder: usize,
    /// Integer arguments the header builder takes, from the highest stack slot it reads.
    pub args: usize,
    /// `theme(cx) -> &Theme`: the builder's first call, with its last argument (the context) and
    /// before anything else: the lookup of the theme whose palette the header text's colour is
    /// read from (it has thousands of callers).
    pub theme: usize,
}

/// The header builder, with the item builder it is called from.
///
/// x86-64 only: the arguments are counted as the build's own convention passes them.
pub fn member_header(ix: &Index<'_>) -> Found<MemberHeader> {
    if !matches!(ix.isa, Isa::X86_64 { .. }) {
        return Err("read on x86-64 only".into());
    }
    let items = ix
        .literal(GROUP_HOST)
        .one("member list item builder (member-group-host-{}-{})")?;
    let builder = header_builder(ix, &items)?;
    let func = ix.func(builder)?;
    let reads_palette = func.steps().iter().any(|s| {
        matches!(
            s.op,
            Op::Load {
                offset: CHANNELS_DEFAULT_AT,
                size: 4,
                ..
            }
        )
    });
    if !reads_palette {
        return Err(format!(
            "the header builder {builder:#x} does not read a colour at palette +{CHANNELS_DEFAULT_AT:#x}"
        ));
    }
    super::floats::no_floats(ix, builder)?;
    let args = stack_arity(ix, &func)
        .ok_or_else(|| format!("the header builder {builder:#x} reads no stack argument"))?;
    let theme = func
        .calls()
        .first()
        .copied()
        .ok_or_else(|| format!("the header builder {builder:#x} calls nothing"))?;
    let callers = ix.call_sites(theme).len();
    if callers < THEME_CALLERS {
        return Err(format!(
            "the header builder's first callee {theme:#x} has {callers} callers, not a theme lookup"
        ));
    }
    Ok(MemberHeader {
        items: items.start,
        builder,
        args,
        theme,
    })
}

/// The one callee of `items` that formats the members label.
fn header_builder(ix: &Index<'_>, items: &Func<'_>) -> Found<usize> {
    let labelled = ix.literal(LABEL);
    let mut found: Vec<usize> = items
        .calls()
        .into_iter()
        .filter(|&callee| labelled.iter().any(|f| f.start == callee))
        .collect();
    found.sort_unstable();
    found.dedup();
    match found.as_slice() {
        [one] => Ok(*one),
        [] => Err("the item builder calls nothing that formats the members label".into()),
        many => Err(format!(
            "the item builder calls {} functions formatting the members label: {many:#x?}",
            many.len()
        )),
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::*;
    use crate::image::{DataHits, Format, Image, Pdata, Segment};

    const BASE: usize = 0x1_4000_0000;
    const TEXT: usize = BASE + 0x1000;
    const RDATA: usize = BASE + 0x8000;
    const PDATA: usize = BASE + 0x9000;

    const ITEMS: usize = TEXT;
    const BUILDER: usize = TEXT + 0x100;
    const THEME: usize = TEXT + 0x200;
    const VIEWS: usize = TEXT + 0x300;

    /// `opcode` with a rel32 to `to` behind it, at `at`.
    fn rel(at: usize, opcode: &[u8], to: usize) -> Vec<u8> {
        let next = at + opcode.len() + 4;
        let mut bytes = opcode.to_vec();
        bytes.extend(
            i32::try_from(to as isize - next as isize)
                .unwrap()
                .to_le_bytes(),
        );
        bytes
    }

    /// An image whose header builder reads its last argument at `[rsp + last]` in its own frame of
    /// 0x28 bytes, and whose theme lookup is called from `callers` more places.
    fn find(win64: bool, last: u8, callers: usize) -> Found<MemberHeader> {
        find_with(win64, last, callers, &[])
    }

    /// [`find`], the header builder starting with `first`.
    fn find_with(win64: bool, last: u8, callers: usize, first: &[u8]) -> Found<MemberHeader> {
        let mut text = vec![0xCC; 0x2000];
        let mut funcs = Vec::new();
        let mut put = |at: usize, code: &[u8]| {
            text[at - TEXT..at - TEXT + code.len()].copy_from_slice(code);
            funcs.push((at, at + code.len()));
        };

        // `lea rdx, group template; call builder; ret`.
        let mut code = rel(ITEMS, &[0x48, 0x8D, 0x15], RDATA);
        code.extend(rel(ITEMS + 7, &[0xE8], BUILDER));
        code.push(0xC3);
        put(ITEMS, &code);

        // `sub rsp, 28h; mov r10, [rsp + last]; call theme; mov eax, [rax + 1FCh]; lea rdx, label;
        // add rsp, 28h; ret`.
        let mut code = first.to_vec();
        code.extend([0x48, 0x83, 0xEC, 0x28]);
        code.extend([0x4C, 0x8B, 0x94, 0x24, last, 0, 0, 0]);
        code.extend(rel(BUILDER + code.len(), &[0xE8], THEME));
        code.extend([0x8B, 0x80, 0xFC, 0x01, 0, 0]);
        code.extend(rel(BUILDER + code.len(), &[0x48, 0x8D, 0x15], RDATA + 0x40));
        code.extend([0x48, 0x83, 0xC4, 0x28, 0xC3]);
        put(BUILDER, &code);
        put(THEME, &[0xC3]);

        let mut code = Vec::new();
        for _ in 0..callers {
            code.extend(rel(VIEWS + code.len(), &[0xE8], THEME));
        }
        code.push(0xC3);
        put(VIEWS, &code);

        let mut data = vec![0u8; 0x100];
        data[..GROUP_HOST.len()].copy_from_slice(GROUP_HOST);
        data[0x40..0x40 + LABEL.len()].copy_from_slice(LABEL);
        let mut pdata = Vec::new();
        for (start, end) in funcs {
            pdata.extend(u32::try_from(start - BASE).unwrap().to_le_bytes());
            pdata.extend(u32::try_from(end - BASE).unwrap().to_le_bytes());
            pdata.extend(0u32.to_le_bytes());
        }
        let len = pdata.len();
        let segment = |addr, bytes: Vec<u8>, executable| Segment {
            addr,
            bytes: Cow::Owned(bytes),
            executable,
            writable: false,
        };
        let image = Image {
            path: "mock.exe".into(),
            format: Format::Pe,
            build_id: None,
            segments: vec![
                segment(TEXT, text, true),
                segment(RDATA, data, false),
                segment(PDATA, pdata, false),
            ],
            eh_frame_hdr: None,
            arm_exidx: None,
            pdata: Pdata::new(0x8664, BASE, PDATA, len),
            pointer_width: 8,
            function_starts: None,
            data_hits: DataHits::default(),
        };
        member_header(&Index::new(&image, Isa::X86_64 { win64 }))
    }

    #[test]
    fn the_header_builder_takes_twelve_words_in_either_convention() {
        // The twelfth word lies past the frame and the return address: after the four places of
        // Win64's registers and seven words, or after System V's five words.
        for (win64, last) in [(true, 0x88), (false, 0x58)] {
            assert_eq!(
                find(win64, last, THEME_CALLERS),
                Ok(MemberHeader {
                    items: ITEMS,
                    builder: BUILDER,
                    args: 12,
                    theme: THEME,
                }),
                "win64: {win64}"
            );
        }
    }

    #[test]
    fn a_header_builder_that_takes_a_float_is_refused_on_linux() {
        // movaps xmm8, xmm0.
        let float = [0x44, 0x0F, 0x28, 0xC0];
        let why = find_with(false, 0x58, THEME_CALLERS, &float).unwrap_err();
        assert!(why.contains("takes a float"), "{why}");
        assert!(find_with(true, 0x88, THEME_CALLERS, &float).is_ok());
    }

    #[test]
    fn a_first_call_few_others_make_is_no_theme_lookup() {
        assert!(find(false, 0x58, 3).is_err());
        assert!(find(true, 0x88, 3).is_err());
    }
}
