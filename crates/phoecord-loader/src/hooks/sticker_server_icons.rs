//! StickerServerIcons: the sticker picker's server icons, which Discord 2.0.102170 leaves empty.
//!
//! The cause is the client's own. The function that fills the picker's categories turns each
//! server's icon hash into the icon's address and keeps the address in the category's icon field.
//! The picker's view takes that field for the hash and builds an address from it once more, so it
//! asks for `https://cdn…/icons/<id>/https://cdn…/icons/<id>/<hash>.webp?size=48.webp?size=32`,
//! which is no picture: the column on the left and the headings over a server's stickers stay
//! empty. The emoji picker's categories keep the hash, so its icons draw. Read statically on
//! Windows 2.0.102170; Canary 2.0.102213 draws the field as an address and is right.
//!
//! The one function every server icon's address comes from (`picture_url_guild_icon`) is
//! detoured. A "hash" that is an address is narrowed to the hash inside it, a part of the same
//! bytes, and the client builds the address it meant to, at the size it asked for. A real hash
//! has no `/`, so on a build that is right the detour changes nothing.
//!
//! On Windows the detour is the picture URL hook's ([`super::cdn`]), which AlwaysAnimate shares;
//! Linux has no such hook, so it has its own here.
//!
//! `[plugins.sticker_server_icons]`, off by default, read once when the loader starts.

use super::abi::Memory;
use std::ops::Range;

/// The plugin's table in `config.toml`.
pub const ID: &str = phoecord_plugins::sticker_server_icons::PLUGIN_ID;

/// The longest hash the client has (`a_` and 32 hex digits); anything up to it is no address and
/// is not read.
const HASH_MAX: usize = 34;
/// The longest address read.
const ADDRESS_MAX: usize = 512;

/// `(out, media_config, guild_id, hash_ptr, hash_len, options, lossless) -> out`.
pub type GuildIconFn = unsafe extern "C-unwind" fn(
    *mut usize,
    *const u8,
    u64,
    *const u8,
    usize,
    *const u8,
    u8,
) -> *mut usize;

/// Where the hash is in `address`, a server icon's address
/// (`https://…/icons/<id>/<hash>.<ext>?size=…`), or `None` when it is no such address.
pub fn hash_in(address: &[u8]) -> Option<Range<usize>> {
    if !address.starts_with(b"https://") {
        return None;
    }
    let path = address
        .iter()
        .position(|&b| b == b'?')
        .unwrap_or(address.len());
    let start = address[..path].iter().rposition(|&b| b == b'/')? + 1;
    let len = address[start..path].iter().position(|&b| b == b'.')?;
    let hash = &address[start..start + len];
    let digits = hash.strip_prefix(b"a_").unwrap_or(hash);
    (!digits.is_empty() && len <= HASH_MAX && digits.iter().all(u8::is_ascii_hexdigit))
        .then_some(start..start + len)
}

/// The hash inside the `len` bytes at `ptr` when they are an icon's address, as an address and a
/// length in the same bytes; `None` leaves the client's arguments alone.
pub fn narrowed(mem: &dyn Memory, ptr: usize, len: usize) -> Option<(usize, usize)> {
    if ptr == 0 || len <= HASH_MAX || len > ADDRESS_MAX {
        return None;
    }
    let mut buf = [0u8; ADDRESS_MAX];
    let bytes = &mut buf[..len];
    if !mem.read(ptr, bytes) {
        return None;
    }
    hash_in(bytes).map(|at| (ptr + at.start, at.len()))
}

/// [`narrowed`] on this process's memory, for a detour; the first time it says so in the log.
#[cfg(all(native_hooks, target_arch = "x86_64"))]
pub(super) fn icon_hash(hash: *const u8, len: usize) -> (*const u8, usize) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static SAID: AtomicBool = AtomicBool::new(false);
    let Some((at, len)) = narrowed(&super::ProcessMemory, hash as usize, len) else {
        return (hash, len);
    };
    if !SAID.swap(true, Ordering::Relaxed) {
        crate::log::Logger::from_env().log(&format!(
            "{ID}: the client gave a server icon's address for its hash; the hash is taken out of it"
        ));
    }
    (hash.with_addr(at), len)
}

#[cfg(all(native_hooks, target_arch = "x86_64", any(target_os = "linux", test)))]
pub use install::prepare;

