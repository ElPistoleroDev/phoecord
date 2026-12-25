//! Phase 5, 5.1.3. `phoecord-android-patcher --loader <libpcl.so> --out <folder> \
//! [--keystore <path>] <base.apk> <split.apk>...`
//!
//! Takes all the APKs of one installed Discord for Android: `base.apk` and its splits. In the
//! one that holds `lib/arm64-v8a/libapp.so` (`config.arm64_v8a`) it renames that library's
//! `DT_NEEDED liblog.so` to our own loader's name and adds the loader next to it. Every APK then
//! loses Discord's own signature (it has to, see `android-facts.md`: the result installs under
//! its own key, never as an update to the Play Store copy), is aligned with `zipalign` and signed
//! with `apksigner`. All of them get the same key, because Android refuses a split app whose
//! APKs are signed differently; it is made on first use and never committed.
//!
//! The results are built in a folder of their own inside `--out` and moved out of it only when
//! every one of them is signed and checked.
//!
//! What this does **not** do: merge the splits into one APK, touch the access gate, or install
//! anything. Whether the result installs and starts is for 5.1.4, on a real phone.

mod apk;
mod cli;
mod needed;
mod sdk;
mod sign;

use std::path::{Path, PathBuf};
use std::{env, fs, process};

use anyhow::Context;

/// What `libapp.so`'s `DT_NEEDED` is renamed to; same length as `REPLACED` on purpose (see
/// `needed::rename`), and the file name the loader is added under.
const INJECTED: &str = "libpcl.so";
const REPLACED: &str = "liblog.so";
const TARGET_ENTRY: &str = "lib/arm64-v8a/libapp.so";

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err:#}");
        process::exit(1);
    }
}

fn run() -> anyhow::Result<()> {
    let args = cli::Args::parse(env::args_os().skip(1))?;
    let keystore = match args.keystore {
        Some(path) => path,
        None => sign::default_keystore()?,
    };

    // Everything that can be wrong with the inputs is found before anything is written.
    let names = cli::file_names(&args.apks)?;
    let outputs: Vec<PathBuf> = names.iter().map(|name| args.out.join(name)).collect();
    let mut inputs: Vec<&Path> = args.apks.iter().map(PathBuf::as_path).collect();
    inputs.extend([args.loader.as_path(), keystore.as_path()]);
    cli::refuse_overwrite(&outputs, &inputs)?;
    let loader =
        fs::read(&args.loader).with_context(|| format!("reading {}", args.loader.display()))?;
    let holds = args
        .apks
        .iter()
        .map(|path| apk::has_entry(path, TARGET_ENTRY))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let target = cli::only_target(&args.apks, &holds, TARGET_ENTRY)?;

    let mut libapp = apk::read_stored(&args.apks[target], TARGET_ENTRY)?;
    let at = needed::rename(&mut libapp, REPLACED, INJECTED)?;
    println!("renamed DT_NEEDED {REPLACED} -> {INJECTED} at file offset {at} of {TARGET_ENTRY}");
    let added = format!("lib/arm64-v8a/{INJECTED}");
    let patch = apk::Patch {
        entry: TARGET_ENTRY,
        bytes: &libapp,
        added: &added,
        added_bytes: &loader,
    };

    let tools = sdk::Tools::find()?;
    let signer = sign::Signer::new(&tools, &keystore)?;
    let work = WorkDir::new(&args.out)?;
    // Apart from the two files made beside it, so that an input may have any name.
    let signed = work.0.join("signed");
    fs::create_dir(&signed)?;
    for (i, (from, name)) in args.apks.iter().zip(&names).enumerate() {
        let unsigned = work.0.join("unsigned");
        let aligned = work.0.join("aligned");
        apk::rebuild(from, &unsigned, (i == target).then_some(&patch))?;
        signer
            .align_and_sign(&unsigned, &aligned, &signed.join(name))
            .with_context(|| format!("signing {}", name.display()))?;
        println!("aligned and signed {}", name.display());
    }

    // The results of an earlier run go first: if a move fails, the set is short, never mixed.
    for output in &outputs {
        if output.exists() {
            fs::remove_file(output).with_context(|| format!("replacing {}", output.display()))?;
        }
    }
    for (name, output) in names.iter().zip(&outputs) {
        fs::rename(signed.join(name), output)
            .with_context(|| format!("writing {}", output.display()))?;
    }

    println!("signed with {}", keystore.display());
    println!(
        "uninstall the Play Store Discord first (another key can't update over it), then install \
         all of them at once:\n{}",
        cli::install_command(&outputs)
    );
    Ok(())
}

/// A folder for unfinished files inside `--out`, so that moving them out is a rename on one
/// disk; removed with whatever is left in it, also when a step fails.
struct WorkDir(PathBuf);

impl WorkDir {
    fn new(out: &Path) -> anyhow::Result<Self> {
        fs::create_dir_all(out).with_context(|| format!("making {}", out.display()))?;
        let dir = out.join(format!(".unfinished-{}", process::id()));
        fs::create_dir(&dir).with_context(|| format!("making {}", dir.display()))?;
        Ok(Self(dir))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_dir_all(&self.0) {
            eprintln!("warning: could not remove {}: {err}", self.0.display());
        }
    }
}
