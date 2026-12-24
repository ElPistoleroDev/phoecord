//! Relative timestamps ("8 years ago", `<t:…:R>`) rounded down, for DontRoundMyTimestamps.
//!
//! Phoenix ports moment.js' `relativeTime` (`libdiscord/crates/intl/src/relative.rs`): it rounds
//! the seconds, minutes, hours, days, months and years with the C runtime's `round`, six calls in
//! one function. Next to it, the function that says when the label next changes takes
//! `round(x / unit) + 0.5` units. Vencord's plugin sets moment's `relativeTimeRounding` to
//! `Math.floor`; here the seven calls to `round` are pointed at the runtime's `floor` and the
//! `0.5` read at `1.0`, so the label changes when the floored value does.
//!
//! Linux x86-64 calls the C library's functions compiled into the client through GOT slots:
//! `relativeTime` loads `round` once into a register it calls six times, so one patch changes all
//! six. No slot that the dynamic linker fills is known to hold `floor`, so the load and the
//! next-change function's call are made direct ones, the way a linker relaxes them.

use crate::{
    Found,
    index::{Func, Index, Isa, Op},
    locate::CodePatch,
    only,
    pattern::Pattern,
};

/// The source file both functions are written in, as Windows builds name it.
const SOURCE: &str = "intl/src\\relative.rs";
/// The same, as macOS and Linux builds name it.
const SOURCE_ARM64: &str = "intl/src/relative.rs";
/// `addsd xmm0, [rip + disp32]`.
const ADDSD_XMM0_RIP: [u8; 4] = [0xF2, 0x0F, 0x58, 0x05];
/// The `floor` dispatcher's SSE4.1 body: `roundsd xmm0, xmm0, 9` (toward −∞, inexact
/// suppressed), `ret`.
const FLOOR_SSE41: [u8; 7] = [0x66, 0x0F, 0x3A, 0x0B, 0xC0, 0x09, 0xC3];
/// How far from `round` the runtime's other rounding functions sit.
const RUNTIME_REACH: usize = 0x2_0000;
/// The rounds in `relativeTime`: seconds, minutes, hours, days, months, years.
const ROUNDS: usize = 6;

/// The relative time functions as found: what the patches are written from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelativeTime {
    /// The runtime's `round` and `floor`.
    pub round: usize,
    pub floor: usize,
    /// moment's `relativeTime`, which rounds each unit.
    pub relative: usize,
    /// The `call round` in the next-change function, and its `addsd xmm0, [half]` right after.
    pub next_round: usize,
    pub next_addsd: usize,
}

/// The patches, in this order: the rounds of `relativeTime` (six `call round`, or on Linux the one
/// load of `round`) and the next-change function's one made `floor`, then its `0.5` read at a
/// `1.0`.
pub fn floor_patches(ix: &Index<'_>) -> Found<Vec<CodePatch>> {
    match ix.isa {
        Isa::Aarch64 => return floor_patches_arm64(ix).map(Vec::from),
        Isa::X86_64 { win64: false } => return floor_patches_sysv(ix),
        _ => {}
    }
    let found = relative_time(ix)?;
    let rounds = round_calls(ix, found.relative, found.round)?;
    let call = |site: usize| CodePatch::at(ix, site + 1, &rel32(site + 5, found.floor)?);
    let one = one_near(ix, found.next_addsd)?;
    let addsd_disp = rel32(found.next_addsd + 8, one)?;
    Ok(vec![
        call(rounds[0])?,
        call(rounds[1])?,
        call(rounds[2])?,
        call(rounds[3])?,
        call(rounds[4])?,
        call(rounds[5])?,
        call(found.next_round)?,
        CodePatch::at(ix, found.next_addsd + 4, &addsd_disp)?,
    ])
}

