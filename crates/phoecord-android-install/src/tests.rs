//! The steps on a made-up phone and a made-up Discord: nothing of Discord's is in this
//! repository. The phone keeps what Android keeps: the installed APKs, the key they are signed
//! with, and open sessions.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::kept::Store;
use crate::*;

const OURS: &str = "lib/arm64-v8a/libpcl.so";
const LIBAPP: &str = "lib/arm64-v8a/libapp.so";
const ARM: &str = "split_config.arm64_v8a.apk";
const SERIAL: &str = "3A021FDH";
const OTHER_SERIAL: &str = "R58N12ABCDE";

/// The smallest library the patcher takes: a header, one segment with everything, and a dynamic
/// section that needs `liblog.so`.
fn library() -> Vec<u8> {
    let names = b"\0liblog.so\0";
    let (names_at, dynamic_at) = (64 + 2 * 56, 64 + 2 * 56 + names.len() as u64);
    // DT_STRTAB, DT_NEEDED, DT_NULL
    let dynamic: Vec<u8> = [5, names_at, 1, 1, 0, 0]
        .iter()
        .flat_map(|word: &u64| word.to_le_bytes())
        .collect();
    let total = dynamic_at + dynamic.len() as u64;

    let mut out = Vec::new();
    out.extend(b"\x7fELF\x02\x01\x01");
    out.resize(16, 0);
    for half in [3u16, 183] {
        out.extend(half.to_le_bytes());
    }
    out.extend(1u32.to_le_bytes());
    for word in [0u64, 64, 0] {
        out.extend(word.to_le_bytes());
    }
    out.extend(0u32.to_le_bytes());
    for half in [64u16, 56, 2, 0, 0, 0] {
        out.extend(half.to_le_bytes());
    }
    for (kind, at, size) in [(1u32, 0, total), (2, dynamic_at, dynamic.len() as u64)] {
        out.extend(kind.to_le_bytes());
        out.extend(4u32.to_le_bytes());
        for word in [at, at, at, size, size, 8] {
            out.extend(word.to_le_bytes());
        }
    }
    out.extend(names);
    out.extend(dynamic);
    out
}

