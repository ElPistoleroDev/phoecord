//! The next Phoenix build Discord installs, searched before it is started (Windows).
//!
//! Discord's updater puts an update into a new `phoenix-<version>` folder beside the running
//! build's, and the first start of it would read that whole exe for the hook targets. The loader
//! looks for such a folder once a minute and has `phoecord warm-client` read the exe in the
//! background ([`crate::search`]), once it has stayed the same between two looks: the updater may
//! still be writing it. Only a client `phoecord launch` started knows where that program is.

use crate::version::is_early_access_dir;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How often the folder is looked at.
const POLL: Duration = Duration::from_secs(60);

/// An exe and what tells whether it changed: its size and modification time.
type Seen = (PathBuf, u64, Option<SystemTime>);

/// The version in a `phoenix-<version>` folder's name, by its numbers.
fn version_in(name: &str) -> Vec<u64> {
    name.get("phoenix-".len()..)
        .unwrap_or_default()
        .split('.')
        .filter_map(|n| n.parse().ok())
        .collect()
}

/// The exe of the newest build beside `running` (`…\Discord\phoenix-x\Discord.exe`), when it is
/// newer than that.
fn newer(running: &Path) -> Option<Seen> {
    let dir = running.parent()?;
    let own = dir
        .file_name()?
        .to_str()
        .filter(|n| is_early_access_dir(n))?;
    let (_, exe) = std::fs::read_dir(dir.parent()?)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let exe = e.path().join(running.file_name()?);
            (is_early_access_dir(&name) && version_in(&name) > version_in(own) && exe.is_file())
                .then(|| (version_in(&name), exe))
        })
        .max()?;
    let meta = std::fs::metadata(&exe).ok()?;
    Some((exe, meta.len(), meta.modified().ok()))
}

/// Tells an exe that is complete from one that is being written.
#[derive(Default)]
struct Settled {
    last: Option<Seen>,
    handed: Option<Seen>,
}

impl Settled {
    /// `now` is what this look found; the exe to search, once for each state it has.
    fn look(&mut self, now: Option<Seen>) -> Option<PathBuf> {
        let same = now.is_some() && now == self.last;
        self.last.clone_from(&now);
        if !same || now == self.handed {
            return None;
        }
        self.handed = now;
        self.handed.as_ref().map(|(exe, ..)| exe.clone())
    }
}

/// Watches on a thread of its own, for a client that Discord updates itself.
#[cfg(windows)]
pub fn watch(launcher: PathBuf, log: impl Fn(&str) + Send + 'static) {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::{
        CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, IDLE_PRIORITY_CLASS,
    };
    let Ok(running) = std::env::current_exe() else {
        return;
    };
    let dir = running.parent().and_then(Path::file_name);
    if !dir
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(is_early_access_dir)
    {
        return;
    }
    let watch = move || {
        let mut settled = Settled::default();
        loop {
            std::thread::sleep(POLL);
            let Some(exe) = settled.look(newer(&running)) else {
                continue;
            };
            let started = std::process::Command::new(&launcher)
                .arg("warm-client")
                .arg(&exe)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | IDLE_PRIORITY_CLASS)
                .spawn();
            match started {
                Ok(_) => log(&format!(
                    "next build: {} is read ahead of its first start",
                    exe.display()
                )),
                Err(e) => log(&format!("next build: phoecord did not start ({e})")),
            }
        }
    };
    let _ = std::thread::Builder::new()
        .name("phoecord-next-build".into())
        .spawn(watch);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_build_beside_the_running_one_is_found() {
        let t = tempfile::tempdir().unwrap();
        let build = |name: &str| {
            let dir = t.path().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let exe = dir.join("Discord.exe");
            std::fs::write(&exe, name).unwrap();
            exe
        };
        let running = build("phoenix-2.0.102170");
        build("phoenix-2.0.99999");
        build("app-9.9.9");
        std::fs::create_dir_all(t.path().join("phoenix")).unwrap();
        assert_eq!(newer(&running), None);
        // A folder the updater has just made has no exe yet.
        std::fs::create_dir_all(t.path().join("phoenix-2.0.103000")).unwrap();
        assert_eq!(newer(&running), None);
        let next = build("phoenix-2.0.102200");
        assert_eq!(newer(&running).unwrap().0, next);
        // PhoeCord's own install has no version in its folder and is not watched.
        assert_eq!(newer(&build("app")), None);
    }

    #[test]
    fn an_exe_is_handed_over_once_it_stopped_changing() {
        let seen = |len| Some((PathBuf::from("Discord.exe"), len, None));
        let mut s = Settled::default();
        assert_eq!(s.look(None), None);
        assert_eq!(s.look(None), None);
        assert_eq!(s.look(seen(1)), None);
        assert_eq!(s.look(seen(2)), None, "still written");
        assert!(s.look(seen(2)).is_some());
        assert_eq!(s.look(seen(2)), None, "once");
        assert_eq!(s.look(seen(3)), None);
        assert!(s.look(seen(3)).is_some(), "replaced by another");
    }
}
