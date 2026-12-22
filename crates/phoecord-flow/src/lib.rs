//! PhoeCord Flow (experimental, `docs/BYPASS.md`): the Windows service `PhoeCordFlow` that runs
//! Flowseal's `winws2.exe` for Discord's traffic, and what installs and removes it.
//!
//! It runs as SYSTEM and is reached by a normal user's programs, so everything here assumes that the
//! other end of the pipe, and every file outside the protected folder, is hostile.
//! `docs/BYPASS.md`, "Threat model", says what is defended and what is not.

pub mod files;
pub mod package;
pub mod server;
pub mod setup;
#[cfg(test)]
#[path = "../examples/test_sign.rs"]
#[allow(dead_code)]
mod signer;
pub mod table;
#[doc(hidden)]
pub mod test_key;
#[cfg(windows)]
pub mod win;

/// The folder under `%ProgramFiles%`.
pub const FOLDER: &str = "PhoeCord Flow";
/// In [`FOLDER`]: everything the service runs and loads.
pub const BIN: &str = "bin";
/// In [`FOLDER`]: the version and the revision, written last. No such file: not installed.
pub const VERSION_FILE: &str = "version.txt";
pub const EXE: &str = "phoecord-flow.exe";
/// The version of this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The text of [`VERSION_FILE`].
pub fn version_text(version: &str, revision: u32) -> String {
    format!("{version}\nrevision {revision}\n")
}

/// The version and the revision in [`VERSION_FILE`]. A revision that cannot be read is 0: old.
pub fn parse_version(text: &str) -> Option<(String, u32)> {
    let mut lines = text.lines();
    let version = lines.next()?.trim();
    if version.is_empty() || version.len() > 64 {
        return None;
    }
    let revision = lines
        .next()
        .and_then(|l| l.trim().strip_prefix("revision "))
        .and_then(|r| r.parse().ok())
        .unwrap_or(0);
    Some((version.to_string(), revision))
}

/// How the elevated step ended. It has no window and writes nothing into the user's folders, so it
/// answers with its exit code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Usage = 10,
    NotAdmin = 11,
    /// The files could not be copied into the protected folder.
    Copy = 12,
    /// Not signed by PhoeCord, or for another version.
    Signature = 13,
    /// The package is not the signed one, or holds something it should not.
    Package = 14,
    /// The protected folder could not be made or replaced.
    Folder = 15,
    /// The service of an older version does not stop.
    Stop = 16,
    /// Windows did not take the service.
    Service = 17,
    /// Something stayed behind.
    Remove = 18,
}

impl Exit {
    const ALL: [Exit; 9] = [
        Exit::Usage,
        Exit::NotAdmin,
        Exit::Copy,
        Exit::Signature,
        Exit::Package,
        Exit::Folder,
        Exit::Stop,
        Exit::Service,
        Exit::Remove,
    ];

    pub fn from_code(code: u32) -> Option<Exit> {
        Exit::ALL.into_iter().find(|e| *e as u32 == code)
    }

    pub fn text(self) -> &'static str {
        match self {
            Exit::Usage => "wrong arguments",
            Exit::NotAdmin => "no administrator rights",
            Exit::Copy => "the files could not be copied into Program Files",
            Exit::Signature => "the package is not signed by PhoeCord for this version",
            Exit::Package => "the package is damaged or was changed",
            Exit::Folder => "the folder in Program Files could not be written (an antivirus?)",
            Exit::Stop => "the old Flow service does not stop; restart Windows and try again",
            Exit::Service => "Windows did not accept the service; restart Windows and try again",
            Exit::Remove => "some of Flow could not be removed; restart Windows and try again",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_file_reads_back() {
        let t = version_text("1.5.0", 3);
        assert_eq!(parse_version(&t), Some(("1.5.0".into(), 3)));
        assert_eq!(parse_version("1.5.0"), Some(("1.5.0".into(), 0)));
        assert_eq!(parse_version("\n"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn every_exit_code_reads_back() {
        for e in Exit::ALL {
            assert_eq!(Exit::from_code(e as u32), Some(e));
            assert!(!e.text().is_empty());
        }
        assert_eq!(Exit::from_code(0), None);
        assert_eq!(Exit::from_code(1), None);
    }
}
