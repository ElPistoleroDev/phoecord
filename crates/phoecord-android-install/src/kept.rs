//! What stays on this computer between runs: the original APKs, as they came from the phone or
//! from the user's files, a note for each phone whose Discord was removed and not replaced yet, and
//! who signed the Discord that phones had.
//!
//! ```text
//! <folder>/originals/<versionCode>-<names' hash>/{base.apk, split_*.apk, kept.json}
//! <folder>/waiting/<serial's hash>.json
//! <folder>/discord-certificates.json
//! ```
//!
//! Phones differ in the splits they get, hence the hash of the names. `kept.json` is written last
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
const CERTIFICATES: &str = "discord-certificates.json";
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
    files: Vec<KeptFile>,
}

/// The note that a phone waits for its Discord.
#[derive(Serialize, Deserialize)]
struct Waiting {
    original: String,
    /// What was to take its place.
    #[serde(default)]
    put: Put,
}

impl Kept {
    pub fn apks(&self) -> Vec<PathBuf> {
        self.files.iter().map(|f| self.dir.join(&f.name)).collect()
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

fn id(version: u64, names: &[&str]) -> String {
    let mut names = names.to_vec();
    names.sort_unstable();
    format!("{version}-{}", short_hash(&names.join("\n")))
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

    /// The copy of this version with these APKs, if there is a whole one.
    pub fn find(&self, version: u64, names: &[&str]) -> Option<Kept> {
        self.open(&id(version, names))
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
    ) -> io::Result<Kept> {
        let files = names
            .iter()
            .map(|name| describe(from.path(), name))
            .collect::<io::Result<Vec<_>>>()?;
        let list = List {
            version: version.clone(),
            source,
            files,
        };
        write_json(&from.path().join(LIST), &list)?;
        let id = id(version.code, names);
        let dir = self.originals().join(&id);
        fs::create_dir_all(self.originals())?;
        // A damaged copy, or `find` had returned it.
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        rename(from.path(), &dir)?;
        // Moved away: there is nothing left to remove.
        let _ = from.keep();
        Ok(Kept {
            version: list.version,
            source,
            id,
            dir,
            files: list.files,
        })
    }

    /// Removes the oldest copies, but never `current` nor one that a phone waits for.
    pub fn prune(&self, current: &Kept) {
        let needed: Vec<String> = fs::read_dir(self.dir.join("waiting"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| Some(read_waiting(&entry.path())?.original))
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

    fn waiting_path(&self, serial: &str) -> PathBuf {
        let name = format!("{}.json", short_hash(serial));
        self.dir.join("waiting").join(name)
    }

    /// Notes that this phone's Discord is about to be removed.
    pub fn set_waiting(&self, serial: &str, original: &Kept, put: Put) -> io::Result<()> {
        let note = Waiting {
            original: original.id.clone(),
            put,
        };
        write_json(&self.waiting_path(serial), &note)
    }

    pub fn clear_waiting(&self, serial: &str) {
        let _ = fs::remove_file(self.waiting_path(serial));
    }

    /// The original of the Discord this phone waits for, and what was to be put on it.
    pub fn waiting(&self, serial: &str) -> Option<(Kept, Put)> {
        let note = read_waiting(&self.waiting_path(serial))?;
        Some((self.open(&note.original)?, note.put))
    }

    /// The certificates of the originals that phones had, as SHA-256 in hex: what files from
    /// elsewhere are compared with. They outlive the originals.
    pub fn certificates(&self) -> Vec<String> {
        fs::read(self.dir.join(CERTIFICATES))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn add_certificate(&self, certificate: String) -> io::Result<()> {
        let mut all = self.certificates();
        if all.contains(&certificate) {
            return Ok(());
        }
        all.push(certificate);
        write_json(&self.dir.join(CERTIFICATES), &all)
    }

    /// Every whole copy that came from a phone.
    pub fn phone_originals(&self) -> Vec<Kept> {
        fs::read_dir(self.originals())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| self.open(entry.file_name().to_str()?))
            .filter(|kept| kept.source == Source::Phone)
            .collect()
    }
}

fn read_waiting(path: &Path) -> Option<Waiting> {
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
            .keep(dir, &version(code), &NAMES, Source::Phone)
            .unwrap()
    }

    #[test]
    fn a_kept_copy_is_found_whole_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        assert!(store.find(5, &NAMES).is_none());
        let kept = keep(&store, 5);
        assert_eq!(store.find(5, &[NAMES[1], NAMES[0]]).unwrap(), kept);
        assert!(store.find(5, &NAMES[..1]).is_none());
        assert!(store.find(6, &NAMES).is_none());
        assert!(kept.is_intact());

        // The same length, other bytes.
        fs::write(&kept.apks()[0], "base.apk6").unwrap();
        assert!(!store.find(5, &NAMES).unwrap().is_intact());
        fs::write(&kept.apks()[0], "").unwrap();
        assert!(store.find(5, &NAMES).is_none());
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
        assert!(store.find(5, &NAMES).is_none());
        assert!(store.open("../originals").is_none());
    }

    #[test]
    fn notes_of_part_two_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let kept = keep(&store, 5);
        let list = kept.dir.join(LIST);
        let text = fs::read_to_string(&list).unwrap();
        fs::write(&list, text.replace("\"source\": \"Phone\",", "")).unwrap();
        assert_eq!(store.phone_originals(), std::slice::from_ref(&kept));
        let note = format!("{{\"original\": \"{}\"}}", kept.id);
        fs::create_dir_all(dir.path().join("waiting")).unwrap();
        fs::write(store.waiting_path("serial"), note).unwrap();
        assert_eq!(store.waiting("serial").unwrap(), (kept, Put::PhoeCord));
    }

    #[test]
    fn a_certificate_is_kept_once() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        assert!(store.certificates().is_empty());
        for name in ["a", "b", "a"] {
            store.add_certificate(name.into()).unwrap();
        }
        assert_eq!(store.certificates(), ["a", "b"]);
    }

    #[test]
    fn old_copies_go_but_not_one_a_phone_waits_for() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        let first = keep(&store, 1);
        store.set_waiting("serial", &first, Put::Original).unwrap();
        for code in 2..=6 {
            std::thread::sleep(Duration::from_millis(20));
            keep(&store, code);
        }
        let last = store.find(6, &NAMES).unwrap();
        store.prune(&last);
        let there = |code| store.find(code, &NAMES).is_some();
        assert_eq!(
            [1, 2, 3, 4, 5, 6].map(there),
            [true, false, false, true, true, true]
        );
        assert_eq!(store.waiting("serial").unwrap(), (first, Put::Original));
        assert!(store.waiting("other").is_none());
        store.clear_waiting("serial");
        assert!(store.waiting("serial").is_none());
    }
}
