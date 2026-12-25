//! The software video decoders Linux playback allows under its hardware ones.

use crate::{arm64::Insn, image::Image};
use iced_x86::Mnemonic;

use crate::{
    Found,
    index::{
        Func, Index, Isa, Native, Op, Step,
        flow::{self, Val},
    },
    locate::{CodePatch, arm64_b},
    one,
};

/// The allowed `(plugin, element)` fallbacks, in Discord's order. Newer
/// builds dropped `vp9dec`.
const FALLBACKS: [&[(&[u8], &[u8])]; 2] = [
    &[
        (b"vpx", b"vp8dec"),
        (b"vpx", b"vp9dec"),
        (b"dav1d", b"dav1ddec"),
    ],
    &[(b"vpx", b"vp8dec"), (b"dav1d", b"dav1ddec")],
];
/// The other table `contains` checks: the demuxers, parsers and audio
/// decoders playback allows.
const ALLOWLIST_LEN: u64 = 22;
/// A `(&str, &str)`: two pointer and length pairs.
const ENTRY: usize = 32;

/// The fallback table and the `<[(&str, &str)]>::contains` that checks a
/// `GStreamer` `(plugin, element)` against it.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct VideoFallbacks {
    /// `[(plugin, element); N]`, ending in `("dav1d", "dav1ddec")`.
    pub table: usize,
    /// `fn(key: &(&str, &str), table, len) -> bool`.
    pub contains: usize,
}

/// The table and `contains`.
///
/// Every check of the table loads it into the second argument with its length
/// in the third, then calls `contains`. Every caller of `contains` passes that
/// length, the allowlist's 22, or a slice it read from memory, so the hook
/// lands on `(&str, &str)` checks alone.
pub fn video_fallbacks(ix: &Index<'_>) -> Found<VideoFallbacks> {
    let (table, len) = fallback_table(ix.image)?;
    let len = Val::Imm(len as u64);
    let checks = calls_passing(ix, ix.loaders(table..table + 1), |passed| {
        passed == Val::Addr(table)
    })?;
    if checks.is_empty() {
        return Err(format!(
            "no call passes the video fallback table {table:#x}"
        ));
    }
    let mut callees = checks
        .iter()
        .map(|call| {
            if call.len == len {
                Ok(call.callee)
            } else {
                Err(format!(
                    "{:#x} checks the video fallbacks with length {:?}",
                    call.site, call.len
                ))
            }
        })
        .collect::<Found<Vec<_>>>()?;
    callees.sort_unstable();
    callees.dedup();
    let contains = one("video fallback contains", &callees)?;
    let sites = ix.call_sites(contains);
    // Every table check is one of these calls, so the constraint below covers
    // them rather than an empty list.
    if let Some(missing) = checks.iter().find(|call| !sites.contains(&call.site)) {
        return Err(format!(
            "{:#x} is no call site of {contains:#x}",
            missing.site
        ));
    }
    // ELF arm64 reaches `contains` through a linker veneer, whose callers hold
    // the calls.
    let flat = ix.func(contains)?.flat_call_sites();
    let mut users = flat
        .iter()
        .filter_map(|&site| ix.function(site))
        .collect::<Vec<_>>();
    users.sort_unstable_by_key(|func| func.start);
    users.dedup_by_key(|func| func.start);
    let calls = calls_passing(ix, users, |_| true)?
        .into_iter()
        .filter(|call| call.callee == contains)
        .collect::<Vec<_>>();
    if calls.len() != flat.len() {
        return Err(format!(
            "{} of {contains:#x}'s {} calls decode",
            calls.len(),
            flat.len()
        ));
    }
    // 2.0.100825 also checks a slice read from memory, whose length is only
    // known at run time. The detour tells the tables apart by address.
    let runtime_slice =
        |call: &Check| !matches!(call.table, Val::Addr(_)) && !matches!(call.len, Val::Imm(_));
    if let Some(other) = calls
        .iter()
        .find(|call| call.len != len && call.len != Val::Imm(ALLOWLIST_LEN) && !runtime_slice(call))
    {
        return Err(format!(
            "{:#x} calls {contains:#x} with length {:?}, not an allowlist check",
            other.site, other.len
        ));
    }
    crate::locate::entry_hookable(ix, contains)?;
    Ok(VideoFallbacks { table, contains })
}

