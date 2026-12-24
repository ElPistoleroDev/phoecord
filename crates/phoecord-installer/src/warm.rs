//! Searching the client before it is started (Windows): the first start of a Discord build by a
//! PhoeCord release reads the client's whole exe for its hook targets, seconds of every core. That
//! is done ahead of time by a process of its own, `phoecord warm-client`
//! ([`phoecord_loader::search`]: idle priority, few threads, one at a time):
//!
//! - after a setup, which starts it (`installer.nsi`);
//! - for a downloaded PhoeCord update, while this one still runs Discord ([`before_update`]): only
//!   the new PhoeCord knows what it will look for, so its verified setup is started with
//!   [`crate::update::NSIS_WARM`], unpacks that `phoecord.exe` into a temporary folder, runs
//!   `warm-client` and installs nothing;
//! - for a build the update of Discord brought: `phoecord phoenix-update` does it for the builds
//!   PhoeCord downloads, the loader (`phoecord_loader::next_build`) for the ones Discord installs.
//!
//! A search that fails or is ended costs nothing but the wait it would have saved. None starts on
//! battery, behind a full-screen program or with little free memory
//! ([`phoecord_loader::search::put_off`]); it is left to the next occasion.

use crate::discover::Client;
use crate::{Channel, update};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// In `<data>/updates`: the update and the clients [`before_update`] was last run for ([`Warmed`]).
const DONE_FILE: &str = "warmed";

/// How often an update is started for the same clients without telling that it is through.
const TRIES: u32 = 3;

/// How long one is given before it counts as failed, in seconds.
const TIME: u64 = 15 * 60;

/// The client exes the next start may open: every Phoenix that is installed, then the last one
/// that was started (a build kept beside the installed one is in no list).
#[must_use]
pub fn clients(installed: &[Client], started: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = installed
        .iter()
        .filter(|c| c.channel == Channel::Phoenix)
        .map(|c| c.exe.clone())
        .collect();
    out.extend(started.iter().find(|exe| exe.is_file()).cloned());
    let mut seen = std::collections::HashSet::new();
    out.retain(|exe| seen.insert(exe.clone()));
    out
}

/// How [`warm`] ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The next start of every exe has nothing left to read.
    Done,
    /// The PC is needed now ([`phoecord_loader::search::put_off`]): another time.
    PutOff,
    /// An exe could not be read, or changed meanwhile.
    Failed,
}

impl Outcome {
    /// What `phoecord warm-client` exits with.
    #[must_use]
    pub fn exit_code(self) -> i32 {
        match self {
            Outcome::Done => 0,
            Outcome::PutOff => phoecord_loader::search::PUT_OFF_EXIT,
            Outcome::Failed => 1,
        }
    }
}

/// Searches `exes`, one after the other, in the background: for a process of its own.
#[must_use]
pub fn warm(exes: &[PathBuf]) -> Outcome {
    let known = phoecord_loader::check::structurally_known;
    warm_with(exes, known, phoecord_loader::search::put_off, search)
}

/// [`warm`] with what tells that an exe was read before, why not to start now, and the search.
fn warm_with(
    exes: &[PathBuf],
    known: impl Fn(&Path) -> bool,
    put_off: impl Fn() -> Option<&'static str>,
    search: impl Fn(&Path),
) -> Outcome {
    let mut outcome = Outcome::Done;
    for exe in exes {
        if known(exe) {
            continue;
        }
        if let Some(why) = put_off() {
            tracing::info!("{} is read ahead another time: {why}", exe.display());
            return match outcome {
                Outcome::Failed => outcome,
                _ => Outcome::PutOff,
            };
        }
        search(exe);
        if !known(exe) {
            outcome = Outcome::Failed;
        }
    }
    outcome
}

fn search(exe: &Path) {
    // For each: a start that waited for the one before took it out of the background.
    phoecord_loader::search::in_background();
    let began = std::time::Instant::now();
    let mut searched = false;
    let ready = phoecord_loader::check::structurally_ready_with(exe, || searched = true);
    if searched {
        tracing::info!(
            "{} was read ahead of its next start in {} ms (every hook target: {ready})",
            exe.display(),
            began.elapsed().as_millis()
        );
    }
}

/// `exes` as they are now.
fn state_of(exes: &[PathBuf]) -> String {
    let mut out = String::new();
    for exe in exes {
        let meta = std::fs::metadata(exe).ok();
        let len = meta.as_ref().map_or(0, std::fs::Metadata::len);
        let modified = meta.and_then(|m| m.modified().ok());
        out.push_str(&format!("{} {len} {modified:?}\n", exe.display()));
    }
    out
}

