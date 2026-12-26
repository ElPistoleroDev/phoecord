//! Discord's APKs from files on this computer, for a phone whose Discord has PhoeCord already:
//! the store can't update that one, so the original of a newer version never gets to the phone.
//!
//! The files are not trusted, and neither are their names. They are copied into a folder of our
//! own under numbers, up to a limit, and only the copies are looked at. What each one is comes
//! from its signed contents ([`patcher::inspect`]), and so does the name it is kept under.

use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

use patcher::{Original, Unfit};
use phoecord_android_patcher as patcher;
use tempfile::TempDir;
use zip::ZipArchive;

use crate::answers::{Version, clean};
use crate::command::ApkPath;
use crate::kept::{Store, hex};
use crate::problem::{BadFiles, Problem};
use crate::steps::{Run, Step};

/// All of Discord's APKs are about 250 MB, an archive with those for every phone some more.
const MAX_BYTES: u64 = 2 << 30;
/// The splits for all languages, screens and processors are about a hundred.
const MAX_APKS: usize = 256;
const MAX_ENTRIES: usize = 4096;

const BASE: &str = "base.apk";
const DENSITIES: [&str; 7] = [
    "ldpi", "mdpi", "tvdpi", "hdpi", "xhdpi", "xxhdpi", "xxxhdpi",
];
const PROCESSORS: [&str; 7] = [
    "arm64_v8a",
    "armeabi_v7a",
    "armeabi",
    "x86_64",
    "x86",
    "mips64",
    "mips",
];

/// One Discord from files that passed every check but the one of whose certificate it is.
#[derive(Debug)]
pub struct Checked {
    /// Holds nothing but the APKs, under the names Android gives them.
    pub dir: TempDir,
    pub names: Vec<String>,
    pub version: Version,
    /// The SHA-256 of the certificate all of them are signed with, or why it is not known.
    pub certificate: Result<String, String>,
}

struct Apk {
    /// The copy.
    path: PathBuf,
    /// The user's name for it, to be shown.
    shown: String,
    /// `base.apk` or `split_<name>.apk`.
    name: String,
    about: Original,
}

/// Copies the files, checks them and takes those the phone needs. `now` is the version the phone
/// has and the names of its APKs.
pub fn check(
    store: &Store,
    files: &[PathBuf],
    now: (&Version, &[&str]),
    run: &mut Run<'_>,
) -> Result<Checked, Problem> {
    (run.report)(Step::Reading);
    let raw = store.work_dir().map_err(|e| Problem::file(&e))?;
    let copies = copy(raw.path(), files, MAX_BYTES, run)?;
    let total = copies.len();
    let mut apks: Vec<Apk> = Vec::new();
    for (done, (path, shown)) in copies.into_iter().enumerate() {
        (run.report)(Step::Checking { done, total });
        stopped(run)?;
        let about = patcher::inspect(&path).map_err(|unfit| bad(unfit, &shown))?;
        let name = file_name(about.split.as_deref()).ok_or_else(|| BadFiles::NotApk {
            file: shown.clone(),
            why: "an odd name of a split".into(),
        })?;
        apks.push(Apk {
            path,
            shown,
            name,
            about,
        });
    }
    (run.report)(Step::Checking { done: total, total });
    stopped(run)?;

    let version = one_discord(&apks)?;
    let (phone, installed) = now;
    if version.code < phone.code {
        return Err(BadFiles::Older {
            files: version.name,
            phone: phone.name.clone(),
        }
        .into());
    }
    // A doubted signature is for the user to judge, with the reason.
    let certificate = match apks.iter().find_map(|apk| apk.about.doubt.clone()) {
        Some(why) => Err(why),
        None => Ok(hex(&apks[0].about.certificate)),
    };
    let chosen = fitting(apks, installed)?;

    let dir = store.work_dir().map_err(|e| Problem::file(&e))?;
    let mut names = Vec::new();
    for apk in chosen {
        fs::rename(&apk.path, dir.path().join(&apk.name)).map_err(|e| Problem::file(&e))?;
        names.push(apk.name);
    }
    Ok(Checked {
        dir,
        names,
        version,
        certificate,
    })
}

