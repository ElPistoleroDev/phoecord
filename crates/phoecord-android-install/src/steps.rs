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
//!   originals from the user's files, which are checked first (`crate::files`).
//! - The original Discord back ([`Installer::restore`]): the kept original in place of the patched
//!   APKs. The phone refuses it because of the key, as in step 3, and step 4 is the same.
//!
//! Originals that are not signed with [`DISCORD_CERTIFICATE`], from a phone or from files, stop with
//! [`Outcome::Unknown`], and only the user's word goes on ([`Installer::use_anyway`]). That word
//! is for one phone: no other one gets those originals.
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
use crate::kept::{Kept, Source, Store};
use crate::phone::{Cancel, Phone};
use crate::problem::{Failure, Problem};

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

/// The SHA-256 of the certificate Discord signs its Android app with. Both the APKs of 359.24 from
/// a phone and <https://discord.com/.well-known/assetlinks.json> name it.
///
/// That file names a second one for `com.discord`:
/// `9903caadd39cb40b6a3ecb33c42cb885651dc4a8eaae27cc66569de86bddfc62`. I have never seen an APK
/// signed with it, so it is not taken for Discord's here. An APK with it ends in the same question
/// as any other: Discord may change its certificate one day, and nobody is locked out by that.
pub const DISCORD_CERTIFICATE: &str =
    "3c39d23cf9367849a5c699395647fe0e5bfea5a1f1f40d8c717ddc70f8bfa113";

/// Where things are on this computer, and whose Discord is taken without a question.
#[derive(Debug, Clone)]
pub struct Installer {
    /// The folder for the originals and the notes (`crate::kept`).
    pub data: PathBuf,
    /// The signing key's file.
    pub keystore: PathBuf,
    /// `libpcl.so`.
    pub loader: PathBuf,
    /// [`DISCORD_CERTIFICATE`], except in tests.
    pub certificate: String,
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
    /// The Discord on the phone, or in the user's files, is not signed with the certificate known
    /// as Discord's: somebody changed it, or Discord has a new one.
    Unknown(Picked),
}

/// The Discord a phone had when it was looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Now {
    /// `answers::About::identity`, so that nothing is done to another phone.
    phone: String,
    /// Where its APKs are. Android makes up a new folder for every install, so this also tells
    /// phones apart that have the same identity.
    paths: Vec<ApkPath>,
    code: u64,
    patched: bool,
}

/// A Discord which only the user can say yes to. The copies of its APKs are deleted with this.
#[derive(Debug)]
pub struct Picked {
    now: Now,
    files: Checked,
    source: Source,
}

impl Picked {
    pub fn version(&self) -> &Version {
        &self.files.version
    }

    /// The SHA-256 of the certificate it is signed with, in hex, or why that can't be told.
    pub fn certificate(&self) -> Result<&str, &str> {
        self.files.certificate.as_deref().map_err(String::as_str)
    }

    /// It is the one the phone has, not one from files.
    pub fn is_from_phone(&self) -> bool {
        self.source == Source::Phone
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
    /// The original is signed by Discord. If not, the user agreed to it.
    pub is_discords: bool,
    apks: Vec<PathBuf>,
    /// Where they are, unless they are the kept originals.
    _dir: Option<Arc<TempDir>>,
}

impl Ready {
    #[cfg(test)]
    pub(crate) fn original(&self) -> &Kept {
        &self.original
    }

    /// One for the window's tests, which can do nothing with it.
    #[cfg(feature = "fixtures")]
    pub fn sample(put: Put) -> Self {
        Self {
            now: Now {
                phone: String::new(),
                paths: Vec::new(),
                code: 0,
                patched: false,
            },
            original: Kept::sample(),
            put,
            other_key: false,
            is_discords: true,
            apks: Vec::new(),
            _dir: None,
        }
    }

    pub fn version(&self) -> &Version {
        &self.original.version
    }

