//! Phase 5, 5.1.3 and 5.4.4: PhoeCord's loader put into the user's own Discord for Android.
//!
//! [`patch`] takes all the APKs of one installed Discord: `base.apk` and its splits. In the one
//! that holds `lib/arm64-v8a/libapp.so` (`config.arm64_v8a`) it renames that library's
//! `DT_NEEDED liblog.so` to our own loader's name and adds the loader next to it. Every APK then
//! loses Discord's own signature (it has to, see `android-facts.md`: the result installs under
//! its own key, never as an update to the Play Store copy), is aligned and is signed. All of them
//! get the same key, because Android refuses a split app whose APKs are signed differently; it is
//! made on first use, stays on this computer and is never committed.
//!
//! Nothing here prints or ends the process: `main.rs` is a thin command line over [`patch`], and
//! the desktop installer can call it the same way. No Android SDK and no Java is needed, except
//! for a keystore in the old format of Java 8, see `key.rs`.
//!
//! The results are built in a folder of their own inside the output folder and moved out of it
//! only when every one of them is signed and checked.
//!
//! [`inspect`] tells what an APK from elsewhere is: whose, which version, which split, and signed by
//! whom.
//!
//! What this does **not** do: merge the splits into one APK, touch the access gate, or install
//! anything.

mod apk;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod inputs;
mod key;
mod manifest;
mod needed;
mod original;
mod sdk;
mod sign;
#[cfg(test)]
mod tests;
mod verify;

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;

pub use key::default_path as default_keystore;
pub use original::{Original, Unfit, inspect};

/// The SHA-256 of the certificate Discord signs its Android app with. Both the APKs of 359.24 from
/// a phone and <https://discord.com/.well-known/assetlinks.json> name it.
///
/// That file names a second one for `com.discord`:
/// `9903caadd39cb40b6a3ecb33c42cb885651dc4a8eaae27cc66569de86bddfc62`. I have never seen an APK
/// signed with it, so it is not taken for Discord's here. An APK with it ends in the same question
/// as any other: Discord may change its certificate one day, and nobody is locked out by that.
pub const DISCORD_CERTIFICATE: &str =
    "3c39d23cf9367849a5c699395647fe0e5bfea5a1f1f40d8c717ddc70f8bfa113";

/// What `libapp.so`'s `DT_NEEDED` is renamed to; same length as `REPLACED` on purpose (see
/// `needed::rename`), and the file name the loader is added under.
const INJECTED: &str = "libpcl.so";
const REPLACED: &str = "liblog.so";
const TARGET_ENTRY: &str = "lib/arm64-v8a/libapp.so";
const ADDED_ENTRY: &str = "lib/arm64-v8a/libpcl.so";

/// What to patch, with what, and where the results go.
#[derive(Debug, Clone, Copy)]
pub struct Job<'a> {
    /// `base.apk` and every split of one installed Discord, as they came from the phone.
    pub apks: &'a [PathBuf],
    /// The bytes of `libpcl.so`.
    pub loader: &'a [u8],
    /// The signing key's file; made if there is none. Usually [`default_keystore`]. Every later
    /// patch needs the same one, or Android does not take the result as an update.
    pub keystore: &'a Path,
    /// The folder for the results, each under its input's file name. Made if missing; the
    /// results of an earlier run are replaced.
    pub out: &'a Path,
}

/// What has just been done, for whoever shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Progress<'a> {
    /// There was no signing key at this path; there is one now.
    KeyMade(&'a Path),
    /// One APK is patched, aligned and signed: `done` of `total`.
    Signed {
        name: &'a OsStr,
        done: usize,
        total: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Patched {
    /// The results, in the order of the inputs. Android installs them only all together.
    pub apks: Vec<PathBuf>,
    /// The key is new, so no copy on any phone can be updated with these results: the Discord
    /// that is there has to be uninstalled first.
    pub new_key: bool,
}

/// Patches, aligns and signs one Discord. On an error the output folder holds no new result.
pub fn patch(job: &Job<'_>, mut progress: impl FnMut(Progress<'_>)) -> anyhow::Result<Patched> {
    // Everything that can be wrong with the inputs is found before anything is written.
    let names = inputs::file_names(job.apks)?;
    let outputs: Vec<PathBuf> = names.iter().map(|name| job.out.join(name)).collect();
    let mut read: Vec<&Path> = job.apks.iter().map(PathBuf::as_path).collect();
    read.push(job.keystore);
    inputs::refuse_overwrite(&outputs, &read)?;
    apk::check_loader(job.loader)?;
    let holds = job
        .apks
        .iter()
        .map(|path| apk::check(path).with_context(|| path.display().to_string()))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let target = inputs::only_target(job.apks, &holds, TARGET_ENTRY)?;
    let mut libapp = apk::read_stored(&job.apks[target], TARGET_ENTRY)?;
    needed::rename(&mut libapp, REPLACED, INJECTED)
        .with_context(|| format!("{TARGET_ENTRY} is not one this patcher knows"))?;
    let patch = apk::Patch {
        entry: TARGET_ENTRY,
        bytes: &libapp,
        added: ADDED_ENTRY,
        added_bytes: job.loader,
    };

    let (key, new_key) = key::Key::open_or_make(job.keystore)?;
    if new_key {
        progress(Progress::KeyMade(job.keystore));
    }

    // Inside the output folder, so that moving the results out is a rename on one disk. Removed
    // with whatever is left in it, also when a step fails.
    fs::create_dir_all(job.out).with_context(|| format!("making {}", job.out.display()))?;
    let work = tempfile::Builder::new()
        .prefix(".unfinished-")
        .tempdir_in(job.out)
        .with_context(|| format!("making a folder in {}", job.out.display()))?;
    // Apart from the file made beside it, so that an input may have any name.
    let signed = work.path().join("signed");
    fs::create_dir(&signed)?;
    for (i, (from, name)) in job.apks.iter().zip(&names).enumerate() {
        let to = signed.join(name);
        apk::rebuild(from, &to, (i == target).then_some(&patch))
            .with_context(|| format!("rebuilding {}", name.display()))?;
        key.sign(&to, &work.path().join("unsigned"))
            .and_then(|()| apk::check_alignment(&to))
            .with_context(|| format!("signing {}", name.display()))?;
        progress(Progress::Signed {
            name,
            done: i + 1,
            total: names.len(),
        });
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
    Ok(Patched {
        apks: outputs,
        new_key,
    })
}
