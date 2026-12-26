//! The steps, in the order that loses nothing:
//!
//! 1. The originals: the copy kept on this computer, or else taken from the phone and kept.
//! 2. They are patched and signed with the user's key.
//! 3. The phone gets them and tries to install over the Discord it has. With PhoeCord's copy of
//!    the same key that is the whole update. With Discord's own the phone refuses because of the
//!    key, and only because of it: whatever else it may have against these APKs or this
//!    computer comes out here, while Discord is still in place.
//! 4. Only then, and only when the user agreed ([`Installer::replace`]): the phone gets the APKs
//!    again, all of them, Discord is removed and the APKs that are there already are installed.
//!
//! Two things begin elsewhere and then go the same way:
//!
//! - A newer Discord for a phone with PhoeCord ([`Installer::update_from`]): step 1 takes the
//!   originals from the user's files, which are checked first (`crate::files`). When there is
//!   nothing to compare their certificate with, it stops with [`Outcome::Unknown`], and only the
//!   user's word goes on ([`Installer::update_anyway`]).
//! - The original Discord back ([`Installer::restore`]): the kept original in place of the patched
//!   APKs. The phone refuses it because of the key, as in step 3, and step 4 is the same.
//!
//! Between removing and installing nothing is sent but two short commands, and a note on this
//! computer says which phone waits. Whatever happens then, [`Installer::recover`] finishes the
//! work or puts the original back.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use phoecord_android_patcher as patcher;
use serde::{Deserialize, Serialize};
use tempfile::TempDir;

use crate::answers::{self, Refusal, Version};
use crate::command::{ApkPath, Command, Session};
use crate::files::{self, Checked};
use crate::kept::{Kept, Source, Store, hex};
use crate::phone::{Cancel, Phone};
use crate::problem::{BadFiles, Failure, Problem};

/// Android 9.
const MIN_SDK: u32 = 28;
/// The longest answer to a question; `dumpsys package` is under 100 KB.
const MAX_ANSWER: usize = 4 << 20;
/// All of Discord's APKs are about 250 MB.
const MAX_APKS: u64 = 4 << 30;
/// What the phone should have free beside the APKs: it compiles them and keeps some for itself.
const SPARE: u64 = 256 << 20;

const OTHER_KEY: &str = "INSTALL_FAILED_UPDATE_INCOMPATIBLE";
const NO_SPACE: &str = "INSTALL_FAILED_INSUFFICIENT_STORAGE";

/// Where things are on this computer.
#[derive(Debug, Clone)]
pub struct Installer {
    /// The folder for the originals and the notes (`crate::kept`).
    pub data: PathBuf,
    /// The signing key's file.
    pub keystore: PathBuf,
    /// `libpcl.so`.
    pub loader: PathBuf,
}

/// The phone and its Discord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub phone: String,
    pub android: String,
    pub state: Discord,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Discord {
    Installed {
        version: Version,
        /// It has PhoeCord already.
        patched: bool,
    },
    /// It was removed and what was to take its place did not get in: the original to go on with,
    /// and what it was to be.
    Waiting(Version, Put),
    Missing,
}

/// What is being done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The originals come from the phone; bytes.
    Copying { done: u64, total: u64 },
    /// The user's files are copied.
    Reading,
    /// And looked at; APKs, not bytes.
    Checking { done: usize, total: usize },
    /// APKs, not bytes.
    Patching { done: usize, total: usize },
    /// The patched APKs, or the originals, go to the phone; bytes.
    Sending { done: u64, total: u64 },
    /// The phone checks and installs; it may ask its user something.
    Installing,
    /// Discord is being removed. From here on the work can't be stopped.
    Removing,
}

/// What the work is watched with.
pub struct Run<'a> {
    pub cancel: &'a Cancel,
    pub report: &'a mut dyn FnMut(Step),
}

#[derive(Debug)]
pub enum Outcome {
    /// It is in, and nobody was signed out.
    Installed,
    /// Everything is ready, but the Discord on the phone has to be removed first.
    MustReplace(Ready),
    /// The user's files are in order, but this computer never saw an original Discord on a phone,
    /// so it can't tell whether they are signed by Discord.
    Unknown(Picked),
}

/// The Discord a phone had when it was looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Now {
    /// The phone's, so that nothing is done to another one.
    serial: String,
    code: u64,
    patched: bool,
}

