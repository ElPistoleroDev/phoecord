//! Reading and rebuilding an APK as a zip file. A compressed entry is copied raw, the way Discord
//! shipped it; a stored one is written anew where Android wants it: libraries on 16 KB pages,
//! which it maps straight from the APK, everything else on 4 bytes.
//!
//! The input is not trusted. Nothing of it becomes a path on this computer, and what could make
//! two readers see different files (a name that is there twice, entries that overlap) is refused.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;

use anyhow::{Context, bail, ensure};
use object::Endianness;
use object::elf::{EM_AARCH64, FileHeader64};
use object::read::elf::FileHeader as _;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{ADDED_ENTRY, TARGET_ENTRY};

pub(crate) const MANIFEST: &str = "AndroidManifest.xml";
pub(crate) const PACKAGE: &str = "com.discord";
/// Discord's own is well under 1 MB.
const MAX_MANIFEST: u64 = 16 << 20;
/// `libapp.so` is about 100 MB.
const MAX_LIBRARY: u64 = 1 << 30;

/// What goes into the one APK that holds the target library.
pub struct Patch<'a> {
    /// The entry whose bytes are replaced.
    pub entry: &'a str,
    pub bytes: &'a [u8],
    /// The entry added at the end, and its bytes.
    pub added: &'a str,
    pub added_bytes: &'a [u8],
}

pub(crate) type Archive = ZipArchive<BufReader<File>>;

pub(crate) fn open(apk: &Path) -> anyhow::Result<Archive> {
    let file = File::open(apk).with_context(|| format!("opening {}", apk.display()))?;
    ZipArchive::new(BufReader::new(file)).context("not an APK (not a zip file, or a damaged one)")
}

/// The loader has to be a 64-bit ARM library, or Discord would not start with it.
pub fn check_loader(loader: &[u8]) -> anyhow::Result<()> {
    let machine = FileHeader64::<Endianness>::parse(loader)
        .ok()
        .and_then(|header| Some(header.e_machine(header.endian().ok()?)));
    ensure!(
        machine == Some(EM_AARCH64),
        "the loader is not a 64-bit ARM library; it should be libpcl.so built for Android"
    );
    Ok(())
}

/// Whether this APK, which has to be one of Discord's and not patched yet, holds the library to
/// patch.
pub fn check(apk: &Path) -> anyhow::Result<bool> {
    let mut archive = open(apk)?;
    check_entries(&mut archive)?;
    ensure!(
        names_package(&manifest(&mut archive)?, PACKAGE),
        "not an APK of Discord ({PACKAGE})"
    );
    ensure!(
        archive.index_for_name(ADDED_ENTRY).is_none(),
        "already patched with PhoeCord; take the APKs of the original Discord"
    );
    Ok(archive.index_for_name(TARGET_ENTRY).is_some())
}

/// Refuses an APK that two readers could see differently, or with names that lead out of it.
pub(crate) fn check_entries(archive: &mut Archive) -> anyhow::Result<()> {
    ensure!(
        !archive.has_duplicate_names() && !archive.has_overlapping_entries()?,
        "a damaged APK: its entries repeat or overlap"
    );
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i)?;
        let name = entry.name().context("an entry's name can't be read")?;
        ensure!(
            entry.enclosed_name().is_some() && !name.contains('\\'),
            "an entry has a name no APK should have: {name:?}"
        );
        ensure!(!entry.encrypted(), "{name:?} is encrypted");
    }
    Ok(())
}

/// The bytes of the binary manifest.
pub(crate) fn manifest(archive: &mut Archive) -> anyhow::Result<Vec<u8>> {
    let Some(manifest) = archive.index_for_name(MANIFEST) else {
        bail!("not an APK: it has no {MANIFEST}");
    };
    let mut bytes = Vec::new();
    archive
        .by_index(manifest)?
        .take(MAX_MANIFEST)
        .read_to_end(&mut bytes)
        .with_context(|| format!("reading {MANIFEST}"))?;
    Ok(bytes)
}

/// Whether a binary manifest has this string among its own: they are all in one pool, each with
/// its length before it and a zero after it, in UTF-8 or UTF-16. A split names the package too.
fn names_package(manifest: &[u8], package: &str) -> bool {
    let length = package.len() as u8;
    let utf8 = [&[length, length], package.as_bytes(), &[0]].concat();
    let utf16: Vec<u8> = [u16::from(length)]
        .into_iter()
        .chain(package.encode_utf16())
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    [utf8, utf16]
        .iter()
        .any(|wanted| manifest.windows(wanted.len()).any(|part| part == wanted))
}

/// The bytes of an entry that has to be stored uncompressed.
pub fn read_stored(apk: &Path, entry: &str) -> anyhow::Result<Vec<u8>> {
    let mut archive = open(apk)?;
    let index = archive
        .index_for_name(entry)
        .with_context(|| format!("{entry} not in {}", apk.display()))?;
    let mut found = archive.by_index(index)?;
    ensure!(
        found.compression() == CompressionMethod::Stored,
        "{entry} is compressed in {}; expected Discord's usual uncompressed native libraries \
         (extractNativeLibs=false)",
        apk.display()
    );
    ensure!(found.size() <= MAX_LIBRARY, "{entry} is too large");
    let mut bytes = Vec::new();
    found
        .read_to_end(&mut bytes)
        .with_context(|| format!("reading {entry} from {}", apk.display()))?;
    Ok(bytes)
}

