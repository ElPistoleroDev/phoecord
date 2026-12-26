//! What stays on this computer between runs: the original APKs, as they came from the phone or
//! from the user's files, a note for each phone whose Discord was removed and not replaced yet, and
//! one for each phone with PhoeCord, which original it has.
//!
//! ```text
//! <folder>/originals/<versionCode>-<contents' hash>/{base.apk, split_*.apk, kept.json}
//! <folder>/waiting/<phone's hash>.json
//! <folder>/phones/<phone's hash>.json
//! ```
//!
//! Phones differ in the splits they get, and files may hold anything, hence the hash. `kept.json` is written last
//! and the folder gets its name after that, so a copy that was cut short is never taken for one.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

use crate::answers::Version;
use crate::command::ApkPath;
use crate::steps::Put;

const LIST: &str = "kept.json";
/// How many versions are kept; one is a quarter of a gigabyte.
const KEEP: usize = 3;
/// Unfinished folders older than this are of a run that ended badly.
const STALE: Duration = Duration::from_secs(24 * 3600);

#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

/// Where an original came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    /// Copied from a phone that had it installed.
    #[default]
    Phone,
    /// The user's files.
    Files,
}

/// One original Discord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub version: Version,
    pub source: Source,
    /// The SHA-256 of the signer's certificate, if it could be told.
    pub certificate: Option<String>,
    id: String,
    dir: PathBuf,
    files: Vec<KeptFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct KeptFile {
    name: String,
    size: u64,
    sha256: String,
}

#[derive(Serialize, Deserialize)]
struct List {
    version: Version,
    #[serde(default)]
    source: Source,
    #[serde(default)]
    certificate: Option<String>,
    files: Vec<KeptFile>,
}

/// The note that a phone waits for its Discord.
#[derive(Serialize, Deserialize)]
struct Waiting {
    original: String,
    /// The hash of the phone's serial number, if it has one.
    #[serde(default)]
    serial: Option<String>,
    /// What was to take its place.
    #[serde(default)]
    put: Put,
    /// Where the Discord was that was to be removed.
    #[serde(default)]
    was: Vec<String>,
}

/// The note which original a phone with PhoeCord has.
#[derive(Serialize, Deserialize)]
struct Has {
    original: String,
}

impl Kept {
    #[cfg(feature = "fixtures")]
    pub fn sample() -> Self {
        Self {
            version: Version {
                code: 0,
                name: String::new(),
            },
            source: Source::Phone,
            certificate: None,
            id: String::new(),
            dir: PathBuf::new(),
            files: Vec::new(),
        }
    }

    pub fn apks(&self) -> Vec<PathBuf> {
        self.files.iter().map(|f| self.dir.join(&f.name)).collect()
    }

    /// Whether it is of this version and has these APKs.
    pub fn is_of(&self, version: u64, names: &[&str]) -> bool {
        self.version.code == version
            && self.files.len() == names.len()
            && names
                .iter()
                .all(|name| self.files.iter().any(|f| f.name == *name))
    }

    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// Whether the files are still what was kept.
    pub fn is_intact(&self) -> bool {
        self.files
            .iter()
            .all(|file| describe(&self.dir, &file.name).is_ok_and(|now| now == *file))
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn short_hash(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes())[..8])
}

/// Of `About::identity`, whose first line is the serial number.
fn serial_hash(phone: &str) -> Option<String> {
    let serial = phone.split('\n').next()?;
    (!serial.is_empty()).then(|| short_hash(serial))
}

/// The same version may come from two places with other contents: each has a folder of its own.
fn id(version: u64, files: &[KeptFile]) -> String {
    let mut parts: Vec<String> = files
        .iter()
        .map(|file| format!("{} {}", file.name, file.sha256))
        .collect();
    parts.sort_unstable();
    format!("{version}-{}", short_hash(&parts.join("\n")))
}

fn describe(dir: &Path, name: &str) -> io::Result<KeptFile> {
    let mut file = File::open(dir.join(name))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    let mut size = 0;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
        size += read as u64;
    }
    Ok(KeptFile {
        name: name.to_owned(),
        size,
        sha256: hex(&hash.finalize()),
    })
}

/// Writes all of the file or nothing, and only returns when it is on the disk.
fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(&serde_json::to_vec_pretty(value)?)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

/// On Windows a virus scanner that still reads the new files makes this fail for a moment.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    for _ in 0..20 {
        match fs::rename(from, to) {
            Err(e) if cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied => {
                std::thread::sleep(Duration::from_millis(250));
            }
            result => return result,
        }
    }
    fs::rename(from, to)
}

impl Store {
    pub fn new(dir: &Path) -> Self {
        Self { dir: dir.into() }
    }

    pub fn originals(&self) -> PathBuf {
        self.dir.join("originals")
    }