fn apk(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let manifest = b"\x0b\x0bcom.discord\0";
    writer.start_file("AndroidManifest.xml", stored).unwrap();
    writer.write_all(manifest).unwrap();
    for (name, bytes) in entries {
        writer.start_file(*name, stored).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn is_patched(apk: &[u8]) -> bool {
    ZipArchive::new(Cursor::new(apk))
        .unwrap()
        .index_for_name(OURS)
        .is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Signer {
    Discord,
    /// The key of the computer in the test.
    Us,
    OtherComputer,
}

#[derive(Clone)]
struct App {
    code: u64,
    files: BTreeMap<String, Vec<u8>>,
    signer: Signer,
}

/// When something goes wrong, by the beginning of the command.
enum Trouble {
    /// The connection breaks: before the phone does it, or right after.
    Before(&'static str),
    After(&'static str),
    /// The phone says this instead of doing it.
    Says(&'static str, &'static str),
    /// Discord updates itself.
    Update(&'static str),
}

struct Fake {
    app: Option<App>,
    sessions: BTreeMap<u32, Vec<Vec<u8>>>,
    sdk: u32,
    abis: &'static str,
    free_kb: u64,
    serial: &'static str,
    system: bool,
    trouble: Option<Trouble>,
    /// What it was asked, without the arguments.
    log: Vec<String>,
}

fn discord(code: u64) -> App {
    let library = library();
    App {
        code,
        files: BTreeMap::from([
            ("base.apk".into(), apk(&[("classes.dex", &[7; 300_000])])),
            (ARM.into(), apk(&[(LIBAPP, &library)])),
        ]),
        signer: Signer::Discord,
    }
}

impl Fake {
    fn new() -> Self {
        Self {
            app: Some(discord(359_024)),
            sessions: BTreeMap::new(),
            sdk: 35,
            abis: "arm64-v8a,armeabi-v7a",
            free_kb: 10 << 20,
            serial: SERIAL,
            system: false,
            trouble: None,
            log: Vec::new(),
        }
    }

    fn with(mut self, trouble: Trouble) -> Self {
        self.trouble = Some(trouble);
        self
    }

    fn file(&self, path: &ApkPath) -> &[u8] {
        &self.app.as_ref().unwrap().files[path.name()]
    }

    fn answer(&mut self, command: &Command, input: &mut dyn Read) -> Vec<u8> {
        let text = match command {
            Command::About => format!(
                "Google\nPixel 8\n{}\n{}\n{}\n{}\n",
                self.sdk - 20,
                self.sdk,
                self.abis,
                self.serial
            ),
            Command::Paths => self
                .app
                .iter()
                .flat_map(|app| app.files.keys())
                .fold(String::new(), |all, name| {
                    format!("{all}package:/data/app/~~a==/com.discord-b==/{name}\n")
                }),
            Command::Package => format!(
                "Packages:\n  Package [com.discord] (1):\n    versionCode={} minSdk=28\n    \
                 versionName=359.24 - Stable\n    flags=[ {}HAS_CODE ]\n",
                self.app.as_ref().unwrap().code,
                if self.system { "SYSTEM " } else { "" }
            ),
            Command::Space => format!("Filesystem\n/dev/x 1 2 {} 9% /data\n", self.free_kb),
            Command::Size(path) => self.file(path).len().to_string(),
            Command::Patched(path) => u8::from(is_patched(self.file(path))).to_string(),
            Command::Read(path) => return self.file(path).to_vec(),
            Command::Create(_) => {
                let id = 100 + self.log.len() as u32;
                self.sessions.insert(id, Vec::new());
                format!("Success: created install session [{id}]\n")
            }
            Command::Write { session, size, .. } => {
                let mut bytes = Vec::new();
                input.read_to_end(&mut bytes).unwrap();
                assert_eq!(bytes.len() as u64, *size);
                self.sessions.get_mut(&session.0).unwrap().push(bytes);
                format!("Success: streamed {size} bytes\n")
            }
            Command::Commit(session) => self.commit(session.0),
            Command::Abandon(session) => {
                self.sessions.remove(&session.0);
                "Success\n".into()
            }
            Command::Uninstall => {
                self.app = None;
                "Success\n".into()
            }
        };
        text.into_bytes()
    }

    /// A session is gone after this, whether it worked or not.
    fn commit(&mut self, session: u32) -> String {
        let apks = self.sessions.remove(&session).unwrap();
        let patched = apks.iter().any(|apk| is_patched(apk));
        let signer = if patched { Signer::Us } else { Signer::Discord };
        if self.app.as_ref().is_some_and(|app| app.signer != signer) {
            return "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE: signatures do not match]".into();
        }
        let files = apks.into_iter().map(|apk| {
            let arm = ZipArchive::new(Cursor::new(&apk))
                .unwrap()
                .index_for_name(LIBAPP)
                .is_some();
            (if arm { ARM } else { "base.apk" }.to_owned(), apk)
        });
        self.app = Some(App {
            code: 359_024,
            files: files.collect(),
            signer,
        });
        "Success\n".into()
    }

    fn state(&self) -> Option<Signer> {
        self.app.as_ref().map(|app| app.signer)
    }

    fn asked(&self, what: &str) -> usize {
        self.log.iter().filter(|line| line.contains(what)).count()
    }
}

impl Phone for Fake {
    fn run(
        &mut self,
        command: &Command,
        input: &mut dyn Read,
        output: &mut dyn Write,
        cancel: &Cancel,
    ) -> io::Result<()> {
        if cancel.is_cancelled() {
            return Err(io::Error::other("cancelled"));
        }
        let line = command.to_string();
        let gone = || io::Error::from(io::ErrorKind::NotConnected);
        let now = |what: &&str| line.contains(*what);
        self.log.push(line.clone());
        match &self.trouble {
            Some(Trouble::Before(what)) if now(what) => return Err(gone()),
            Some(Trouble::After(what)) if now(what) => {
                self.answer(command, input);
                return Err(gone());
            }
            Some(Trouble::Says(what, words)) if now(what) => {
                return output.write_all(words.as_bytes());
            }
            Some(Trouble::Update(what)) if now(what) => {
                self.app = Some(discord(359_999));
                self.trouble = None;
            }
            _ => {}
        }
        output.write_all(&self.answer(command, input))
    }
}

struct Computer {
    dir: TempDir,
    installer: Installer,
    cancel: Cancel,
    steps: Vec<Step>,
}

impl Computer {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("libpcl.so"), library()).unwrap();
        let installer = Installer {
            data: dir.path().join("data"),
            keystore: dir.path().join("key.jks"),
            loader: dir.path().join("libpcl.so"),
        };
        Self {
            dir,
            installer,
            cancel: Cancel::default(),
            steps: Vec::new(),
        }
    }

    fn run<T>(&mut self, work: impl FnOnce(&Installer, &mut Run<'_>) -> T) -> T {
        self.cancel = Cancel::default();
        self.steps.clear();
        let steps = &mut self.steps;
        work(
            &self.installer,
            &mut Run {
                cancel: &self.cancel,
                report: &mut |step| steps.push(step),
            },
        )
    }

    fn look(&mut self, phone: &mut Fake) -> Result<Look, Problem> {
        self.installer.look(phone, &Cancel::default())
    }

    fn install(&mut self, phone: &mut Fake) -> Result<Outcome, Problem> {
        self.run(|installer, run| installer.install(phone, run))
    }

    fn ready(&mut self, phone: &mut Fake) -> Ready {
        match self.install(phone).unwrap() {
            Outcome::MustReplace(ready) => ready,
            Outcome::Installed => panic!("installed over Discord's own"),
        }
    }

    fn replace(&mut self, phone: &mut Fake, ready: &Ready) -> Result<(), Failure> {
        self.run(|installer, run| installer.replace(phone, ready, run))
    }

    fn recover(&mut self, phone: &mut Fake, put: Put) -> Result<(), Failure> {
        self.run(|installer, run| installer.recover(phone, put, run))
    }

    fn problem(&mut self, phone: &mut Fake) -> Problem {
        self.install(phone).unwrap_err()
    }

    fn originals(&self) -> PathBuf {
        Store::new(&self.installer.data).originals()
    }

    /// Unfinished folders.
    fn left(&self) -> usize {
        files(&self.installer.data.join("work"))
    }
}

fn files(dir: &Path) -> usize {
    fs::read_dir(dir).map_or(0, Iterator::count)
}

/// Installed for the first time and all the way.
fn patched() -> (Computer, Fake) {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    let ready = computer.ready(&mut phone);
    computer.replace(&mut phone, &ready).unwrap();
    assert_eq!(phone.state(), Some(Signer::Us));
    phone.log.clear();
    (computer, phone)
}

#[test]
fn the_first_install_asks_before_it_removes_anything() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    let before = phone.app.clone().unwrap();
    let look = computer.look(&mut phone).unwrap();
    assert_eq!(look.phone, "Google Pixel 8");
    let Discord::Installed { version, patched } = look.state else {
        panic!("{look:?}");
    };
    assert_eq!((version.code, patched), (359_024, false));

    let ready = computer.ready(&mut phone);
    assert!(!ready.other_key);
    assert_eq!(ready.version().name, "359.24 - Stable");
    // Discord is untouched, its copy is on the computer, and nothing is left on the phone.
    assert_eq!(phone.state(), Some(Signer::Discord));
    assert_eq!(phone.asked("uninstall"), 0);
    assert!(phone.sessions.is_empty());
    let kept = Store::new(&computer.installer.data)
        .find(359_024, &["base.apk", ARM])
        .unwrap();
    for path in kept.apks() {
        let name = path.file_name().unwrap().to_str().unwrap();
        assert_eq!(fs::read(&path).unwrap(), before.files[name]);
    }

    computer.replace(&mut phone, &ready).unwrap();
    assert_eq!(phone.state(), Some(Signer::Us));
    let last: Vec<&str> = phone.log[phone.log.len() - 2..]
        .iter()
        .map(String::as_str)
        .collect();
    assert!(last[0].contains("uninstall") && last[1].contains("install-commit"));
    let end = &computer.steps[computer.steps.len() - 2..];
    assert_eq!(end, [Step::Removing, Step::Installing]);
    drop(ready);
    assert_eq!(computer.left(), 0);
    let look = computer.look(&mut phone).unwrap();
    assert!(matches!(
        look.state,
        Discord::Installed { patched: true, .. }
    ));
}

#[test]
fn progress_goes_from_nothing_to_all() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    computer.ready(&mut phone);
    let all = phone
        .app
        .unwrap()
        .files
        .values()
        .map(Vec::len)
        .sum::<usize>() as u64;
    let copied = computer.steps.iter().rev().find_map(|step| match step {
        Step::Copying { done, total } => Some((*done, *total)),
        _ => None,
    });
    assert_eq!(copied, Some((all, all)));
    let sent = computer.steps.iter().rev().find_map(|step| match step {
        Step::Sending { done, total } => Some((*done, *total)),
        _ => None,
    });
    assert!(sent.is_some_and(|(done, total)| done == total && total > all));
    assert!(
        computer
            .steps
            .contains(&Step::Patching { done: 2, total: 2 })
    );
}

#[test]
fn an_update_keeps_the_user_signed_in() {
    let (mut computer, mut phone) = patched();
    fs::write(&computer.installer.loader, [library(), vec![1]].concat()).unwrap();
    assert!(matches!(
        computer.install(&mut phone).unwrap(),
        Outcome::Installed
    ));
    assert_eq!(phone.asked("uninstall"), 0);
    assert_eq!(phone.asked("cat "), 0, "the kept originals are used");
    assert_eq!(phone.state(), Some(Signer::Us));
    assert_eq!(computer.left(), 0);
}

#[test]
fn a_patched_discord_without_its_original_is_left_alone() {
    let (mut computer, mut phone) = patched();
    fs::remove_dir_all(computer.originals()).unwrap();
    let Problem::NoOriginal { version, folder } = computer.problem(&mut phone) else {
        panic!("another problem");
    };
    assert_eq!(version, "359.24 - Stable");
    assert_eq!(folder, computer.originals());
    assert_eq!(phone.asked("install-create"), 0);
}

#[test]
fn a_damaged_copy_is_not_used() {
    let (mut computer, mut phone) = patched();
    let set = fs::read_dir(computer.originals()).unwrap().next().unwrap();
    let base = set.unwrap().path().join("base.apk");
    let size = fs::metadata(&base).unwrap().len() as usize;
    fs::write(&base, vec![0; size]).unwrap();
    let problem = computer.problem(&mut phone);
    assert!(matches!(problem, Problem::NoOriginal { .. }), "{problem:?}");
}

#[test]
fn one_patched_on_another_computer_has_to_be_replaced() {
    let (mut computer, mut phone) = patched();
    phone.app.as_mut().unwrap().signer = Signer::OtherComputer;
    let ready = computer.ready(&mut phone);
    assert!(ready.other_key);
    computer.replace(&mut phone, &ready).unwrap();
    assert_eq!(phone.state(), Some(Signer::Us));
}

#[test]
fn phones_that_cannot_have_it_are_told_apart() {
    let mut computer = Computer::new();
    let mut old = Fake::new();
    old.sdk = 27;
    assert_eq!(computer.problem(&mut old), Problem::TooOld("7".into()));
    let mut narrow = Fake::new();
    narrow.abis = "armeabi-v7a,armeabi";
    assert_eq!(computer.problem(&mut narrow), Problem::NotArm64);
    let mut empty = Fake::new();
    empty.app = None;
    assert_eq!(computer.look(&mut empty).unwrap().state, Discord::Missing);
    assert_eq!(computer.problem(&mut empty), Problem::NoDiscord);
    let mut preinstalled = Fake::new();
    preinstalled.system = true;
    assert_eq!(computer.problem(&mut preinstalled), Problem::SystemDiscord);
    let mut full = Fake::new();
    full.free_kb = 1000;
    let problem = computer.problem(&mut full);
    assert!(
        matches!(
            problem,
            Problem::PhoneSpace {
                free: Some(1_024_000),
                ..
            }
        ),
        "{problem:?}"
    );
    for phone in [old, narrow, empty, preinstalled, full] {
        assert_eq!(phone.asked("install"), 0);
    }
}

#[test]
fn a_missing_loader_is_found_first() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    fs::remove_file(&computer.installer.loader).unwrap();
    let path = computer.dir.path().join("libpcl.so");
    assert_eq!(computer.problem(&mut phone), Problem::NoLoader(path));
    assert!(phone.log.is_empty());
}

#[test]
fn a_discord_the_patcher_does_not_know_stays() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    phone.app.as_mut().unwrap().files.remove(ARM);
    let problem = computer.problem(&mut phone);
    assert!(matches!(problem, Problem::Patcher(_)), "{problem:?}");
    assert_eq!(phone.state(), Some(Signer::Discord));
    assert_eq!(computer.left(), 0);
}

#[test]
fn a_refusal_of_the_phone_comes_before_anything_is_removed() {
    let mut computer = Computer::new();
    let words = "Failure [INSTALL_FAILED_USER_RESTRICTED: Install canceled by user]";
    let mut phone = Fake::new().with(Trouble::Says("install-commit", words));
    let Problem::Refused(refusal) = computer.problem(&mut phone) else {
        panic!("another problem");
    };
    assert_eq!(refusal.code, "INSTALL_FAILED_USER_RESTRICTED");
    assert_eq!(phone.asked("uninstall"), 0);

    let words = "Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]";
    let mut phone = Fake::new().with(Trouble::Says("install-create", words));
    let problem = computer.problem(&mut phone);
    assert!(matches!(problem, Problem::PhoneSpace { free: None, .. }));

    let mut phone = Fake::new().with(Trouble::Says("install-write", "Error: no"));
    assert!(matches!(computer.problem(&mut phone), Problem::Refused(_)));
    assert!(phone.sessions.is_empty(), "the session is given back");
}

#[test]
fn odd_answers_are_not_worked_with() {
    let mut computer = Computer::new();
    for (what, words) in [
        ("getprop", "error: closed"),
        ("package path", "package:/data/app/x';reboot;'/base.apk"),
        ("dumpsys", "Unable to find package"),
        ("stat -c", "99999999999999"),
        ("stat -c", "none"),
    ] {
        let mut phone = Fake::new().with(Trouble::Says(what, words));
        let problem = computer.problem(&mut phone);
        assert!(matches!(problem, Problem::Answer(_)), "{what}: {problem:?}");
    }
    // More or less than it said.
    for words in ["5", "400000000"] {
        let mut phone = Fake::new().with(Trouble::Says("stat -c", words));
        let problem = computer.problem(&mut phone);
        assert!(matches!(problem, Problem::Gone(_)), "{words}: {problem:?}");
    }
    assert_eq!(files(&computer.originals()), 0);
    assert_eq!(computer.left(), 0);
}

#[test]
fn a_cable_pulled_before_the_end_changes_nothing() {
    for what in [
        "getprop",
        "cat ",
        "install-create",
        "install-write",
        "install-commit",
    ] {
        let mut computer = Computer::new();
        let mut phone = Fake::new().with(Trouble::Before(what));
        let problem = computer.problem(&mut phone);
        assert!(matches!(problem, Problem::Gone(_)), "{what}: {problem:?}");
        assert_eq!(phone.state(), Some(Signer::Discord));
        assert_eq!(computer.left(), 0);
        phone.trouble = None;
        computer.ready(&mut phone);
    }
}

#[test]
fn cancelling_works_until_discord_is_removed() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    // At the first piece that is sent.
    let stop = |installer: &Installer, phone: &mut Fake, ready: Option<&Ready>| {
        let cancel = Cancel::default();
        let mut report = |step| {
            if matches!(step, Step::Sending { .. }) {
                assert!(cancel.cancel());
            }
        };
        let mut run = Run {
            cancel: &cancel,
            report: &mut report,
        };
        match ready {
            None => installer.install(phone, &mut run).unwrap_err(),
            Some(ready) => {
                let failure = installer.replace(phone, ready, &mut run).unwrap_err();
                assert!(!failure.removed);
                failure.problem
            }
        }
    };
    let problem = stop(&computer.installer, &mut phone, None);
    assert_eq!(problem, Problem::Cancelled);
    assert!(phone.sessions.is_empty());
    let ready = computer.ready(&mut phone);
    let problem = stop(&computer.installer, &mut phone, Some(&ready));
    assert_eq!(problem, Problem::Cancelled);
    assert!(phone.sessions.is_empty());
    assert_eq!(phone.asked("uninstall"), 0);
    assert!(
        Store::new(&computer.installer.data)
            .waiting(SERIAL)
            .is_none()
    );

    let cancel = Cancel::default();
    let mut refused = 0;
    let mut report = |step| {
        if matches!(step, Step::Removing | Step::Installing) {
            assert!(!cancel.cancel());
            refused += 1;
        }
    };
    let mut run = Run {
        cancel: &cancel,
        report: &mut report,
    };
    computer
        .installer
        .replace(&mut phone, &ready, &mut run)
        .unwrap();
    assert_eq!(refused, 2);
    assert_eq!(phone.state(), Some(Signer::Us));
}

