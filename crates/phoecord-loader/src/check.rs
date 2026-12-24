//! Offline signature check (task 2.2.6): run the signature table of a client exe against the exe
//! on disk, the way the loader would inside the process. `phoecord check` prints the result and
//! touches nothing of the exe or Phoenix's own files; the one write is [`structural`]'s own
//! `%LOCALAPPDATA%\PhoeCord\locators.json` cache, the same one the loader keeps live (2.4.22).
//!
//! The AOB signatures of `signatures/*.toml` are checked, and so are the typed locators of the
//! hook targets (2.2.5 part 2, [`crate::locators`]): [`Report::locators`], one row each, with the
//! RVAs they found and how (2.2.6 part 2). The locators are built for Phoenix; on an Electron
//! exe they are expected to miss, so [`Report::passed`] stays about the signatures and the caller
//! adds [`Report::locators_passed`] for a Phoenix exe.
//!
//! [`transport_plan`] is the same check as the in-process transport sees it: the hook locators of
//! [`crate::found`] run on the exe on disk and give a [`Plan`]. `phoecord launch --channel
//! phoenix` picks the launch's transport from it (2.2.8).
//!
//! Both also run the structural locators ([`crate::structural`], 2.4.22) on the exe: a target they
//! find counts as found even when the AOB table misses it or there is no table for the build, as
//! it does for the loader.

use crate::found::{HookPlan, Scan};
use crate::kept::Kept;
use crate::locators::{self, Image, LocatorError};
use crate::pe::Pe;
use crate::plan::Plan;
use crate::search::SearchLock;
use crate::signatures::{ResolveError, SignatureError, SignatureSet, resolve_all};
use crate::structural::Structural;
use crate::version::{self, ClientVersion, VersionError};
use phoecord_sigs::targets::Targets;
use std::{ffi::OsStr, fmt, io, path::Path};

#[derive(Debug)]
pub enum CheckError {
    /// The signature folder cannot be listed.
    Signatures(io::Error),
    /// The file is not a PE executable with a `.text` section.
    Exe(VersionError),
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CheckError::Signatures(e) => write!(f, "cannot read the signature folder: {e}"),
            CheckError::Exe(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for CheckError {}

/// One signature of the selected table: its name and the RVA it resolved to.
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub result: Result<u32, ResolveError>,
}

/// What a locator found: its RVAs by role (`send`, `alloc`, ...) and how.
#[derive(Debug, PartialEq, Eq)]
pub struct Located {
    pub rvas: Vec<(&'static str, u32)>,
    pub how: String,
}

/// One typed locator run on the exe on disk.
#[derive(Debug, PartialEq, Eq)]
pub struct LocatorEntry {
    pub name: &'static str,
    pub result: Result<Located, LocatorError>,
}

/// Every typed locator of [`crate::locators`] over the exe's `.text`, `.rdata` and `.pdata`. An
/// exe the locators cannot read at all gives one failed row per locator.
pub fn locate_all(exe: &[u8]) -> Vec<LocatorEntry> {
    let pe = Pe::parse(exe).ok();
    let image = pe.as_ref().and_then(Image::from_pe);
    let run = |name: &'static str, f: &dyn Fn(&Image<'_>) -> Result<Located, LocatorError>| {
        LocatorEntry {
            name,
            result: match &image {
                Some(img) => f(img),
                None => Err(LocatorError::Missing {
                    what: format!("{name}: no .text section to search"),
                }),
            },
        }
    };
    vec![
        run("http_send", &|img| {
            locators::http_transport::find(img).map(|f| Located {
                rvas: vec![("send", f.value.send_rva)],
                how: f.how,
            })
        }),
        run("allocator", &|img| {
            locators::allocator::find(img).map(|f| Located {
                rvas: vec![
                    ("alloc", f.value.alloc_rva),
                    ("dealloc", f.value.dealloc_rva),
                ],
                how: f.how,
            })
        }),
        run("settings_page", &|img| {
            locators::settings_page::find(img).map(|f| Located {
                rvas: vec![
                    ("render", f.value.render_rva),
                    ("switch_row", f.value.switch_row_rva),
                    ("switch_label", f.value.switch_label_rva),
                    ("switch_into_any", f.value.switch_into_any_rva),
                ],
                how: f.how,
            })
        }),
        run("gateway_registry", &|img| {
            locators::gateway::find(img).map(|f| Located {
                rvas: vec![("registry", f.value.rva)],
                how: f.how,
            })
        }),
        run("colour_builder", &|img| {
            const COPIES: [&str; locators::colour::MAX_COPIES] = [
                "copy 1", "copy 2", "copy 3", "copy 4", "copy 5", "copy 6", "copy 7", "copy 8",
            ];
            locators::colour::find(img).map(|f| Located {
                rvas: COPIES.iter().copied().zip(f.value.rvas).collect(),
                how: f.how,
            })
        }),
    ]
}

#[derive(Debug)]
pub struct Report {
    pub version: ClientVersion,
    /// Key of the table picked for this build; `None` when no table matches it.
    pub table: Option<String>,
    /// In name order; empty without a table.
    pub entries: Vec<Entry>,
    /// Signature files that were skipped because they do not load.
    pub skipped: Vec<(String, SignatureError)>,
    /// The typed locators, in a fixed order.
    pub locators: Vec<LocatorEntry>,
    /// The structural locators' targets; `None` for an exe they cannot read (not x86-64, no
    /// function table).
    pub structural: Option<Targets>,
}

impl Report {
    /// Entries found by their signature, or by the structural locator of the same name.
    pub fn found(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.result.is_ok() || self.structural_rva(&e.name).is_some())
            .count()
    }

