//! The steps on a made-up phone and a made-up Discord: nothing of Discord's is in this
//! repository. The phone keeps what Android keeps: the installed APKs, the key they are signed
//! with, and open sessions.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering};

use phoecord_android_patcher::fixtures::{self, Manifest};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::kept::{Store, hex};
use crate::*;

const OURS: &str = "lib/arm64-v8a/libpcl.so";
const LIBAPP: &str = "lib/arm64-v8a/libapp.so";
const ARM: &str = "split_config.arm64_v8a.apk";
const SERIAL: &str = "3A021FDH";
const ANDROID_ID: &str = "0123456789abcdef";
/// Both together, as the notes name the phone.
const IDENTITY: &str = "3A021FDH\n0123456789abcdef";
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

static DISCORD: LazyLock<fixtures::Signer> = LazyLock::new(fixtures::Signer::new);
static STRANGER: LazyLock<fixtures::Signer> = LazyLock::new(fixtures::Signer::new);

/// One of Discord's APKs, as its signer left it; the base without a split's name.
fn apk(split: Option<&str>, code: u64, by: &fixtures::Signer) -> Vec<u8> {
    let library = library();
    let entries: &[(&str, &[u8])] = match split {
        None => &[("classes.dex", &[7; 300_000])],
        Some("config.arm64_v8a") => &[(LIBAPP, &library)],
        Some(_) => &[("res/x", b"picture")],
    };
    let about = Manifest {
        package: "com.discord".into(),
        split: split.map(Into::into),
        version_code: code,
        version_name: split.is_none().then(|| version_name(code)),
    };
    signed(&fixtures::apk(&about, entries), by)
}

fn signed(apk: &[u8], by: &fixtures::Signer) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.apk");
    fs::write(&path, apk).unwrap();
    by.sign(&path);
    fs::read(&path).unwrap()
}

/// `359.24 - Stable` of 359024.
fn version_name(code: u64) -> String {
    format!("{}.{} - Stable", code / 1000, code % 1000)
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
    /// Its folder: Android makes up another one with every install.
    place: u32,
}