#[test]
fn a_discord_that_changed_meanwhile_is_not_removed() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    let ready = computer.ready(&mut phone);
    phone.app = Some(discord(359_999));
    let failure = computer.replace(&mut phone, &ready).unwrap_err();
    assert_eq!(failure, Failure::from(Problem::Changed));
    assert_eq!(phone.state(), Some(Signer::Discord));
    // The same when it changes while the APKs are on their way.
    phone.app = Some(discord(359_024));
    let mut phone = phone.with(Trouble::Update("install-write"));
    let failure = computer.replace(&mut phone, &ready).unwrap_err();
    assert_eq!(failure, Failure::from(Problem::Changed));
    assert_eq!(phone.app.unwrap().code, 359_999);
}

#[test]
fn another_phone_with_the_same_discord_is_left_alone() {
    let (mut computer, mut phone, mut other) = (Computer::new(), Fake::new(), Fake::new());
    other.serial = OTHER_SERIAL;
    let ready = computer.ready(&mut phone);
    let failure = computer.replace(&mut other, &ready).unwrap_err();
    assert_eq!(failure, Failure::from(Problem::Changed));
    assert_eq!(other.state(), Some(Signer::Discord));
    assert_eq!(other.asked("install-create"), 0);
}

#[test]
fn a_way_back_that_is_damaged_stops_it() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    let ready = computer.ready(&mut phone);
    fs::remove_dir_all(computer.originals()).unwrap();
    let failure = computer.replace(&mut phone, &ready).unwrap_err();
    assert!(matches!(failure.problem, Problem::File(_)) && !failure.removed);
    assert_eq!(phone.state(), Some(Signer::Discord));
}