/// The `[(&str, &str); N]` holding one of [`FALLBACKS`] and its length, found
/// through its relocated string slices.
fn fallback_table(image: &Image<'_>) -> Found<(usize, usize)> {
    // The length is checked before the read, since a slot that isn't a slice
    // can hold any length and `Image::read` adds it to the offset unchecked.
    let holds = |slot: usize, text: &[u8]| {
        image.read_usize(slot + 8) == Some(text.len())
            && image
                .read_usize(slot)
                .and_then(|ptr| image.read(ptr, text.len()))
                == Some(text)
    };
    let is_table = |table: usize, entries: &[(&[u8], &[u8])]| {
        entries
            .iter()
            .enumerate()
            .all(|(index, &(plugin, element))| {
                let entry = table + index * ENTRY;
                holds(entry, plugin) && holds(entry + 16, element)
            })
    };
    let slots = image
        .find_data(b"dav1ddec")
        .into_iter()
        .flat_map(|name| image.pointers_to(name))
        .collect::<Vec<_>>();
    let mut tables = FALLBACKS
        .iter()
        .flat_map(|entries| {
            let last = (entries.len() - 1) * ENTRY + 16;
            slots
                .iter()
                .filter_map(move |slot| slot.checked_sub(last))
                .filter(|&table| is_table(table, entries))
                .map(|table| (table, entries.len()))
        })
        .collect::<Vec<_>>();
    tables.sort_unstable();
    tables.dedup();
    one("video fallback table", &tables)
}

/// A direct call and what its second and third arguments, the table and its
/// length, hold.
struct Check {
    site: usize,
    callee: usize,
    table: Val,
    len: Val,
}

/// The direct calls in `funcs` whose second argument passes `keep`.
fn calls_passing<'ix>(
    ix: &'ix Index<'ix>,
    funcs: impl IntoIterator<Item = Func<'ix>>,
    keep: impl Fn(Val) -> bool,
) -> Found<Vec<Check>> {
    let table_arg = ix.isa.arg(1).ok_or("no register for the table")?;
    let len_arg = ix.isa.arg(2).ok_or("no register for the length")?;
    let mut checks = Vec::new();
    for func in funcs {
        flow::walk(ix.isa, &func.flat_steps(), |_, step, regs| {
            let Op::Call(callee) = step.op else {
                return;
            };
            let table = regs[usize::from(table_arg)];
            if keep(table) {
                checks.push(Check {
                    site: step.at,
                    callee,
                    table,
                    len: regs[usize::from(len_arg)],
                });
            }
        });
    }
    Ok(checks)
}

