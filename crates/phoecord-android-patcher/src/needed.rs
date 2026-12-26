//! Renames one `DT_NEEDED` entry of an ELF64 shared library in place, byte for byte, so the
//! file's size and every other offset stay exactly as they were.
//!
//! Third-party code (EUPL-1.2): see LICENSES/. Reads the need from the program headers, never
//! the section headers, because a stripped release build such as Discord's `libapp.so` can
//! lose the section header table and still run (the dynamic linker never reads it; only
//! `PT_DYNAMIC` matters at load time).

use anyhow::{Context, bail, ensure};
use object::Endianness;
use object::elf::{self, FileHeader64};
use object::read::elf::{Dyn as _, FileHeader as _, ProgramHeader as _};

/// Finds the one `DT_NEEDED` entry named `from` and overwrites it with `to` in place.
///
/// `from` and `to` must be the same length: a `DT_NEEDED` value is an offset into the dynamic
/// string table, shared with other strings that follow it, so growing or shrinking it would
/// require moving everything after it and fixing up every offset that points past it.
pub fn rename(bytes: &mut [u8], from: &str, to: &str) -> anyhow::Result<usize> {
    ensure!(
        from.len() == to.len(),
        "{from:?} and {to:?} must be the same length to rename in place"
    );

    let header = FileHeader64::<Endianness>::parse(&*bytes).context("not an ELF64 file")?;
    let endian = header.endian().context("unsupported ELF endianness")?;
    let program_headers = header
        .program_headers(endian, &*bytes)
        .context("invalid ELF program headers")?;

    // DT_STRTAB is a virtual address; every DT_NEEDED value is an offset from it. Collecting
    // both first means the loop below does not care which PT_DYNAMIC segment, if more than
    // one, held which entry.
    let mut strtab_vaddr = None;
    let mut needed_vals = Vec::new();
    for ph in program_headers {
        let Some(dynamics) = ph
            .dynamic(endian, &*bytes)
            .context("invalid PT_DYNAMIC segment")?
        else {
            continue;
        };
        for d in dynamics {
            match d.d_tag(endian) {
                elf::DT_STRTAB => strtab_vaddr = Some(d.d_val(endian)),
                elf::DT_NEEDED => needed_vals.push(d.d_val(endian)),
                _ => {}
            }
        }
    }
    let strtab_vaddr = strtab_vaddr.context("no DT_STRTAB in this file's dynamic section")?;

    // vaddr -> file offset, through whichever PT_LOAD segment maps that address: the same
    // translation the dynamic linker itself does to find the string table at load time.
    let strtab_offset = program_headers
        .iter()
        .find_map(|ph| {
            if ph.p_type(endian) != elf::PT_LOAD {
                return None;
            }
            let start = ph.p_vaddr(endian);
            let into = strtab_vaddr.checked_sub(start)?;
            (into < ph.p_filesz(endian))
                .then(|| ph.p_offset(endian).checked_add(into))
                .flatten()
        })
        .context("DT_STRTAB's address isn't inside any PT_LOAD segment")?;

    let mut hits = Vec::new();
    for val in needed_vals {
        let Some(at) = strtab_offset
            .checked_add(val)
            .and_then(|at| usize::try_from(at).ok())
        else {
            continue;
        };
        // With the zero that ends it: `liblog.so.1` is another library.
        if bytes
            .get(at..)
            .and_then(|rest| rest.strip_prefix(from.as_bytes()))
            .is_some_and(|rest| rest.first() == Some(&0))
        {
            hits.push(at);
        }
    }
    match hits.len() {
        1 => {}
        0 => bail!("no DT_NEEDED entry named {from:?}"),
        n => bail!("{n} DT_NEEDED entries named {from:?}, want exactly one"),
    }
    let at = hits[0];
    bytes[at..at + to.len()].copy_from_slice(to.as_bytes());
    Ok(at)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The smallest ELF64 a loader will actually look at: a file header, one `PT_LOAD` mapping
    /// everything from offset 0, one `PT_DYNAMIC` with `DT_STRTAB`, two `DT_NEEDED` and
    /// `DT_NULL`, and the string table itself. Built by hand, field by field, so this test does
    /// not depend on an external linker or a real Android library.
    pub(crate) fn tiny_elf(needed: &[&str]) -> Vec<u8> {
        const EHDR: usize = 64;
        const PHDR: usize = 56;
        let phnum = 2u16;
        let strtab_off = (EHDR + PHDR * phnum as usize) as u64;
        let mut strtab = vec![0u8]; // offset 0 is the empty string, as every ELF string table starts.
        let needed_offsets: Vec<u64> = needed
            .iter()
            .map(|name| {
                let at = strtab.len() as u64;
                strtab.extend_from_slice(name.as_bytes());
                strtab.push(0);
                at
            })
            .collect();
        let dynamic_off = strtab_off + strtab.len() as u64;
        let mut dynamic = Vec::new();
        let mut push_dyn = |tag: i64, val: u64| {
            dynamic.extend_from_slice(&tag.to_le_bytes());
            dynamic.extend_from_slice(&val.to_le_bytes());
        };
        push_dyn(elf::DT_STRTAB.0, strtab_off);
        for &off in &needed_offsets {
            push_dyn(elf::DT_NEEDED.0, off);
        }
        push_dyn(elf::DT_NULL.0, 0);
        let total = (dynamic_off + dynamic.len() as u64) as usize;

        let mut out = vec![0u8; total];
        out[..4].copy_from_slice(&elf::ELFMAG);
        out[4] = elf::ELFCLASS64.0;
        out[5] = elf::ELFDATA2LSB.0;
        out[6] = elf::EV_CURRENT.0;
        out[32..40].copy_from_slice(&(EHDR as u64).to_le_bytes()); // e_phoff
        out[54..56].copy_from_slice(&(PHDR as u16).to_le_bytes()); // e_phentsize
        out[18..20].copy_from_slice(&elf::EM_AARCH64.0.to_le_bytes()); // e_machine
        out[56..58].copy_from_slice(&phnum.to_le_bytes()); // e_phnum
        out[16..18].copy_from_slice(&2u16.to_le_bytes()); // e_type = ET_EXEC, not load-bearing here

        let load_filesz = total as u64;
        let mut ph = |base: usize, p_type: u32, offset: u64, vaddr: u64, filesz: u64| {
            out[base..base + 4].copy_from_slice(&p_type.to_le_bytes());
            out[base + 8..base + 16].copy_from_slice(&offset.to_le_bytes());
            out[base + 16..base + 24].copy_from_slice(&vaddr.to_le_bytes());
            out[base + 32..base + 40].copy_from_slice(&filesz.to_le_bytes());
        };
        ph(EHDR, elf::PT_LOAD.0, 0, 0, load_filesz);
        ph(
            EHDR + PHDR,
            elf::PT_DYNAMIC.0,
            dynamic_off,
            dynamic_off,
            dynamic.len() as u64,
        );
        out[strtab_off as usize..strtab_off as usize + strtab.len()].copy_from_slice(&strtab);
        out[dynamic_off as usize..dynamic_off as usize + dynamic.len()].copy_from_slice(&dynamic);
        out
    }

    #[test]
    fn renames_the_one_match() {
        let mut elf = tiny_elf(&["liblog.so", "libc.so"]);
        let at = rename(&mut elf, "liblog.so", "libpcl.so").unwrap();
        assert_eq!(&elf[at..at + 9], b"libpcl.so");
        // libc.so, right after it in the string table, must be untouched.
        assert!(elf.windows(8).any(|w| w == b"libc.so\0"));
    }

    #[test]
    fn refuses_a_length_mismatch() {
        let mut elf = tiny_elf(&["liblog.so"]);
        assert!(rename(&mut elf, "liblog.so", "liblogging.so").is_err());
    }

    #[test]
    fn refuses_zero_matches() {
        let mut elf = tiny_elf(&["libc.so"]);
        assert!(rename(&mut elf, "liblog.so", "libpcl.so").is_err());
    }

    #[test]
    fn a_longer_name_is_another_library() {
        let mut elf = tiny_elf(&["liblog.so.1"]);
        assert!(rename(&mut elf, "liblog.so", "libpcl.so").is_err());
    }

    /// Every byte of the headers and the dynamic section set to a few bad values in turn.
    #[test]
    fn a_damaged_file_does_not_panic() {
        let whole = tiny_elf(&["liblog.so", "libc.so"]);
        for at in 0..whole.len() {
            let _ = rename(&mut whole[..at].to_vec(), "liblog.so", "libpcl.so");
            for bad in [0, 1, 0x7F, 0xFF] {
                let mut elf = whole.clone();
                elf[at] = bad;
                let _ = rename(&mut elf, "liblog.so", "libpcl.so");
            }
        }
    }

    #[test]
    fn refuses_more_than_one_match() {
        let mut elf = tiny_elf(&["liblog.so", "liblog.so"]);
        assert!(rename(&mut elf, "liblog.so", "libpcl.so").is_err());
    }
}
