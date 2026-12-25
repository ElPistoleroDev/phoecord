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
//! other splits or touch the access gate. Whether the result installs and starts is for 5.1.4,
//! on a real phone.

mod apk;
mod needed;
mod sdk;
mod sign;

use std::path::PathBuf;
use std::{env, fs};

use anyhow::{Context, bail, ensure};

/// What `libapp.so`'s `DT_NEEDED` is renamed to; same length as `REPLACED` on purpose (see
/// `needed::rename`), and the file name the loader is added under.
const INJECTED: &str = "libpcl.so";
const REPLACED: &str = "liblog.so";
const TARGET_ENTRY: &str = "lib/arm64-v8a/libapp.so";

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

    ensure!(
        apk::has_entry(&args.apk, TARGET_ENTRY)?,
        "{TARGET_ENTRY} not in {}",
        args.apk.display()
    );
    let mut libapp = apk::read_stored(&args.apk, TARGET_ENTRY)?;
    let at = needed::rename(&mut libapp, REPLACED, INJECTED)?;
    println!("renamed DT_NEEDED {REPLACED} -> {INJECTED} at file offset {at} of {TARGET_ENTRY}");

    let unsigned = args.out.with_extension("unsigned");
    let aligned = args.out.with_extension("aligned");
    apk::rebuild(
        &args.apk,
        &unsigned,
        Some(&apk::Patch {
            entry: TARGET_ENTRY,
            bytes: &libapp,
            added: &format!("lib/arm64-v8a/{INJECTED}"),
            added_bytes: &loader_bytes,
        }),
    )?;
    let tools = sdk::Tools::find()?;
    sign::Signer::new(&tools, &args.keystore)?.align_and_sign(&unsigned, &aligned, &args.out)?;
    fs::remove_file(&unsigned)?;
    fs::remove_file(&aligned)?;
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