/// Where a stored entry's bytes have to start: a multiple of this.
fn alignment(name: &str) -> u16 {
    if name.ends_with(".so") { 16 * 1024 } else { 4 }
}

/// Copies `from` to `to` without the old signature, applying `patch` on the way if there is one.
/// The result is aligned but not signed yet. Folders, which an APK does not need, are left out.
pub fn rebuild(from: &Path, to: &Path, patch: Option<&Patch<'_>>) -> anyhow::Result<()> {
    let mut archive = open(from)?;
    let file = File::create_new(to).with_context(|| format!("writing {}", to.display()))?;
    let mut writer = ZipWriter::new(BufWriter::new(file));
    let new = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let aligned =
        |options: SimpleFileOptions, name: &str| options.with_android_alignment(alignment(name));
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i)?;
        let name = entry.name()?.into_owned();
        if entry.is_dir() || is_signature_file(&name) {
            continue;
        }
        if let Some(patch) = patch.filter(|patch| patch.entry == name) {
            writer.start_file(&name, aligned(new, &name))?;
            writer.write_all(patch.bytes)?;
        } else if entry.compression() == CompressionMethod::Stored {
            let options = aligned(entry.options(), &name);
            drop(entry);
            writer.start_file(&name, options)?;
            // Not raw, so that its checksum is checked.
            io::copy(&mut archive.by_index(i)?, &mut writer)
                .with_context(|| format!("copying {name}"))?;
        } else {
            writer.raw_copy_file(entry)?;
        }
    }
    if let Some(patch) = patch {
        writer.start_file(patch.added, aligned(new, patch.added))?;
        writer.write_all(patch.added_bytes)?;
    }
    writer.finish()?.flush()?;
    Ok(())
}

/// Checks a finished APK, whoever signed it: an old `apksigner` lays the entries out again and
/// knows only 4 KB pages.
pub fn check_alignment(apk: &Path) -> anyhow::Result<()> {
    let mut archive = open(apk)?;
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        if entry.compression() != CompressionMethod::Stored {
            continue;
        }
        let name = entry.name()?;
        let start = entry.data_start().context("an entry without a place")?;
        ensure!(
            start % u64::from(alignment(&name)) == 0,
            "{name} is not aligned in the signed APK"
        );
    }
    Ok(())
}

/// Whether an entry belongs to an old signature: a JAR (v1) one, or the Play Store's
/// `stamp-cert-sha256`. In `META-INF/` only files directly in it count: the rest of that folder
/// is the app's own, and `base.apk` has `META-INF/services/` there, which `ServiceLoader` reads
/// at run time. A v2 or v3 signature is not an entry at all; it sits between the entries and the
/// central directory and is lost when the zip is rebuilt.
fn is_signature_file(entry: &str) -> bool {
    if entry == "stamp-cert-sha256" {
        return true;
    }
    let upper = entry.to_ascii_uppercase();
    let Some(name) = upper.strip_prefix("META-INF/") else {
        return false;
    };
    !name.contains('/')
        && (name == "MANIFEST.MF"
            || [".SF", ".RSA", ".DSA", ".EC"]
                .iter()
                .any(|ext| name.ends_with(ext)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_files_are_recognised() {
        for name in [
            "META-INF/MANIFEST.MF",
            "META-INF/BNDLTOOL.SF",
            "META-INF/BNDLTOOL.RSA",
            "META-INF/CERT.DSA",
            "META-INF/CERT.EC",
            "meta-inf/cert.rsa",
            "stamp-cert-sha256",
        ] {
            assert!(is_signature_file(name), "{name}");
        }
    }

    #[test]
    fn the_rest_of_meta_inf_stays() {
        for name in [
            "META-INF/services/b60.c",
            "META-INF/services/some.RSA",
            "META-INF/androidx.core_core.version",
            "META-INF/kotlin_release.kotlin_module",
            "META-INF/com/android/build/gradle/app-metadata.properties",
            "assets/META-INF/MANIFEST.MF",
            "MANIFEST.MF",
            "res/raw/cert.rsa",
            "assets/stamp-cert-sha256",
        ] {
            assert!(!is_signature_file(name), "{name}");
        }
    }

    #[test]
    fn the_package_is_the_whole_string() {
        let utf16 = |text: &str| -> Vec<u8> {
            [text.len() as u16]
                .into_iter()
                .chain(text.encode_utf16())
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect()
        };
        assert!(names_package(b"..\x0b\x0bcom.discord\0..", PACKAGE));
        assert!(names_package(&utf16("com.discord"), PACKAGE));
        assert!(!names_package(&utf16("com.discord.other"), PACKAGE));
        assert!(!names_package(b"\x11\x11com.discord.other\0", PACKAGE));
        assert!(!names_package(b"", PACKAGE));
    }
}