/// `floor` as the client has it on Linux, the whole function: the fraction's bits are cleared,
/// after adding them all to a negative number, and a number below 1 gives 0 or the constant the
/// masked `movsd xmm1, [rip + disp32]` at [`FLOOR_MINUS_ONE`] loads, which must be -1.
const FLOOR_SYSV: Pattern = Pattern::new(
    "66 48 0F 7E C0 48 89 C1 48 C1 E9 34 81 E1 FF 07 00 00 81 F9 32 04 00 00 77 51 81 F9 FE 03 \
     00 00 76 3D 81 C1 01 FC FF FF 48 BA FF FF FF FF FF FF 0F 00 48 D3 EA 48 85 C2 74 31 89 C9 \
     48 89 C6 48 C1 FE 3F 48 BF 00 00 00 00 00 00 F0 FF 48 D3 FF 48 21 D6 48 01 C6 48 21 F7 66 \
     48 0F 6E C7 C3 66 0F 57 C9 66 0F 2E C1 75 03 7A 01 C3 48 85 C0 79 08 F2 0F 10 0D ?? ?? ?? \
     ?? 66 0F 28 C1 C3",
);
/// Where [`FLOOR_SYSV`] loads its -1: the instruction, 8 bytes with its displacement last.
const FLOOR_MINUS_ONE: usize = 0x71;

/// [`floor_patches`] on Linux x86-64 (2.0.101989 to 2.0.102198): three patches.
fn floor_patches_sysv(ix: &Index<'_>) -> Found<Vec<CodePatch>> {
    let next = next_change(ix, SOURCE_ARM64)?;
    let relative = ix
        .function(next.relative)
        .filter(|f| f.start == next.relative)
        .ok_or_else(|| format!("relativeTime {:#x} is no function start", next.relative))?;
    let load = round_load(ix, &relative, next.round)?;
    let floors = ix
        .image
        .scan(FLOOR_SYSV)
        .into_iter()
        .filter(|&at| {
            loaded_at(ix, at + FLOOR_MINUS_ONE, 4).and_then(|c| read_f64(ix, c)) == Some(-1.0)
        })
        .collect();
    let floor = only(floors, "floor")?;
    let one = one_near(ix, next.next_addsd)?;
    Ok(vec![
        CodePatch::at(ix, load, &direct_load(ix, load, floor)?)?,
        CodePatch::at(
            ix,
            next.next_round,
            &direct_call(ix, next.next_round, floor)?,
        )?,
        CodePatch::at(ix, next.next_addsd + 4, &rel32(next.next_addsd + 8, one)?)?,
    ])
}

/// The one `mov reg, [rip + slot]` of `round` in `relativeTime`, whose register it calls exactly
/// [`ROUNDS`] times, and nothing else before it returns or panics.
fn round_load(ix: &Index<'_>, relative: &Func<'_>, round: usize) -> Found<usize> {
    let steps = relative.steps();
    let loads = steps
        .iter()
        .filter_map(|step| {
            let reg = got_load(ix, step.at)?;
            let slot = loaded_at(ix, step.at, 3)?;
            (ix.image.read_usize(slot) == Some(round)).then_some((step.at, reg))
        })
        .collect::<Vec<_>>();
    let [(at, reg)] = loads[..] else {
        return Err(format!(
            "relativeTime {:#x} loads round {} times, not once",
            relative.start,
            loads.len()
        ));
    };
    // `call reg`: `FF D0+r`, with `41` in front for r8 to r15.
    let called = steps
        .iter()
        .filter(|step| {
            let code = ix.image.read(step.at, usize::from(step.len));
            match code {
                Some([0xFF, modrm]) => *modrm == 0xD0 | reg,
                Some([0x41, 0xFF, modrm]) => 0xD0 | (reg & 7) == *modrm && reg >= 8,
                _ => false,
            }
        })
        .map(|step| step.at)
        .collect::<Vec<_>>();
    if called.len() != ROUNDS || called[0] < at {
        return Err(format!(
            "relativeTime {:#x} rounds {} times, not {ROUNDS}",
            relative.start,
            called.len()
        ));
    }
    // From the load to the last round the register holds `round` alone, and only it is called.
    let last = called[ROUNDS - 1];
    let other = steps
        .iter()
        .filter(|step| step.at > at && step.at <= last)
        .any(|step| step.writes & (1 << reg) != 0 || matches!(step.op, Op::Call(_)));
    if other {
        return Err(format!(
            "relativeTime {:#x} calls or keeps something else between its rounds",
            relative.start
        ));
    }
    Ok(at)
}

