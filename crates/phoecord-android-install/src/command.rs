//! What is asked of the phone: fixed commands, filled in only with values checked here. They run
//! in the phone's shell, so nothing the phone said may reach one of them unchecked.

use std::fmt;
use std::time::Duration;

pub(crate) const PACKAGE: &str = "com.discord";
pub(crate) const END: &str = "end";
/// How much of an APK's end is searched for our loader. The patcher adds it as the last entry, so
/// its name is in the last kilobytes of the file.
const TAIL: u32 = 64 * 1024;

/// The place of one of Discord's APKs on the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApkPath(String);

impl ApkPath {
    /// Android keeps an installed app as `base.apk` and `split_<name>.apk` in a folder with random
    /// letters, digits, `=`, `-`, `_` and `~`. Anything else is not taken.
    pub fn new(path: &str) -> Option<Self> {
        let allowed = |c: char| c.is_ascii_alphanumeric() || "/._=~-".contains(c);
        let (folder, name) = path.rsplit_once('/')?;
        let known = name == "base.apk" || (name.starts_with("split_") && name.ends_with(".apk"));
        let fits = path.len() <= 512 && name.len() <= 128;
        (folder.starts_with('/')
            && known
            && fits
            && path.chars().all(allowed)
            && !path.split('/').any(|part| part == ".."))
        .then(|| Self(path.to_owned()))
    }

    /// `base.apk` or `split_<name>.apk`; safe as a file name on this computer too.
    pub fn name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or_default()
    }
}

impl fmt::Display for ApkPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One of the phone's install sessions: APKs it has been given but not installed yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Session(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Model, Android version, processors, serial number, and the number Android made up for this
    /// phone (for its first user, whoever is in front) when it was set up: one line each (`answers::about`).
    About,
    /// Where Discord's APKs are; nothing when it is not installed. The last line says that the
    /// answer is whole: an answer that was cut off must not look like "not installed".
    Paths,
    /// All Android knows about the package, its version among it.
    Package,
    /// The free space where apps are kept.
    Space,
    Size(ApkPath),
    /// How many lines of the APK's end name our loader.
    Patched(ApkPath),
    Read(ApkPath),
    /// Opens a session for APKs of this many bytes together.
    Create(u64),
    /// Takes one APK of `size` bytes from the input into the session.
    Write {
        session: Session,
        index: usize,
        size: u64,
    },
    Commit(Session),
    Abandon(Session),
    Uninstall,
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::About => f.write_str(
                "getprop ro.product.manufacturer; getprop ro.product.model; \
                 getprop ro.build.version.release; getprop ro.build.version.sdk; \
                 getprop ro.product.cpu.abilist; getprop ro.serialno; \
                 settings --user 0 get secure android_id",
            ),
            Self::Paths => write!(f, "cmd package path {PACKAGE}; echo {END}"),
            Self::Package => write!(f, "dumpsys package {PACKAGE}"),
            Self::Space => f.write_str("df -k /data"),
            Self::Size(path) => write!(f, "stat -c %s '{}'", path.0),
            Self::Patched(path) => {
                write!(f, "tail -c {TAIL} '{}' | grep -c libpcl.so", path.0)
            }
            Self::Read(path) => write!(f, "cat '{}' 2>/dev/null", path.0),
            Self::Create(size) => write!(f, "cmd package install-create -r -S {size}"),
            Self::Write {
                session,
                index,
                size,
            } => write!(
                f,
                "cmd package install-write -S {size} {} {index}.apk -",
                session.0
            ),
            Self::Commit(session) => write!(f, "cmd package install-commit {}", session.0),
            Self::Abandon(session) => write!(f, "cmd package install-abandon {}", session.0),
            Self::Uninstall => write!(f, "cmd package uninstall {PACKAGE}"),
        }
    }
}

impl Command {
    /// How long the phone may be silent before it counts as lost.
    pub fn patience(&self) -> Duration {
        Duration::from_secs(match self {
            // Some makers ask on the phone's screen first, and Play Protect may scan.
            Self::Commit(_) => 300,
            Self::Uninstall | Self::Write { .. } => 120,
            _ => 30,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_paths_android_makes() {
        for path in [
            "/data/app/~~Yq1_x-3w==/com.discord-aB9_-Zz==/base.apk",
            "/data/app/com.discord-1/split_config.arm64_v8a.apk",
            "/mnt/expand/57f8f4bc/app/com.discord-1/split_config.en.apk",
        ] {
            assert!(ApkPath::new(path).is_some(), "{path}");
        }
        let path = ApkPath::new("/data/app/a/split_config.en.apk").unwrap();
        assert_eq!(path.name(), "split_config.en.apk");
    }

    #[test]
    fn takes_nothing_that_could_leave_the_quotes_or_the_folder() {
        for path in [
            "",
            "base.apk",
            "/data/app/x/other.apk",
            "/data/app/x/split_a.so",
            "/data/app/x'; reboot; '/base.apk",
            "/data/app/$(reboot)/base.apk",
            "/data/app/x y/base.apk",
            "/data/app/../../sdcard/base.apk",
            "/data/app/x/split_a\\b.apk",
            "/data/app/x\n/base.apk",
            "/data/app/ы/base.apk",
        ] {
            assert!(ApkPath::new(path).is_none(), "{path:?}");
        }
        assert!(ApkPath::new(&format!("/{}/base.apk", "a".repeat(600))).is_none());
    }

    #[test]
    fn commands_are_what_the_phone_expects() {
        let path = ApkPath::new("/data/app/x==/base.apk").unwrap();
        for (command, want) in [
            (
                Command::Read(path.clone()),
                "cat '/data/app/x==/base.apk' 2>/dev/null",
            ),
            (
                Command::Patched(path),
                "tail -c 65536 '/data/app/x==/base.apk' | grep -c libpcl.so",
            ),
            (
                Command::Write {
                    session: Session(12),
                    index: 1,
                    size: 345,
                },
                "cmd package install-write -S 345 12 1.apk -",
            ),
            (Command::Uninstall, "cmd package uninstall com.discord"),
        ] {
            assert_eq!(command.to_string(), want);
        }
    }
}
