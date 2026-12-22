//! What picks the shape of an avatar's status mark, which ColorSighted makes the online one.
//!
//! Phoenix draws the presence mark of an avatar (`mana_gpui::components::avatar_status`) from a
//! geometry function: it takes the avatar size in `dl` and the status in `r8` (0 online, 1 idle,
//! 2 do not disturb, 3 offline, 4 streaming; seen live on 2.0.101321 with the member list and
//! with the account's own status changed through each of the first four) and answers the
//! rectangles and radii of the mark's cutout, which differ per status (the moon of idle, the
//! bar of do not disturb, the hollow ring of offline). The colour comes from elsewhere, so a
//! mark drawn as if the status were online keeps its colour and loses only its shape, which is
//! what Vencord's ColorSighted does with the web client's masks.
//!
//! The function opens on `mov ebx, r8d; mov rsi, rcx; test r8b, r8b; sete dil; movzx eax, dl`
//! (the status is kept in `bl` for a jump table further on, and `dil` marks "online" for a
//! variant). Two patches make the status zero before either use: `mov ebx, r8d` becomes
//! `xor ebx, ebx` and `test r8b, r8b` becomes `xor r8d, r8d` (which also sets the zero flag
//! that `sete` reads), so the table and the variant both see "online".
//!
//! Located from code flow: among the functions that can panic in `components/avatar_status.rs`,
//! the one with that opening and the jump table on `bl`.
//!
//! On arm64 (macOS 2.0.101321) the function takes the status in `w2` (`x0` is the result slot, `w1`
//! the size): it opens on `tst w2, #0xff` (the "online" test) and keeps the status with `mov xN,
//! x2` for a jump table read later. The patches are the same two: `tst w2, #0xff` becomes `tst wzr,
//! #0xff` (the flags of an online mark) and `mov xN, x2` becomes `mov xN, xzr`.

use crate::{
    Found,
    index::{Index, Isa},
    locate::CodePatch,
};

/// The source file of the status mark.
const SOURCE: &str = "components/avatar_status.rs";

/// `mov ebx, r8d; mov rsi, rcx; test r8b, r8b; sete dil; movzx eax, dl`.
const OPENING: [u8; 16] = [
    0x44, 0x89, 0xC3, 0x48, 0x89, 0xCE, 0x45, 0x84, 0xC0, 0x40, 0x0F, 0x94, 0xC7, 0x0F, 0xB6, 0xC2,
];
/// Where the opening starts, at the latest: after the pushes, the frame and the xmm spills.
const OPENS_WITHIN: usize = 0x80;
/// `movzx eax, bl; lea rcx, [rip + rel32]`: the jump table of the shapes, indexed by the status.
const TABLE: [u8; 6] = [0x0F, 0xB6, 0xC3, 0x48, 0x8D, 0x0D];
/// The largest geometry function (0x804 bytes on 2.0.101321).
const MAX_SIZE: usize = 0x1000;

/// `xor ebx, ebx; nop`, and the byte after it as the build has it: the loader writes a patch with
/// one store, which is 1, 2 or 4 bytes wide on Windows, never 3.
const STATUS_KEPT: [u8; 4] = [0x31, 0xDB, 0x90, OPENING[3]];
/// `xor r8d, r8d`, and the unchanged byte after it.
const STATUS_TESTED: [u8; 4] = [0x45, 0x31, 0xC0, OPENING[9]];

/// The two patches that make every status mark the online one, in address order.
pub fn shape_patches(ix: &Index<'_>) -> Found<[CodePatch; 2]> {
    if ix.isa == Isa::Aarch64 {
        return shape_patches_arm64(ix);
    }
    if !matches!(ix.isa, Isa::X86_64 { win64: true }) {
        return Err("the status shape is patched on Windows x86-64 only".into());
    }
    let mut sites = Vec::new();
    for func in ix.source(SOURCE).iter() {
        if func.end - func.start > MAX_SIZE {
            continue;
        }
        let Some(code) = ix.image.read(func.start, func.end - func.start) else {
            continue;
        };
        if let Some(at) = geometry_opening(code) {
            sites.push(func.start + at);
        }
    }
    sites.sort_unstable();
    sites.dedup();
    let [site] = sites[..] else {
        return Err(format!(
            "avatar status: {} geometry functions, not 1",
            sites.len()
        ));
    };
    Ok([
        CodePatch::at(ix, site, &STATUS_KEPT)?,
        CodePatch::at(ix, site + 6, &STATUS_TESTED)?,
    ])
}

/// `tst w2, #0xff`: the status argument tested against online (0).
const TST_STATUS: u32 = 0x7200_1C5F;
/// `tst wzr, #0xff`: the same test of a status that is always online.
const TST_ONLINE: u32 = 0x7200_1FFF;
/// `mov xN, x2` is `0xAA0203E0 | N`.
const KEEP_STATUS: u32 = 0xAA02_03E0;
/// `mov xN, xzr` is `0xAA1F03E0 | N`.
const KEEP_ONLINE: u32 = 0xAA1F_03E0;
/// Where the opening starts on arm64, at the latest: after the stack frame and the register saves.
const ARM64_OPENS_WITHIN: usize = 0x40;
/// How far after the test the status is moved into a callee-saved register.
const ARM64_KEPT_WITHIN: usize = 0x40;