#[cfg(all(native_hooks, target_arch = "x86_64", any(target_os = "linux", test)))]
mod install {
    use super::GuildIconFn;
    use crate::hook::{HookError, HookSet};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C-unwind" fn guild_icon(
        out: *mut usize,
        config: *const u8,
        guild: u64,
        hash: *const u8,
        hash_len: usize,
        options: *const u8,
        lossless: u8,
    ) -> *mut usize {
        let (hash, hash_len) = super::icon_hash(hash, hash_len);
        // SAFETY: the trampoline of the function this detour covers, stored by `prepare` before
        // the hook was installed; the arguments are the client's own, the hash or a part of it.
        unsafe {
            let original: GuildIconFn = std::mem::transmute(ORIGINAL.load(Ordering::Acquire));
            original(out, config, guild, hash, hash_len, options, lossless)
        }
    }

    /// Prepares the detour over the server icon's address builder at `target`.
    ///
    /// # Safety
    /// `target` is the entry of `picture_url_guild_icon`, found by its locator in this image,
    /// with enough relocatable bytes at its start.
    pub unsafe fn prepare(set: &mut HookSet, target: usize) -> Result<(), HookError> {
        // SAFETY: forwarded from the caller's contract; the detour has the function's arguments
        // and passes on every one.
        let hook = unsafe { set.add(target as *const (), guild_icon as GuildIconFn as *const ()) }?;
        ORIGINAL.store(hook.original() as usize, Ordering::Release);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "0123456789abcdef0123456789abcdef";

    fn taken(address: &str) -> Option<&str> {
        hash_in(address.as_bytes()).map(|at| &address[at])
    }

    #[test]
    fn the_hash_is_taken_out_of_an_icon_s_address() {
        for (hash, end) in [
            (HASH.to_owned(), ".webp?size=48"),
            (HASH.to_owned(), ".png?size=96&quality=lossless"),
            (format!("a_{HASH}"), ".gif?size=48"),
            (format!("a_{HASH}"), ".webp?size=48&animated=true"),
            (HASH.to_owned(), ".webp"),
        ] {
            let address = format!("https://cdn.discordapp.com/icons/42/{hash}{end}");
            assert_eq!(taken(&address), Some(hash.as_str()), "{address}");
        }
    }

    #[test]
    fn anything_else_is_left_alone() {
        for other in [
            String::new(),
            HASH.to_owned(),
            format!("a_{HASH}"),
            format!("icons/42/{HASH}.webp"),
            format!("https://cdn.discordapp.com/icons/42/{HASH}"),
            "https://cdn.discordapp.com/icons/42/.webp?size=48".into(),
            "https://cdn.discordapp.com/icons/42/a_.webp?size=48".into(),
            "https://example.org/some-picture.png?size=48".into(),
            format!("https://cdn.discordapp.com/icons/42/{HASH}00000.webp"),
            "https://".into(),
        ] {
            assert_eq!(taken(&other), None, "{other}");
        }
    }

    struct Fake(Vec<u8>);
    impl Memory for Fake {
        fn read(&self, addr: usize, buf: &mut [u8]) -> bool {
            let Some(src) = addr
                .checked_sub(0x1000)
                .and_then(|off| self.0.get(off..off.checked_add(buf.len())?))
            else {
                return false;
            };
            buf.copy_from_slice(src);
            true
        }
    }

    #[test]
    fn the_narrowed_hash_is_a_part_of_the_client_s_bytes() {
        let address = format!("https://cdn.discordapp.com/icons/42/{HASH}.webp?size=48");
        let at = address.find(HASH).unwrap();
        let mem = Fake(address.clone().into_bytes());
        assert_eq!(
            narrowed(&mem, 0x1000, address.len()),
            Some((0x1000 + at, HASH.len()))
        );
        assert_eq!(narrowed(&mem, 0x1000, HASH_MAX), None, "as long as a hash");
        assert_eq!(narrowed(&mem, 0, address.len()), None, "null");
        assert_eq!(
            narrowed(&mem, 0x1000, address.len() + 1),
            None,
            "unreadable"
        );
        assert_eq!(narrowed(&mem, 0x1000, usize::MAX), None, "too long");
    }

    #[cfg(all(native_hooks, target_arch = "x86_64"))]
    #[test]
    fn the_detour_gives_the_original_the_hash_and_every_other_argument() {
        use crate::hook::HookSet;
        use std::hint::black_box;

        /// Writes `[hash_ptr, hash_len, guild + lossless]`.
        #[inline(never)]
        unsafe extern "C-unwind" fn stand_in(
            out: *mut usize,
            _config: *const u8,
            guild: u64,
            hash: *const u8,
            hash_len: usize,
            options: *const u8,
            lossless: u8,
        ) -> *mut usize {
            // SAFETY: the test passes a three-word record.
            unsafe {
                out.write(black_box(hash) as usize);
                out.add(1).write(hash_len);
                out.add(2)
                    .write(guild as usize + options as usize + usize::from(lossless));
            }
            out
        }

        let call = |text: &str| {
            let mut out = [0usize; 3];
            let f = black_box(stand_in as GuildIconFn);
            let null = std::ptr::null();
            // SAFETY: the stand-in only writes the record.
            unsafe {
                f(
                    out.as_mut_ptr(),
                    null,
                    40,
                    text.as_ptr(),
                    text.len(),
                    std::ptr::without_provenance(8),
                    1,
                )
            };
            (out[0] - text.as_ptr() as usize, out[1], out[2])
        };
        let mut set = HookSet::new();
        // SAFETY: the stand-in has the builder's signature.
        unsafe { prepare(&mut set, stand_in as GuildIconFn as usize) }.unwrap();
        set.install_all().unwrap();
        let address = format!("https://cdn.discordapp.com/icons/42/{HASH}.webp?size=48");
        assert_eq!(call(HASH), (0, 32, 49), "a hash passes as it is");
        assert_eq!(call(&address), (address.find(HASH).unwrap(), 32, 49));
        set.uninstall_all().unwrap();
        assert_eq!(call(&address), (0, address.len(), 49));
    }
}