/// What [`DONE_FILE`] holds. The PhoeCord that is running counts the starts, and the update says
/// with [`finish`] how its search ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Warmed {
    version: String,
    /// [`state_of`] the clients.
    clients: String,
    tries: u32,
    /// When it was last started, in seconds since 1970; 0 after a search that was put off.
    started: u64,
    done: bool,
}

impl Warmed {
    fn load(file: &Path) -> Option<Warmed> {
        serde_json::from_slice(&std::fs::read(file).ok()?).ok()
    }

    fn save(&self, file: &Path) -> std::io::Result<()> {
        std::fs::write(file, serde_json::to_vec(self)?)
    }

    /// What to write before `version` is started for `clients` at `now`; `None`: not (again).
    fn next(old: Option<Warmed>, version: &str, clients: String, now: u64) -> Option<Warmed> {
        let tries = match old {
            Some(w) if w.version == version && w.clients == clients => {
                if w.done || w.tries >= TRIES || now.abs_diff(w.started) < TIME {
                    return None;
                }
                w.tries
            }
            _ => 0,
        };
        Some(Warmed {
            version: version.to_string(),
            clients,
            tries: tries + 1,
            started: now,
            done: false,
        })
    }

    /// After a search that ended so. A failed one stays counted, as one that was ended does.
    fn after(mut self, outcome: Outcome) -> Warmed {
        match outcome {
            Outcome::Done => self.done = true,
            Outcome::PutOff => {
                self.tries = self.tries.saturating_sub(1);
                self.started = 0;
            }
            Outcome::Failed => {}
        }
        self
    }
}

/// Tells the PhoeCord that started this one for its update ([`before_update`], in the updates
/// folder `dir`) how the search ended.
pub fn finish(dir: &Path, outcome: Outcome) {
    finish_as(dir, env!("CARGO_PKG_VERSION"), outcome);
}

fn finish_as(dir: &Path, version: &str, outcome: Outcome) {
    let file = dir.join(DONE_FILE);
    if let Some(w) = Warmed::load(&file).filter(|w| w.version == version) {
        let _ = w.after(outcome).save(&file);
    }
}

/// Has the downloaded update of `u` search `exes`, before it is put in, until that is done once
/// for these clients (at most [`TRIES`] starts that fail). The setup is hashed again ([`update::Updater::ready`]) and only started, never waited
/// for. `false`: nothing to do.
pub fn before_update(u: &update::Updater<'_>, exes: &[PathBuf]) -> bool {
    if u.kind != update::Kind::Nsis || exes.is_empty() {
        return false;
    }
    let done = u.dir.join(DONE_FILE);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let next = |version: &str| Warmed::next(Warmed::load(&done), version, state_of(exes), now);
    // Before the file is hashed: this is asked at every look for an update. The update asks
    // whether the PC is needed too; here it saves unpacking it for nothing.
    if u.state().pending.is_none_or(|p| next(&p.version).is_none())
        || phoecord_loader::search::put_off().is_some()
    {
        return false;
    }
    let Ok(Some((p, setup))) = u.ready() else {
        return false;
    };
    // Counted first: a search that crashes is not started again and again.
    if next(&p.version).is_none_or(|w| w.save(&done).is_err()) {
        return false;
    }
    match start_setup(&setup) {
        Ok(()) => {
            tracing::info!(
                "PhoeCord {} reads Discord ahead of its first start",
                p.version
            );
            true
        }
        Err(e) => {
            tracing::warn!("PhoeCord {} cannot read Discord ahead: {e}", p.version);
            false
        }
    }
}