    /// The RVA the structural locators found for a signature name they cover.
    pub fn structural_rva(&self, name: &str) -> Option<u32> {
        let targets = self.structural.clone()?;
        crate::structural::Structural { targets }.rva(name)?.ok()
    }

    /// Every structural target was found.
    pub fn structural_passed(&self) -> bool {
        self.structural
            .as_ref()
            .is_some_and(|t| t.report().iter().all(|(_, r)| r.is_ok()))
    }

    /// Everything resolved, and no signature file was skipped (a skipped file may hold entries
    /// nobody checked): either a table was picked, it is not empty and every entry matched
    /// exactly once or was found structurally; or there is no table and every structural target
    /// was found.
    pub fn passed(&self) -> bool {
        let table =
            self.table.is_some() && !self.entries.is_empty() && self.found() == self.entries.len();
        let structural_only = self.table.is_none() && self.structural_passed();
        (table || structural_only) && self.skipped.is_empty()
    }

    /// Every typed locator found its target, or the structural locators found the same one.
    pub fn locators_passed(&self) -> bool {
        self.locators.iter().all(|l| {
            l.result.is_ok()
                || match l.name {
                    "http_send" => self.structural_rva(crate::found::HTTP_SEND).is_some(),
                    "allocator" => {
                        self.structural_rva(crate::found::RUST_ALLOC).is_some()
                            && self.structural_rva(crate::found::RUST_DEALLOC).is_some()
                    }
                    "settings_page" => self
                        .structural
                        .as_ref()
                        .is_some_and(|t| t.settings_page.is_ok()),
                    _ => false,
                }
        })
    }
}

/// The structural targets of the exe in `exe`, from `%LOCALAPPDATA%\PhoeCord\locators.json`
/// when this locator code already ran on the same build, else located now (seconds) and
/// remembered there.
pub fn structural(exe: &[u8], version: &ClientVersion) -> Option<Targets> {
    let local = phoecord_core::portable::local_app_data();
    structural_in(local.as_deref(), exe, version, &locate)
}

/// The real search: [`crate::structural::locate`] on the file's own addresses.
fn locate(pe: &Pe<'_>) -> Option<Targets> {
    crate::structural::locate(pe, pe.image_base as usize, None)
}

