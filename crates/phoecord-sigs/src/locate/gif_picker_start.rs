//! Where the GIF picker's constructor builds a picker, for BetterGifPicker (P.27).
//!
//! Vencord's BetterGifPicker makes the picker open on the favourites view instead of trending and
//! categories (`resultType: null` becomes `"Favorites"`). Phoenix's `GifPicker` keeps its view as
//! one byte, 0 for the front page (trending and categories) and 4 for favourites mode, which the
//! tile pick sets and the render tests for ("No GIFs here yet. Use Add to Favorites…"). The
//! constructor, `GifPicker::new(out, ..) -> out`, never stores that byte: the front page is the
//! zero of the value it builds. A detour on it can set the byte to 4 on the way out (live on
//! Stable 2.0.101321, 2026-12-15: that one byte opens the picker on favourites, and Back goes to
//! the normal front page).
//!
//! The byte's offset and the favourites value come from the render, the one function of the
//! picker that compares it with a constant 4. The constructor is the one function of the picker's
//! source file called from a single place that copies a value a little longer than that offset to
//! its out pointer (`rep movsb` on Stable, a linked `memcpy` on Canary 2.0.101700). On Linux x86-64
//! (2.0.101989 to 2.0.102198) that copy is an import whose name is not in the code, so its
//! arguments are matched too: from a local, of that size, to the out pointer the function returns.

use iced_x86::Mnemonic;

use crate::{
    Found,
    index::{Func, Index, Isa, Native, Op, Reg, Step},
    locate::gif_picker,
};

/// The picker's source file, whose functions can panic there (the render, the constructor, and
/// the methods that index the category table).
const SOURCE: &str = "chat/gif_picker.rs";
/// Most the picker value may reach past its mode byte: a tag byte, flags and padding follow it
/// (2 bytes on Stable 2.0.101321, 9 on Canary 2.0.101700).
const TAIL: u64 = 0x20;
const LINUX: Isa = Isa::X86_64 { win64: false };
/// The stack pointer.
const RSP: Reg = 4;
/// The steps after a size load that may hold the copy of that many bytes.
const COPY_REACH: usize = 8;

/// The constructor and the byte it should set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GifPickerStart {
    /// `fn(out: *mut GifPicker, ..) -> *mut GifPicker`, `GifPicker::new` (Rust's out pointer in
    /// the first argument register, returned in the first return register).
    pub new: usize,
    /// The offset in the picker of the mode byte, 0 on the front page.
    pub mode: usize,
    /// The mode byte's value in favourites mode.
    pub favorites: u8,
}

/// Locates [`GifPickerStart`].
pub fn gif_picker_start(ix: &Index<'_>) -> Found<GifPickerStart> {
    if !matches!(ix.isa, Isa::X86_64 { .. }) {
        return Err("only x86-64 is supported".to_owned());
    }
    let render = ix
        .func(gif_picker::gif_picker(ix)?.render)
        .map_err(|e| format!("GIF picker render: {e}"))?;
    let (mode, favorites) = mode_byte(&render)?;
    let candidates = ix
        .source(SOURCE)
        .into_iter()
        .filter(|func| func.start != render.start)
        .filter(|func| ix.call_sites(func.start).len() == 1)
        .filter(|func| copies_value(ix, &func.flat_steps(), mode as u64))
        .map(|func| func.start)
        .collect::<Vec<_>>();
    let new = crate::only(candidates, "GIF picker constructor")?;
    crate::locate::entry_hookable(ix, new)?;
    super::floats::no_floats(ix, new)?;
    if ix.isa == LINUX {
        crate::locate::passes_on(ix, &ix.func(new)?)?;
    }
    Ok(GifPickerStart {
        new,
        mode,
        favorites,
    })
}

/// The offset of the byte the render compares with the constant 4 (favourites mode), and 4.
fn mode_byte(render: &Func<'_>) -> Found<(usize, u8)> {
    const FAVORITES: u64 = 4;
    let steps = render.flat_steps();
    let mut offsets = Vec::new();
    for (at, step) in steps.iter().enumerate() {
        match step.op {
            Op::CmpMem {
                offset,
                size: 1,
                value: FAVORITES,
                ..
            } if offset > 0 => offsets.push(offset),
            Op::Cmp {
                reg,
                value: FAVORITES,
            } => {
                // `mov al, [reg + offset]; cmp al, 4`, as the empty-favourites test is built.
                let loaded =
                    steps[at.saturating_sub(3)..at]
                        .iter()
                        .rev()
                        .find_map(|prev| match prev.op {
                            Op::Load {
                                reg: into,
                                offset,
                                size: 1,
                                ..
                            } if into == reg && offset > 0 => Some(offset),
                            _ => None,
                        });
                offsets.extend(loaded);
            }
            _ => {}
        }
    }
    let offset = crate::only(offsets, "GIF picker mode byte")?;
    let offset = usize::try_from(offset).map_err(|_| "GIF picker mode byte is negative")?;
    Ok((offset, 4))
}