fn start_setup(setup: &Path) -> std::io::Result<()> {
    let mut cmd = std::process::Command::new(setup);
    cmd.args([update::NSIS_SILENT, update::NSIS_WARM])
        .env_remove("PHOECORD_DETACHED")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// What it starts gets the same priority.
        const IDLE_PRIORITY_CLASS: u32 = 0x40;
        cmd.creation_flags(IDLE_PRIORITY_CLASS);
    }
    cmd.spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discover::Source;

    fn client(channel: Channel, exe: &Path) -> Client {
        Client {
            channel,
            source: Source::Native,
            root: exe.parent().unwrap().to_path_buf(),
            exe: exe.to_path_buf(),
            version: None,
        }
    }

    #[test]
    fn the_installed_phoenix_and_the_last_started_one_are_searched_once_each() {
        let t = tempfile::tempdir().unwrap();
        let [app, electron, kept, older] =
            ["app.exe", "electron.exe", "kept.exe", "older.exe"].map(|n| t.path().join(n));
        for f in [&app, &electron, &kept, &older] {
            std::fs::write(f, b"x").unwrap();
        }
        let installed = [
            client(Channel::Stable, &electron),
            client(Channel::Phoenix, &app),
        ];
        let gone = t.path().join("gone.exe");
        assert_eq!(
            clients(&installed, &[gone, kept.clone(), older]),
            [app.clone(), kept]
        );
        assert_eq!(clients(&installed, std::slice::from_ref(&app)), [app]);
        assert!(clients(&installed[..1], &[]).is_empty());
    }

    #[test]
    fn an_update_is_warmed_again_only_for_another_version_or_client() {
        let t = tempfile::tempdir().unwrap();
        let exe = t.path().join("Discord.exe");
        std::fs::write(&exe, b"one").unwrap();
        let exes = [exe.clone()];
        let next = |old: &Warmed, version: &str| {
            Warmed::next(Some(old.clone()), version, state_of(&exes), TIME * 9)
        };
        let done = Warmed::next(None, "1.6.0", state_of(&exes), TIME)
            .unwrap()
            .after(Outcome::Done);
        assert_eq!(next(&done, "1.6.0"), None);
        assert!(next(&done, "1.6.1").is_some());
        std::fs::write(&exe, b"another").unwrap();
        assert!(next(&done, "1.6.0").is_some());
    }

    #[test]
    fn an_update_whose_search_did_not_end_is_tried_again_a_few_times() {
        let mut now = TIME * 10;
        let mut tries = 0;
        let mut w = None;
        while let Some(next) = Warmed::next(w.clone(), "1.6.0", "c".into(), now) {
            tries += 1;
            assert!(!next.done);
            // Still running, for all this one knows.
            assert_eq!(
                Warmed::next(Some(next.clone()), "1.6.0", "c".into(), now + 1),
                None
            );
            // One that was put off costs no try and may come at once.
            let off = next.clone().after(Outcome::PutOff);
            assert_eq!(off.tries, tries - 1);
            assert!(Warmed::next(Some(off), "1.6.0", "c".into(), now + 1).is_some());
            w = Some(next);
            now += TIME;
        }
        assert_eq!(tries, TRIES);
    }

    #[test]
    fn only_the_update_that_was_started_says_how_it_ended() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join(DONE_FILE);
        finish_as(t.path(), "1.6.0", Outcome::Done);
        assert!(!file.exists(), "nobody asked");
        let w = Warmed::next(None, "1.6.0", "c".into(), TIME).unwrap();
        w.save(&file).unwrap();
        finish_as(t.path(), "1.5.9", Outcome::Done);
        assert_eq!(Warmed::load(&file), Some(w.clone()));
        finish_as(t.path(), "1.6.0", Outcome::Failed);
        assert_eq!(Warmed::load(&file), Some(w));
        finish_as(t.path(), "1.6.0", Outcome::Done);
        assert!(Warmed::load(&file).unwrap().done);
        // A file that is no JSON counts as none.
        std::fs::write(&file, "1.6.0\nC:/Discord.exe 1 None\n").unwrap();
        assert_eq!(Warmed::load(&file), None);
    }

    #[test]
    fn a_needed_pc_puts_the_search_off_and_a_known_client_needs_none() {
        use std::cell::RefCell;
        let exes = ["a.exe", "b.exe", "c.exe"].map(PathBuf::from);
        let read = RefCell::new(vec![exes[0].clone()]);
        let known = |exe: &Path| read.borrow().iter().any(|e| e == exe);
        let run = |exe: &Path| read.borrow_mut().push(exe.to_path_buf());
        let busy = || Some("busy");
        let none = |_: &Path| panic!("no search");
        assert_eq!(warm_with(&exes[..1], known, busy, none), Outcome::Done);
        assert_eq!(warm_with(&exes, known, busy, none), Outcome::PutOff);
        // Someone starts a game after the second one.
        let later = || known(&exes[1]).then_some("busy");
        assert_eq!(warm_with(&exes, known, later, run), Outcome::PutOff);
        assert_eq!(warm_with(&exes, known, || None, |_| ()), Outcome::Failed);
        assert_eq!(warm_with(&exes, known, || None, run), Outcome::Done);
        assert_eq!(read.borrow().len(), 3);
    }
}