    /// A folder for work that is removed with the value, on the same disk as the rest.
    pub fn work_dir(&self) -> io::Result<TempDir> {
        let dir = self.dir.join("work");
        fs::create_dir_all(&dir)?;
        for old in fs::read_dir(&dir)?.flatten() {
            let age = old
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|at| SystemTime::now().duration_since(at).ok());
            if age.is_some_and(|age| age > STALE) {
                let _ = fs::remove_dir_all(old.path());
            }
        }
        TempDir::new_in(dir)
    }

    /// The whole copies of this version with these APKs.
    pub fn find(&self, version: u64, names: &[&str]) -> Vec<Kept> {
        fs::read_dir(self.originals())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| self.open(entry.file_name().to_str()?))
            .filter(|kept| kept.is_of(version, names))
            .collect()
    }

    fn open(&self, id: &str) -> Option<Kept> {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
        if id.is_empty() || !id.chars().all(plain) {
            return None;
        }
        let dir = self.originals().join(id);
        let list: List = serde_json::from_slice(&fs::read(dir.join(LIST)).ok()?).ok()?;
        let named = |file: &KeptFile| ApkPath::new(&format!("/x/{}", file.name)).is_some();
        let there = |file: &KeptFile| {
            fs::metadata(dir.join(&file.name)).is_ok_and(|m| m.is_file() && m.len() == file.size)
        };
        let whole = !list.files.is_empty() && list.files.iter().all(|f| named(f) && there(f));
        whole.then(|| Kept {
            version: list.version,
            source: list.source,
            certificate: list.certificate,
            id: id.to_owned(),
            dir,
            files: list.files,
        })
    }

    /// Keeps the APKs that lie in `from`, which is one of [`Store::work_dir`].
    pub fn keep(
        &self,
        from: TempDir,
        version: &Version,
        names: &[&str],
        source: Source,
        certificate: Option<String>,
    ) -> io::Result<Kept> {
        let files = names
            .iter()
            .map(|name| describe(from.path(), name))
            .collect::<io::Result<Vec<_>>>()?;
        let id = id(version.code, &files);
        // The same bytes from a phone are worth more than from a file.
        if let Some(kept) = self.open(&id)
            && kept.source == Source::Phone
            && kept.is_intact()
        {
            return Ok(kept);
        }
        let list = List {
            version: version.clone(),
            source,
            certificate,
            files,
        };
        write_json(&from.path().join(LIST), &list)?;
        let dir = self.originals().join(&id);
        fs::create_dir_all(self.originals())?;
        // A damaged copy, or one from a file.
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        rename(from.path(), &dir)?;
        // Moved away: there is nothing left to remove.
        let _ = from.keep();
        Ok(Kept {
            version: list.version,
            source,
            certificate: list.certificate,
            id,
            dir,
            files: list.files,
        })
    }

    /// Removes the oldest copies, but never `current` nor one that a phone waits for or
    /// has with PhoeCord in it.
    pub fn prune(&self, current: &Kept) {
        // Both kinds of note name their original.
        let needed: Vec<String> = ["waiting", "phones"]
            .iter()
            .filter_map(|kind| fs::read_dir(self.dir.join(kind)).ok())
            .flatten()
            .flatten()
            .filter_map(|entry| Some(read::<Has>(&entry.path())?.original))
            .collect();
        let mut others: Vec<(SystemTime, PathBuf)> = fs::read_dir(self.originals())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                let name = entry.file_name();
                name != *current.id && !needed.iter().any(|id| name == **id)
            })
            .filter_map(|entry| {
                let made = fs::metadata(entry.path().join(LIST))
                    .ok()?
                    .modified()
                    .ok()?;
                Some((made, entry.path()))
            })
            .collect();
        others.sort();
        let extra = (others.len() + 1).saturating_sub(KEEP);
        for (_, dir) in others.into_iter().take(extra) {
            let _ = fs::remove_dir_all(dir);
        }
    }

    /// The file of a phone's note. A phone without a name (`About::identity`) gets none, or it
    /// would be the note of every such phone.
    fn note(&self, kind: &str, phone: &str) -> PathBuf {
        let name = format!("{}.json", short_hash(phone));
        self.dir.join(kind).join(name)
    }

    fn write_note(&self, kind: &str, phone: &str, note: &impl Serialize) -> io::Result<()> {
        if phone.is_empty() {
            return Err(io::Error::other("the phone has no name"));
        }
        write_json(&self.note(kind, phone), note)
    }

    /// Notes that this phone's Discord, which is at `was`, is about to be removed.
    pub fn set_waiting(
        &self,
        phone: &str,
        original: &Kept,
        put: Put,
        was: &[ApkPath],
    ) -> io::Result<()> {
        let note = Waiting {
            original: original.id.clone(),
            serial: serial_hash(phone),
            put,
            was: was.iter().map(ToString::to_string).collect(),
        };
        self.write_note("waiting", phone, &note)
    }

    pub fn clear_waiting(&self, phone: &str) {
        let _ = fs::remove_file(self.note("waiting", phone));
    }

    /// Clears the note that [`Store::waiting`] found.
    pub fn clear_waited(&self, phone: &str) {
        if let Some((path, _)) = self.waiting_note(phone) {
            let _ = fs::remove_file(path);
        }
    }

    /// This phone's note. Its `android_id` may be another one now, or not be told: then the one
    /// note with its serial number.
    fn waiting_note(&self, phone: &str) -> Option<(PathBuf, Waiting)> {
        let own = self.note("waiting", phone);
        if let Some(note) = read(&own) {
            return Some((own, note));
        }
        let serial = Some(serial_hash(phone)?);
        let mut same = fs::read_dir(self.dir.join("waiting"))
            .ok()?
            .flatten()
            .filter_map(|entry| Some((entry.path(), read::<Waiting>(&entry.path())?)))
            .filter(|(_, note)| note.serial == serial);
        let one = same.next()?;
        same.next().is_none().then_some(one)
    }

    /// The same when a Discord was seen on the phone, but not when it is the one that was to be
    /// removed: it may go yet.
    pub fn clear_waiting_unless(&self, phone: &str, there: &[ApkPath]) {
        let path = self.note("waiting", phone);
        let same = read::<Waiting>(&path).is_some_and(|note| {
            note.was.len() == there.len() && there.iter().all(|p| note.was.contains(&p.to_string()))
        });
        if !same {
            let _ = fs::remove_file(path);
        }
    }

    /// The original of the Discord this phone waits for, and what was to be put on it.
    pub fn waiting(&self, phone: &str) -> Option<(Kept, Put)> {
        let (_, note) = self.waiting_note(phone)?;
        Some((self.open(&note.original)?, note.put))
    }

    /// Notes that this phone has PhoeCord in this original, which is kept as long as that is so.
    pub fn set_original(&self, phone: &str, original: &Kept) -> io::Result<()> {
        let note = Has {
            original: original.id.clone(),
        };
        self.write_note("phones", phone, &note)
    }

    pub fn clear_original(&self, phone: &str) {
        let _ = fs::remove_file(self.note("phones", phone));
    }

    pub fn original_of(&self, phone: &str) -> Option<Kept> {
        self.open(&read::<Has>(&self.note("phones", phone))?.original)
    }
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 2] = ["base.apk", "split_config.arm64_v8a.apk"];

    fn version(code: u64) -> Version {
        Version {
            code,
            name: "1 - Stable".into(),
        }
    }

    fn keep(store: &Store, code: u64) -> Kept {
        let dir = store.work_dir().unwrap();
        for name in NAMES {
            fs::write(dir.path().join(name), format!("{name}{code}")).unwrap();
        }
        store
            .keep(dir, &version(code), &NAMES, Source::Phone, None)
            .unwrap()
    }

    #[test]
    fn a_kept_copy_is_found_whole_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let find = |code, names: &[&str]| store.find(code, names).pop();
        assert!(find(5, &NAMES).is_none());
        let kept = keep(&store, 5);
        assert_eq!(find(5, &[NAMES[1], NAMES[0]]).unwrap(), kept);
        assert!(find(5, &NAMES[..1]).is_none());
        assert!(find(6, &NAMES).is_none());
        assert!(kept.is_intact());

        // The same length, other bytes.
        fs::write(&kept.apks()[0], "base.apk6").unwrap();
        assert!(!find(5, &NAMES).unwrap().is_intact());
        fs::write(&kept.apks()[0], "").unwrap();
        assert!(find(5, &NAMES).is_none());
        // A new copy takes its place.
        assert!(keep(&store, 5).is_intact());
    }

    #[test]
    fn names_in_the_list_stay_in_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let kept = keep(&store, 5);
        let list = kept.dir.join(LIST);
        let text = fs::read_to_string(&list).unwrap();
        fs::write(&list, text.replace("base.apk", "../../../base.apk")).unwrap();
        assert!(store.open(&kept.id).is_none());
        assert!(store.open("../originals").is_none());
    }

    #[test]
    fn the_same_version_with_other_contents_is_another_copy() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let first = keep(&store, 5);
        let other = store.work_dir().unwrap();
        for name in NAMES {
            fs::write(other.path().join(name), "other").unwrap();
        }
        store
            .keep(other, &version(5), &NAMES, Source::Files, None)
            .unwrap();
        assert_eq!(store.find(5, &NAMES).len(), 2);
        assert!(first.is_intact());
    }

    #[test]
    fn old_copies_go_but_not_one_a_phone_needs() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let first = keep(&store, 1);
        store
            .set_waiting("one", &first, Put::Original, &[])
            .unwrap();
        for code in 2..=7 {
            std::thread::sleep(Duration::from_millis(20));
            let kept = keep(&store, code);
            if code == 2 {
                store.set_original("two", &kept).unwrap();
            }
        }
        let last = store.find(7, &NAMES).pop().unwrap();
        store.prune(&last);
        let there = |code| !store.find(code, &NAMES).is_empty();
        assert_eq!(
            [1, 2, 3, 4, 5, 6, 7].map(there),
            [true, true, false, false, true, true, true]
        );
        assert_eq!(store.waiting("one").unwrap(), (first, Put::Original));
        assert!(store.waiting("two").is_none());
        store.clear_waiting("one");
        assert!(store.waiting("one").is_none());
        assert_eq!(store.original_of("two").unwrap().version.code, 2);
        store.clear_original("two");
        assert!(store.original_of("two").is_none());
    }
}