/// The branch before the clip pipeline's `vapostproc` lookup that skips it,
/// and the patch taking it always.
///
/// With Mesa's radeonsi, `vapostproc` fails every frame after the first with
/// `vaBeginPicture: invalid VASurfaceID` (build 2233), freezing the clip. A
/// failed lookup tests the returned pointer (`je` on x86, `cbz x0` on arm64)
/// and branches where the skip goes. arm64 loads the name in a stub the
/// builder calls. The two branches go to one place, or on Linux Canary
/// 2.0.102216 to two copies of it ([`same_way_on`]).
pub fn va_scaler(ix: &Index<'_>) -> Found<CodePatch> {
    const BEFORE: usize = 4;
    const AFTER: usize = 6;
    const STUB: usize = 4 * 4;
    let mut sites = Vec::new();
    for text in ix.text(b"\0vapostproc\0") {
        for (site, _) in ix.loads_of(text + 1..text + 2) {
            sites.push(site);
            if let Some(stub) = ix.function(site).filter(|func| func.size() <= STUB) {
                sites.extend(ix.call_sites(stub.start));
            }
        }
    }
    let skips_lookup = |step: &Step| match step.native {
        Native::X86(mnemonic) => mnemonic == Mnemonic::Jne,
        _ => matches!(step.op, Op::Branch(_)),
    };
    let lookup_failed = |step: &Step| match step.native {
        Native::X86(mnemonic) => mnemonic == Mnemonic::Je,
        Native::Arm64(insn) => {
            matches!(
                insn,
                Insn::Cbz {
                    rt: 0,
                    nonzero: false,
                    ..
                }
            )
        }
        Native::Thumb(_) => false,
    };
    let mut skips = sites
        .into_iter()
        .filter_map(|site| {
            let steps = ix.function(site)?.steps();
            let at = steps.iter().position(|step| step.at == site)?;
            let head = at.saturating_sub(BEFORE);
            let skip = head + steps[head..at].iter().rposition(skips_lookup)?;
            let fails = at
                + 1
                + steps[at + 1..steps.len().min(at + 1 + AFTER)]
                    .iter()
                    .position(lookup_failed)?;
            match (steps[skip].op, steps[fails].op) {
                (Op::Branch(target), Op::Branch(failed))
                    if target == failed || same_way_on(ix.image, ix.isa, &steps, skip, fails) =>
                {
                    Some((steps[skip].at, target))
                }
                _ => None,
            }
        })
        .collect::<Vec<_>>();
    skips.sort_unstable();
    skips.dedup();
    let (site, target) = one("VA scaler lookup", &skips)?;
    if ix.isa == Isa::Aarch64 {
        return CodePatch::at(ix, site, &arm64_b(site, target)?.to_le_bytes());
    }
    // `jne rel8` becomes `jmp rel8`, `jne rel32` a `nop` and `jmp rel32`.
    match ix.image.read(site, 2) {
        Some([0x75, _]) => CodePatch::at(ix, site, &[0xEB]),
        Some([0x0F, 0x85]) => CodePatch::at(ix, site, &[0x90, 0xE9]),
        _ => Err(format!("VA scaler branch at {site:#x} is no jne")),
    }
}