fn stopped(run: &Run<'_>) -> Result<(), Problem> {
    if run.cancel.is_cancelled() {
        Err(Problem::Cancelled)
    } else {
        Ok(())
    }
}

fn bad(unfit: Unfit, shown: &str) -> Problem {
    let file = shown.to_owned();
    match unfit {
        Unfit::NotApk(why) => BadFiles::NotApk {
            file,
            why: clean(&why, 200),
        },
        Unfit::OtherPackage => BadFiles::NotDiscord(file),
        Unfit::Patched => BadFiles::Patched(file),
        Unfit::Signature(why) => BadFiles::Signature {
            file,
            why: clean(&why, 200),
        },
    }
    .into()
}

/// Copies every APK, also those in archives, to `<dir>/<number>.apk`, `limit` bytes in all. Returns the copies with a
/// name to show for each.
fn copy(
    dir: &Path,
    files: &[PathBuf],
    limit: u64,
    run: &Run<'_>,
) -> Result<Vec<(PathBuf, String)>, Problem> {
    let mut copies = Vec::new();
    let mut left = limit;
    let mut take = |from: &mut dyn Read, shown: String| -> Result<(), Problem> {
        if copies.len() == MAX_APKS {
            return Err(BadFiles::TooLarge.into());
        }
        let path = dir.join(format!("{}.apk", copies.len()));
        let mut to = File::create_new(&path).map_err(|e| Problem::file(&e))?;
        // By pieces, so that the work can be stopped in a large one.
        loop {
            stopped(run)?;
            // One byte more than allowed tells a file that is too large.
            let piece = (left + 1).min(8 << 20);
            let copied = io::copy(&mut from.take(piece), &mut to).map_err(|e| {
                if e.kind() == io::ErrorKind::StorageFull {
                    return Problem::ComputerSpace;
                }
                let why = clean(&e.to_string(), 200);
                let file = shown.clone();
                BadFiles::NotApk { file, why }.into()
            })?;
            if copied == 0 {
                break;
            }
            left = left.checked_sub(copied).ok_or(BadFiles::TooLarge)?;
        }
        copies.push((path, shown));
        Ok(())
    };

    for path in files {
        let shown = path
            .file_name()
            .map(|name| clean(&name.to_string_lossy(), 80))
            .unwrap_or_default();
        let not_apk = |why: String| BadFiles::NotApk {
            file: shown.clone(),
            why: clean(&why, 200),
        };
        let about = fs::metadata(path).map_err(|e| Problem::file(&e))?;
        if !about.is_file() {
            return Err(not_apk("not a file".into()).into());
        }
        if about.len() > limit {
            return Err(BadFiles::TooLarge.into());
        }
        let file = File::open(path).map_err(|e| Problem::file(&e))?;
        let mut archive =
            ZipArchive::new(BufReader::new(file)).map_err(|e| not_apk(e.to_string()))?;
        if archive.index_for_name("AndroidManifest.xml").is_some() {
            drop(archive);
            let mut file = File::open(path).map_err(|e| Problem::file(&e))?;
            take(&mut file, shown)?;
            continue;
        }
        if archive.len() > MAX_ENTRIES {
            return Err(BadFiles::TooLarge.into());
        }
        let mut found = false;
        for index in 0..archive.len() {
            let mut entry = archive
                .by_index(index)
                .map_err(|e| not_apk(e.to_string()))?;
            // The name is only looked at and shown. Archives hold other things too: an icon, a
            // description.
            let name = entry.name().map_or_else(|_| String::new(), Into::into);
            if entry.is_dir() || !name.to_ascii_lowercase().ends_with(".apk") {
                continue;
            }
            found = true;
            let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
            take(&mut entry, format!("{shown}: {}", clean(last, 80)))?;
        }
        if !found {
            return Err(not_apk("no APK in it".into()).into());
        }
    }
    if copies.is_empty() {
        return Err(BadFiles::NoBase.into());
    }
    Ok(copies)
}