/// Files which only the user can say yes to. The copies of them are deleted with this.
#[derive(Debug)]
pub struct Picked {
    now: Now,
    files: Checked,
}

impl Picked {
    pub fn version(&self) -> &Version {
        &self.files.version
    }

    /// The SHA-256 of the certificate the files are signed with, in hex.
    pub fn certificate(&self) -> &str {
        &self.files.certificate
    }
}

/// APKs which the phone takes once the Discord it has is gone. They are deleted with the
/// last copy of this.
#[derive(Debug, Clone)]
pub struct Ready {
    now: Now,
    original: Kept,
    /// What the APKs are.
    pub put: Put,
    /// The Discord on the phone is a patched one, signed with a key this computer does not have.
    pub other_key: bool,
    apks: Vec<PathBuf>,
    /// Where they are, unless they are the kept originals.
    _dir: Option<Arc<TempDir>>,
}

impl Ready {
    pub fn version(&self) -> &Version {
        &self.original.version
    }
}

/// What to put on a phone that lost its Discord.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Put {
    #[default]
    PhoeCord,
    /// Discord as it was.
    Original,
}

#[derive(Debug)]
struct Installed {
    version: Version,
    apks: Vec<ApkPath>,
    patched: bool,
}

struct Seen {
    look: Look,
    serial: String,
    installed: Option<Installed>,
}

impl Seen {
    fn installed(self) -> Result<(Now, Installed), Problem> {
        let installed = self.installed.ok_or(Problem::NoDiscord)?;
        let now = Now {
            serial: self.serial,
            code: installed.version.code,
            patched: installed.patched,
        };
        Ok((now, installed))
    }

    /// The same for what is only done to a Discord with PhoeCord.
    fn patched(self) -> Result<(Now, Installed), Problem> {
        let (now, installed) = self.installed()?;
        if installed.patched {
            Ok((now, installed))
        } else {
            Err(Problem::Changed)
        }
    }
}

impl Installed {
    fn names(&self) -> Vec<&str> {
        self.apks.iter().map(ApkPath::name).collect()
    }
}

impl Installer {
    fn store(&self) -> Store {
        Store::new(&self.data)
    }

    /// What this phone is and has.
    pub fn look(&self, phone: &mut dyn Phone, cancel: &Cancel) -> Result<Look, Problem> {
        Ok(self.see(phone, cancel)?.look)
    }

    fn see(&self, phone: &mut dyn Phone, cancel: &Cancel) -> Result<Seen, Problem> {
        let about = answers::about(&ask(phone, &Command::About, cancel)?);
        if about.sdk == 0 {
            return Err(Problem::Answer("no Android version".into()));
        }
        if about.sdk < MIN_SDK {
            return Err(Problem::TooOld(about.android));
        }
        if !about.arm64 {
            return Err(Problem::NotArm64);
        }
        let answer = ask(phone, &Command::Paths, cancel)?;
        let apks =
            answers::paths(&answer).ok_or_else(|| Problem::Answer(answers::clean(&answer, 200)))?;
        let mut installed = None;
        let state = if apks.is_empty() {
            match self.store().waiting(&about.serial) {
                Some((original, put)) => Discord::Waiting(original.version, put),
                None => Discord::Missing,
            }
        } else {
            // An install that went through after its connection broke.
            self.store().clear_waiting(&about.serial);
            let answer = ask(phone, &Command::Package, cancel)?;
            let (version, system) = answers::package(&answer)
                .ok_or_else(|| Problem::Answer("no version of Discord".into()))?;
            if system {
                return Err(Problem::SystemDiscord);
            }
            let mut patched = false;
            for apk in &apks {
                let answer = ask(phone, &Command::Patched(apk.clone()), cancel)?;
                patched |= answers::number(&answer).is_some_and(|lines| lines > 0);
            }
            installed = Some(Installed {
                version: version.clone(),
                apks,
                patched,
            });
            Discord::Installed { version, patched }
        };
        Ok(Seen {
            look: Look {
                phone: about.name,
                android: about.android,
                state,
            },
            serial: about.serial,
            installed,
        })
    }

    /// Steps 1 to 3. The Discord on the phone stays, or is updated in place.
    pub fn install(&self, phone: &mut dyn Phone, run: &mut Run<'_>) -> Result<Outcome, Problem> {
        let loader = self.read_loader()?;
        let (now, installed) = self.see(phone, run.cancel)?.installed()?;
        let original = self.original(phone, &installed, run)?;
        self.put_in(phone, now, original, &loader, run)
    }