/// A folder no Discord had before.
fn new_place() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// When something goes wrong, by the beginning of the command.
enum Trouble {
    /// The connection breaks: before the phone does it, or right after.
    Before(&'static str),
    After(&'static str),
    /// The phone does it, and the ADB server of the computer ends every answer from then on as if
    /// it were complete.
    Cut(&'static str),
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
    /// Behind an ADB server that lost it: every answer is empty.
    cut: bool,
    android_id: &'static str,
    /// The same of the user in front, when that is not the first one.
    front_id: Option<&'static str>,
    /// Who signed the Discord another profile of the phone has.
    profile: Option<Signer>,
    /// What it was asked, without the arguments.
    log: Vec<String>,
}

fn discord(code: u64) -> App {
    App {
        code,
        files: BTreeMap::from([
            ("base.apk".into(), apk(None, code, &DISCORD)),
            (ARM.into(), apk(Some("config.arm64_v8a"), code, &DISCORD)),
        ]),
        signer: Signer::Discord,
        place: new_place(),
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
            cut: false,
            android_id: ANDROID_ID,
            front_id: None,
            profile: None,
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
                "Google\nPixel 8\n{}\n{}\n{}\n{}\n{}\n",
                self.sdk - 20,
                self.sdk,
                self.abis,
                self.serial,
                self.front_id
                    .filter(|_| !command.to_string().contains("--user 0"))
                    .unwrap_or(self.android_id)
            ),
            Command::Paths => {
                let mut all = String::new();
                if let Some(app) = &self.app {
                    for name in app.files.keys() {
                        let folder = format!("/data/app/~~a==/com.discord-{}==", app.place);
                        all += &format!("package:{folder}/{name}\n");
                    }
                }
                all + "end\n"
            }
            Command::Package => format!(
                "Packages:\n  Package [com.discord] (1):\n    versionCode={} minSdk=28\n    \
                 versionName={}\n    flags=[ {}HAS_CODE ]\n",
                self.app.as_ref().unwrap().code,
                version_name(self.app.as_ref().unwrap().code),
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
                if self.profile.is_some() {
                    "Failure [DELETE_FAILED_OWNER_BLOCKED]\n".into()
                } else {
                    "Success\n".into()
                }
            }
        };
        text.into_bytes()
    }

    /// A session is gone after this, whether it worked or not.
    fn commit(&mut self, session: u32) -> String {
        let apks = self.sessions.remove(&session).unwrap();
        let patched = apks.iter().any(|apk| is_patched(apk));
        let signer = if patched { Signer::Us } else { Signer::Discord };
        let there = self.app.as_ref().map(|app| app.signer).or(self.profile);
        if there.is_some_and(|there| there != signer) {
            return "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE: signatures do not match]".into();
        }
        let code = fixtures::about(&apks[0]).version_code;
        let files = apks.into_iter().map(|apk| {
            let about = fixtures::about(&apk);
            assert_eq!(about.version_code, code);
            let name = about
                .split
                .map_or("base.apk".into(), |split| format!("split_{split}.apk"));
            (name, apk)
        });
        self.app = Some(App {
            code,
            files: files.collect(),
            signer,
            place: new_place(),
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
        if self.cut {
            return Ok(());
        }
        match &self.trouble {
            Some(Trouble::Before(what)) if now(what) => return Err(gone()),
            Some(Trouble::After(what)) if now(what) => {
                self.answer(command, input);
                return Err(gone());
            }
            Some(Trouble::Cut(what)) if now(what) => {
                self.answer(command, input);
                self.cut = true;
                return Ok(());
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
            certificate: hex(&DISCORD.certificate()),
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
            other => panic!("{other:?}"),
        }
    }

    fn update_from(&mut self, phone: &mut Fake, files: &[PathBuf]) -> Result<Outcome, Problem> {
        self.run(|installer, run| installer.update_from(phone, files, run))
    }

    /// Why the files are not taken. Nothing of them may have reached the phone or been kept.
    fn bad(&mut self, phone: &mut Fake, files: &[PathBuf]) -> BadFiles {
        let kept = self::files(&self.originals());
        let sent = phone.asked("install");
        let problem = self.update_from(phone, files).unwrap_err();
        assert_eq!(phone.asked("install"), sent);
        assert_eq!(self::files(&self.originals()), kept);
        assert_eq!(self.left(), 0);
        match problem {
            Problem::Files(bad) => bad,
            other => panic!("{other:?}"),
        }
    }

    fn restore(&mut self, phone: &mut Fake) -> Result<Outcome, Problem> {
        self.run(|installer, run| installer.restore(phone, run))
    }

    /// Writes a file of the user's.
    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.path().join("downloads").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    /// The two files of one Discord, under names that say nothing.
    fn pair(&self, code: u64, by: &fixtures::Signer) -> Vec<PathBuf> {
        vec![
            self.file("one.apk", &apk(None, code, by)),
            self.file("two.apk", &apk(Some("config.arm64_v8a"), code, by)),
        ]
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
    assert!(!ready.other_key && ready.is_discords);
    assert_eq!(ready.version().name, "359.24 - Stable");
    // Discord is untouched, its copy is on the computer, and nothing is left on the phone.
    assert_eq!(phone.state(), Some(Signer::Discord));
    assert_eq!(phone.asked("uninstall"), 0);
    assert!(phone.sessions.is_empty());
    let kept = Store::new(&computer.installer.data)
        .find(359_024, &["base.apk", ARM])
        .remove(0);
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
        let lost = if what == "install-commit" {
            matches!(problem, Problem::Unclear(_))
        } else {
            matches!(problem, Problem::Gone(_))
        };
        assert!(lost, "{what}: {problem:?}");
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
            .waiting(IDENTITY)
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
    let before = phone.app.replace(discord(359_999));
    let failure = computer.replace(&mut phone, &ready).unwrap_err();
    assert_eq!(failure, Failure::from(Problem::Changed));
    assert_eq!(phone.state(), Some(Signer::Discord));
    // The same when it changes while the APKs are on their way.
    phone.app = before;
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
            .waiting(IDENTITY)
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
        let Discord::Waiting(version, Put::PhoeCord) = look.state else {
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
                .waiting(IDENTITY)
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
    assert_eq!(failure.problem, Problem::NoDiscord);
}

const NEW: u64 = 361_205;

/// A plain zip with these files in it.
fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn a_newer_discord_from_files_keeps_the_user_signed_in() {
    let (mut computer, mut phone) = patched();
    let files = computer.pair(NEW, &DISCORD);
    let outcome = computer.update_from(&mut phone, &files).unwrap();
    assert!(matches!(outcome, Outcome::Installed), "{outcome:?}");
    assert_eq!(phone.asked("uninstall"), 0);
    let look = computer.look(&mut phone).unwrap();
    let Discord::Installed { version, patched } = look.state else {
        panic!("{look:?}");
    };
    assert_eq!((version.code, patched), (NEW, true));
    assert_eq!(version.name, "361.205 - Stable");
    assert_eq!(computer.steps[0], Step::Reading);
    assert!(
        computer
            .steps
            .contains(&Step::Checking { done: 2, total: 2 })
    );
    assert_eq!(computer.left(), 0);

    // They are kept like the ones from a phone: the next update of PhoeCord needs no files.
    let outcome = computer.install(&mut phone).unwrap();
    assert!(matches!(outcome, Outcome::Installed));
    assert_eq!(phone.asked("cat "), 0);
    // The user's files are where they were.
    assert!(files.iter().all(|file| file.is_file()));
}

#[test]
fn an_archive_is_taken_and_what_is_for_other_phones_left_out() {
    let (mut computer, mut phone) = patched();
    let part = |split| apk(split, NEW, &DISCORD);
    let library = part(Some("config.arm64_v8a"));
    let bytes = archive(&[
        ("info.json", b"{}"),
        ("../../outside.apk", &part(None)),
        ("C:\\x\\split_config.arm64_v8a.apk", &library),
        ("a/b/split_config.de.apk", &part(Some("config.de"))),
        ("split_config.x86.apk", &part(Some("config.x86"))),
    ]);
    for name in ["discord.apks", "discord.xapk", "discord.apkm"] {
        let file = computer.file(name, &bytes);
        let outcome = computer.update_from(&mut phone, &[file]).unwrap();
        assert!(matches!(outcome, Outcome::Installed));
        let names: Vec<&String> = phone.app.as_ref().unwrap().files.keys().collect();
        assert_eq!(names, ["base.apk", ARM]);
    }
    // Nothing was written where the names lead.
    let beside: Vec<_> = fs::read_dir(computer.dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(beside.len(), 4, "{beside:?}");
    assert!(
        !computer
            .dir
            .path()
            .parent()
            .unwrap()
            .join("outside.apk")
            .exists()
    );
}

#[test]
fn files_that_are_not_discords_are_refused() {
    let (mut computer, mut phone) = patched();
    let base = apk(None, NEW, &DISCORD);
    let arm = apk(Some("config.arm64_v8a"), NEW, &DISCORD);
    let good = computer.file("arm.apk", &arm);
    let mut with = |bytes: &[u8]| {
        let file = computer.file("base.apk", bytes);
        computer.bad(&mut phone, &[good.clone(), file])
    };

    // No APK, a locked archive, nothing in it, an APK in an APK's archive that is none.
    assert!(matches!(with(b"encrypted"), BadFiles::NotApk { file, .. } if file == "base.apk"));
    let empty = archive(&[("readme.txt", b"x")]);
    assert!(matches!(with(&empty), BadFiles::NotApk { .. }));
    let odd = archive(&[("x/a.apk", b"x")]);
    assert!(matches!(with(&odd), BadFiles::NotApk { file, .. } if file == "base.apk: a.apk"));

    let other = |package: &str| Manifest {
        package: package.into(),
        split: None,
        version_code: NEW,
        version_name: None,
    };
    let bytes = signed(&fixtures::apk(&other("com.discord.other"), &[]), &DISCORD);
    assert_eq!(with(&bytes), BadFiles::NotDiscord("base.apk".into()));
    let ours = signed(
        &fixtures::apk(&other("com.discord"), &[(OURS, b"x")]),
        &DISCORD,
    );
    assert_eq!(with(&ours), BadFiles::Patched("base.apk".into()));
    let mut odd = other("com.discord");
    odd.split = Some("../x".into());
    let odd = signed(&fixtures::apk(&odd, &[]), &DISCORD);
    assert!(matches!(with(&odd), BadFiles::NotApk { .. }));

    // Not signed, and changed after it was.
    let bare = fixtures::apk(&other("com.discord"), &[]);
    assert!(matches!(with(&bare), BadFiles::Signature { .. }));
    let mut changed = base.clone();
    let at = changed.windows(9).position(|w| w == [7; 9]).unwrap();
    changed[at] = 8;
    assert!(matches!(with(&changed), BadFiles::Signature { .. }));

    // By somebody else: one of the files, or all of them.
    let strangers = apk(None, NEW, &STRANGER);
    assert!(matches!(with(&strangers), BadFiles::MixedCertificates(_)));
}

#[test]
fn files_that_do_not_belong_together_or_to_the_phone_are_refused() {
    let (mut computer, mut phone) = patched();
    let base = computer.file("base.apk", &apk(None, NEW, &DISCORD));
    let arm = apk(Some("config.arm64_v8a"), NEW, &DISCORD);
    let arm = computer.file("arm.apk", &arm);
    let older = apk(Some("config.arm64_v8a"), NEW - 1, &DISCORD);
    let older = computer.file("older.apk", &older);
    let mut bad = |files: &[&PathBuf]| {
        let files: Vec<PathBuf> = files.iter().map(|file| (*file).clone()).collect();
        computer.bad(&mut phone, &files)
    };
    assert_eq!(bad(&[]), BadFiles::NoBase);
    assert_eq!(bad(&[&arm]), BadFiles::NoBase);
    assert_eq!(bad(&[&base]), BadFiles::NoArm64);
    assert_eq!(bad(&[&base, &older]), BadFiles::MixedVersions);
    assert_eq!(
        bad(&[&base, &arm, &base]),
        BadFiles::Twice("base.apk".into())
    );

    let english = "split_config.en.apk";
    let app = phone.app.as_mut().unwrap();
    app.files
        .insert(english.into(), apk(Some("config.en"), 359_024, &DISCORD));
    let bad = computer.bad(&mut phone, &[base, arm]);
    assert_eq!(bad, BadFiles::Missing(english.into()));
    phone.app.as_mut().unwrap().files.remove(english);

    let files = computer.pair(359_023, &DISCORD);
    let bad = computer.bad(&mut phone, &files);
    let (files, phone) = ("359.23 - Stable".into(), "359.24 - Stable".into());
    assert_eq!(bad, BadFiles::Older { files, phone });
}

#[test]
fn files_signed_by_somebody_else_are_taken_only_after_a_question() {
    let (mut computer, mut phone) = patched();
    let kept = files_kept(&computer);
    let files = computer.pair(NEW, &STRANGER);
    let Outcome::Unknown(picked) = computer.update_from(&mut phone, &files).unwrap() else {
        panic!("not asked");
    };
    assert_eq!(picked.version().code, NEW);
    assert!(!picked.is_from_phone());
    assert_eq!(picked.certificate(), Ok(&*hex(&STRANGER.certificate())));
    assert_eq!(phone.asked("install"), 0);
    // No is no.
    drop(picked);
    assert_eq!(computer.left(), 0);
    assert_eq!(files_kept(&computer), kept);

    let Outcome::Unknown(picked) = computer.update_from(&mut phone, &files).unwrap() else {
        panic!("not asked");
    };
    let outcome = computer.run(|installer, run| installer.use_anyway(&mut phone, picked, run));
    assert!(matches!(outcome.unwrap(), Outcome::Installed));
    assert_eq!(phone.app.as_ref().unwrap().code, NEW);
    // The next update of PhoeCord on this phone takes them without another question.
    assert!(matches!(
        computer.install(&mut phone),
        Ok(Outcome::Installed)
    ));
    // But a yes is no certificate: files are asked about again.
    let again = computer.update_from(&mut phone, &files).unwrap();
    assert!(matches!(again, Outcome::Unknown(_)));
}

/// Somebody else's Discord on a phone: nothing goes on, and nothing is kept, before a yes.
#[test]
fn a_changed_discord_on_the_phone_is_told_first() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    let own = phone.app.as_mut().unwrap();
    for (name, split) in [("base.apk", None), (ARM, Some("config.arm64_v8a"))] {
        own.files
            .insert(name.into(), apk(split, 359_024, &STRANGER));
    }
    let Outcome::Unknown(picked) = computer.install(&mut phone).unwrap() else {
        panic!("not told");
    };
    assert!(picked.is_from_phone());
    assert_eq!(picked.certificate(), Ok(&*hex(&STRANGER.certificate())));
    assert_eq!(phone.asked("install"), 0);
    assert_eq!(files_kept(&computer), 0);

    let outcome = computer.run(|installer, run| installer.use_anyway(&mut phone, picked, run));
    let Outcome::MustReplace(ready) = outcome.unwrap() else {
        panic!("not asked");
    };
    assert!(!ready.is_discords && ready.is_from_phone());
    computer.replace(&mut phone, &ready).unwrap();
    assert!(matches!(
        computer.install(&mut phone),
        Ok(Outcome::Installed)
    ));

    // Another phone gets its own, not that one.
    let mut other = twin(&mut phone);
    let ready = computer.ready(&mut other);
    let base = ready.original().apks().remove(0);
    assert!(fs::read(base).unwrap() == other.app.as_ref().unwrap().files["base.apk"]);
}

/// Every APK counts, not the base alone.
#[test]
fn one_odd_apk_among_discords_is_enough_to_ask() {
    let odd = [
        apk(Some("config.arm64_v8a"), 359_024, &STRANGER),
        apk(Some("config.arm64_v8a"), 359_023, &DISCORD),
        fixtures::apk(&fixtures::about(&apk(None, 359_024, &DISCORD)), &[]),
    ];
    for bytes in odd {
        let (mut computer, mut phone) = (Computer::new(), Fake::new());
        phone.app.as_mut().unwrap().files.insert(ARM.into(), bytes);
        let Outcome::Unknown(picked) = computer.install(&mut phone).unwrap() else {
            panic!("not told");
        };
        let why = picked.certificate().unwrap_err();
        assert!(why.starts_with(ARM), "{why}");
    }
}

fn files_kept(computer: &Computer) -> usize {
    files(&computer.originals())
}

#[test]
fn files_the_user_agreed_to_stay_with_their_phone() {
    let (mut computer, mut phone) = patched();
    let files = computer.pair(NEW, &STRANGER);
    let Outcome::Unknown(picked) = computer.update_from(&mut phone, &files).unwrap() else {
        panic!("not asked");
    };
    phone.serial = OTHER_SERIAL;
    let outcome = computer.run(|installer, run| installer.use_anyway(&mut phone, picked, run));
    assert_eq!(outcome.unwrap_err(), Problem::Changed);
    assert_eq!(phone.asked("install"), 0);
}

#[test]
fn files_of_the_version_on_the_phone_mend_a_lost_original() {
    let (mut computer, mut phone) = patched();
    fs::remove_dir_all(computer.originals()).unwrap();
    let problem = computer.problem(&mut phone);
    assert!(matches!(problem, Problem::NoOriginal { .. }));
    let files = computer.pair(359_024, &DISCORD);
    let outcome = computer.update_from(&mut phone, &files).unwrap();
    assert!(matches!(outcome, Outcome::Installed));
    computer.install(&mut phone).unwrap();
}

#[test]
fn files_are_only_for_a_discord_with_phoecord() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    let files = computer.pair(NEW, &DISCORD);
    let problem = computer.update_from(&mut phone, &files).unwrap_err();
    assert_eq!(problem, Problem::Changed);
    assert_eq!(computer.restore(&mut phone).unwrap_err(), Problem::Changed);
    phone.app = None;
    let problem = computer.update_from(&mut phone, &files).unwrap_err();
    assert_eq!(problem, Problem::NoDiscord);
    assert_eq!(phone.asked("install"), 0);
}

#[test]
fn files_over_another_computers_copy_ask_before_it_is_removed() {
    let (mut computer, mut phone) = patched();
    phone.app.as_mut().unwrap().signer = Signer::OtherComputer;
    let files = computer.pair(NEW, &DISCORD);
    let Outcome::MustReplace(ready) = computer.update_from(&mut phone, &files).unwrap() else {
        panic!("not asked");
    };
    assert!(ready.other_key && ready.put == Put::PhoeCord);
    assert_eq!(ready.version().code, NEW);
    assert_eq!(phone.asked("uninstall"), 0);
    computer.replace(&mut phone, &ready).unwrap();
    assert_eq!(phone.app.as_ref().unwrap().code, NEW);
    assert_eq!(phone.state(), Some(Signer::Us));
}

#[test]
fn a_cable_pulled_during_an_update_from_files_changes_nothing() {
    for what in [
        "getprop",
        "install-create",
        "install-write",
        "install-commit",
    ] {
        let (mut computer, mut phone) = patched();
        let files = computer.pair(NEW, &DISCORD);
        phone.trouble = Some(Trouble::Before(what));
        let problem = computer.update_from(&mut phone, &files).unwrap_err();
        let lost = if what == "install-commit" {
            matches!(problem, Problem::Unclear(_))
        } else {
            matches!(problem, Problem::Gone(_))
        };
        assert!(lost, "{what}: {problem:?}");
        assert_eq!(phone.app.as_ref().unwrap().code, 359_024);
        assert_eq!(phone.state(), Some(Signer::Us));
        assert_eq!(computer.left(), 0);
        phone.trouble = None;
        let outcome = computer.update_from(&mut phone, &files).unwrap();
        assert!(matches!(outcome, Outcome::Installed));
    }
}

#[test]
fn checking_files_can_be_stopped() {
    let (computer, mut phone) = patched();
    let files = computer.pair(NEW, &DISCORD);
    for at in [Step::Reading, Step::Checking { done: 1, total: 2 }] {
        let cancel = Cancel::default();
        let mut report = |step| {
            if step == at {
                cancel.cancel();
            }
        };
        let mut run = Run {
            cancel: &cancel,
            report: &mut report,
        };
        let stopped = computer.installer.update_from(&mut phone, &files, &mut run);
        assert_eq!(stopped.unwrap_err(), Problem::Cancelled);
    }
    assert_eq!(phone.asked("install"), 0);
    assert_eq!(computer.left(), 0);
}

#[test]
fn the_original_goes_back_after_the_same_question() {
    let (mut computer, mut phone) = patched();
    let Outcome::MustReplace(ready) = computer.restore(&mut phone).unwrap() else {
        panic!("not asked");
    };
    assert_eq!(ready.put, Put::Original);
    assert_eq!(phone.state(), Some(Signer::Us));
    assert_eq!(phone.asked("uninstall"), 0);
    assert!(phone.sessions.is_empty());

    phone.log.clear();
    computer.replace(&mut phone, &ready).unwrap();
    let first = |what| phone.log.iter().position(|line| line.contains(what));
    let last = |what| phone.log.iter().rposition(|line| line.contains(what));
    assert!(last("install-write") < first("package uninstall"));
    assert_eq!(last("install-commit"), Some(phone.log.len() - 1));
    let app = phone.app.as_ref().unwrap();
    assert_eq!(app.signer, Signer::Discord);
    // To the byte what was copied from the phone.
    let kept = Store::new(&computer.installer.data)
        .find(359_024, &["base.apk", ARM])
        .remove(0);
    for path in kept.apks() {
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(fs::read(&path).unwrap() == app.files[name], "{name}");
    }
    let look = computer.look(&mut phone).unwrap();
    assert!(matches!(
        look.state,
        Discord::Installed { patched: false, .. }
    ));
    // And PhoeCord can come again.
    computer.ready(&mut phone);
}

#[test]
fn no_original_goes_back_that_is_missing_or_damaged() {
    let (mut computer, mut phone) = patched();
    let set = fs::read_dir(computer.originals()).unwrap().next().unwrap();
    let base = set.unwrap().path().join("base.apk");
    let bytes = fs::read(&base).unwrap();
    fs::write(&base, vec![0; bytes.len()]).unwrap();
    let problem = computer.restore(&mut phone).unwrap_err();
    assert!(matches!(problem, Problem::NoOriginal { .. }), "{problem:?}");
    assert_eq!(phone.asked("install"), 0);

    // Damaged between the question and the answer.
    fs::write(&base, bytes).unwrap();
    let Outcome::MustReplace(ready) = computer.restore(&mut phone).unwrap() else {
        panic!("not asked");
    };
    fs::remove_dir_all(computer.originals()).unwrap();
    let failure = computer.replace(&mut phone, &ready).unwrap_err();
    assert!(!failure.removed);
    assert_eq!(phone.state(), Some(Signer::Us));
    assert_eq!(phone.asked("package uninstall"), 0);
}

#[test]
fn a_refusal_or_a_change_leaves_phoecord_in_place() {
    let (mut computer, mut phone) = patched();
    phone.free_kb = 1000;
    let problem = computer.restore(&mut phone).unwrap_err();
    assert!(matches!(problem, Problem::PhoneSpace { .. }));
    phone.free_kb = 10 << 20;
    let words = "Failure [INSTALL_FAILED_USER_RESTRICTED]";
    phone.trouble = Some(Trouble::Says("install-commit", words));
    let problem = computer.restore(&mut phone).unwrap_err();
    assert!(matches!(problem, Problem::Refused(_)));
    phone.trouble = None;

    let Outcome::MustReplace(ready) = computer.restore(&mut phone).unwrap() else {
        panic!("not asked");
    };
    // Its user put the store's Discord on it meanwhile.
    let ours = phone.app.replace(discord(359_024));
    let failure = computer.replace(&mut phone, &ready).unwrap_err();
    assert_eq!(failure, Failure::from(Problem::Changed));
    phone.app = ours;
    phone.serial = OTHER_SERIAL;
    let failure = computer.replace(&mut phone, &ready).unwrap_err();
    assert_eq!(failure, Failure::from(Problem::Changed));
    assert_eq!(phone.asked("package uninstall"), 0);
}

#[test]
fn an_interrupted_way_back_is_finished_either_way() {
    for (trouble, put, want) in [
        (
            Trouble::After("package uninstall"),
            Put::Original,
            Signer::Discord,
        ),
        (
            Trouble::Before("install-commit"),
            Put::Original,
            Signer::Discord,
        ),
        (Trouble::Before("install-commit"), Put::PhoeCord, Signer::Us),
    ] {
        let (mut computer, mut phone) = patched();
        let Outcome::MustReplace(ready) = computer.restore(&mut phone).unwrap() else {
            panic!("not asked");
        };
        phone.trouble = Some(trouble);
        assert!(computer.replace(&mut phone, &ready).unwrap_err().removed);
        assert_eq!(phone.state(), None);
        drop(ready);

        // Another start of the program: only the disk knows.
        phone.trouble = None;
        let look = computer.look(&mut phone).unwrap();
        let Discord::Waiting(version, Put::Original) = look.state else {
            panic!("{look:?}");
        };
        assert_eq!(version.code, 359_024);
        computer.recover(&mut phone, put).unwrap();
        assert_eq!(phone.state(), Some(want));
        let store = Store::new(&computer.installer.data);
        assert!(store.waiting(IDENTITY).is_none());
        assert_eq!(computer.left(), 0);
    }
}

/// Another phone that has the same serial number, or none.
fn twin(phone: &mut Fake) -> Fake {
    let mut other = Fake::new();
    other.serial = phone.serial;
    other.android_id = "fedcba9876543210";
    other
}

#[test]
fn an_uninstall_without_an_answer_is_not_nothing_removed() {
    for trouble in [
        Trouble::Cut("package uninstall"),
        Trouble::After("package uninstall"),
        Trouble::Says("package uninstall", ""),
    ] {
        let there = matches!(trouble, Trouble::Says(..));
        let (mut computer, mut phone) = (Computer::new(), Fake::new());
        let ready = computer.ready(&mut phone);
        phone.trouble = Some(trouble);
        let failure = computer.replace(&mut phone, &ready).unwrap_err();
        // It may go yet when it was seen again, so that is not "unchanged" either.
        let unclear = matches!(failure.problem, Problem::Unclear(_));
        assert_eq!(unclear, there, "{failure:?}");
        assert_eq!(failure.removed, !there);
        assert_eq!(phone.app.is_some(), there);
        (phone.trouble, phone.cut) = (None, false);
        if !there {
            let look = computer.look(&mut phone).unwrap();
            assert!(matches!(look.state, Discord::Waiting(..)), "{look:?}");
            computer.recover(&mut phone, Put::Original).unwrap();
        }
    }
}

#[test]
fn an_empty_answer_is_no_answer() {
    for what in ["install-create", "install-write", "install-commit"] {
        let mut computer = Computer::new();
        let mut phone = Fake::new().with(Trouble::Says(what, ""));
        let problem = computer.problem(&mut phone);
        let lost = matches!(problem, Problem::Gone(_) | Problem::Unclear(_));
        assert!(lost, "{what}: {problem:?}");
    }
}

#[test]
fn a_discord_that_another_profile_keeps_is_told() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    let ready = computer.ready(&mut phone);
    phone.profile = Some(Signer::Discord);
    let failure = computer.replace(&mut phone, &ready).unwrap_err();
    let told = Failure {
        problem: Problem::OtherProfile,
        removed: true,
    };
    assert_eq!(failure, told);
    let look = computer.look(&mut phone).unwrap();
    assert!(matches!(look.state, Discord::Waiting(..)));
    // PhoeCord can come only when the other profile has let go.
    let failure = computer.recover(&mut phone, Put::PhoeCord).unwrap_err();
    assert_eq!(failure, told);
    phone.profile = None;
    computer.recover(&mut phone, Put::PhoeCord).unwrap();
}

#[test]
fn a_recovery_without_the_phone_does_not_say_unchanged() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    let ready = computer.ready(&mut phone);
    phone.trouble = Some(Trouble::After("package uninstall"));
    computer.replace(&mut phone, &ready).unwrap_err();
    for trouble in [
        Trouble::Before("getprop"),
        Trouble::Before("package path"),
        Trouble::Before("install-create"),
    ] {
        phone.trouble = Some(trouble);
        let failure = computer.recover(&mut phone, Put::PhoeCord).unwrap_err();
        assert!(failure.removed, "{failure:?}");
    }
    // Another phone without Discord is not the one that waits.
    let mut other = twin(&mut phone);
    other.serial = OTHER_SERIAL;
    other.app = None;
    assert!(
        computer
            .recover(&mut other, Put::PhoeCord)
            .unwrap_err()
            .removed
    );
}

#[test]
fn files_for_one_phone_never_reach_another_phones_own_discord() {
    let (mut computer, mut phone) = patched();
    let files = computer.pair(NEW, &STRANGER);
    let Outcome::Unknown(picked) = computer.update_from(&mut phone, &files).unwrap() else {
        panic!("not asked");
    };
    computer
        .run(|installer, run| installer.use_anyway(&mut phone, picked, run))
        .unwrap();

    let mut other = twin(&mut phone);
    other.serial = OTHER_SERIAL;
    other.app = Some(discord(NEW));
    let own = other.app.as_ref().unwrap().files["base.apk"].clone();
    let ready = computer.ready(&mut other);
    assert!(other.asked("cat ") > 0, "it was not copied");
    let base = ready.original().apks().remove(0);
    assert!(fs::read(base).unwrap() == own);
    // And the first phone still goes on with its own.
    computer.install(&mut phone).unwrap();
}

#[test]
fn phones_with_one_serial_number_are_not_one_phone() {
    for serial in ["", "0123456789ABCDEF"] {
        let (mut computer, mut phone) = (Computer::new(), Fake::new());
        phone.serial = serial;
        let mut other = twin(&mut phone);
        let ready = computer.ready(&mut phone);
        let failure = computer.replace(&mut other, &ready).unwrap_err();
        assert_eq!(failure, Failure::from(Problem::Changed));
        assert_eq!(other.state(), Some(Signer::Discord));

        // A look at the other one does not make this one's note go.
        phone.trouble = Some(Trouble::After("package uninstall"));
        computer.replace(&mut phone, &ready).unwrap_err();
        phone.trouble = None;
        computer.look(&mut other).unwrap();
        let look = computer.look(&mut phone).unwrap();
        assert!(matches!(look.state, Discord::Waiting(..)), "{look:?}");
    }
}

#[test]
fn a_phone_that_cannot_be_told_from_others_keeps_its_discord() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    (phone.serial, phone.android_id) = ("", "null");
    let result = computer.install(&mut phone);
    assert!(matches!(result, Err(Problem::Nameless)), "{result:?}");
    assert_eq!(phone.state(), Some(Signer::Discord));

    // One that has PhoeCord already is updated, but leaves no note that others would share.
    let (mut computer, mut phone) = patched();
    (phone.serial, phone.android_id) = ("", "null");
    assert!(matches!(
        computer.install(&mut phone),
        Ok(Outcome::Installed)
    ));
    let store = Store::new(&computer.installer.data);
    assert!(store.original_of("").is_none());
}

/// The dialog promised that the original is kept.
#[test]
fn another_phones_updates_do_not_push_out_an_original() {
    let (mut computer, mut phone) = patched();
    let mut other = twin(&mut phone);
    other.serial = OTHER_SERIAL;
    for code in [360_001, 360_002, 360_003, 360_004] {
        other.app = Some(discord(code));
        let ready = computer.ready(&mut other);
        computer.replace(&mut other, &ready).unwrap();
    }
    let outcome = computer.restore(&mut phone).unwrap();
    assert!(matches!(outcome, Outcome::MustReplace(_)));
    // What no phone has goes.
    assert_eq!(
        files_kept(&computer),
        4,
        "three, and the one that is needed"
    );
}

#[test]
fn a_note_goes_only_when_another_discord_is_there() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    let ready = computer.ready(&mut phone);
    // It is still there when it is looked at, and goes after that.
    let app = phone.app.clone();
    phone.trouble = Some(Trouble::After("package uninstall"));
    computer.replace(&mut phone, &ready).unwrap_err();
    phone.trouble = None;
    phone.app = app;
    computer.look(&mut phone).unwrap();
    phone.app = None;
    let look = computer.look(&mut phone).unwrap();
    assert!(matches!(look.state, Discord::Waiting(..)), "{look:?}");
    phone.app = Some(discord(359_024));
    computer.look(&mut phone).unwrap();
    phone.app = None;
    let look = computer.look(&mut phone).unwrap();
    assert_eq!(look.state, Discord::Missing);
}

#[test]
fn a_lost_answer_to_an_update_is_not_unchanged() {
    // The phone did it, and can be asked.
    let (mut computer, mut phone) = patched();
    let files = computer.pair(NEW, &DISCORD);
    phone.trouble = Some(Trouble::After("install-commit"));
    let outcome = computer.update_from(&mut phone, &files);
    assert!(matches!(outcome, Ok(Outcome::Installed)), "{outcome:?}");
    // It can't be asked, or has the old one still: nobody knows.
    for trouble in [
        Trouble::Cut("install-commit"),
        Trouble::Before("install-commit"),
        Trouble::Says("install-commit", ""),
    ] {
        let (mut computer, mut phone) = patched();
        let files = computer.pair(NEW, &DISCORD);
        phone.trouble = Some(trouble);
        let problem = computer.update_from(&mut phone, &files).unwrap_err();
        assert!(matches!(problem, Problem::Unclear(_)), "{problem:?}");
        // Whatever it did, the next look finds which original it has.
        (phone.trouble, phone.cut) = (None, false);
        let Discord::Installed { version, .. } = computer.look(&mut phone).unwrap().state else {
            panic!("no Discord");
        };
        let store = Store::new(&computer.installer.data);
        let original = store.original_of(IDENTITY).unwrap();
        assert_eq!(original.version, version);
    }
}

/// Files the user agreed to, in place on the phone.
fn with_agreed_files() -> (Computer, Fake) {
    let (mut computer, mut phone) = patched();
    let files = computer.pair(NEW, &STRANGER);
    let Outcome::Unknown(picked) = computer.update_from(&mut phone, &files).unwrap() else {
        panic!("not asked");
    };
    computer
        .run(|installer, run| installer.use_anyway(&mut phone, picked, run))
        .unwrap();
    (computer, phone)
}

#[test]
fn a_cut_answer_does_not_make_a_discord_unpatched() {
    for words in ["", "grep: closed"] {
        let (mut computer, mut phone) = with_agreed_files();
        phone.trouble = Some(Trouble::Says("grep -c", words));
        let look = computer.look(&mut phone);
        assert!(look.is_err(), "{look:?}");
        // The note of the agreed original is still there, or this would not find it.
        phone.trouble = None;
        let outcome = computer.install(&mut phone);
        assert!(matches!(outcome, Ok(Outcome::Installed)), "{outcome:?}");
    }
}

#[test]
fn a_look_that_breaks_keeps_the_waiting_note() {
    let (mut computer, mut phone) = patched();
    let files = computer.pair(NEW, &STRANGER);
    let Outcome::Unknown(picked) = computer.update_from(&mut phone, &files).unwrap() else {
        panic!("not asked");
    };
    // The phone does it, and nobody hears.
    phone.trouble = Some(Trouble::Cut("install-commit"));
    computer
        .run(|installer, run| installer.use_anyway(&mut phone, picked, run))
        .unwrap_err();
    phone.cut = false;
    for what in ["dumpsys", "grep -c"] {
        phone.trouble = Some(Trouble::Before(what));
        computer.look(&mut phone).unwrap_err();
    }
    phone.trouble = None;
    let outcome = computer.install(&mut phone);
    assert!(matches!(outcome, Ok(Outcome::Installed)), "{outcome:?}");
}

#[test]
fn another_user_in_front_does_not_hide_a_waiting_phone() {
    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    let ready = computer.ready(&mut phone);
    phone.trouble = Some(Trouble::After("package uninstall"));
    computer.replace(&mut phone, &ready).unwrap_err();
    phone.trouble = None;
    phone.front_id = Some("1111222233334444");
    let look = computer.look(&mut phone).unwrap();
    assert!(matches!(look.state, Discord::Waiting(..)), "{look:?}");

    // The number is another one after all, or not told: the serial number is enough to offer it.
    for id in ["1111222233334444", "null"] {
        phone.android_id = id;
        let look = computer.look(&mut phone).unwrap();
        assert!(matches!(look.state, Discord::Waiting(..)), "{look:?}");
    }
    let mut other = twin(&mut phone);
    (other.serial, other.app) = ("", None);
    let look = computer.look(&mut other).unwrap();
    assert_eq!(look.state, Discord::Missing);

    computer.recover(&mut phone, Put::Original).unwrap();
    phone.app = None;
    let look = computer.look(&mut phone).unwrap();
    assert_eq!(look.state, Discord::Missing, "the note is gone");
}

#[test]
fn an_original_without_a_recorded_certificate_is_used() {
    let (mut computer, mut phone) = patched();
    let set = fs::read_dir(computer.originals()).unwrap().next().unwrap();
    let list = set.unwrap().path().join("kept.json");
    let mut text: serde_json::Value = serde_json::from_slice(&fs::read(&list).unwrap()).unwrap();
    text.as_object_mut().unwrap().remove("certificate").unwrap();
    fs::write(&list, text.to_string()).unwrap();
    fs::remove_dir_all(computer.installer.data.join("phones")).unwrap();
    let outcome = computer.install(&mut phone);
    assert!(matches!(outcome, Ok(Outcome::Installed)), "{outcome:?}");
}

/// Discord's own key is this short, so a stranger with one must not look like a damaged file.
#[test]
fn a_strangers_short_key_leads_to_the_question() {
    let short = fixtures::Signer::short();
    let (mut computer, mut phone) = patched();
    let files = computer.pair(NEW, &short);
    let Outcome::Unknown(picked) = computer.update_from(&mut phone, &files).unwrap() else {
        panic!("not asked");
    };
    let why = picked.certificate().unwrap_err();
    assert!(why.contains("1024 bits"), "{why}");

    let (mut computer, mut phone) = (Computer::new(), Fake::new());
    let own = phone.app.as_mut().unwrap();
    for (name, split) in [("base.apk", None), (ARM, Some("config.arm64_v8a"))] {
        own.files.insert(name.into(), apk(split, 359_024, &short));
    }
    let Outcome::Unknown(picked) = computer.install(&mut phone).unwrap() else {
        panic!("not told");
    };
    let why = picked.certificate().unwrap_err();
    assert!(why.contains("1024 bits"), "{why}");
}