/// The certificate the APKs copied from a phone are signed with. The phone runs them, so whatever
/// is odd about them is said and not refused here.
pub fn signer_of(apks: &[PathBuf], version: u64) -> Result<String, String> {
    let mut signer = None;
    for path in apks {
        let name = path.file_name().unwrap_or_default().display().to_string();
        let about = patcher::inspect(path).map_err(|e| clean(&format!("{name}: {e}"), 200))?;
        if let Some(why) = about.doubt {
            return Err(format!("{name}: {why}"));
        }
        if about.version_code != version {
            return Err(format!("{name}: another version"));
        }
        if *signer.get_or_insert(about.certificate) != about.certificate {
            return Err(format!("{name}: another signer"));
        }
    }
    signer.map(|signer| hex(&signer)).ok_or_else(String::new)
}

/// How Android names an installed APK; `None` for a split whose name is not one it could have.
fn file_name(split: Option<&str>) -> Option<String> {
    let name = split.map_or_else(|| BASE.into(), |split| format!("split_{split}.apk"));
    let known = ApkPath::new(&format!("/x/{name}")).is_some_and(|path| path.name() == name);
    known.then_some(name)
}

/// Whether the APKs belong together and are enough. Their version.
fn one_discord(apks: &[Apk]) -> Result<Version, BadFiles> {
    let first = &apks[0].about;
    for (index, apk) in apks.iter().enumerate() {
        if apk.about.certificate != first.certificate {
            return Err(BadFiles::MixedCertificates(apk.shown.clone()));
        }
        if apk.about.version_code != first.version_code {
            return Err(BadFiles::MixedVersions);
        }
        let same = |other: &Apk| other.name.eq_ignore_ascii_case(&apk.name);
        if apks[..index].iter().any(same) {
            return Err(BadFiles::Twice(apk.name.clone()));
        }
    }
    let base = apks.iter().find(|apk| apk.name == BASE);
    let base = base.ok_or(BadFiles::NoBase)?;
    if !apks.iter().any(|apk| apk.about.has_library) {
        return Err(BadFiles::NoArm64);
    }
    let code = first.version_code;
    let name = base.about.version_name.as_deref().unwrap_or_default();
    let name = Some(clean(name, 40)).filter(|name| !name.is_empty());
    Ok(Version {
        code,
        name: name.unwrap_or_else(|| code.to_string()),
    })
}

/// What a split is for: `xxhdpi` of `split_config.xxhdpi.apk`. `None` when it is a part of the app
/// itself and not made for some phones only.
fn made_for(name: &str) -> Option<&str> {
    let split = name.strip_prefix("split_")?.strip_suffix(".apk")?;
    match split.rsplit_once('.') {
        Some((before, last)) if before == "config" || before.ends_with(".config") => Some(last),
        _ => None,
    }
}

