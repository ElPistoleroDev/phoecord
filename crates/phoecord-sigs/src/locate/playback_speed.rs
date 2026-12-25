//! What MediaPlaybackSpeed changes in Discord's own playback speed controls. Read on Stable
//! 2.0.102170 and Canary 2.0.102213 (Windows x64), and on Linux x86-64 2.0.102170 and 2.0.102196.
//!
//! The player takes any speed, keeps the pitch, and keeps the sound with the picture; only the
//! controls are narrow. Videos have a slider with seven marks from 0.5 to 2, voice messages a
//! button that goes round four speeds. Both keep their speeds in constants, so the same controls
//! offer 0.25 to 3 once the constants are others. Labels are written from the values.
//!
//! **Videos** ([`video`]). `snap(speed) -> speed` answers the nearest of the seven: it starts at
//! the first, a load of its own, and goes through the list. Two functions build a slider: one
//! gives it its ends as one packed constant and copies the marks from the list's start to its end,
//! the other copies exactly seven marks and gets its ends where the slider's state is made, right
//! after a call of `snap`. Each has a popout [`NATIVE_WIDTH`] wide, too narrow for the longer
//! scale. Seven marks stay seven, because the second slider's copy has a fixed size. Since Canary
//! 2.0.102219 the chat's player and the media viewer's are one, with the first slider: the second
//! is gone, both its list's load and its state's ends.
//!
//! **Voice messages** ([`voice`]). Two small functions, one after the other: `allowed(speed) ->
//! bool`, whether the list of four has it, and `next(speed) -> speed`, the one after it, going
//! round with `and 3`. Eight speeds need a list twice as long, and nothing may be written past the
//! four: `allowed` becomes a check of the range, which is shorter, and the new list takes the rest
//! of its bytes.
//!
//! No memory of ours is needed: every new address is one in the client's image. Each of the two
//! is all or nothing.

use iced_x86::{Code, Decoder, DecoderOptions, Instruction, OpKind};

use crate::{
    Found,
    index::{Func, Index, Isa},
    locate::CodePatch,
    pattern::Pattern,
};