    /// The original was copied from a phone, not taken from files.
    pub fn is_from_phone(&self) -> bool {
        self.original.source == Source::Phone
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
    /// `answers::About::identity`.
    phone: String,
    installed: Option<Installed>,
}

impl Seen {
    fn installed(self) -> Result<(Now, Installed), Problem> {
        let installed = self.installed.ok_or(Problem::NoDiscord)?;
        let now = Now {
            phone: self.phone,
            paths: installed.apks.clone(),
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

    fn is_from(&self, original: &Kept) -> bool {
        original.is_of(self.version.code, &self.names())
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
        let id = about.identity();
        let store = self.store();
        let mut installed = None;
        let state = if apks.is_empty() {
            match store.waiting(&id) {
                Some((original, put)) => Discord::Waiting(original.version, put),
                None => Discord::Missing,
            }
        } else {
            let answer = ask(phone, &Command::Package, cancel)?;
            let (version, system) = answers::package(&answer)
                .ok_or_else(|| Problem::Answer("no version of Discord".into()))?;
            if system {
                return Err(Problem::SystemDiscord);
            }
            let mut patched = false;
            for apk in &apks {
                let answer = ask(phone, &Command::Patched(apk.clone()), cancel)?;
                // `grep -c` always says a number. Anything else is a cut answer, not a "no".
                let lines = answers::number(&answer)
                    .ok_or_else(|| Problem::Answer(answers::clean(&answer, 200)))?;
                patched |= lines > 0;
            }
            let now = Installed {
                version: version.clone(),
                apks,
                patched,
            };
            // All is known now. An install that went through after its connection broke has its
            // original in the note, so that is written down before the note goes.
            let waited = store
                .waiting(&id)
                .filter(|(original, _)| patched && now.is_from(original));
            let noted = match waited {
                Some((original, _)) => store.set_original(&id, &original).is_ok(),
                None => true,
            };
            if !patched {
                store.clear_original(&id);
            }
            if noted {
                store.clear_waiting_unless(&id, &now.apks);
            }
            installed = Some(now);
            Discord::Installed { version, patched }
        };
        Ok(Seen {
            look: Look {
                phone: about.name,
                android: about.android,
                state,
            },
            phone: id,
            installed,
        })
    }

    /// Steps 1 to 3. The Discord on the phone stays, or is updated in place.
    pub fn install(&self, phone: &mut dyn Phone, run: &mut Run<'_>) -> Result<Outcome, Problem> {
        let loader = self.read_loader()?;
        let (now, installed) = self.see(phone, run.cancel)?.installed()?;
        let original = if installed.patched {
            self.original_of(&now, &installed)?
        } else {
            match self.copy(phone, &now, &installed, run)? {
                Copied::Discords(original) => original,
                Copied::Unknown(picked) => return Ok(Outcome::Unknown(picked)),
            }
        };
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
        let discords = files.certificate.as_ref() == Ok(&self.certificate);
        let picked = Picked {
            now,
            files,
            source: Source::Files,
        };
        if discords {
            self.use_picked(phone, picked, run)
        } else {
            Ok(Outcome::Unknown(picked))
        }
    }

    /// Goes on after [`Outcome::Unknown`]: only when the user said so.
    pub fn use_anyway(
        &self,
        phone: &mut dyn Phone,
        picked: Picked,
        run: &mut Run<'_>,
    ) -> Result<Outcome, Problem> {
        self.still_that(phone, &picked.now, run.cancel)?;
        self.use_picked(phone, picked, run)
    }

    fn use_picked(
        &self,
        phone: &mut dyn Phone,
        picked: Picked,
        run: &mut Run<'_>,
    ) -> Result<Outcome, Problem> {
        let loader = self.read_loader()?;
        let original = self.keep(picked.files, picked.source)?;
        self.put_in(phone, picked.now, original, &loader, run)
    }

    fn keep(&self, files: Checked, source: Source) -> Result<Kept, Problem> {
        let names: Vec<&str> = files.names.iter().map(String::as_str).collect();
        let certificate = files.certificate.ok();
        self.store()
            .keep(files.dir, &files.version, &names, source, certificate)
            .map_err(|e| Problem::file(&e))
    }

    /// Whether a kept original is Discord's own, so that any phone may get it.
    fn is_discords(&self, kept: &Kept) -> bool {
        match &kept.certificate {
            Some(certificate) => *certificate == self.certificate,
            // Kept before it was written down, or it could not be told.
            None => {
                files::signer_of(&kept.apks(), kept.version.code).as_ref() == Ok(&self.certificate)
            }
        }
    }

    /// The kept original of a Discord with PhoeCord: the one this phone was given, or else any
    /// that is Discord's own. Never one the user agreed to for another phone.
    fn original_of(&self, now: &Now, installed: &Installed) -> Result<Kept, Problem> {
        let store = self.store();
        let given = store
            .original_of(&now.phone)
            .filter(|kept| installed.is_from(kept));
        let others = store.find(installed.version.code, &installed.names());
        given
            .into_iter()
            .chain(others.into_iter().filter(|kept| self.is_discords(kept)))
            .find(Kept::is_intact)
            .ok_or_else(|| Problem::NoOriginal {
                version: installed.version.name.clone(),
                folder: store.originals(),
            })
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
            is_discords: self.is_discords(&original),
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
        let original = self.original_of(&now, &installed)?;
        enough_space(phone, original.size(), run.cancel)?;
        let ready = Ready {
            now,
            apks: original.apks(),
            is_discords: self.is_discords(&original),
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
                self.settled(&ready);
                Ok(Outcome::Installed)
            }
            Err(Problem::Refused(refusal)) if refusal.code == OTHER_KEY => {
                // Without a name there can be no note that the phone waits, and a yes for this
                // phone could be used on another one.
                if ready.now.phone.is_empty() {
                    return Err(Problem::Nameless);
                }
                Ok(Outcome::MustReplace(ready))
            }
            Err(Problem::Gone(why)) => {
                // The phone had everything it needs: it may have done it, or may do it yet.
                let went = self
                    .see(phone, run.cancel)
                    .and_then(Seen::installed)
                    .is_ok_and(|(now, installed)| {
                        now.phone == ready.now.phone
                            && now.paths != ready.now.paths
                            && now.patched == (ready.put == Put::PhoeCord)
                            && installed.is_from(&ready.original)
                    });
                if went {
                    self.settled(&ready);
                    Ok(Outcome::Installed)
                } else {
                    // If it does it later, `see` finds here which original it has.
                    if ready.put == Put::PhoeCord {
                        let (id, was) = (&ready.now.phone, &ready.now.paths);
                        let _ = self
                            .store()
                            .set_waiting(id, &ready.original, ready.put, was);
                    }
                    Err(Problem::Unclear(why))
                }
            }
            Err(problem) => Err(problem),
        }
    }

    /// The phone has it: remembers which original is in it, and lets go of what no phone needs.
    fn settled(&self, ready: &Ready) {
        let store = self.store();
        match ready.put {
            Put::PhoeCord
                if store
                    .set_original(&ready.now.phone, &ready.original)
                    .is_err() =>
            {
                return;
            }
            Put::PhoeCord => {}
            Put::Original => store.clear_original(&ready.now.phone),
        }
        store.clear_waiting(&ready.now.phone);
        store.prune(&ready.original);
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
        let id = &ready.now.phone;
        store
            .set_waiting(id, &ready.original, ready.put, &ready.now.paths)
            .map_err(|e| Problem::file(&e))
            .and_then(|()| run.cancel.hold())
            .inspect_err(|_| {
                store.clear_waiting(id);
                abandon(phone, session);
            })?;

        (run.report)(Step::Removing);
        let answer = tell(phone, &Command::Uninstall, run.cancel);
        let problem = match answer.map(|answer| answers::success(&answer)) {
            Ok(Ok(())) => None,
            Ok(Err(refusal)) => Some(Problem::NotRemoved(refusal)),
            Err(problem) => Some(problem),
        };
        if let Some(problem) = problem {
            // It may be gone all the same: the answer was lost, or only another profile keeps
            // it. Unchanged is only what is seen to be there.
            let there = ask(phone, &Command::Paths, run.cancel)
                .ok()
                .and_then(|answer| answers::paths(&answer))
                .map(|paths| !paths.is_empty());
            let refused = matches!(problem, Problem::NotRemoved(_));
            if there == Some(true) && refused {
                store.clear_waiting(id);
            }
            abandon(phone, session);
            run.cancel.release();
            return Err(match problem {
                Problem::NotRemoved(_) if there == Some(false) => gone(Problem::OtherProfile),
                Problem::NotRemoved(refusal) if there.is_none() => {
                    gone(Problem::Gone(refusal.text))
                }
                // It may go yet. The note stays, and `see` sorts it out.
                Problem::Gone(why) if there == Some(true) => Problem::Unclear(why).into(),
                problem => Failure {
                    problem,
                    removed: there != Some(true),
                },
            });
        }
        (run.report)(Step::Installing);
        commit(phone, session, run.cancel)
            .map_err(not_in)
            .map_err(gone)?;
        self.settled(ready);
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
        let seen = self.see(phone, run.cancel).map_err(|problem| Failure {
            // Discord is there when it came with the phone.
            removed: problem != Problem::SystemDiscord,
            problem,
        })?;
        let store = self.store();
        if seen.installed.is_some() {
            return Err(Problem::Changed.into());
        }
        let (original, _) = store
            .waiting(&seen.phone)
            .ok_or_else(|| gone(Problem::NoDiscord))?;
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
        answer.map_err(not_in).map_err(gone)?;
        match put {
            // Without this note it is only found by its version later.
            Put::PhoeCord => {
                let _ = store.set_original(&seen.phone, &original);
            }
            Put::Original => store.clear_original(&seen.phone),
        }
        store.clear_waited(&seen.phone);
        Ok(())
    }

    fn read_loader(&self) -> Result<Vec<u8>, Problem> {
        fs::read(&self.loader).map_err(|_| Problem::NoLoader(self.loader.clone()))
    }

    /// Step 1 for a Discord without PhoeCord.
    fn copy(
        &self,
        phone: &mut dyn Phone,
        now: &Now,
        installed: &Installed,
        run: &mut Run<'_>,
    ) -> Result<Copied, Problem> {
        let store = self.store();
        let names = installed.names();
        // Only what came from a phone and is Discord's own: this one's may be another.
        let kept = store
            .find(installed.version.code, &names)
            .into_iter()
            .filter(|kept| kept.source == Source::Phone && self.is_discords(kept))
            .find(Kept::is_intact);
        if let Some(kept) = kept {
            return Ok(Copied::Discords(kept));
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
        let apks: Vec<PathBuf> = names.iter().map(|name| dir.path().join(name)).collect();
        let files = Checked {
            certificate: files::signer_of(&apks, installed.version.code),
            dir,
            names: names.iter().map(ToString::to_string).collect(),
            version: installed.version.clone(),
        };
        if files.certificate.as_ref() == Ok(&self.certificate) {
            return self.keep(files, Source::Phone).map(Copied::Discords);
        }
        Ok(Copied::Unknown(Picked {
            now: now.clone(),
            files,
            source: Source::Phone,
        }))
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

/// An original from a phone.
enum Copied {
    Discords(Kept),
    Unknown(Picked),
}

/// Discord is, or may be, gone.
fn gone(problem: Problem) -> Failure {
    Failure {
        problem,
        removed: true,
    }
}

/// This profile has no Discord, so one with another key is another profile's.
fn not_in(problem: Problem) -> Problem {
    match problem {
        Problem::Refused(refusal) if refusal.code == OTHER_KEY => Problem::OtherProfile,
        problem => problem,
    }
}

/// Has the phone do something. It always says something then, so no words at all are a lost
/// answer: an ADB server ends them like that when the cable is pulled.
fn tell(phone: &mut dyn Phone, command: &Command, cancel: &Cancel) -> Result<String, Problem> {
    ask(phone, command, cancel).and_then(said)
}

fn said(answer: String) -> Result<String, Problem> {
    if answer.trim().is_empty() {
        return Err(Problem::Gone("the phone gave no answer".into()));
    }
    Ok(answer)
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
    let answer = tell(phone, &Command::Create(total), run.cancel)?;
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
    let answer = said(String::from_utf8_lossy(&answer.0).into_owned())?;
    answers::success(&answer).map_err(|no| refused(no, part.total + SPARE))
}

fn commit(phone: &mut dyn Phone, session: Session, cancel: &Cancel) -> Result<(), Problem> {
    let answer = tell(phone, &Command::Commit(session), cancel)?;
    answers::success(&answer).map_err(|no| refused(no, SPARE))
}

/// Frees the space on the phone. If it does not work, Android does it by itself some days later.
/// Also after the user stopped the work, so with a `Cancel` of its own.
fn abandon(phone: &mut dyn Phone, session: Session) {
    let _ = ask(phone, &Command::Abandon(session), &Cancel::default());
}
