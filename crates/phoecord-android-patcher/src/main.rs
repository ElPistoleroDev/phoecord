//! Phase 5, 5.1.3. `phoecord-android-patcher --loader <libpcl.so> --out <patched.apk> \
//! [--keystore <path>] <arm64-v8a split.apk>`
//!
//! Takes one Discord Android split APK (the `config.arm64_v8a` split, which holds
//! `lib/arm64-v8a/libapp.so`), renames that library's `DT_NEEDED liblog.so` to our own loader's
//! name, adds the loader next to it, drops Discord's own signature (it has to, see
//! `android-facts.md`: the result installs under its own key, never as an update to the Play
//! Store copy), and signs the result with a key of our own, made on first use and never
//! committed.
//!
//! What this does **not** do, because 5.1.3 only needs to prove the loader runs: merge the
//! other splits, touch the access gate, or sign with anything stronger than a plain JAR (v1)
//! signature — `apksigner` and `zipalign` are not installed on this machine. Whether a v1-only,
//! unaligned split installs and starts is for 5.1.4, on a real phone.

mod needed;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use anyhow::{Context, bail, ensure};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// What `libapp.so`'s `DT_NEEDED` is renamed to; same length as `REPLACED` on purpose (see
/// `needed::rename`), and the file name the loader is added under.
const INJECTED: &str = "libpcl.so";
const REPLACED: &str = "liblog.so";
const TARGET_ENTRY: &str = "lib/arm64-v8a/libapp.so";
const KEYSTORE_ALIAS: &str = "phoecord";
/// A local, throwaway password for a key that exists only to let one person sideload their own
/// patched copy of their own app; it protects nothing a stranger could use against them.
const KEYSTORE_PASSWORD: &str = "phoecord-android-trial";

const USAGE: &str = "usage: phoecord-android-patcher --loader <libpcl.so> --out <patched.apk> \
                      [--keystore <path>] <arm64-v8a split.apk>";

struct Args {
    loader: PathBuf,
    out: PathBuf,
    apk: PathBuf,
    keystore: PathBuf,
}

fn main() -> anyhow::Result<()> {
    if let Err(err) = run() {
        eprintln!("error: {err:#}");
        std::process::exit(1);
    }
    Ok(())
}

fn run() -> anyhow::Result<()> {
    let args = parse_args()?;
    let loader_bytes =
        fs::read(&args.loader).with_context(|| format!("reading {}", args.loader.display()))?;
    let apk_bytes =
        fs::read(&args.apk).with_context(|| format!("reading {}", args.apk.display()))?;

    let mut archive = ZipArchive::new(std::io::Cursor::new(apk_bytes.as_slice()))
        .with_context(|| format!("{} isn't a zip", args.apk.display()))?;

    let mut target_index = None;
    for i in 0..archive.len() {
        if archive.by_index_raw(i)?.name()?.into_owned() == TARGET_ENTRY {
            target_index = Some(i);
            break;
        }
    }
    let target_index =
        target_index.with_context(|| format!("{TARGET_ENTRY} not in {}", args.apk.display()))?;

    let mut libapp = Vec::new();
    {
        let mut entry = archive.by_index(target_index)?;
        ensure!(
            entry.compression() == CompressionMethod::Stored,
            "{TARGET_ENTRY} is compressed in this split; expected Discord's usual uncompressed \
          native libraries (extractNativeLibs=false)"
        );
        entry.read_to_end(&mut libapp)?;
    }
    let at = needed::rename(&mut libapp, REPLACED, INJECTED)?;
    println!("renamed DT_NEEDED {REPLACED} -> {INJECTED} at file offset {at} of {TARGET_ENTRY}");

    let mut out_bytes = Vec::new();
    {
        let mut writer = ZipWriter::new(std::io::Cursor::new(&mut out_bytes));
        for i in 0..archive.len() {
            let entry = archive.by_index_raw(i)?;
            let name = entry.name()?.into_owned();
            if name.starts_with("META-INF/") {
                // Discord's own v1/v2 signature: dropped, this APK is signed fresh below.
                continue;
            }
            if name == TARGET_ENTRY {
                writer.start_file(
                    &name,
                    SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
                )?;
                writer.write_all(&libapp)?;
            } else {
                writer.raw_copy_file(entry)?;
            }
        }
        writer.start_file(
            format!("lib/arm64-v8a/{INJECTED}"),
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )?;
        writer.write_all(&loader_bytes)?;
        writer.finish()?;
    }

    fs::write(&args.out, &out_bytes).with_context(|| format!("writing {}", args.out.display()))?;
    sign(&args.out, &args.keystore)?;
    println!("wrote {}", args.out.display());
    println!(
        "signed with {}; install with `adb install {}` after uninstalling the Play Store Discord \
       (a different key, so it can't update over it)",
        args.keystore.display(),
        args.out.display()
    );
    Ok(())
}

