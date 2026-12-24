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
//! A search that fails or is ended costs nothing but the wait it would have saved.

use crate::discover::Client;
use crate::{Channel, update};
use std::path::{Path, PathBuf};

/// In `<data>/updates`: the update and the clients [`before_update`] was last run for.
const DONE_FILE: &str = "warmed";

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

/// Searches `exes`, one after the other, in the background: for a process of its own.
pub fn warm(exes: &[PathBuf]) {
    for exe in exes {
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
}

/// What [`DONE_FILE`] holds once `version` was warmed for `exes` as they are now.
fn done_for(version: &str, exes: &[PathBuf]) -> String {
    let mut out = format!("{version}\n");
    for exe in exes {
        let meta = std::fs::metadata(exe).ok();
        let len = meta.as_ref().map_or(0, std::fs::Metadata::len);
        let modified = meta.and_then(|m| m.modified().ok());
        out.push_str(&format!("{} {len} {modified:?}\n", exe.display()));
    }
    out
}

/// Has the downloaded update of `u` search `exes`, before it is put in; once per update and
/// client. The setup is hashed again ([`update::Updater::ready`]) and only started, never waited
/// for. `false`: nothing to do.
pub fn before_update(u: &update::Updater<'_>, exes: &[PathBuf]) -> bool {
    if u.kind != update::Kind::Nsis || exes.is_empty() {
        return false;
    }
    let done = u.dir.join(DONE_FILE);
    let already = |version: &str| {
        std::fs::read_to_string(&done).is_ok_and(|text| text == done_for(version, exes))
    };
    // Before the file is hashed: this is asked at every look for an update.
    if u.state().pending.is_none_or(|p| already(&p.version)) {
        return false;
    }
    let Ok(Some((p, setup))) = u.ready() else {
        return false;
    };
    // Written first: a search that is ended is not started again and again.
    if std::fs::write(&done, done_for(&p.version, exes)).is_err() {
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
        let first = done_for("1.6.0", &exes);
        assert_eq!(first, done_for("1.6.0", &exes));
        assert_ne!(first, done_for("1.6.1", &exes));
        std::fs::write(&exe, b"another").unwrap();
        assert_ne!(first, done_for("1.6.0", &exes));
    }
}