/// Whether the function of `steps` loads a size a little past `mode` and copies that many bytes (a `rep movsb`, or
/// a call to a linked block copy) right after.
fn copies_value(ix: &Index<'_>, steps: &[Step], mode: u64) -> bool {
    if ix.isa == LINUX {
        return copies_value_sysv(ix, steps, mode);
    }
    steps.iter().enumerate().any(|(at, step)| {
        matches!(step.op, Op::Imm { value, .. } if (mode + 1..=mode + TAIL).contains(&value))
            && steps[at + 1..].iter().take(COPY_REACH).any(|next| {
                matches!(next.native, Native::X86(Mnemonic::Movsb))
                    || matches!(next.op, Op::Call(target) if ix.is_block_copy(target))
            })
    })
}

/// [`copies_value`] on Linux: `call [rip + slot]` through a slot the dynamic linker fills, handed
/// a local (which rules `memset` out), a size a little past `mode`, and a place outside the
/// function's frame, which it then returns: its out pointer. The hook compares the two as well.
fn copies_value_sysv(ix: &Index<'_>, steps: &[Step], mode: u64) -> bool {
    let isa = ix.isa;
    let (Some(to), Some(from), Some(size)) = (isa.arg(0), isa.arg(1), isa.arg(2)) else {
        return false;
    };
    steps.iter().enumerate().any(|(at, step)| {
        let import =
            matches!(step.op, Op::Other) && ix.image.read(step.at, 2) == Some(&[0xFF, 0x15][..]);
        // The last write of each argument before the call.
        let given = |reg: Reg| {
            steps[at.saturating_sub(COPY_REACH)..at]
                .iter()
                .rev()
                .find(|step| step.writes & 1 << reg != 0)
                .map(|step| step.op)
        };
        let Some(Op::Move { src: out, .. }) = given(to) else {
            return false;
        };
        import
            && matches!(given(from), Some(Op::Offset { base: RSP, .. }))
            && matches!(
                given(size),
                Some(Op::Imm { value, .. }) if (mode + 1..=mode + TAIL).contains(&value)
            )
            && steps[at + 1..]
                .iter()
                .take_while(|step| step.op != Op::Ret)
                .filter(|step| step.writes & 1 != 0)
                .last()
                .is_some_and(|step| step.op == Op::Move { dst: 0, src: out })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        image::Format,
        index::{
            op,
            test_image::{BASE, image},
        },
    };

    const MODE: u64 = 0x4D7;
    /// `mov rbx, rdi`; `lea rsi, [rsp+10h]`; `mov edx, 4E0h`; `mov rdi, rbx`.
    const HEAD: &[u8] = &[
        0x48, 0x89, 0xFB, 0x48, 0x8D, 0x74, 0x24, 0x10, 0xBA, 0xE0, 0x04, 0, 0, 0x48, 0x89, 0xDF,
    ];
    /// `call [rip+10000h]`, a slot the file says nothing of.
    const COPY: &[u8] = &[0xFF, 0x15, 0, 0, 1, 0];
    /// `mov rax, rbx`; `ret`.
    const RETURNS: &[u8] = &[0x48, 0x89, 0xD8, 0xC3];

    fn copies(win64: bool, code: &[&[u8]]) -> bool {
        let code = code.concat();
        let (isa, end) = (Isa::X86_64 { win64 }, BASE + code.len());
        let img = image(if win64 { Format::Pe } else { Format::Elf }, code);
        let steps = op::decode(&img, isa, BASE, end);
        copies_value(&Index::new(&img, isa), &steps, MODE)
    }

    #[test]
    fn windows_copies_the_picker_with_a_string_move() {
        // `mov ecx, 4E0h`; `rep movsb`.
        assert!(copies(true, &[&[0xB9, 0xE0, 0x04, 0, 0, 0xF3, 0xA4]]));
        // `mov ecx, 5E0h`: something longer.
        assert!(!copies(true, &[&[0xB9, 0xE0, 0x05, 0, 0, 0xF3, 0xA4]]));
    }

    #[test]
    fn linux_copies_the_picker_to_the_pointer_it_returns() {
        assert!(copies(false, &[HEAD, COPY, RETURNS]));
        // `mov rax, r12`: the copy went elsewhere.
        assert!(!copies(false, &[HEAD, COPY, &[0x4C, 0x89, 0xE0, 0xC3]]));
        // `xor esi, esi` for the source, as `memset` is called.
        let clears = [&HEAD[..3], &[0x31, 0xF6][..], &HEAD[8..]].concat();
        assert!(!copies(false, &[&clears, COPY, RETURNS]));
        // `mov edx, 4D7h`: the mode byte is past the end.
        let mut short = HEAD.to_vec();
        short[9] = 0xD7;
        assert!(!copies(false, &[&short, COPY, RETURNS]));
    }
}