fn parse_args() -> anyhow::Result<Args> {
    let mut loader = None;
    let mut out = None;
    let mut apk = None;
    let mut keystore = None;
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--loader") => loader = Some(PathBuf::from(args.next().context(USAGE)?)),
            Some("--out") => out = Some(PathBuf::from(args.next().context(USAGE)?)),
            Some("--keystore") => keystore = Some(PathBuf::from(args.next().context(USAGE)?)),
            Some(flag) if flag.starts_with("--") => bail!("unknown flag {flag}\n{USAGE}"),
            _ => apk = Some(PathBuf::from(arg)),
        }
    }
    Ok(Args {
        loader: loader.context(USAGE)?,
        out: out.context(USAGE)?,
        apk: apk.context(USAGE)?,
        keystore: keystore.map(Ok).unwrap_or_else(default_keystore)?,
    })
}

/// `~/.local/share/phoecord/android-signing.jks` (or the platform's equivalent): next to other
/// local app data, never inside the repository, because a signing key is not something to
/// commit even when it is this disposable.
fn default_keystore() -> anyhow::Result<PathBuf> {
    Ok(dirs::data_local_dir()
        .context("no local data directory on this platform; pass --keystore")?
        .join("phoecord")
        .join("android-signing.jks"))
}

fn sign(apk: &Path, keystore: &Path) -> anyhow::Result<()> {
    ensure_keystore(keystore)?;
    let status = Command::new("jarsigner")
        .arg("-keystore")
        .arg(keystore)
        .args([
            "-storepass",
            KEYSTORE_PASSWORD,
            "-sigalg",
            "SHA256withRSA",
            "-digestalg",
            "SHA-256",
        ])
        .arg(apk)
        .arg(KEYSTORE_ALIAS)
        .status()
        .context("running jarsigner (needs a JDK's bin on PATH)")?;
    ensure!(
        status.success(),
        "jarsigner failed signing {}",
        apk.display()
    );
    Ok(())
}

fn ensure_keystore(keystore: &Path) -> anyhow::Result<()> {
    if keystore.exists() {
        return Ok(());
    }
    if let Some(dir) = keystore.parent() {
        fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
    }
    let status = Command::new("keytool")
        .arg("-genkeypair")
        .arg("-keystore")
        .arg(keystore)
        .args([
            "-storepass",
            KEYSTORE_PASSWORD,
            "-keypass",
            KEYSTORE_PASSWORD,
            "-alias",
            KEYSTORE_ALIAS,
            "-keyalg",
            "RSA",
            "-keysize",
            "2048",
            "-validity",
            "10000",
            "-dname",
            "CN=PhoeCord Android trial, OU=Phase 5, O=PhoeCord",
        ])
        .status()
        .context("running keytool (needs a JDK's bin on PATH)")?;
    ensure!(
        status.success(),
        "keytool failed making {}",
        keystore.display()
    );
    println!(
        "made a new signing key at {} (local only; never committed, never shared)",
        keystore.display()
    );
    Ok(())
}
