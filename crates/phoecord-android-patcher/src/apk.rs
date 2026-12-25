//! Reading and rebuilding an APK as a zip file. Every entry is copied raw, still compressed the
//! way Discord shipped it; only the patched library and the added loader are written anew.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use anyhow::{Context, ensure};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// What goes into the one APK that holds the target library.
pub struct Patch<'a> {
    /// The entry whose bytes are replaced.
    pub entry: &'a str,
    pub bytes: &'a [u8],
    /// The entry added at the end, and its bytes.
    pub added: &'a str,
    pub added_bytes: &'a [u8],
}

fn open(apk: &Path) -> anyhow::Result<ZipArchive<BufReader<File>>> {
    let file = File::open(apk).with_context(|| format!("opening {}", apk.display()))?;
    ZipArchive::new(BufReader::new(file)).with_context(|| format!("{} isn't a zip", apk.display()))
}

pub fn has_entry(apk: &Path, entry: &str) -> anyhow::Result<bool> {
    Ok(open(apk)?.index_for_name(entry).is_some())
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
    let mut bytes = Vec::new();
    found.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Copies `from` to `to` without the old signature, applying `patch` on the way if there is one.
/// The result is neither aligned nor signed yet.
pub fn rebuild(from: &Path, to: &Path, patch: Option<&Patch<'_>>) -> anyhow::Result<()> {
    let mut archive = open(from)?;
    let file = File::create(to).with_context(|| format!("writing {}", to.display()))?;
    let mut writer = ZipWriter::new(BufWriter::new(file));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i)?;
        let name = entry.name()?.into_owned();
        if is_signature_file(&name) {
            continue;
        }
        match patch {
            Some(patch) if patch.entry == name => {
                writer.start_file(&name, stored)?;
                writer.write_all(patch.bytes)?;
            }
            _ => writer.raw_copy_file(entry)?,
        }
    }
    if let Some(patch) = patch {
        writer.start_file(patch.added, stored)?;
        writer.write_all(patch.added_bytes)?;
    }
    writer.finish()?.flush()?;
    Ok(())
}

/// Whether an entry belongs to a JAR (v1) signature. Only files directly in `META-INF/` count:
/// the rest of that folder is the app's own, and `base.apk` has `META-INF/services/` there,
/// which `ServiceLoader` reads at run time. A v2 or v3 signature is not an entry at all; it sits
/// between the entries and the central directory and is lost when the zip is rebuilt. The Play
/// Store's `stamp-cert-sha256` is left to `apksigner`, which drops it.
fn is_signature_file(entry: &str) -> bool {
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
        ] {
            assert!(!is_signature_file(name), "{name}");
        }
    }

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let mut writer = ZipWriter::new(File::create(path).unwrap());
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, bytes) in entries {
            writer.start_file(*name, stored).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn rebuild_patches_adds_and_drops_only_the_signature() {
        let dir = std::env::temp_dir().join(format!("phoecord-patcher-apk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (from, to) = (dir.join("in.apk"), dir.join("out.apk"));
        write_zip(
            &from,
            &[
                ("lib/app.so", b"old"),
                ("META-INF/MANIFEST.MF", b"signed"),
                ("META-INF/services/x", b"impl"),
            ],
        );
        rebuild(
            &from,
            &to,
            Some(&Patch {
                entry: "lib/app.so",
                bytes: b"new",
                added: "lib/pcl.so",
                added_bytes: b"loader",
            }),
        )
        .unwrap();

        assert!(!has_entry(&to, "META-INF/MANIFEST.MF").unwrap());
        assert_eq!(read_stored(&to, "lib/app.so").unwrap(), b"new");
        assert_eq!(read_stored(&to, "META-INF/services/x").unwrap(), b"impl");
        assert_eq!(read_stored(&to, "lib/pcl.so").unwrap(), b"loader");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
