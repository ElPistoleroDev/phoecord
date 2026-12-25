//! Reading a loaded ELF library, and `/proc/self/maps`, as plain data.
//!
//! Third-party code (EUPL-1.2): see LICENSES/. Android keeps `libart.so` out of an app's reach
//! for `dlopen` and `dlsym` (before Android 12 there is no public way to the JavaVM at all), but
//! still lists it in `dl_iterate_phdr`, so its exports are read from its own symbol table.

const DT_NULL: u64 = 0;
const DT_STRTAB: u64 = 5;
const DT_SYMTAB: u64 = 6;
const DT_GNU_HASH: u64 = 0x6fff_fef5;
const SYM_SIZE: u64 = 24;

/// Fills the buffer from an address counted from the library's load bias; `false` when any of it
/// is not mapped.
pub type Read<'a> = &'a dyn Fn(u64, &mut [u8]) -> bool;

fn u32_at(read: Read, at: u64) -> Option<u32> {
    let mut b = [0; 4];
    read(at, &mut b).then(|| u32::from_le_bytes(b))
}

fn u64_at(read: Read, at: u64) -> Option<u64> {
    let mut b = [0; 8];
    read(at, &mut b).then(|| u64::from_le_bytes(b))
}

/// The address, from the load bias, of the exported symbol `name` of a 64-bit library whose
/// dynamic section is at `dynamic`. Through the GNU hash table, which Android's own libraries
/// and Discord's both have.
pub fn symbol(dynamic: u64, name: &[u8], read: Read) -> Option<u64> {
    let (mut strings, mut symbols, mut hash) = (None, None, None);
    for i in 0..256 {
        let entry = dynamic.checked_add(i * 16)?;
        let value = u64_at(read, entry + 8)?;
        match u64_at(read, entry)? {
            DT_NULL => break,
            DT_STRTAB => strings = Some(value),
            DT_SYMTAB => symbols = Some(value),
            DT_GNU_HASH => hash = Some(value),
            _ => {}
        }
    }
    let (strings, symbols, table) = (strings?, symbols?, hash?);

    let wanted = name.iter().fold(5381u32, |h, &b| {
        h.wrapping_mul(33).wrapping_add(u32::from(b))
    });
    let buckets = u32_at(read, table)?;
    let first = u32_at(read, table + 4)?;
    let bloom_words = u32_at(read, table + 8)?;
    if buckets == 0 {
        return None;
    }
    let bucket_table = table + 16 + u64::from(bloom_words) * 8;
    let chains = bucket_table + u64::from(buckets) * 4;
    let mut index = u32_at(read, bucket_table + u64::from(wanted % buckets) * 4)?;
    loop {
        let chained = u32_at(read, chains + u64::from(index.checked_sub(first)?) * 4)?;
        if chained | 1 == wanted | 1 {
            let entry = symbols + u64::from(index) * SYM_SIZE;
            let mut found = vec![0; name.len() + 1];
            let named = read(strings + u64::from(u32_at(read, entry)?), &mut found)
                && found.split_last() == Some((&0, name));
            // Bytes 6 and 7 are the section index: 0 is a symbol this library only imports.
            if named && u32_at(read, entry + 4)? >> 16 != 0 {
                return u64_at(read, entry + 8).filter(|&at| at != 0);
            }
        }
        // The last symbol of a bucket has the low bit of its hash set.
        if chained & 1 != 0 {
            return None;
        }
        index = index.checked_add(1)?;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Protection {
    pub read: bool,
    pub write: bool,
    pub exec: bool,
}

/// The protection of the mapping that holds `addr`, from the text of `/proc/self/maps`.
pub fn protection(maps: &str, addr: usize) -> Option<Protection> {
    maps.lines().find_map(|line| {
        let mut fields = line.split_ascii_whitespace();
        let (start, end) = fields.next()?.split_once('-')?;
        let start = usize::from_str_radix(start, 16).ok()?;
        let end = usize::from_str_radix(end, 16).ok()?;
        let perms = fields.next()?;
        (start..end).contains(&addr).then(|| Protection {
            read: perms.contains('r'),
            write: perms.contains('w'),
            exec: perms.contains('x'),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A library in miniature: `import` (undefined) outside the hash table, then `one` and
    /// `two` in one bucket.
    fn library() -> Vec<u8> {
        let mut lib = vec![0u8; 0x400];
        let mut put = |at: usize, bytes: &[u8]| lib[at..at + bytes.len()].copy_from_slice(bytes);
        for (i, (tag, value)) in [
            (DT_STRTAB, 0x100u64),
            (DT_SYMTAB, 0x200),
            (DT_GNU_HASH, 0x300),
            (DT_NULL, 0),
        ]
        .into_iter()
        .enumerate()
        {
            put(i * 16, &tag.to_le_bytes());
            put(i * 16 + 8, &value.to_le_bytes());
        }
        put(0x100, b"\0import\0one\0two\0");
        for (i, (name, section, value)) in [
            (0u32, 0u16, 0u64),
            (1, 0, 0),
            (8, 9, 0x1110),
            (12, 9, 0x2220),
        ]
        .into_iter()
        .enumerate()
        {
            put(0x200 + i * 24, &name.to_le_bytes());
            put(0x200 + i * 24 + 6, &section.to_le_bytes());
            put(0x200 + i * 24 + 8, &value.to_le_bytes());
        }
        let hash = |name: &[u8]| {
            name.iter().fold(5381u32, |h, &b| {
                h.wrapping_mul(33).wrapping_add(u32::from(b))
            })
        };
        // One bucket, hashed symbols from index 2, one bloom word, then the bucket and chains.
        let words = [1, 2, 1, 0, 0, 0, 2, hash(b"one") & !1, hash(b"two") | 1];
        for (i, w) in words.into_iter().enumerate() {
            put(0x300 + i * 4, &w.to_le_bytes());
        }
        lib
    }

    fn find(lib: &[u8], name: &[u8]) -> Option<u64> {
        symbol(0, name, &|at, out| {
            let at = at as usize;
            let Some(from) = lib.get(at..at + out.len()) else {
                return false;
            };
            out.copy_from_slice(from);
            true
        })
    }

    #[test]
    fn exports_are_found_by_name() {
        let lib = library();
        assert_eq!(find(&lib, b"one"), Some(0x1110));
        assert_eq!(find(&lib, b"two"), Some(0x2220));
        assert_eq!(find(&lib, b"import"), None);
        assert_eq!(find(&lib, b"on"), None);
        assert_eq!(find(&lib, b"three"), None);
    }

    #[test]
    fn a_library_cut_short_is_a_miss() {
        let lib = library();
        for len in [0, 0x20, 0x150, 0x210, 0x310, 0x318] {
            assert_eq!(find(&lib[..len], b"two"), None, "{len:#x}");
        }
    }

    #[test]
    fn the_mapping_that_holds_the_address_is_read() {
        let maps = "7000-8000 r--p 00000000 fe:00 1 /apex/com.android.art/lib64/libart.so\n\
                    8000-c000 rw-p 00000000 00:00 0\n\
                    c000-d000 r-xp 00000000 fe:00 1 /apex/com.android.art/lib64/libart.so\n";
        let got = |addr| protection(maps, addr).map(|p| (p.read, p.write, p.exec));
        assert_eq!(got(0x7fff), Some((true, false, false)));
        assert_eq!(got(0x8000), Some((true, true, false)));
        assert_eq!(got(0xc010), Some((true, false, true)));
        assert_eq!(got(0xd000), None);
    }
}