/// The register of a `mov r64, [rip + disp32]` at `at`.
fn got_load(ix: &Index<'_>, at: usize) -> Option<u8> {
    match ix.image.read(at, 3)? {
        [rex @ (0x48 | 0x4C), 0x8B, modrm] if modrm & 0xC7 == 0x05 => {
            Some((modrm >> 3 & 7) | (rex & 4) << 1)
        }
        _ => None,
    }
}

/// The address an instruction at `at` reads when its `[rip + disp32]` comes last, after `before`
/// bytes.
fn loaded_at(ix: &Index<'_>, at: usize, before: usize) -> Option<usize> {
    let disp = ix.image.read(at + before, 4)?;
    let disp = i32::from_le_bytes(disp.try_into().ok()?);
    (at + before + 4).checked_add_signed(disp as isize)
}

/// The `mov reg, [rip + slot]` at `at` as `lea reg, [rip + to]`.
fn direct_load(ix: &Index<'_>, at: usize, to: usize) -> Found<[u8; 7]> {
    let head = ix.image.read(at, 3).ok_or("the load is unmapped")?;
    let [a, b, c, d] = rel32(at + 7, to)?;
    Ok([head[0], 0x8D, head[2], a, b, c, d])
}

/// The `call [rip + slot]` at `at` as a `call to` of the same 6 bytes, with an address-size prefix
/// that changes nothing.
fn direct_call(ix: &Index<'_>, at: usize, to: usize) -> Found<[u8; 6]> {
    if ix.image.read(at, 2) != Some(&[0xFF, 0x15]) {
        return Err(format!("{at:#x} calls round in another way"));
    }
    let [a, b, c, d] = rel32(at + 6, to)?;
    Ok([0x67, 0xE8, a, b, c, d])
}

/// `frinta dN, dM` (round half away from zero) is `0x1E66_4000 | M << 5 | N`; `frintm` (floor) is
/// the same with `0x1E65_4000`.
const FRINTA_MASK: u32 = 0xFFFF_FC00;
const FRINTA: u32 = 0x1E66_4000;
const FRINTM: u32 = 0x1E65_4000;
/// `fmov dN, #0.5` is `0x1E6C_1000 | N`; `fmov dN, #1.0` is `0x1E6E_1000 | N`.
const HALF_MASK: u32 = 0xFFFF_FFE0;
const HALF: u32 = 0x1E6C_1000;
const ONE: u32 = 0x1E6E_1000;
/// How many instructions after the next-change function's `frinta` the `0.5` is loaded.
const HALF_WITHIN: usize = 3;

/// The words of the code at `[start, end)` with their addresses.
fn code_words(ix: &Index<'_>, start: usize, end: usize) -> Vec<(usize, u32)> {
    ix.image
        .read(start, end - start)
        .map_or_else(Vec::new, |code| {
            let (words, _) = code.as_chunks::<4>();
            words
                .iter()
                .enumerate()
                .map(|(i, w)| (start + 4 * i, u32::from_le_bytes(*w)))
                .collect()
        })
}