    /// Steps 1 to 3 with a newer Discord, or the same one, from files on this computer, for a
    /// phone that has PhoeCord already.
    pub fn update_from(
        &self,
        phone: &mut dyn Phone,
        files: &[PathBuf],
        run: &mut Run<'_>,
    ) -> Result<Outcome, Problem> {
        self.read_loader()?;
        let (now, installed) = self.see(phone, run.cancel)?.patched()?;
        let has = (&installed.version, &installed.names()[..]);
        let files = files::check(&self.store(), files, has, run)?;
        let known = self.certificates();
        if !known.is_empty() && !known.contains(&files.certificate) {
            return Err(BadFiles::OtherCertificate.into());
        }
        let picked = Picked { now, files };
        if known.is_empty() {
            return Ok(Outcome::Unknown(picked));
        }
        self.update_with(phone, picked, run)
    }

    /// Goes on after [`Outcome::Unknown`]: only when the user said that the files are Discord's.
    pub fn update_anyway(
        &self,
        phone: &mut dyn Phone,
        picked: Picked,
        run: &mut Run<'_>,
    ) -> Result<Outcome, Problem> {
        self.still_that(phone, &picked.now, run.cancel)?;
        self.update_with(phone, picked, run)
    }

    fn update_with(
        &self,
        phone: &mut dyn Phone,
        picked: Picked,
        run: &mut Run<'_>,
    ) -> Result<Outcome, Problem> {
        let loader = self.read_loader()?;
        let store = self.store();
        let Checked {
            dir,
            names,
            version,
            ..
        } = picked.files;
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        // One that came from a phone is better than any file.
        let kept = store
            .find(version.code, &names)
            .filter(|kept| kept.source == Source::Phone && kept.is_intact());
        let original = match kept {
            Some(kept) => kept,
            None => store
                .keep(dir, &version, &names, Source::Files)
                .map_err(|e| Problem::file(&e))?,
        };
        self.put_in(phone, picked.now, original, &loader, run)
    }

    /// The certificates files are compared with: those of the originals that phones had.
    fn certificates(&self) -> Vec<String> {
        let store = self.store();
        let known = store.certificates();
        if known.is_empty() {
            for kept in store.phone_originals() {
                if kept.is_intact() {
                    self.learn(&kept);
                }
            }
            return store.certificates();
        }
        known
    }

    /// Remembers who signed an original that came from a phone. When that does not work, there is
    /// one thing less to compare files with, and nothing else is lost.
    fn learn(&self, original: &Kept) {
        let base = original
            .apks()
            .into_iter()
            .find(|apk| apk.ends_with("base.apk"));
        if let Some(about) = base.and_then(|base| patcher::inspect(&base).ok()) {
            let _ = self.store().add_certificate(hex(&about.certificate));
        }
    }

    /// Steps 2 and 3.
    fn put_in(
        &self,
        phone: &mut dyn Phone,
        now: Now,
        original: Kept,
        loader: &[u8],
        run: &mut Run<'_>,
    ) -> Result<Outcome, Problem> {
        enough_space(phone, original.size(), run.cancel)?;
        let (dir, apks) = self.patch(&original, loader, run)?;
        let ready = Ready {
            other_key: now.patched,
            now,
            original,
            put: Put::PhoeCord,
            apks,
            _dir: Some(Arc::new(dir)),
        };
        self.offer(phone, ready, run)
    }

    /// Discord's own copy in place of the one with PhoeCord: all there is to it before the user
    /// has to agree.
    pub fn restore(&self, phone: &mut dyn Phone, run: &mut Run<'_>) -> Result<Outcome, Problem> {
        let (now, installed) = self.see(phone, run.cancel)?.patched()?;
        let store = self.store();
        let original = store
            .find(installed.version.code, &installed.names())
            .filter(Kept::is_intact)
            .ok_or_else(|| self.no_original(&installed))?;
        enough_space(phone, original.size(), run.cancel)?;
        let ready = Ready {
            now,
            apks: original.apks(),
            original,
            put: Put::Original,
            other_key: false,
            _dir: None,
        };
        self.offer(phone, ready, run)
    }

