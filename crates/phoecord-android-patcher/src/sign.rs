//! Aligns and signs an APK: `zipalign`, then `apksigner`. The order matters, because a v2
//! signature covers the whole file and moving an entry afterwards breaks it.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, ensure};

use crate::sdk::Tools;

const KEYSTORE_ALIAS: &str = "phoecord";
/// A local, throwaway password for a key that exists only to let one person sideload their own
/// patched copy of their own app; it protects nothing a stranger could use against them.
const KEYSTORE_PASSWORD: &str = "phoecord-android-trial";

/// Android 9, the oldest version Phase 5 supports.
const MIN_SDK: &str = "28";

pub struct Signer<'a> {
    tools: &'a Tools,
    keystore: &'a Path,
    page_flags: &'static [&'static str],
}

impl<'a> Signer<'a> {
    pub fn new(tools: &'a Tools, keystore: &'a Path) -> anyhow::Result<Self> {
        // Called with no arguments it prints its usage and fails, so the exit code says nothing.
        let output = Command::new(&tools.zipalign)
            .output()
            .with_context(|| format!("running {}", tools.zipalign.display()))?;
        let usage = [output.stdout, output.stderr].concat();
        let page_flags = page_flags(&String::from_utf8_lossy(&usage));
        if page_flags == PAGE_4K {
            eprintln!(
                "warning: {} can't align to 16 KB pages (build-tools 35 or newer can); the result \
                 only suits phones with 4 KB pages",
                tools.zipalign.display()
            );
        }
        ensure_keystore(keystore)?;
        Ok(Self {
            tools,
            keystore,
            page_flags,
        })
    }

    /// Writes `unsigned`, aligned, to `aligned`, and that one, signed, to `signed`; then checks
    /// the result.
    pub fn align_and_sign(
        &self,
        unsigned: &Path,
        aligned: &Path,
        signed: &Path,
    ) -> anyhow::Result<()> {
        run(Command::new(&self.tools.zipalign)
            .arg("-f")
            .args(self.page_flags)
            .arg("4")
            .args([unsigned, aligned]))?;

        // Only v2. Android 9 and later all verify it, and never look at v1 when it is there, so
        // v1 would only add files to META-INF. What v3 adds is replacing the key later, which a
        // key made for one person's own copy does not need.
        run(Command::new(&self.tools.apksigner)
            .arg("sign")
            .arg("--ks")
            .arg(self.keystore)
            .args(["--ks-key-alias", KEYSTORE_ALIAS])
            .args(["--ks-pass", &format!("pass:{KEYSTORE_PASSWORD}")])
            .args(["--min-sdk-version", MIN_SDK])
            .args(["--v1-signing-enabled", "false"])
            .args(["--v2-signing-enabled", "true"])
            .args(["--v3-signing-enabled", "false"])
            .args(["--v4-signing-enabled", "false"])
            .arg("--out")
            .args([signed, aligned]))?;

        // apksigner lays the entries out again while signing, and an old one knows only 4 KB
        // pages, so the alignment is checked on the signed file.
        run(Command::new(&self.tools.zipalign)
            .arg("-c")
            .args(self.page_flags)
            .arg("4")
            .arg(signed))
        .context("the signed APK is not aligned; is apksigner older than zipalign?")?;
        run(Command::new(&self.tools.apksigner)
            .args(["verify", "--min-sdk-version", MIN_SDK])
            .arg(signed))
    }
}

const PAGE_16K: &[&str] = &["-P", "16"];
const PAGE_4K: &[&str] = &["-p"];

/// The page alignment of uncompressed libraries, which Android maps straight from the APK:
/// 16 KB, as Discord ships them, or 4 KB from a `zipalign` whose usage text has no `-P`.
fn page_flags(usage: &str) -> &'static [&'static str] {
    if usage.contains("-P <") {
        PAGE_16K
    } else {
        PAGE_4K
    }
}

/// Runs a tool quietly; what it printed is shown only if it failed.
fn run(command: &mut Command) -> anyhow::Result<()> {
    // Named by its program alone: the arguments hold the keystore password.
    let program = PathBuf::from(command.get_program());
    let name = program
        .file_name()
        .unwrap_or(OsStr::new("tool"))
        .to_string_lossy()
        .into_owned();
    let output = command
        .output()
        .with_context(|| format!("running {}", program.display()))?;
    ensure!(
        output.status.success(),
        "{name} failed ({}): {}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

/// `~/.local/share/phoecord/android-signing.jks` (or the platform's equivalent): next to other
/// local app data, never inside the repository, because a signing key is not something to
/// commit even when it is this disposable.
pub fn default_keystore() -> anyhow::Result<PathBuf> {
    Ok(dirs::data_local_dir()
        .context("no local data directory on this platform; pass --keystore")?
        .join("phoecord")
        .join("android-signing.jks"))
}

/// Makes the signing key on first use; the same one signs every run after that.
fn ensure_keystore(keystore: &Path) -> anyhow::Result<()> {
    if keystore.exists() {
        return Ok(());
    }
    if let Some(dir) = keystore.parent() {
        fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
    }
    run(Command::new("keytool")
        .arg("-genkeypair")
        .arg("-keystore")
        .arg(keystore)
        .args(["-storepass", KEYSTORE_PASSWORD])
        .args(["-keypass", KEYSTORE_PASSWORD])
        .args(["-alias", KEYSTORE_ALIAS])
        .args(["-keyalg", "RSA", "-keysize", "2048"])
        .args(["-validity", "10000"])
        .args([
            "-dname",
            "CN=PhoeCord Android trial, OU=Phase 5, O=PhoeCord",
        ]))
    .context("making a signing key (needs a JDK's bin on PATH)")?;
    println!(
        "made a new signing key at {} (local only; never committed, never shared)",
        keystore.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_alignment_follows_the_usage_text() {
        let new = "Usage: zipalign [-f] [-p] [-P <pagesize_kb>] [-v] [-z] <align> in out";
        let old = "Usage: zipalign [-f] [-p] [-v] [-z] <align> infile.zip outfile.zip";
        assert_eq!(page_flags(new), PAGE_16K);
        assert_eq!(page_flags(old), PAGE_4K);
    }

    #[test]
    fn an_existing_keystore_is_left_alone() {
        let path = std::env::temp_dir().join(format!("phoecord-ks-{}.jks", std::process::id()));
        fs::write(&path, "a key").unwrap();
        ensure_keystore(&path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"a key");
        fs::remove_file(&path).unwrap();
    }
}