/// [`floor_patches`] on arm64 (macOS 2.0.101321), where `round` is the inline `frinta`: the
/// next-change function (in `intl/src/relative.rs`) rounds `x / unit` with one and adds `0.5` right
/// after; the function it calls that holds exactly [`ROUNDS`] `frinta` is `relativeTime`. Each
/// `frinta` becomes `frintm` (floor, the same registers) and the `fmov dN, #0.5` becomes `#1.0`.
fn floor_patches_arm64(ix: &Index<'_>) -> Found<[CodePatch; 8]> {
    let mut next = Vec::new();
    for func in ix.source(SOURCE_ARM64).iter() {
        let words = code_words(ix, func.start, func.end);
        for (i, &(at, w)) in words.iter().enumerate() {
            if w & FRINTA_MASK != FRINTA {
                continue;
            }
            let half = words[i + 1..]
                .iter()
                .take(HALF_WITHIN)
                .find(|&&(_, w)| w & HALF_MASK == HALF);
            if let Some(&(half_at, _)) = half {
                next.push((func.start, at, half_at));
            }
        }
    }
    next.sort_unstable();
    next.dedup();
    let [(owner, round_at, half_at)] = next[..] else {
        return Err(format!(
            "relative time: {} `round(x) + 0.5` sites, not 1",
            next.len()
        ));
    };
    let func = ix
        .function(owner)
        .ok_or("the next-change function has no bounds")?;
    let mut relative = Vec::new();
    for callee in func.calls() {
        let Some(f) = ix.function(callee).filter(|f| f.start == callee) else {
            continue;
        };
        let rounds = code_words(ix, f.start, f.end)
            .into_iter()
            .filter(|&(_, w)| w & FRINTA_MASK == FRINTA)
            .map(|(at, _)| at)
            .collect::<Vec<_>>();
        if rounds.len() == ROUNDS {
            relative.push(rounds);
        }
    }
    relative.sort_unstable();
    relative.dedup();
    let [rounds] = &relative[..] else {
        return Err(format!(
            "relativeTime: {} candidates with {ROUNDS} rounds, not 1",
            relative.len()
        ));
    };
    let floor = |at: usize| -> Found<CodePatch> {
        let w = ix
            .image
            .read_u32(at)
            .ok_or_else(|| format!("{at:#x} is unmapped"))?;
        CodePatch::at(ix, at, &(FRINTM | (w & !FRINTA_MASK)).to_le_bytes())
    };
    let half = {
        let w = ix.image.read_u32(half_at).ok_or("the 0.5 is unmapped")?;
        CodePatch::at(ix, half_at, &(ONE | (w & !HALF_MASK)).to_le_bytes())?
    };
    Ok([
        floor(rounds[0])?,
        floor(rounds[1])?,
        floor(rounds[2])?,
        floor(rounds[3])?,
        floor(rounds[4])?,
        floor(rounds[5])?,
        floor(round_at)?,
        half,
    ])
}

/// The functions and sites [`floor_patches`] rewrites.
fn relative_time(ix: &Index<'_>) -> Found<RelativeTime> {
    let mut found = next_change(ix, SOURCE)?;
    found.floor = floor_near(ix, found.round)?;
    Ok(found)
}

/// The next-change function in `source`: its `round(x) + 0.5`, and `relativeTime`, its first
/// callee. `floor` is left 0.
fn next_change(ix: &Index<'_>, source: &str) -> Found<RelativeTime> {
    // `call rel32`, or on Linux `call [rip + slot]`.
    let call = match ix.isa {
        Isa::X86_64 { win64: false } => 6,
        _ => 5,
    };
    let mut found = Vec::new();
    for func in ix.source(source).iter() {
        let calls = func.calls_at();
        for &(site, callee) in &calls {
            let addsd = site + call;
            let Some(bytes) = ix.image.read(addsd, 8) else {
                continue;
            };
            if bytes[..4] != ADDSD_XMM0_RIP {
                continue;
            }
            let disp = i32::from_le_bytes(bytes[4..8].try_into().expect("4 bytes"));
            let constant = (addsd + 8).wrapping_add_signed(disp as isize);
            if read_f64(ix, constant) != Some(0.5) {
                continue;
            }
            let Some(&(_, relative)) = calls.first() else {
                continue;
            };
            found.push(RelativeTime {
                round: callee,
                floor: 0,
                relative,
                next_round: site,
                next_addsd: addsd,
            });
        }
    }
    found.dedup();
    let [found] = found[..] else {
        return Err(format!(
            "relative time: {} `round(x) + 0.5` sites, not 1",
            found.len()
        ));
    };
    Ok(found)
}