    /// Step 3: the phone gets the APKs and tries to install them over what it has.
    fn offer(
        &self,
        phone: &mut dyn Phone,
        ready: Ready,
        run: &mut Run<'_>,
    ) -> Result<Outcome, Problem> {
        let session = send(phone, &ready.apks, run)?;
        run.cancel.hold().inspect_err(|_| abandon(phone, session))?;
        (run.report)(Step::Installing);
        let answer = commit(phone, session, run.cancel);
        run.cancel.release();
        match answer {
            Ok(()) => {
                self.store().prune(&ready.original);
                Ok(Outcome::Installed)
            }
            Err(Problem::Refused(refusal)) if refusal.code == OTHER_KEY => {
                Ok(Outcome::MustReplace(ready))
            }
            Err(problem) => Err(problem),
        }
    }

    /// Step 4. Signs the user out: only after they agreed to exactly that.
    pub fn replace(
        &self,
        phone: &mut dyn Phone,
        ready: &Ready,
        run: &mut Run<'_>,
    ) -> Result<(), Failure> {
        self.still_that(phone, &ready.now, run.cancel)?;
        // The way back has to be there before Discord goes.
        if !ready.original.is_intact() {
            return Err(Problem::File("the kept original is damaged".into()).into());
        }
        let store = self.store();
        let session = send(phone, &ready.apks, run)?;
        // Again, because sending takes a while and Discord may have updated itself.
        self.still_that(phone, &ready.now, run.cancel)
            .inspect_err(|_| abandon(phone, session))?;
        let serial = &ready.now.serial;
        store
            .set_waiting(serial, &ready.original, ready.put)
            .map_err(|e| Problem::file(&e))
            .and_then(|()| run.cancel.hold())
            .inspect_err(|_| {
                store.clear_waiting(serial);
                abandon(phone, session);
            })?;

        (run.report)(Step::Removing);
        // An error of the connection says nothing about whether the phone did it.
        let answer = ask(phone, &Command::Uninstall, run.cancel).map_err(|problem| Failure {
            problem,
            removed: true,
        })?;
        if let Err(refusal) = answers::success(&answer) {
            store.clear_waiting(serial);
            abandon(phone, session);
            run.cancel.release();
            return Err(Problem::NotRemoved(refusal).into());
        }
        (run.report)(Step::Installing);
        commit(phone, session, run.cancel).map_err(|problem| Failure {
            problem,
            removed: true,
        })?;
        store.clear_waiting(serial);
        store.prune(&ready.original);
        Ok(())
    }

    /// Checks that this is the same phone with the same Discord.
    fn still_that(
        &self,
        phone: &mut dyn Phone,
        before: &Now,
        cancel: &Cancel,
    ) -> Result<(), Problem> {
        match self.see(phone, cancel)?.installed() {
            Ok((now, _)) if now == *before => Ok(()),
            _ => Err(Problem::Changed),
        }
    }

    /// Goes on after a [`Failure`] that left the phone without Discord, now or weeks later.
    pub fn recover(
        &self,
        phone: &mut dyn Phone,
        put: Put,
        run: &mut Run<'_>,
    ) -> Result<(), Failure> {
        let seen = self.see(phone, run.cancel)?;
        let store = self.store();
        if seen.installed.is_some() {
            return Err(Problem::Changed.into());
        }
        let gone = |problem| Failure {
            problem,
            removed: true,
        };
        let (original, _) = store
            .waiting(&seen.serial)
            .ok_or(Failure::from(Problem::NoDiscord))?;
        if !original.is_intact() {
            return Err(gone(Problem::File("the kept original is damaged".into())));
        }
        enough_space(phone, original.size(), run.cancel).map_err(gone)?;
        // Lives until the APKs are on the phone.
        let mut work = None;
        let apks = match put {
            Put::Original => original.apks(),
            Put::PhoeCord => {
                let loader = self.read_loader().map_err(gone)?;
                let (dir, apks) = self.patch(&original, &loader, run).map_err(gone)?;
                work = Some(dir);
                apks
            }
        };
        let session = send(phone, &apks, run).map_err(gone)?;
        drop(work);
        run.cancel.hold().map_err(gone)?;
        (run.report)(Step::Installing);
        let answer = commit(phone, session, run.cancel);
        run.cancel.release();
        answer.map_err(gone)?;
        store.clear_waiting(&seen.serial);
        Ok(())
    }

    fn read_loader(&self) -> Result<Vec<u8>, Problem> {
        fs::read(&self.loader).map_err(|_| Problem::NoLoader(self.loader.clone()))
    }