/// Whether the branches at `steps[skip]` and `steps[fails]`, the first over
/// the lookup and the second after it, go on the same way from two places.
///
/// The compiler may give a failed lookup its own copy of the few instructions
/// the skip goes to, ending in a jump into the skip's. Linux Canary 2.0.102216:
/// `mov rbp, r14; mov qword [rsp+0x10], 0; xor r15d, r15d`, which the skip
/// follows with `mov r13, [rsp+0xA0]`, a word the way to the lookup had loaded
/// already. So the copy is the same bytes, and all the skip does more is load
/// registers that hold the same word after the lookup too.
fn same_way_on(image: &Image<'_>, isa: Isa, steps: &[Step], skip: usize, fails: usize) -> bool {
    const COPY: usize = 8;
    const RELOADS: usize = 2;
    let (Op::Branch(target), Op::Branch(failed)) = (steps[skip].op, steps[fails].op) else {
        return false;
    };
    let from = |at: usize| steps.iter().position(|step| step.at == at);
    let (Some(target), Some(failed)) = (from(target), from(failed)) else {
        return false;
    };
    let code = |step: &Step| image.read(step.at, usize::from(step.len));
    let same = |a: &Step, b: &Step| a.op == b.op && code(a).is_some() && code(a) == code(b);
    let copy = steps[failed..]
        .iter()
        .take(COPY + 1)
        .position(|step| matches!(step.op, Op::Jump(_)));
    let Some(copy @ 1..) = copy else {
        return false;
    };
    let Op::Jump(joins) = steps[failed + copy].op else {
        return false;
    };
    let copied = &steps[failed..failed + copy];
    let Some(skipped) = steps.get(target..target + copy) else {
        return false;
    };
    if !copied.iter().zip(skipped).all(|(a, b)| same(a, b)) {
        return false;
    }
    let after = &steps[target + copy..];
    let Some(more) = after
        .iter()
        .take(RELOADS + 1)
        .position(|step| step.at == joins)
    else {
        return false;
    };
    let lookup = &steps[skip + 1..fails];
    after[..more].iter().all(|load| {
        let Op::Load {
            reg,
            base,
            offset,
            size: 8,
        } = load.op
        else {
            return false;
        };
        let Some(loaded) = lookup.iter().position(|step| same(step, load)) else {
            return false;
        };
        let keeps = |step: &Step| {
            let stored = match step.op {
                Op::Store {
                    base: to,
                    offset: at,
                    size,
                    ..
                } => to != base || at < offset + 8 && offset < at + isize::from(size),
                Op::StorePair { .. } | Op::Atomic { .. } => true,
                _ => false,
            };
            !stored && step.writes & 1 << reg == 0
        };
        base == isa.sp()
            && isa.caller_saved() & 1 << reg == 0
            && lookup[loaded + 1..].iter().chain(copied).all(keeps)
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

    /// Linux Canary 2.0.102216's lookup, the skip's way on and the failed lookup's copy of it.
    const LOOKUP: [&[u8]; 5] = [
        &[0x75, 0x15],                            // jne skipped
        &[0x4C, 0x8B, 0xAC, 0x24, 0xA0, 0, 0, 0], // mov r13, [rsp+0xa0]
        &[0x41, 0xFF, 0x55, 0x28],                // call [r13+0x28]
        &[0x48, 0x85, 0xC0],                      // test rax, rax
        &[0x74, 0x1D, 0x90, 0x90, 0x90, 0x90],    // je failed; the lookup's use
    ];
    const WAY_ON: [&[u8]; 3] = [
        &[0x4C, 0x89, 0xF5],                         // mov rbp, r14
        &[0x48, 0xC7, 0x44, 0x24, 0x10, 0, 0, 0, 0], // mov qword [rsp+0x10], 0
        &[0x45, 0x31, 0xFF],                         // xor r15d, r15d
    ];
    const RELOAD: &[u8] = &[0x4C, 0x8B, 0xAC, 0x24, 0xA0, 0, 0, 0]; // mov r13, [rsp+0xa0]
    const JOINED: &[u8] = &[0x90, 0xC3]; // nop; ret
    const BACK: &[u8] = &[0xEB, 0xED]; // jmp joined

    fn same_way(lookup: [&[u8]; 5], skipped: &[&[u8]], reload: &[u8], copy: &[&[u8]]) -> bool {
        let parts = [&lookup[..], skipped, &[reload, JOINED], copy, &[BACK]].concat();
        let code = parts.concat();
        let end = BASE + code.len();
        let isa = Isa::X86_64 { win64: false };
        let image = image(Format::Elf, code);
        let steps = op::decode(&image, isa, BASE, end);
        same_way_on(&image, isa, &steps, 0, 4)
    }

    #[test]
    fn a_failed_lookup_may_go_on_through_its_own_copy_of_the_skip() {
        assert!(same_way(LOOKUP, &WAY_ON, RELOAD, &WAY_ON));
    }

    #[test]
    fn a_failed_lookup_that_does_something_else_is_not_the_skip() {
        // xor r14d, r14d where the skip clears r15.
        let other: [&[u8]; 3] = [WAY_ON[0], WAY_ON[1], &[0x45, 0x31, 0xF6]];
        assert!(!same_way(LOOKUP, &WAY_ON, RELOAD, &other));
    }

    #[test]
    fn a_skip_that_loads_what_the_lookup_did_not_is_not_the_same_way() {
        // mov r13, [rsp+0xa8]
        let another = [0x4C, 0x8B, 0xAC, 0x24, 0xA8, 0, 0, 0];
        assert!(!same_way(LOOKUP, &WAY_ON, &another, &WAY_ON));
        // The copy writes r13 after the lookup loaded it: xor r13d, r13d.
        let writes: [&[u8]; 3] = [WAY_ON[0], WAY_ON[1], &[0x45, 0x31, 0xED]];
        assert!(!same_way(LOOKUP, &writes, RELOAD, &writes));
        // The copy clears the frame word the skip loads: mov r13, [rsp+0x10].
        let low = [0x4C, 0x8B, 0xAC, 0x24, 0x10, 0, 0, 0];
        let mut lookup = LOOKUP;
        lookup[1] = &low;
        assert!(!same_way(lookup, &WAY_ON, &low, &WAY_ON));
    }
}