/// The speeds of the client's video slider.
pub const NATIVE_VIDEO: [f32; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
/// The speeds it gets.
pub const VIDEO: [f32; 7] = [0.25, 0.5, 1.0, 1.25, 1.5, 2.0, 3.0];
/// The speeds of the client's voice message button, in the order it goes through them.
pub const NATIVE_VOICE: [f32; 4] = [0.75, 1.0, 1.5, 2.0];
/// The speeds it gets: up from the normal one, then the slow ones.
pub const VOICE: [f32; 8] = [1.0, 1.25, 1.5, 2.0, 3.0, 0.25, 0.5, 0.75];
/// The slowest and the fastest of [`VOICE`].
const SLOWEST: usize = 5;
const FASTEST: usize = 4;

/// The width of the slider's popout, and the one it gets.
pub const NATIVE_WIDTH: f32 = 292.0;
pub const WIDTH: f32 = 400.0;

/// `snap`: the first speed's load, the list's address, and the loop up to its return. Which
/// registers hold the two distances differs by platform.
const SNAP: Pattern = Pattern::new(
    "F3 0F 10 15 ?? ?? ?? ?? B8 01 00 00 00 48 8D 0D ?? ?? ?? ?? BA FF FF FF 7F \
     F3 0F 10 0C 81 0F 28 DA F3 0F 5C D8",
);
/// The end of each instruction of [`SNAP`] that reads the list; its displacement is the four
/// bytes before.
const SNAP_FIRST_END: usize = 8;
const SNAP_LIST_END: usize = 20;

/// The packed ends of a slider, `mov r64, 0.5 | 2.0 << 32`.
const ENDS: Pattern = Pattern::new("48 B8 00 00 00 3F 00 00 00 40");

/// `allowed` and, right after it, `next`.
pub const VOICE_PAIR: Pattern = Pattern::new(
    "31 C0 48 8D 0D ?? ?? ?? ?? 0F 28 15 ?? ?? ?? ?? F3 0F 10 0D ?? ?? ?? ?? \
     F3 0F 10 1C 08 F3 0F 5C D8 0F 54 DA 0F 2E CB 77 0A 48 83 F8 0C 48 8D 40 04 75 E5 \
     0F 2E CB 0F 97 C0 C3 \
     0F 28 C8 31 C0 48 8D 0D ?? ?? ?? ?? 0F 28 15 ?? ?? ?? ?? F3 0F 10 1D ?? ?? ?? ?? \
     F3 0F 10 05 ?? ?? ?? ?? 31 D2 F3 0F 10 24 0A F3 0F 5C E1 0F 54 E2 0F 2E DC 77 0E \
     48 83 C2 04 48 FF C0 48 83 FA 10 75 E2 C3 FF C0 83 E0 03 F3 0F 10 04 81 C3",
);
/// The length of `allowed`, and where `next` begins.
pub const ALLOWED_LEN: usize = 0x3A;
/// The end of `allowed`'s and `next`'s `lea` of the list, from the start of `allowed`.
const ALLOWED_LIST_END: usize = 9;
const NEXT_LIST_END: usize = ALLOWED_LEN + 12;
/// `next`'s list size in bytes (`cmp rdx, imm8`) and the mask it goes round with (`and eax,
/// imm8`).
const NEXT_SIZE: usize = ALLOWED_LEN + 0x40;
const NEXT_MASK: usize = ALLOWED_LEN + 0x48;
/// The length of [`range_check`].
const CHECK_LEN: usize = 23;

/// How many instructions after its call of `snap` the slider's state is given its ends.
const ENDS_AFTER: usize = 12;

fn bytes_of(speeds: &[f32]) -> Vec<u8> {
    speeds.iter().flat_map(|s| s.to_le_bytes()).collect()
}

fn float(ix: &Index<'_>, addr: usize) -> Option<f32> {
    ix.image.read_u32(addr).map(f32::from_bits)
}

/// What the four displacement bytes before `end` point at.
fn pointed(ix: &Index<'_>, end: usize) -> Found<usize> {
    let disp = ix
        .image
        .read_u32(end - 4)
        .ok_or_else(|| format!("{end:#x} is unmapped"))?;
    end.checked_add_signed(disp as i32 as isize)
        .ok_or_else(|| format!("{end:#x} points outside the image"))
}

/// The displacement that makes the instruction ending at `end` point at `target`.
fn disp(end: usize, target: usize) -> Found<[u8; 4]> {
    i32::try_from(target as i64 - end as i64)
        .map(i32::to_le_bytes)
        .map_err(|_| format!("{target:#x} is too far from {end:#x}"))
}

/// Adds the patches that make `at` hold `bytes`, in aligned stores of 4, 2 or 1 bytes: one of
/// those never crosses a cache line. What already holds its byte is left out.
fn put(ix: &Index<'_>, patches: &mut Vec<CodePatch>, at: usize, bytes: &[u8]) -> Found<()> {
    let mut done = 0;
    while done < bytes.len() {
        let (site, left) = (at + done, bytes.len() - done);
        let len = match () {
            () if site % 4 == 0 && left >= 4 => 4,
            () if site % 2 == 0 && left >= 2 => 2,
            () => 1,
        };
        let patch = CodePatch::at(ix, site, &bytes[done..done + len])?;
        if patch.shipped != patch.patched {
            patches.push(patch);
        }
        done += len;
    }
    Ok(())
}

fn decode(ix: &Index<'_>, func: &Func<'_>) -> Vec<Instruction> {
    ix.image
        .read(func.start, func.size())
        .map(|code| {
            Decoder::with_ip(64, code, func.start as u64, DecoderOptions::NONE)
                .into_iter()
                .collect()
        })
        .unwrap_or_default()
}

/// The end of `insn`, if it is a scalar `f32` instruction reading `value` through `[rip + ..]`.
/// Its displacement is its last four bytes.
fn reads_float(ix: &Index<'_>, insn: &Instruction, value: f32) -> Option<usize> {
    let scalar = matches!(
        insn.code(),
        Code::Movss_xmm_xmmm32
            | Code::Mulss_xmm_xmmm32
            | Code::Addss_xmm_xmmm32
            | Code::Subss_xmm_xmmm32
            | Code::Divss_xmm_xmmm32
            | Code::Minss_xmm_xmmm32
            | Code::Maxss_xmm_xmmm32
    );
    (scalar
        && insn.op1_kind() == OpKind::Memory
        && insn.is_ip_rel_memory_operand()
        && float(ix, insn.ip_rel_memory_address() as usize)?.to_bits() == value.to_bits())
    .then_some(insn.next_ip() as usize)
}

/// The ends of the instructions of `func` that read `value`.
fn floats_read(ix: &Index<'_>, func: &Func<'_>, value: f32) -> Vec<usize> {
    decode(ix, func)
        .iter()
        .filter_map(|insn| reads_float(ix, insn, value))
        .collect()
}

/// A constant of the client equal to `value` that its own code reads as an `f32`. Being read so
/// is what tells it from bytes that only look like it, such as a part of a relocated pointer,
/// which is another one the next time the client runs.
fn constant(ix: &Index<'_>, value: f32) -> Found<usize> {
    let writable = |addr: usize| {
        ix.image
            .segments
            .iter()
            .any(|segment| segment.contains(addr) && segment.writable)
    };
    ix.image
        .find_data(&value.to_le_bytes())
        .into_iter()
        .filter(|&at| at % 4 == 0 && !writable(at))
        .find(|&at| {
            ix.loads_of(at..at + 1).into_iter().any(|(site, _)| {
                ix.function(site).is_some_and(|func| {
                    decode(ix, &func).iter().any(|insn| {
                        insn.ip() as usize == site && reads_float(ix, insn, value).is_some()
                    })
                })
            })
        })
        .ok_or_else(|| format!("no constant {value} in the client's code"))
}

fn x86(ix: &Index<'_>) -> Found<()> {
    matches!(ix.isa, Isa::X86_64 { .. })
        .then_some(())
        .ok_or_else(|| "read on x86-64 only".to_owned())
}

/// The patches that give the video slider the speeds of [`VIDEO`].
pub fn video(ix: &Index<'_>) -> Found<Vec<CodePatch>> {
    x86(ix)?;
    let snap = crate::one("nearest video speed", &ix.image.scan(SNAP))?;
    let first_end = snap + SNAP_FIRST_END;
    let list_end = snap + SNAP_LIST_END;
    let list = pointed(ix, list_end)?;
    let native = bytes_of(&NATIVE_VIDEO);
    if ix.image.read(list, native.len()) != Some(native.as_slice()) {
        return Err(format!("{list:#x} is not the list of video speeds"));
    }
    if float(ix, pointed(ix, first_end)?) != Some(NATIVE_VIDEO[0]) {
        return Err(format!("{snap:#x} does not start at the first video speed"));
    }

    // The slider with its ends packed, and the popout that shows it.
    let packed = crate::one("video slider's ends", &ix.image.scan(ENDS))?;
    let slider = ix
        .function(packed)
        .ok_or_else(|| format!("{packed:#x} is in no function"))?;
    let popouts = ix.funcs(ix.call_sites(slider.start));
    let mut widths = popouts
        .iter()
        .flat_map(|func| floats_read(ix, func, NATIVE_WIDTH))
        .collect::<Vec<_>>();
    crate::one("video slider's width", &widths)?;

    // The lists the sliders copy their marks from: one, or one for each. Lists of other features
    // hold the same numbers after some others, and are read from those.
    let mut lists = vec![list];
    let mut fixed = Vec::new();
    for at in ix.image.find_data(&native) {
        for (site, _) in ix.loads_of(at..at + 1) {
            if (snap..list_end).contains(&site) {
                continue;
            }
            let func = ix
                .function(site)
                .ok_or_else(|| format!("{site:#x} is in no function"))?;
            if func.start != slider.start {
                fixed.push(func.start);
            }
            lists.push(at);
        }
    }
    lists.sort_unstable();
    lists.dedup();
    let marks = |at: usize| ix.loads_of(at..at + 1);
    if !lists.iter().any(|&at| {
        marks(at)
            .iter()
            .any(|s| (slider.start..slider.end).contains(&s.0))
    }) {
        return Err(format!(
            "the video slider {:#x} has no list of marks",
            slider.start
        ));
    }

    // The other slider: seven marks, and a popout of its own.
    fixed.sort_unstable();
    fixed.dedup();
    let ends = state_ends(ix, snap);
    // Both of its marks at once: one alone is a slider that is only half found.
    let second = if fixed.is_empty() && ends.is_empty() {
        None
    } else {
        let other = ix.func(crate::one("second video slider", &fixed)?)?;
        let width = floats_read(ix, &other, NATIVE_WIDTH);
        widths.push(crate::one("second video slider's width", &width)?);
        Some(crate::one("second video slider's ends", &ends)?)
    };

    let mut patches = Vec::new();
    for &at in &lists {
        put(ix, &mut patches, at, &bytes_of(&VIDEO))?;
    }
    let mut aim = |end: usize, target: usize| put(ix, &mut patches, end - 4, &disp(end, target)?);
    aim(first_end, list)?;
    if let Some((min, max)) = second {
        aim(min, list)?;
        aim(max, list + 4 * (VIDEO.len() - 1))?;
    }
    let wide = constant(ix, WIDTH)?;
    for width in widths {
        aim(width, wide)?;
    }
    put(
        ix,
        &mut patches,
        packed + 2,
        &bytes_of(&[VIDEO[0], VIDEO[6]]),
    )?;
    Ok(patches)
}

/// Where the second slider's state is made: the ends of the instructions that load the slowest
/// and the fastest speed right after a call of `snap`.
fn state_ends(ix: &Index<'_>, snap: usize) -> Vec<(usize, usize)> {
    let mut ends = Vec::new();
    for site in ix.call_sites(snap) {
        let Some(func) = ix.function(site) else {
            continue;
        };
        let code = decode(ix, &func);
        let after = code
            .iter()
            .skip_while(|insn| insn.ip() as usize != site)
            .skip(1)
            .take(ENDS_AFTER)
            .collect::<Vec<_>>();
        let read = |value| after.iter().find_map(|insn| reads_float(ix, insn, value));
        if let (Some(min), Some(max)) = (read(NATIVE_VIDEO[0]), read(NATIVE_VIDEO[6])) {
            ends.push((min, max));
        }
    }
    ends
}

/// `allowed` at `at`, asking whether the speed lies between the ends of the list at `list`:
///
/// ```text
/// comiss xmm0, [slowest]     ; carry when below it, or no number
/// jb no
/// comiss xmm0, [fastest]
/// setbe al
/// ret
/// no: xor eax, eax
/// ret
/// ```
fn range_check(at: usize, list: usize) -> Found<[u8; CHECK_LEN]> {
    let mut code = [
        0x0F, 0x2F, 0x05, 0, 0, 0, 0, 0x72, 0x0B, 0x0F, 0x2F, 0x05, 0, 0, 0, 0, 0x0F, 0x96, 0xC0,
        0xC3, 0x31, 0xC0, 0xC3,
    ];
    code[3..7].copy_from_slice(&disp(at + 7, list + 4 * SLOWEST)?);
    code[12..16].copy_from_slice(&disp(at + 16, list + 4 * FASTEST)?);
    Ok(code)
}

/// The patches that give the voice message button the speeds of [`VOICE`].
pub fn voice(ix: &Index<'_>) -> Found<Vec<CodePatch>> {
    x86(ix)?;
    let allowed = crate::one("voice message speeds", &ix.image.scan(VOICE_PAIR))?;
    let native = bytes_of(&NATIVE_VOICE);
    let list = pointed(ix, allowed + ALLOWED_LIST_END)?;
    if pointed(ix, allowed + NEXT_LIST_END)? != list
        || ix.image.read(list, native.len()) != Some(native.as_slice())
    {
        return Err(format!("{list:#x} is not the list of voice message speeds"));
    }
    let list = (allowed + CHECK_LEN).next_multiple_of(4);
    let speeds = bytes_of(&VOICE);
    debug_assert!(list + speeds.len() <= allowed + ALLOWED_LEN);
    let mut patches = Vec::new();
    put(ix, &mut patches, allowed, &range_check(allowed, list)?)?;
    put(ix, &mut patches, list, &speeds)?;
    let end = allowed + NEXT_LIST_END;
    put(ix, &mut patches, end - 4, &disp(end, list)?)?;
    put(ix, &mut patches, allowed + NEXT_SIZE, &[speeds.len() as u8])?;
    put(
        ix,
        &mut patches,
        allowed + NEXT_MASK,
        &[VOICE.len() as u8 - 1],
    )?;
    Ok(patches)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        image::{Format, Segment, test_eh_frame},
        index::test_image::{BASE, image},
    };

    /// `allowed` and `next` at `BASE + pad` with their list of `speeds` after them; the other
    /// constants are not looked at.
    fn pair(pad: usize, speeds: &[f32]) -> Vec<u8> {
        let mut code = vec![0xCC; pad];
        for token in VOICE_PAIR.to_string().split_ascii_whitespace() {
            code.push(u8::from_str_radix(token, 16).unwrap_or(0));
        }
        let list = BASE + code.len();
        for end in [ALLOWED_LIST_END, NEXT_LIST_END] {
            let bytes = disp(BASE + pad + end, list).unwrap();
            code[pad + end - 4..pad + end].copy_from_slice(&bytes);
        }
        code.extend(bytes_of(speeds));
        code
    }

    fn patched(code: Vec<u8>) -> Found<Vec<u8>> {
        let image = image(Format::Pe, code.clone());
        let ix = Index::new(&image, Isa::X86_64 { win64: true });
        let mut out = code;
        for patch in voice(&ix)? {
            let at = patch.site - BASE;
            assert!(matches!(patch.len, 1 | 2 | 4) && patch.site % patch.len == 0);
            assert_eq!(out[at..at + patch.len], patch.shipped[..patch.len]);
            out[at..at + patch.len].copy_from_slice(&patch.patched[..patch.len]);
        }
        Ok(out)
    }

    #[test]
    fn the_voice_list_of_eight_stays_inside_the_first_function() {
        for pad in 0..8 {
            let shipped = pair(pad, &NATIVE_VOICE);
            let code = patched(shipped.clone()).unwrap();
            let end = pad + NEXT_LIST_END;
            let rel = i32::from_le_bytes(code[end - 4..end].try_into().unwrap());
            let list = (end as i32 + rel) as usize;
            assert!(list >= pad + CHECK_LEN && list + 32 <= pad + ALLOWED_LEN);
            assert_eq!(code[list..list + 32], bytes_of(&VOICE));
            assert_eq!(
                code[pad + NEXT_SIZE - 3..=pad + NEXT_SIZE],
                [0x48, 0x83, 0xFA, 32]
            );
            assert_eq!(code[pad + NEXT_MASK - 2..=pad + NEXT_MASK], [0x83, 0xE0, 7]);
            // Nothing but those bytes of `next` changes, and the client's own list stays.
            let next = pad + ALLOWED_LEN;
            let changed = (next..code.len()).filter(|&i| code[i] != shipped[i]);
            assert!(changed.into_iter().all(|i| (end - 4..end).contains(&i)
                || i == pad + NEXT_SIZE
                || i == pad + NEXT_MASK));
        }
    }

    #[test]
    fn the_range_check_reads_the_ends_of_the_list() {
        let code = range_check(BASE, BASE + 24).unwrap();
        let insns = Decoder::with_ip(64, &code, BASE as u64, DecoderOptions::NONE)
            .into_iter()
            .collect::<Vec<_>>();
        let text = insns.iter().map(|i| i.mnemonic()).collect::<Vec<_>>();
        use iced_x86::Mnemonic::{Comiss, Jb, Ret, Setbe, Xor};
        assert_eq!(text, [Comiss, Jb, Comiss, Setbe, Ret, Xor, Ret]);
        let list = BASE as u64 + 24;
        assert_eq!(insns[0].ip_rel_memory_address(), list + 4 * SLOWEST as u64);
        assert_eq!(insns[2].ip_rel_memory_address(), list + 4 * FASTEST as u64);
        assert_eq!(insns[1].near_branch_target(), insns[5].ip());
        assert_eq!((VOICE[SLOWEST], VOICE[FASTEST]), (0.25, 3.0));
        assert!(VOICE.iter().all(|s| (0.25..=3.0).contains(s)));
    }

    #[test]
    fn other_speeds_or_two_pairs_are_left_alone() {
        assert!(patched(pair(0, &[0.75, 1.0, 1.5, 2.5])).is_err());
        let twice = [pair(0, &NATIVE_VOICE), pair(0, &NATIVE_VOICE)].concat();
        assert!(patched(twice).is_err());
    }

    #[test]
    fn the_new_speeds_keep_the_normal_one_and_their_order() {
        assert!(VIDEO.contains(&1.0) && VOICE.contains(&1.0));
        assert!(VIDEO.is_sorted());
        assert!(NATIVE_VOICE.iter().all(|s| VOICE.contains(s)));
    }

    /// Each made-up function of [`player`] starts at a multiple of this.
    const STEP: usize = 0x40;
    /// The marks, then the constants 0.5, 2, 292 and 400.
    const LIST: usize = 0x8000;
    const HALF: usize = LIST + 28;
    const TWO: usize = HALF + 4;
    const NARROW: usize = TWO + 4;
    const WIDE: usize = NARROW + 4;
    const EH: usize = 0xA000;

    /// The made-up player's code and data after [`video`]'s patches: `snap`, the slider with its
    /// packed ends, its popout, a reader of [`WIDTH`], and of the second slider its popout
    /// (`marks`) and what makes its state (`state`).
    fn player(marks: bool, state: bool) -> Found<(Vec<u8>, Vec<u8>)> {
        let at = |index: usize| BASE + STEP * index;
        let mut funcs = Vec::<Vec<u8>>::new();
        let rel = |body: &mut Vec<u8>, index: usize, op: &[u8], to: usize| {
            body.extend(op);
            let end = at(index) + body.len() + 4;
            body.extend(disp(end, to).unwrap());
        };
        const CALL: &[u8] = &[0xE8];
        const MOVSS_XMM0: &[u8] = &[0xF3, 0x0F, 0x10, 0x05];
        const MOVSS_XMM1: &[u8] = &[0xF3, 0x0F, 0x10, 0x0D];
        const MULSS_XMM0: &[u8] = &[0xF3, 0x0F, 0x59, 0x05];
        const LEA_RSI: &[u8] = &[0x48, 0x8D, 0x35];

        let mut snap = SNAP
            .to_string()
            .split_ascii_whitespace()
            .map(|token| u8::from_str_radix(token, 16).unwrap_or(0))
            .collect::<Vec<_>>();
        for (end, to) in [(SNAP_FIRST_END, HALF), (SNAP_LIST_END, LIST)] {
            snap[end - 4..end].copy_from_slice(&disp(at(0) + end, to).unwrap());
        }
        funcs.push(snap);
        let mut slider = Vec::new();
        rel(&mut slider, 1, CALL, at(0));
        slider.extend([0x48, 0xB8, 0, 0, 0, 0x3F, 0, 0, 0, 0x40]);
        rel(&mut slider, 1, LEA_RSI, LIST);
        funcs.push(slider);
        let mut popout = Vec::new();
        rel(&mut popout, 2, CALL, at(1));
        rel(&mut popout, 2, MULSS_XMM0, NARROW);
        funcs.push(popout);
        let mut wide = Vec::new();
        rel(&mut wide, 3, MOVSS_XMM0, WIDE);
        funcs.push(wide);
        let mut other = Vec::new();
        if marks {
            rel(&mut other, 4, LEA_RSI, LIST);
            rel(&mut other, 4, MULSS_XMM0, NARROW);
        }
        funcs.push(other);
        let mut made = Vec::new();
        if state {
            rel(&mut made, 5, CALL, at(0));
            rel(&mut made, 5, MOVSS_XMM0, HALF);
            rel(&mut made, 5, MOVSS_XMM1, TWO);
        }
        funcs.push(made);

        let mut code = Vec::new();
        for body in &mut funcs {
            body.push(0xC3);
            body.resize(STEP, 0xCC);
            code.extend(&*body);
        }
        let data = [
            bytes_of(&NATIVE_VIDEO),
            bytes_of(&[0.5, 2.0, NATIVE_WIDTH, WIDTH]),
        ]
        .concat();
        let bounds = (0..funcs.len())
            .map(|index| (at(index), at(index) + STEP, None))
            .collect::<Vec<_>>();
        let mut image = image(Format::Elf, code.clone());
        for (addr, bytes) in [(LIST, data.clone()), (EH, test_eh_frame(EH, &bounds))] {
            image.segments.push(Segment {
                addr,
                bytes: bytes.into(),
                executable: false,
                writable: false,
            });
        }
        image.eh_frame_hdr = Some(EH);
        let ix = Index::new(&image, Isa::X86_64 { win64: false });
        let (mut code, mut data) = (code, data);
        for patch in video(&ix)? {
            let (bytes, from) = if patch.site >= LIST {
                (&mut data, LIST)
            } else {
                (&mut code, BASE)
            };
            let at = patch.site - from;
            assert_eq!(bytes[at..at + patch.len], patch.shipped[..patch.len]);
            bytes[at..at + patch.len].copy_from_slice(&patch.patched[..patch.len]);
        }
        Ok((code, data))
    }

    /// What the instruction of function `index` whose displacement ends at `end` reads.
    fn read(code: &[u8], index: usize, end: usize) -> usize {
        let end = STEP * index + end;
        let disp = i32::from_le_bytes(code[end - 4..end].try_into().unwrap());
        (BASE + end).checked_add_signed(disp as isize).unwrap()
    }

    #[test]
    fn a_player_with_one_slider_gets_the_new_speeds() {
        let (code, data) = player(false, false).unwrap();
        assert_eq!(data[..28], bytes_of(&VIDEO));
        assert_eq!(read(&code, 0, SNAP_FIRST_END), LIST);
        assert_eq!(code[STEP + 7..STEP + 15], bytes_of(&[VIDEO[0], VIDEO[6]]));
        assert_eq!(read(&code, 2, 13), WIDE);
    }

    #[test]
    fn a_second_slider_is_changed_whole_or_not_at_all() {
        let (code, _) = player(true, true).unwrap();
        assert_eq!(read(&code, 2, 13), WIDE);
        assert_eq!(read(&code, 4, 15), WIDE);
        assert_eq!(read(&code, 5, 13), LIST);
        assert_eq!(read(&code, 5, 21), LIST + 24);
        assert!(player(true, false).is_err());
        assert!(player(false, true).is_err());
    }
}