    /// Step 1.
    fn original(
        &self,
        phone: &mut dyn Phone,
        installed: &Installed,
        run: &mut Run<'_>,
    ) -> Result<Kept, Problem> {
        let store = self.store();
        let names = installed.names();
        if let Some(kept) = store.find(installed.version.code, &names)
            && kept.is_intact()
        {
            return Ok(kept);
        }
        if installed.patched {
            return Err(self.no_original(installed));
        }

        let mut sizes = Vec::new();
        for apk in &installed.apks {
            let answer = ask(phone, &Command::Size(apk.clone()), run.cancel)?;
            let size = answers::number(&answer).filter(|size| (1..=MAX_APKS).contains(size));
            sizes.push(size.ok_or_else(|| Problem::Answer(answers::clean(&answer, 200)))?);
        }
        let total: u64 = sizes.iter().sum();
        if total > MAX_APKS {
            return Err(Problem::Answer("the APKs are too large".into()));
        }
        let dir = store.work_dir().map_err(|e| Problem::file(&e))?;
        let mut before = 0;
        for (apk, size) in installed.apks.iter().zip(sizes) {
            let path = dir.path().join(apk.name());
            let mut file = Meter {
                inner: File::create_new(&path).map_err(|e| Problem::file(&e))?,
                left: size,
                failed: None,
                moved: |left| {
                    let done = before + (size - left);
                    (run.report)(Step::Copying { done, total });
                },
            };
            let command = Command::Read(apk.clone());
            let read = phone.run(&command, &mut io::empty(), &mut file, run.cancel);
            let (left, failed) = (file.left, file.failed.take());
            finished(read, failed, run.cancel)?;
            if left > 0 {
                return Err(Problem::Gone(format!("{} was cut short", apk.name())));
            }
            before += size;
        }
        let kept = store
            .keep(dir, &installed.version, &names, Source::Phone)
            .map_err(|e| Problem::file(&e))?;
        self.learn(&kept);
        Ok(kept)
    }

    fn no_original(&self, installed: &Installed) -> Problem {
        Problem::NoOriginal {
            version: installed.version.name.clone(),
            folder: self.store().originals(),
        }
    }

    /// Step 2.
    fn patch(
        &self,
        original: &Kept,
        loader: &[u8],
        run: &mut Run<'_>,
    ) -> Result<(TempDir, Vec<PathBuf>), Problem> {
        let dir = self.store().work_dir().map_err(|e| Problem::file(&e))?;
        let apks = original.apks();
        let job = patcher::Job {
            apks: &apks,
            loader,
            keystore: &self.keystore,
            out: dir.path(),
        };
        let total = apks.len();
        (run.report)(Step::Patching { done: 0, total });
        let patched = patcher::patch(&job, |progress| {
            if let patcher::Progress::Signed { done, total, .. } = progress {
                (run.report)(Step::Patching { done, total });
            }
        })
        .map_err(|error| {
            let full = error.chain().any(|cause| {
                cause
                    .downcast_ref::<io::Error>()
                    .is_some_and(|e| e.kind() == io::ErrorKind::StorageFull)
            });
            if full {
                Problem::ComputerSpace
            } else {
                Problem::Patcher(format!("{error:#}"))
            }
        })?;
        if run.cancel.is_cancelled() {
            return Err(Problem::Cancelled);
        }
        Ok((dir, patched.apks))
    }
}

/// Asks the phone something that has a short answer.
fn ask(phone: &mut dyn Phone, command: &Command, cancel: &Cancel) -> Result<String, Problem> {
    let mut answer = Short(Vec::new());
    phone
        .run(command, &mut io::empty(), &mut answer, cancel)
        .map_err(|e| lost(&e, cancel))?;
    Ok(String::from_utf8_lossy(&answer.0).into_owned())
}

struct Short(Vec<u8>);