/// The APKs for this phone. The store chose the ones it has, so every one of them has to be there,
/// and of the others only those that are not for other phones are taken.
fn fitting(apks: Vec<Apk>, installed: &[&str]) -> Result<Vec<Apk>, BadFiles> {
    for name in installed {
        if !apks.iter().any(|apk| apk.name == **name) {
            return Err(BadFiles::Missing((*name).to_owned()));
        }
    }
    let has: Vec<&str> = installed.iter().filter_map(|name| made_for(name)).collect();
    let any_density = has.iter().any(|for_| DENSITIES.contains(for_));
    let fits = |apk: &Apk| {
        let Some(for_) = made_for(&apk.name) else {
            return true;
        };
        if PROCESSORS.contains(&for_) {
            return apk.about.has_library || for_ == "arm64_v8a";
        }
        // Without any of its own the phone takes the nearest.
        has.contains(&for_) || (!any_density && DENSITIES.contains(&for_))
    };
    let mut chosen: Vec<Apk> = apks.into_iter().filter(fits).collect();
    chosen.sort_by_key(|apk| (apk.name != BASE, apk.name.clone()));
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_split_is_named_as_android_does_it() {
        assert_eq!(file_name(None).unwrap(), "base.apk");
        assert_eq!(file_name(Some("config.en")).unwrap(), "split_config.en.apk");
        for odd in ["../../x", "a/b", "a\\b", "a b", "a:b", "a'b", "ы"] {
            assert!(file_name(Some(odd)).is_none(), "{odd}");
        }
    }

    #[test]
    fn knows_what_a_split_is_for() {
        assert_eq!(made_for("split_config.xxhdpi.apk"), Some("xxhdpi"));
        assert_eq!(made_for("split_voice.config.en.apk"), Some("en"));
        assert_eq!(made_for("split_voice.apk"), None);
        assert_eq!(made_for("split_myconfig.en.apk"), None);
        assert_eq!(made_for("base.apk"), None);
    }

    /// A small file can hold a lot: what counts is what comes out of it.
    #[test]
    fn no_more_than_the_limit_is_unpacked() {
        use std::io::Write as _;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("bomb.apks");
        let mut writer = zip::ZipWriter::new(File::create(&file).unwrap());
        for name in ["a.apk", "b.apk"] {
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file(name, options).unwrap();
            writer.write_all(&vec![0; 500_000]).unwrap();
        }
        writer.finish().unwrap();
        assert!(fs::metadata(&file).unwrap().len() < 5000);

        let cancel = crate::Cancel::default();
        let run = Run {
            cancel: &cancel,
            report: &mut |_| {},
        };
        for (limit, fits) in [(1_000_000, true), (999_999, false), (10_000, false)] {
            let to = tempfile::tempdir().unwrap();
            let result = copy(to.path(), std::slice::from_ref(&file), limit, &run);
            let unpacked: u64 = fs::read_dir(to.path())
                .unwrap()
                .map(|entry| entry.unwrap().metadata().unwrap().len())
                .sum();
            assert!(unpacked <= limit + 1);
            match result {
                Ok(copies) => assert!(fits && copies.len() == 2),
                Err(problem) => assert!(!fits && problem == BadFiles::TooLarge.into()),
            }
        }
    }

    fn apk(name: &str) -> Apk {
        Apk {
            path: PathBuf::new(),
            shown: String::new(),
            name: name.into(),
            about: Original {
                split: None,
                version_code: 1,
                version_name: None,
                certificate: [0; 32],
                doubt: None,
                has_library: name.contains("arm64"),
            },
        }
    }

    #[test]
    fn takes_what_the_phone_has_and_nothing_for_other_phones() {
        let all = [
            "split_voice.apk",
            "split_config.x86.apk",
            "split_config.armeabi_v7a.apk",
            "split_config.arm64_v8a.apk",
            "split_config.de.apk",
            "split_config.en.apk",
            "split_config.xxhdpi.apk",
            "split_config.hdpi.apk",
            "base.apk",
        ];
        let choose = |installed: &[&str]| {
            fitting(all.map(apk).into(), installed)
                .map(|apks| apks.into_iter().map(|apk| apk.name).collect::<Vec<_>>())
        };
        let phone = [
            "base.apk",
            "split_config.arm64_v8a.apk",
            "split_config.en.apk",
            "split_config.xxhdpi.apk",
        ];
        assert_eq!(
            choose(&phone).unwrap(),
            [
                "base.apk",
                "split_config.arm64_v8a.apk",
                "split_config.en.apk",
                "split_config.xxhdpi.apk",
                "split_voice.apk",
            ]
        );
        // All densities for a phone that had none of its own.
        assert_eq!(choose(&phone[..2]).unwrap().len(), 5);
        assert_eq!(
            choose(&["base.apk", "split_config.fr.apk"]),
            Err(BadFiles::Missing("split_config.fr.apk".into()))
        );
    }
}