/// [`structural`] with its cache under `local` and the search `run`. Only one process searches at
/// a time ([`SearchLock`]): the others wait and take what it found.
fn structural_in(
    local: Option<&OsStr>,
    exe: &[u8],
    version: &ClientVersion,
    run: &dyn Fn(&Pe<'_>) -> Option<Targets>,
) -> Option<Targets> {
    use crate::structural::{Cache, Lookup, build_key, cached_checked, pe_probes};
    let pe = Pe::parse(exe).ok()?;
    let cache = Cache::default_path(local.map(OsStr::to_os_string));
    let build = build_key(version);
    // The fingerprint is read from the file: the same bytes the loader reads in memory (#1160).
    let probes = pe_probes(&pe, None);
    let search = || {
        cached_checked(cache.as_deref(), &build, &probes, || run(&pe)).map(|(targets, _)| targets)
    };
    let Some(path) = cache.as_deref() else {
        return search();
    };
    if let Lookup::Hit(t) = Cache::load(path).lookup(&build, phoecord_sigs::SOURCE, &probes) {
        return Some(t.clone());
    }
    let Some(dir) = path.parent() else {
        return search();
    };
    // Looked up once more with the lock: the process before may have found it.
    match SearchLock::wait(dir, crate::search::WAIT) {
        Some(lock) => lock.run(dir, search),
        None => search(),
    }
}

/// Whether the structural locators find on the exe at `exe` everything a full start rests on
/// ([`Targets::core_found`]), from `%LOCALAPPDATA%\PhoeCord\locators.json` when this locator
/// code already ran on the build. A build without a signature table of its own (Discord 2.0.x
/// Stable and Canary) then starts with every hook instead of gate-only. `false` when the exe
/// cannot be read.
///
/// An exe that did not change since the last answer (same path, size and modification time,
/// same locator code) is not read again: reading the 280 MB file and hashing its `.text` to find
/// the cache entry took seconds of every `phoecord launch` (2026-12-12).
pub fn structurally_ready(exe: &Path) -> bool {
    structurally_ready_with(exe, || {})
}

/// [`structurally_ready`], calling `slow` once right before the exe is read, when no memo holds
/// the answer (seconds of work follow: the caller can say so on screen).
pub fn structurally_ready_with(exe: &Path, slow: impl FnOnce()) -> bool {
    let local = phoecord_core::portable::local_app_data();
    structurally_ready_in(local.as_deref(), exe, slow, &locate)
}

/// [`structurally_ready_with`] with its files under `local` and the search `run`.
fn structurally_ready_in(
    local: Option<&OsStr>,
    exe: &Path,
    slow: impl FnOnce(),
    run: &dyn Fn(&Pe<'_>) -> Option<Targets>,
) -> bool {
    let source = ready_source();
    let memo = ready_memo_path(local);
    let stamp = file_stamp(exe);
    if let Some(ready) = remembered(local, exe) {
        return ready;
    }
    slow();
    let (ready, build) = structurally_ready_read(local, exe, run);
    if let (Some(memo), Some(stamp)) = (&memo, stamp) {
        // Only an answer about an exe that could be read and is still the same file: Discord's
        // updater may have replaced it meanwhile.
        if std::fs::metadata(exe).is_ok() && file_stamp(exe).as_ref() == Some(&stamp) {
            let _ = ReadyMemo::change(memo, |m| m.put(exe, stamp, &source, ready, &build));
        }
    }
    ready
}

/// Whether [`structurally_ready`] answers for `exe` without reading it.
pub fn structurally_known(exe: &Path) -> bool {
    let local = phoecord_core::portable::local_app_data();
    remembered(local.as_deref(), exe).is_some()
}

/// The answer the memo under `local` holds for `exe` as it is now.
fn remembered(local: Option<&OsStr>, exe: &Path) -> Option<bool> {
    let memo = ReadyMemo::load(&ready_memo_path(local)?);
    let (ready, build) = memo.get(exe, file_stamp(exe)?, &ready_source())?;
    // The loader reads the targets themselves: an answer whose targets are gone (a cache file
    // that broke or was deleted) is worked out again, not only remembered.
    (!ready || cached_here(local, build)).then_some(ready)
}

/// What an answer in the memo was given by: the locator code and the release, as the targets'
/// own cache asks for both.
fn ready_source() -> String {
    format!("{}+{}", crate::structural::PHOECORD, phoecord_sigs::SOURCE)
}

/// Whether `locators.json` holds what this PhoeCord found on `build`.
fn cached_here(local: Option<&OsStr>, build: &str) -> bool {
    use crate::structural::Cache;
    Cache::default_path(local.map(OsStr::to_os_string)).is_some_and(|path| {
        Cache::load(&path)
            .get(build, phoecord_sigs::SOURCE)
            .is_some()
    })
}

/// [`structurally_ready`] reading the whole exe, with the key of its build.
fn structurally_ready_read(
    local: Option<&OsStr>,
    exe: &Path,
    run: &dyn Fn(&Pe<'_>) -> Option<Targets>,
) -> (bool, String) {
    let Ok(bytes) = std::fs::read(exe) else {
        return (false, String::new());
    };
    let Ok(version) = version::detect(&bytes) else {
        return (false, String::new());
    };
    (
        structural_in(local, &bytes, &version, run).is_some_and(|t| t.core_found()),
        crate::structural::build_key(&version),
    )
}

/// The client exes a start asked about, the last one first.
pub fn recent_exes() -> Vec<std::path::PathBuf> {
    let local = phoecord_core::portable::local_app_data();
    let memo = ready_memo_path(local.as_deref()).map(|path| ReadyMemo::load(&path));
    let entries = memo.unwrap_or_default().entries;
    let read = entries.iter().rev().filter_map(Kept::read);
    read.map(|e| e.path.clone()).collect()
}

/// `(length, modification time in ns)` of a file: it is the same file while both are the same.
pub type FileStamp = (u64, u64);

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let m = std::fs::metadata(path).ok()?;
    let ns = m
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some((m.len(), u64::try_from(ns).ok()?))
}

/// `%LOCALAPPDATA%\PhoeCord\structural-ready.json`.
fn ready_memo_path(local_app_data: Option<&std::ffi::OsStr>) -> Option<std::path::PathBuf> {
    Some(
        std::path::PathBuf::from(local_app_data?)
            .join("PhoeCord")
            .join("structural-ready.json"),
    )
}

/// What [`structurally_ready`] answered for an exe, remembered by the exe's stamp.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct ReadyMemo {
    entries: Vec<Kept<ReadyEntry>>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct ReadyEntry {
    path: std::path::PathBuf,
    len: u64,
    modified: u64,
    /// The PhoeCord that gave the answer ([`ready_source`]).
    source: String,
    ready: bool,
    /// The build's key in `locators.json`.
    #[serde(default)]
    build: String,
}

impl ReadyMemo {
    /// The most exes kept; the oldest go first.
    const KEEP: usize = 8;

    fn load(path: &Path) -> ReadyMemo {
        ReadyMemo::parse(std::fs::read(path).ok().as_deref())
    }

    fn parse(bytes: Option<&[u8]>) -> ReadyMemo {
        bytes
            .and_then(|b| serde_json::from_slice(b).ok())
            .unwrap_or_default()
    }

    /// Changes the file at `path` as it is now, as [`crate::structural::Cache::change`] does.
    fn change(path: &Path, change: impl Fn(&mut ReadyMemo)) -> io::Result<()> {
        crate::search::change_whole(path, |old| {
            let mut memo = ReadyMemo::parse(old);
            change(&mut memo);
            Ok(serde_json::to_vec(&memo)?)
        })
    }

    fn get(&self, exe: &Path, (len, modified): FileStamp, source: &str) -> Option<(bool, &str)> {
        self.entries
            .iter()
            .filter_map(Kept::read)
            .find(|e| e.path == exe && e.len == len && e.modified == modified && e.source == source)
            .map(|e| (e.ready, e.build.as_str()))
    }

    /// Another PhoeCord's answer stays, as its targets do ([`crate::structural::Cache::put`]).
    fn put(
        &mut self,
        exe: &Path,
        (len, modified): FileStamp,
        source: &str,
        ready: bool,
        build: &str,
    ) {
        let path = exe.to_string_lossy();
        let own = [("path", path.as_ref()), ("source", source)];
        self.entries.retain(|e| !e.says(&own));
        self.entries.extend(Kept::new(ReadyEntry {
            path: exe.to_path_buf(),
            len,
            modified,
            source: source.to_string(),
            ready,
            build: build.to_string(),
        }));
        let extra = self.entries.len().saturating_sub(Self::KEEP);
        self.entries.drain(..extra);
    }
}

/// Checks the bytes of a client exe against every table in `signatures_dir`.
pub fn check(exe: &[u8], signatures_dir: &Path) -> Result<Report, CheckError> {
    let version = version::detect(exe).map_err(CheckError::Exe)?;
    // `detect` has already read `.text`, so neither step can fail here; no panic either way.
    let text = Pe::parse(exe)
        .map_err(|e| CheckError::Exe(e.into()))?
        .section_bytes(".text")
        .ok_or(CheckError::Exe(VersionError::NoTextSection))?;
    let (set, skipped) = SignatureSet::load_with_builtin(Some(signatures_dir));
    let (table, entries) = match set.select(&version) {
        Some((key, sigs)) => {
            let entries = resolve_all(sigs, text, version.text_rva)
                .into_iter()
                .map(|(name, result)| Entry {
                    name: name.to_string(),
                    result,
                })
                .collect();
            (Some(key.to_string()), entries)
        }
        None => (None, Vec::new()),
    };
    let structural = structural(exe, &version);
    Ok(Report {
        version,
        table,
        entries,
        skipped,
        locators: locate_all(exe),
        structural,
    })
}

/// The degradation plan the loader would make for this exe: the build's signature table (the same
/// selection as [`check`]), the hook locators run over its `.text`, then [`Plan::from_hooks`]. A
/// build without a table is [`Plan::unknown_build`]. Signature files that do not load are skipped,
/// as the loader skips them; what they held is then simply not found.
pub fn transport_plan(
    exe: &[u8],
    signatures_dir: &Path,
) -> Result<(ClientVersion, Plan), CheckError> {
    let version = version::detect(exe).map_err(CheckError::Exe)?;
    let text = Pe::parse(exe)
        .map_err(|e| CheckError::Exe(e.into()))?
        .section_bytes(".text")
        .ok_or(CheckError::Exe(VersionError::NoTextSection))?;
    let image_len = Pe::image_size(exe)
        .ok()
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0);
    let (set, _skipped) = SignatureSet::load_with_builtin(Some(signatures_dir));
    let structural = structural(exe, &version).map(|targets| Structural { targets });
    let plan = match (set.select(&version), &structural) {
        (Some((_, sigs)), _) => Some(sigs),
        // No table: what the structural locators find alone, as the loader does.
        (None, Some(_)) => Some(&[][..]),
        (None, None) => None,
    }
    .map_or_else(Plan::unknown_build, |sigs| {
        Plan::from_hooks(&HookPlan::locate(&Scan {
            sigs,
            text,
            text_rva: version.text_rva,
            image_len,
            structural: structural.as_ref(),
            build: version.file_version.as_deref().unwrap_or(""),
        }))
    });
    Ok((version, plan))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pe::testutil::build_pe;
    use std::path::PathBuf;

    #[test]
    fn a_remembered_answer_is_for_the_same_file_stamp_and_locator_code_only() {
        let exe = Path::new("C:/Discord/Discord.exe");
        let mut m = ReadyMemo::default();
        assert_eq!(m.get(exe, (10, 20), "src"), None);
        m.put(exe, (10, 20), "src", true, "b");
        assert_eq!(m.get(exe, (10, 20), "src"), Some((true, "b")));
        assert_eq!(m.get(exe, (11, 20), "src"), None, "another size");
        assert_eq!(
            m.get(exe, (10, 21), "src"),
            None,
            "another modification time"
        );
        assert_eq!(m.get(exe, (10, 20), "new"), None, "other locator code");
        assert_eq!(m.get(Path::new("other.exe"), (10, 20), "src"), None);
        // A new answer for the same exe replaces the old one, and the memo stays small.
        m.put(exe, (12, 30), "src", false, "c");
        assert_eq!(m.get(exe, (10, 20), "src"), None);
        assert_eq!(m.get(exe, (12, 30), "src"), Some((false, "c")));
        // The answer of an update that is still to be put in stands beside this one's.
        m.put(exe, (12, 30), "next", true, "c");
        assert_eq!(m.get(exe, (12, 30), "src"), Some((false, "c")));
        assert_eq!(m.get(exe, (12, 30), "next"), Some((true, "c")));
        for i in 0..20 {
            m.put(Path::new(&format!("{i}.exe")), (1, 1), "src", true, "");
        }
        assert_eq!(m.entries.len(), ReadyMemo::KEEP);
    }

    #[test]
    fn the_memo_survives_a_save_and_a_load() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("PhoeCord").join("structural-ready.json");
        ReadyMemo::change(&file, |m| {
            m.put(Path::new("a.exe"), (1, 2), "src", true, "b");
        })
        .unwrap();
        assert_eq!(
            ReadyMemo::load(&file).get(Path::new("a.exe"), (1, 2), "src"),
            Some((true, "b"))
        );
        assert!(
            ReadyMemo::load(&dir.path().join("none.json"))
                .entries
                .is_empty()
        );
    }

    #[test]
    fn an_answer_of_an_unknown_shape_survives_a_save() {
        let (_t, exe, local) = client();
        let memo = ready_memo_path(Some(&local)).unwrap();
        std::fs::create_dir_all(memo.parent().unwrap()).unwrap();
        let foreign = serde_json::json!({ "path": exe, "source": "99.0.0+x", "answer": [1, "y"] });
        let file = serde_json::json!({ "entries": [foreign] });
        std::fs::write(&memo, file.to_string()).unwrap();
        let ran = std::sync::atomic::AtomicUsize::new(0);
        assert_eq!(remembered(Some(&local), &exe), None);
        let ready = structurally_ready_in(Some(&local), &exe, || {}, &counting(&ran));
        assert_eq!(remembered(Some(&local), &exe), Some(ready));
        let now: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&memo).unwrap()).unwrap();
        assert_eq!(now["entries"].as_array().unwrap().len(), 2);
        assert_eq!(now["entries"][0], foreign);
    }

    /// A client exe in a folder of its own, and the folder its answers are kept in.
    fn client() -> (tempfile::TempDir, PathBuf, std::ffi::OsString) {
        let t = tempfile::tempdir().unwrap();
        let exe_file = t.path().join("Discord.exe");
        std::fs::write(&exe_file, exe()).unwrap();
        let local = t.path().join("local").into_os_string();
        (t, exe_file, local)
    }

    /// A search that counts how often it ran and finds what a full start rests on.
    fn counting(ran: &std::sync::atomic::AtomicUsize) -> impl Fn(&Pe<'_>) -> Option<Targets> {
        move |_| {
            ran.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_millis(300));
            Some(crate::structural::tests::targets(0x1000))
        }
    }

    #[test]
    fn a_search_runs_once_and_again_when_its_cache_file_broke() {
        let (_t, exe, local) = client();
        let ran = std::sync::atomic::AtomicUsize::new(0);
        let ask = |run: &dyn Fn(&Pe<'_>) -> Option<Targets>| {
            structurally_ready_in(Some(&local), &exe, || {}, run)
        };
        let first = ask(&counting(&ran));
        assert_eq!(ask(&|_| panic!("remembered")), first);
        let folder = Path::new(&local).join("PhoeCord");
        // The memo, the targets or both are broken files: the search runs again and mends them.
        for (broken, text) in [
            (
                vec!["locators.json", "structural-ready.json"],
                "{ \"entries\": [ {",
            ),
            (vec!["structural-ready.json", "locators.json"], ""),
        ] {
            let before = ran.load(std::sync::atomic::Ordering::Relaxed);
            for file in broken {
                std::fs::write(folder.join(file), text).unwrap();
            }
            assert_eq!(ask(&counting(&ran)), first);
            assert_eq!(ran.load(std::sync::atomic::Ordering::Relaxed), before + 1);
            assert_eq!(ask(&|_| panic!("mended")), first);
        }
    }

    #[test]
    fn a_ready_answer_without_its_targets_is_worked_out_again() {
        let (_t, exe, local) = client();
        let memo = ready_memo_path(Some(&local)).unwrap();
        ReadyMemo::change(&memo, |m| {
            m.put(&exe, file_stamp(&exe).unwrap(), &ready_source(), true, "x");
        })
        .unwrap();
        let ran = std::sync::atomic::AtomicUsize::new(0);
        structurally_ready_in(Some(&local), &exe, || {}, &counting(&ran));
        assert_eq!(ran.into_inner(), 1);
    }

    #[test]
    fn a_client_replaced_while_it_is_read_is_not_remembered() {
        let (_t, exe_file, local) = client();
        let ran = std::sync::atomic::AtomicUsize::new(0);
        let mut other = exe();
        other.extend([0; 64]);
        // Discord's updater puts another build there while the search runs.
        let run = |pe: &Pe<'_>| {
            std::fs::write(&exe_file, &other).unwrap();
            counting(&ran)(pe)
        };
        structurally_ready_in(Some(&local), &exe_file, || {}, &run);
        let memo = ReadyMemo::load(&ready_memo_path(Some(&local)).unwrap());
        assert!(memo.entries.is_empty());
        // The next start reads the new one.
        structurally_ready_in(Some(&local), &exe_file, || {}, &counting(&ran));
        let memo = ReadyMemo::load(&ready_memo_path(Some(&local)).unwrap());
        assert_eq!(memo.entries.len(), 1);
        assert_eq!(memo.entries[0].read().unwrap().len, other.len() as u64);
    }

    #[cfg(windows)]
    #[test]
    fn two_starts_at_once_search_once() {
        let (_t, exe, local) = client();
        let ran = std::sync::atomic::AtomicUsize::new(0);
        let run = counting(&ran);
        std::thread::scope(|s| {
            for _ in 0..2 {
                s.spawn(|| structurally_ready_in(Some(&local), &exe, || {}, &run));
            }
        });
        assert_eq!(ran.load(std::sync::atomic::Ordering::Relaxed), 1);
    }

    /// A fresh folder with the given signature files; removed on drop.
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str, files: &[(&str, &str)]) -> Dir {
            let dir =
                std::env::temp_dir().join(format!("phoecord-check-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            for (file, text) in files {
                std::fs::write(dir.join(file), text).unwrap();
            }
            Dir(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Made-up code: `55 8B EC` once, `90 90` twice.
    fn exe() -> Vec<u8> {
        build_pe(
            &[0x90, 0x90, 0x55, 0x8B, 0xEC, 0x90, 0x90, 0xC3],
            &[],
            Some((1, 0, 0, 1)),
        )
    }

    #[test]
    fn every_signature_found_passes() {
        let dir = Dir::new(
            "pass",
            &[("a.toml", "[build.\"1.0.0.1\"]\nf = { aob = \"55 8B EC\" }")],
        );
        let r = check(&exe(), &dir.0).unwrap();
        assert_eq!(r.table.as_deref(), Some("1.0.0.1"));
        assert_eq!(
            r.entries,
            [Entry {
                name: "f".into(),
                result: Ok(0x202)
            }]
        );
        assert!(r.passed());
    }

    #[test]
    fn a_miss_and_an_ambiguous_match_fail() {
        let dir = Dir::new(
            "miss",
            &[(
                "a.toml",
                "[build.\"1.0.0.1\"]\n\
                 a = { aob = \"55 8B EC\" }\n\
                 b = { aob = \"90 90\" }\n\
                 c = { aob = \"11 22\" }",
            )],
        );
        let r = check(&exe(), &dir.0).unwrap();
        let results: Vec<_> = r.entries.iter().map(|e| &e.result).collect();
        assert_eq!(
            results,
            [
                &Ok(0x202),
                &Err(ResolveError::Ambiguous(2)),
                &Err(ResolveError::NotFound)
            ]
        );
        assert_eq!(r.found(), 1);
        assert!(!r.passed());
    }

    #[test]
    fn unknown_build_and_empty_table_fail() {
        let other = Dir::new(
            "other",
            &[("a.toml", "[build.\"9.9.9.9\"]\nf = { aob = \"55 8B EC\" }")],
        );
        let r = check(&exe(), &other.0).unwrap();
        assert!(r.table.is_none() && r.entries.is_empty() && !r.passed());
        let empty = Dir::new("empty", &[("a.toml", "[build.\"1.0.0.1\"]")]);
        let r = check(&exe(), &empty.0).unwrap();
        assert!(r.table.is_some() && !r.passed());
    }

    #[test]
    fn a_skipped_file_fails_even_when_the_rest_resolves() {
        let dir = Dir::new(
            "skipped",
            &[
                ("a.toml", "[build.\"1.0.0.1\"]\nf = { aob = \"55 8B EC\" }"),
                ("b.toml", "garbage ["),
            ],
        );
        let r = check(&exe(), &dir.0).unwrap();
        assert_eq!(r.found(), 1);
        assert_eq!(r.skipped[0].0, "b.toml");
        assert!(!r.passed());
    }

    #[test]
    fn a_bad_exe_is_an_error_and_a_missing_folder_leaves_the_built_in_tables() {
        let dir = Dir::new("bad", &[]);
        assert!(matches!(check(b"nope", &dir.0), Err(CheckError::Exe(_))));
        // No hot-fix folder: only the compiled-in tables, which have no table for this test build.
        let r = check(&exe(), &dir.0.join("absent")).unwrap();
        assert_eq!(r.table, None);
        assert!(r.skipped.is_empty());
    }

    #[test]
    fn the_built_in_tables_parse_and_a_folder_replaces_a_build() {
        let (set, errors) = SignatureSet::load_with_builtin(None);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(set.builds().any(|(k, n)| k == "0.1.0.2208" && n > 0));
        let dir = Dir::new(
            "override",
            &[(
                "z.toml",
                "[build.\"0.1.0.2208\"]
only = { aob = \"55 8B EC\" }",
            )],
        );
        let (set, _) = SignatureSet::load_with_builtin(Some(&dir.0));
        assert!(set.builds().any(|(k, n)| k == "0.1.0.2208" && n == 1));
    }

    /// [`exe`] with `SizeOfImage` set, as a real image has it (the locators check results against it).
    fn exe_with_image_size() -> Vec<u8> {
        let mut bytes = exe();
        let at = 0x80 + 24 + 56;
        bytes[at..at + 4].copy_from_slice(&0x10_000u32.to_le_bytes());
        bytes
    }

    #[test]
    fn the_transport_plan_runs_the_hook_locators() {
        use crate::plan::{EntryPoint, Reason, Route};
        let dir = Dir::new(
            "plan",
            &[(
                "a.toml",
                "[build.\"1.0.0.1\"]\n\
                 http_send = { aob = \"55 8B EC\" }\n\
                 http_poll = { aob = \"8B EC 90\" }",
            )],
        );
        let (version, plan) = transport_plan(&exe_with_image_size(), &dir.0).unwrap();
        assert_eq!(version.file_version.as_deref(), Some("1.0.0.1"));
        // Not build 0.1.0.2208 and no structural locators: the request layout is unknown, so
        // both the request and (needing it) the response go through the proxy, even though
        // `http_send`/`http_poll` themselves resolved.
        assert!(matches!(
            plan.route(EntryPoint::Request),
            Route::Proxy(Reason::Locator(why)) if why.contains("http layout")
        ));
        assert!(matches!(
            plan.route(EntryPoint::Response),
            Route::Proxy(Reason::Locator(why)) if why.contains("http layout")
        ));
        assert!(matches!(
            plan.route(EntryPoint::Dispatch),
            Route::Proxy(Reason::Locator(why)) if why.contains("gateway_inflate")
        ));
        assert!(!plan.all_in_process());
    }

    #[test]
    fn a_build_without_a_table_is_an_unknown_build() {
        let dir = Dir::new(
            "plan-unknown",
            &[("a.toml", "[build.\"9.9.9.9\"]\nf = { aob = \"55 8B EC\" }")],
        );
        let (_, plan) = transport_plan(&exe_with_image_size(), &dir.0).unwrap();
        assert_eq!(plan, Plan::unknown_build());
        assert!(matches!(
            transport_plan(b"nope", &dir.0),
            Err(CheckError::Exe(_))
        ));
    }

    #[test]
    fn typed_locators_are_reported_and_miss_on_foreign_code() {
        let dir = Dir::new("loc", &[]);
        let r = check(&exe(), &dir.0).unwrap();
        let names: Vec<&str> = r.locators.iter().map(|l| l.name).collect();
        assert_eq!(
            names,
            [
                "http_send",
                "allocator",
                "settings_page",
                "gateway_registry",
                "colour_builder"
            ]
        );
        assert!(!r.locators_passed(), "made-up code has none of the targets");
        assert!(locate_all(b"not a pe").iter().all(|l| l.result.is_err()));
    }

    /// On a real client exe, when `PHOECORD_TEST_PHOENIX_EXE` names one (never in CI, which has
    /// none): the signatures the 2.4.16 avatar hook needs resolve once in this repository's table
    /// for its build. Without the variable the test checks nothing.
    #[test]
    fn the_avatar_render_resolves_in_a_real_exe_when_one_is_given() {
        let Some(path) = std::env::var_os("PHOECORD_TEST_PHOENIX_EXE") else {
            return;
        };
        let bytes = std::fs::read(&path).expect("the exe named by PHOECORD_TEST_PHOENIX_EXE");
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../signatures");
        let report = check(&bytes, &dir).expect("a client exe");
        let Some(table) = &report.table else {
            panic!("no table for {:?}", report.version.file_version);
        };
        let avatar = report
            .entries
            .iter()
            .find(|e| e.name == "avatar_render")
            .unwrap_or_else(|| panic!("table {table} has no avatar_render"));
        let rva = avatar.result.as_ref().expect("avatar_render found once");
        eprintln!("{table}: avatar_render at {rva:#010x}");
    }
}