/// The `call round` sites of `relativeTime`, exactly [`ROUNDS`] of them.
fn round_calls(ix: &Index<'_>, relative: usize, round: usize) -> Found<[usize; ROUNDS]> {
    let func = ix
        .function(relative)
        .filter(|f| f.start == relative)
        .ok_or_else(|| format!("relativeTime {relative:#x} is no function start"))?;
    let sites = func
        .steps()
        .iter()
        .filter(|step| matches!(step.op, Op::Call(target) if target == round))
        .map(|step| step.at)
        .collect::<Vec<_>>();
    sites.try_into().map_err(|sites: Vec<usize>| {
        format!(
            "relativeTime {relative:#x} rounds {} times, not {ROUNDS}",
            sites.len()
        )
    })
}

/// The runtime's `floor` near its `round`: the one dispatcher whose SSE4.1 path is
/// [`FLOOR_SSE41`] (`cmp [isa_available], 2; jge sse41`).
fn floor_near(ix: &Index<'_>, round: usize) -> Found<usize> {
    let from = round.saturating_sub(RUNTIME_REACH);
    let code = ix
        .image
        .read(from, 2 * RUNTIME_REACH)
        .ok_or_else(|| format!("the runtime around round {round:#x} is unmapped"))?;
    let found = dispatchers(code, from)
        .into_iter()
        .filter(|&(_, sse41)| ix.image.read(sse41, FLOOR_SSE41.len()) == Some(&FLOOR_SSE41[..]))
        .map(|(dispatcher, _)| dispatcher)
        .collect::<Vec<_>>();
    match found[..] {
        [floor] => Ok(floor),
        _ => Err(format!(
            "{} floor dispatchers near round {round:#x}, not 1",
            found.len()
        )),
    }
}

/// Each `cmp dword [rip + x], 2; jge rel32` in `code` (which starts at `start`): its address
/// and the `jge` target.
fn dispatchers(code: &[u8], start: usize) -> Vec<(usize, usize)> {
    (0..code.len().saturating_sub(13))
        .filter(|&at| {
            code[at..at + 2] == [0x83, 0x3D]
                && code[at + 6] == 0x02
                && code[at + 7..at + 9] == [0x0F, 0x8D]
        })
        .map(|at| {
            let rel = i32::from_le_bytes(code[at + 9..at + 13].try_into().expect("4 bytes"));
            (
                start + at,
                (start + at + 13).wrapping_add_signed(rel as isize),
            )
        })
        .collect()
}

/// An 8-aligned `1.0` in read-only data (not code, not writable), the nearest to `site`.
fn one_near(ix: &Index<'_>, site: usize) -> Found<usize> {
    ix.image
        .find_data(&1.0f64.to_le_bytes())
        .into_iter()
        .filter(|&at| at % 8 == 0 && read_only_data(ix, at))
        .filter(|&at| i32::try_from(at as i64 - (site + 8) as i64).is_ok())
        .min_by_key(|&at| at.abs_diff(site))
        .ok_or_else(|| format!("no read-only 1.0 within reach of {site:#x}"))
}

/// Whether `addr` is in a segment that is neither code nor writable.
fn read_only_data(ix: &Index<'_>, addr: usize) -> bool {
    ix.image
        .segments
        .iter()
        .any(|s| !s.executable && !s.writable && (s.addr..s.addr + s.bytes.len()).contains(&addr))
}

fn read_f64(ix: &Index<'_>, addr: usize) -> Option<f64> {
    let bytes = ix.image.read(addr, 8)?;
    Some(f64::from_le_bytes(bytes.try_into().ok()?))
}