/// [`shape_patches`] on arm64: the geometry function is the one in `components/avatar_status.rs`
/// that tests `w2` against zero near its start, keeps `x2` in a callee-saved register and reads it
/// back through a jump table (`br`).
fn shape_patches_arm64(ix: &Index<'_>) -> Found<[CodePatch; 2]> {
    let mut sites = Vec::new();
    for func in ix.source(SOURCE).iter() {
        if func.end - func.start > MAX_SIZE {
            continue;
        }
        let Some(code) = ix.image.read(func.start, func.end - func.start) else {
            continue;
        };
        if let Some(at) = arm64_opening(code) {
            sites.push((func.start + at.0, func.start + at.1));
        }
    }
    sites.sort_unstable();
    sites.dedup();
    let [(test, keep)] = sites[..] else {
        return Err(format!(
            "avatar status: {} geometry functions, not 1",
            sites.len()
        ));
    };
    let kept = ix
        .image
        .read_u32(keep)
        .ok_or_else(|| format!("{keep:#x} is unmapped"))?;
    let reg = kept & 0x1F;
    Ok([
        CodePatch::at(ix, test, &TST_ONLINE.to_le_bytes())?,
        CodePatch::at(ix, keep, &(KEEP_ONLINE | reg).to_le_bytes())?,
    ])
}

/// The offsets of the `tst w2, #0xff` and of the `mov xN, x2` after it in `code` (a whole
/// function), when it also holds an indirect `br` (the shape table's jump).
fn arm64_opening(code: &[u8]) -> Option<(usize, usize)> {
    let word = |at: usize| {
        code.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let test = (0..ARM64_OPENS_WITHIN)
        .step_by(4)
        .find(|&at| word(at) == Some(TST_STATUS))?;
    let keep = (test + 4..test + 4 + ARM64_KEPT_WITHIN)
        .step_by(4)
        .find(|&at| word(at).is_some_and(|w| w & !0x1F == KEEP_STATUS))?;
    // `br xN`: 0xD61F0000 | N << 5.
    (0..code.len())
        .step_by(4)
        .any(|at| word(at).is_some_and(|w| w & 0xFFFF_FC1F == 0xD61F_0000))
        .then_some((test, keep))
}

/// Where the status mark's geometry function opens in `code`, which holds the whole function:
/// the opening within [`OPENS_WITHIN`] and the shape table's index somewhere after it.
fn geometry_opening(code: &[u8]) -> Option<usize> {
    let head = code.get(..OPENS_WITHIN + OPENING.len())?;
    let at = memchr::memmem::find(head, &OPENING)?;
    memchr::memmem::find(&code[at + OPENING.len()..], &TABLE)?;
    Some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn function(pad: usize, table: bool) -> Vec<u8> {
        let mut code = vec![0x56; pad];
        code.extend(OPENING);
        code.extend([0x90; 40]);
        if table {
            code.extend(TABLE);
            code.extend([0, 0, 0, 0]);
        }
        code.extend([0x90; OPENS_WITHIN]);
        code
    }

    #[test]
    fn the_opening_is_found_with_its_table() {
        assert_eq!(geometry_opening(&function(0x60, true)), Some(0x60));
        assert_eq!(geometry_opening(&function(0, true)), Some(0));
    }

    #[test]
    fn a_function_without_the_table_or_with_a_late_opening_is_not_it() {
        assert_eq!(geometry_opening(&function(0x60, false)), None);
        assert_eq!(geometry_opening(&function(OPENS_WITHIN + 1, true)), None);
        assert_eq!(geometry_opening(&[]), None);
    }

    fn words(ws: &[u32]) -> Vec<u8> {
        ws.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn the_arm64_opening_is_the_test_and_the_move_with_a_jump_table() {
        let nop = 0xD503_201F;
        let code = words(&[nop, TST_STATUS, nop, KEEP_STATUS | 20, nop, 0xD61F_0140]);
        assert_eq!(arm64_opening(&code), Some((4, 12)));
        // No jump table, or no test: not the geometry function.
        assert_eq!(arm64_opening(&code[..20]), None);
        assert_eq!(
            arm64_opening(&words(&[nop, KEEP_STATUS | 20, 0xD61F_0140])),
            None
        );
    }

    #[test]
    fn the_patches_read_the_shipped_instructions() {
        // `mov ebx, r8d` and `test r8b, r8b`, six bytes apart, are what the patches rewrite.
        assert_eq!(&OPENING[..3], [0x44, 0x89, 0xC3]);
        assert_eq!(&OPENING[6..9], [0x45, 0x84, 0xC0]);
        // The fourth byte is the next instruction's first, written back unchanged, so each patch
        // is a width the loader can store at once.
        assert_eq!(STATUS_KEPT[3], OPENING[3]);
        assert_eq!(STATUS_TESTED[3], OPENING[9]);
        assert!(matches!(STATUS_KEPT.len(), 1 | 2 | 4));
        assert!(matches!(STATUS_TESTED.len(), 1 | 2 | 4));
    }
}