#[test]
fn a_phone_that_keeps_discord_is_no_disaster() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    let ready = computer.ready(&mut phone);
    let words = "Failure [DELETE_FAILED_DEVICE_POLICY_MANAGER]";
    phone.trouble = Some(Trouble::Says("package uninstall", words));
    let failure = computer.replace(&mut phone, &ready).unwrap_err();
    assert!(!failure.removed);
    let Problem::NotRemoved(refusal) = failure.problem else {
        panic!("another problem");
    };
    assert_eq!(refusal.code, "DELETE_FAILED_DEVICE_POLICY_MANAGER");
    assert!(phone.sessions.is_empty());
    assert!(
        Store::new(&computer.installer.data)
            .waiting(SERIAL)
            .is_none()
    );
}

#[test]
fn an_interruption_after_the_uninstall_is_mended_either_way() {
    for (trouble, put, want) in [
        (
            Trouble::After("package uninstall"),
            Put::PhoeCord,
            Signer::Us,
        ),
        (Trouble::Before("install-commit"), Put::PhoeCord, Signer::Us),
        (
            Trouble::Says("install-commit", "Failure [INSTALL_FAILED_X]"),
            Put::Original,
            Signer::Discord,
        ),
    ] {
        let (mut computer, mut phone) = (Computer::new(), Fake::new());
        let ready = computer.ready(&mut phone);
        phone.trouble = Some(trouble);
        let failure = computer.replace(&mut phone, &ready).unwrap_err();
        assert!(failure.removed, "{failure:?}");
        assert_eq!(phone.state(), None);
        drop(ready);

        // Another start of the program: only the disk knows.
        phone.trouble = None;
        let look = computer.look(&mut phone).unwrap();
        let Discord::Waiting(version) = look.state else {
            panic!("{look:?}");
        };
        assert_eq!(version.code, 359_024);
        // It may be interrupted again.
        phone.trouble = Some(Trouble::Before("install-write"));
        assert!(computer.recover(&mut phone, put).unwrap_err().removed);
        phone.trouble = None;
        computer.recover(&mut phone, put).unwrap();
        assert_eq!(phone.state(), Some(want));
        let look = computer.look(&mut phone).unwrap();
        assert!(matches!(look.state, Discord::Installed { .. }));
        assert!(
            Store::new(&computer.installer.data)
                .waiting(SERIAL)
                .is_none()
        );
        assert_eq!(computer.left(), 0);
    }
}

#[test]
fn an_install_that_went_through_unseen_is_seen_later() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    let ready = computer.ready(&mut phone);
    phone.trouble = Some(Trouble::After("install-commit"));
    assert!(computer.replace(&mut phone, &ready).unwrap_err().removed);
    phone.trouble = None;
    let look = computer.look(&mut phone).unwrap();
    assert!(matches!(
        look.state,
        Discord::Installed { patched: true, .. }
    ));
    let failure = computer.recover(&mut phone, Put::Original).unwrap_err();
    assert_eq!(failure, Failure::from(Problem::Changed));
    assert_eq!(phone.state(), Some(Signer::Us));
}

#[test]
fn nothing_is_put_on_a_phone_that_waits_for_nothing() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    phone.app = None;
    let failure = computer.recover(&mut phone, Put::Original).unwrap_err();
    assert_eq!(failure, Failure::from(Problem::NoDiscord));
}