/// The `rel32` at an instruction ending at `next` that reaches `to`.
fn rel32(next: usize, to: usize) -> Found<[u8; 4]> {
    i32::try_from(to as i64 - next as i64)
        .map(i32::to_le_bytes)
        .map_err(|_| format!("{to:#x} is out of rel32 reach from {next:#x}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arm64_words_are_floor_for_round_and_one_for_half() {
        // `frinta d1, d1` -> `frintm d1, d1`; `fmov d2, #0.5` -> `fmov d2, #1.0`.
        assert_eq!(FRINTM | (0x1E66_4021 & !FRINTA_MASK), 0x1E65_4021);
        assert_eq!(ONE | (0x1E6C_1002 & !HALF_MASK), 0x1E6E_1002);
        assert_eq!(0x1E66_4021 & FRINTA_MASK, FRINTA);
        assert_eq!(0x1E6C_1002 & HALF_MASK, HALF);
    }

    /// A made-up Linux client: the next-change function, `relativeTime`, `round` and `floor`, a
    /// GOT slot of `round`, and the constants. `rounds` is how often `relativeTime` calls it.
    fn sysv_patches(rounds: usize, floors: usize) -> Found<Vec<CodePatch>> {
        use crate::image::{DataHits, Format, Image, Segment, test_eh_frame};
        use std::borrow::Cow;
        const TEXT: usize = 0x1000;
        const DATA: usize = 0x4000;
        const EH: usize = 0x6000;
        const RELATIVE: usize = TEXT + 0x100;
        const ROUND: usize = TEXT + 0x200;
        const FLOOR: usize = TEXT + 0x300;
        let (slot, half, one, minus, location, name) = (
            DATA,
            DATA + 8,
            DATA + 0x10,
            DATA + 0x18,
            DATA + 0x20,
            DATA + 0x40,
        );
        let mut text = vec![0xCC; 0x500];
        let mut put = |at: usize, parts: &[(&[u8], usize)]| {
            let mut to = at - TEXT;
            for &(op, target) in parts {
                text[to..to + op.len()].copy_from_slice(op);
                to += op.len();
                if target != 0 {
                    let disp = rel32(TEXT + to + 4, target).unwrap();
                    text[to..to + 4].copy_from_slice(&disp);
                    to += 4;
                }
            }
            TEXT + to
        };
        let next_end = put(
            TEXT,
            &[
                (&[0xE8], RELATIVE),
                (&[0xFF, 0x15], slot),
                (&ADDSD_XMM0_RIP, half),
                (&[0x48, 0x8D, 0x15], location),
                (&[0xC3], 0),
            ],
        );
        // `mov r14, [rip + slot]`, the `call r14`s, `ret`.
        let mut relative: Vec<(&[u8], usize)> = vec![(&[0x4C, 0x8B, 0x35], slot)];
        relative.extend(vec![(&[0x41, 0xFF, 0xD6][..], 0); rounds]);
        relative.push((&[0xC3], 0));
        let relative_end = put(RELATIVE, &relative);
        put(ROUND, &[(&[0xC3], 0)]);
        let head = "66480f7ec04889c148c1e93481e1ff07000081f932040000775181f9fe030000763d81c101fcffff\
                    48baffffffffffff0f0048d3ea4885c2743189c94889c648c1fe3f48bf000000000000f0ff48d3ff\
                    4821d64801c64821f766480f6ec7c3660f57c9660f2ec175037a01c34885c07908f20f100d";
        let head = (0..head.len() / 2)
            .map(|i| u8::from_str_radix(&head[2 * i..2 * i + 2], 16).unwrap())
            .collect::<Vec<_>>();
        let mut funcs = vec![
            (TEXT, next_end, None),
            (RELATIVE, relative_end, None),
            (ROUND, ROUND + 1, None),
        ];
        for n in 0..floors {
            let at = FLOOR + 0x100 * n;
            let end = put(at, &[(&head, minus), (&[0x66, 0x0F, 0x28, 0xC1, 0xC3], 0)]);
            funcs.push((at, end, None));
        }
        let mut data = vec![0; 0x100];
        for (at, word) in [
            (slot, ROUND as u64),
            (half, 0.5f64.to_bits()),
            (one, 1.0f64.to_bits()),
            (minus, (-1.0f64).to_bits()),
            (location, name as u64),
            (location + 8, SOURCE_ARM64.len() as u64),
            (location + 16, 676 | 16 << 32),
        ] {
            data[at - DATA..at - DATA + 8].copy_from_slice(&word.to_le_bytes());
        }
        data[name - DATA..name - DATA + SOURCE_ARM64.len()]
            .copy_from_slice(SOURCE_ARM64.as_bytes());
        let segment = |addr, bytes, executable| Segment {
            addr,
            bytes: Cow::Owned(bytes),
            executable,
            writable: false,
        };
        let image = Image {
            path: "mock".into(),
            format: Format::Elf,
            build_id: None,
            segments: vec![
                segment(TEXT, text, true),
                segment(DATA, data, false),
                segment(EH, test_eh_frame(EH, &funcs), false),
            ],
            eh_frame_hdr: Some(EH),
            arm_exidx: None,
            pdata: None,
            pointer_width: 8,
            function_starts: None,
            data_hits: DataHits::default(),
        };
        floor_patches(&Index::new(&image, Isa::X86_64 { win64: false }))
    }

    #[test]
    fn on_linux_the_load_and_the_call_of_round_become_direct_ones_of_floor() {
        let patches = sysv_patches(ROUNDS, 1).unwrap();
        let bytes = patches
            .iter()
            .map(|p| (p.site, p.patched[..p.len].to_vec()))
            .collect::<Vec<_>>();
        // `lea r14, [rip + floor]`; `addr32 call floor`; the 1.0 eight bytes past the 0.5.
        let disp = |next: usize| rel32(next, 0x1300).unwrap().to_vec();
        assert_eq!(
            bytes,
            [
                (0x1100, [vec![0x4C, 0x8D, 0x35], disp(0x1107)].concat()),
                (0x1005, [vec![0x67, 0xE8], disp(0x100B)].concat()),
                (0x100F, rel32(0x1013, 0x4010).unwrap().to_vec()),
            ]
        );
    }

    #[test]
    fn on_linux_another_count_of_rounds_or_of_floors_is_a_miss() {
        assert!(sysv_patches(ROUNDS - 1, 1).is_err());
        assert!(sysv_patches(ROUNDS + 1, 1).is_err());
        assert!(sysv_patches(ROUNDS, 0).is_err());
        assert!(sysv_patches(ROUNDS, 2).is_err());
    }

    #[test]
    fn dispatchers_are_read_with_their_sse41_target() {
        let mut code = vec![0xCC; 4];
        // cmp dword [rip+0x11223344], 2; jge +0x100
        code.extend([0x83, 0x3D, 0x44, 0x33, 0x22, 0x11, 0x02, 0x0F, 0x8D]);
        code.extend(0x100i32.to_le_bytes());
        code.extend([0xCC; 4]);
        // a compare with 3 is no dispatcher
        code.extend([0x83, 0x3D, 0, 0, 0, 0, 0x03, 0x0F, 0x8D, 0, 0, 0, 0]);
        code.extend([0xCC; 16]);
        let start = 0x5000;
        assert_eq!(
            dispatchers(&code, start),
            vec![(start + 4, start + 4 + 13 + 0x100)]
        );
    }

    #[test]
    fn rel32_reaches_both_ways_and_refuses_far_targets() {
        assert_eq!(rel32(0x1000, 0x1010), Ok(0x10i32.to_le_bytes()));
        assert_eq!(rel32(0x1010, 0x1000), Ok((-0x10i32).to_le_bytes()));
        assert!(rel32(0, 0x1_0000_0000).is_err());
    }
}