impl Write for Short {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.len() + bytes.len() > MAX_ANSWER {
            return Err(io::Error::other("the phone's answer is too long"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn lost(error: &io::Error, cancel: &Cancel) -> Problem {
    if cancel.is_cancelled() {
        Problem::Cancelled
    } else {
        Problem::Gone(error.to_string())
    }
}

/// A file on this computer that is read or written while the phone does the opposite. Tells how
/// far it is, and keeps its own error apart from the phone's.
struct Meter<F: FnMut(u64)> {
    inner: File,
    /// Bytes still to come; not one more is taken.
    left: u64,
    failed: Option<io::Error>,
    moved: F,
}

impl<F: FnMut(u64)> Meter<F> {
    fn note(&mut self, result: io::Result<usize>) -> io::Result<usize> {
        match result {
            Ok(count) => {
                self.left -= count as u64;
                (self.moved)(self.left);
                Ok(count)
            }
            Err(error) => {
                let told = io::Error::new(error.kind(), error.to_string());
                self.failed = Some(error);
                Err(told)
            }
        }
    }
}

impl<F: FnMut(u64)> Read for Meter<F> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let most = buffer
            .len()
            .min(usize::try_from(self.left).unwrap_or(usize::MAX));
        let result = self.inner.read(&mut buffer[..most]);
        self.note(result)
    }
}

impl<F: FnMut(u64)> Write for Meter<F> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() as u64 > self.left {
            return Err(io::Error::other("the phone sent more than it said"));
        }
        let result = self.inner.write(bytes);
        self.note(result)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn finished(
    phone: io::Result<()>,
    file: Option<io::Error>,
    cancel: &Cancel,
) -> Result<(), Problem> {
    match (phone, file) {
        (_, Some(error)) => Err(Problem::file(&error)),
        (Err(error), None) => Err(lost(&error, cancel)),
        (Ok(()), None) => Ok(()),
    }
}

fn enough_space(phone: &mut dyn Phone, apks: u64, cancel: &Cancel) -> Result<(), Problem> {
    // The phone checks too when it installs, so an answer nobody can read is no reason to stop.
    let free = answers::space(&ask(phone, &Command::Space, cancel)?);
    let need = apks + SPARE;
    if free.is_some_and(|free| free < need) {
        return Err(Problem::PhoneSpace { need, free });
    }
    Ok(())
}

fn refused(refusal: Refusal, need: u64) -> Problem {
    if refusal.code == NO_SPACE {
        Problem::PhoneSpace { need, free: None }
    } else {
        Problem::Refused(refusal)
    }
}

/// Gives the APKs to the phone, all of them, without installing anything yet.
fn send(phone: &mut dyn Phone, apks: &[PathBuf], run: &mut Run<'_>) -> Result<Session, Problem> {
    let sizes = apks
        .iter()
        .map(|apk| Ok(fs::metadata(apk)?.len()))
        .collect::<io::Result<Vec<u64>>>()
        .map_err(|e| Problem::file(&e))?;
    let total = sizes.iter().sum();
    let answer = ask(phone, &Command::Create(total), run.cancel)?;
    let session = answers::session(&answer).map_err(|no| refused(no, total + SPARE))?;
    let mut before = 0;
    for (index, (apk, size)) in apks.iter().zip(sizes).enumerate() {
        let part = Part {
            session,
            index,
            size,
            before,
            total,
        };
        if let Err(problem) = send_one(phone, apk, &part, run) {
            abandon(phone, session);
            return Err(problem);
        }
        before += size;
    }
    if run.cancel.is_cancelled() {
        abandon(phone, session);
        return Err(Problem::Cancelled);
    }
    Ok(session)
}

struct Part {
    session: Session,
    index: usize,
    size: u64,
    before: u64,
    total: u64,
}

fn send_one(
    phone: &mut dyn Phone,
    apk: &Path,
    part: &Part,
    run: &mut Run<'_>,
) -> Result<(), Problem> {
    let mut file = Meter {
        inner: File::open(apk).map_err(|e| Problem::file(&e))?,
        left: part.size,
        failed: None,
        moved: |left| {
            (run.report)(Step::Sending {
                done: part.before + (part.size - left),
                total: part.total,
            });
        },
    };
    let mut answer = Short(Vec::new());
    let command = Command::Write {
        session: part.session,
        index: part.index,
        size: part.size,
    };
    let sent = phone.run(&command, &mut file, &mut answer, run.cancel);
    finished(sent, file.failed.take(), run.cancel)?;
    answers::success(&String::from_utf8_lossy(&answer.0))
        .map_err(|no| refused(no, part.total + SPARE))
}

fn commit(phone: &mut dyn Phone, session: Session, cancel: &Cancel) -> Result<(), Problem> {
    let answer = ask(phone, &Command::Commit(session), cancel)?;
    answers::success(&answer).map_err(|no| refused(no, SPARE))
}

/// Frees the space on the phone. If it does not work, Android does it by itself some days later.
/// Also after the user stopped the work, so with a `Cancel` of its own.
fn abandon(phone: &mut dyn Phone, session: Session) {
    let _ = ask(phone, &Command::Abandon(session), &Cancel::default());
}
