//! Append-only log file of the loader: `%LOCALAPPDATA%\PhoeCord\loader.log` on Windows,
//! `loader.log` in PhoeCord's data folder on Linux and macOS ([`linux_data_dir`], [`mac_data_dir`]: where the proxy and the
//! CLI keep `ca.pem` and the plugins, `~/.local/share/phoecord` by default).
//!
//! Plain `std::fs`, no logging framework: the loader lives inside someone else's process and must
//! not install global state (a `tracing` subscriber, a panic hook) the client could trip over.

use std::{
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// `<local app data>/PhoeCord/loader.log`.
pub fn log_path(local_app_data: Option<OsString>) -> Option<PathBuf> {
    let base = PathBuf::from(local_app_data?);
    (!base.as_os_str().is_empty()).then(|| base.join("PhoeCord").join("loader.log"))
}

/// PhoeCord's data folder on Linux, as `phoecord_transport::config::Paths::resolve` finds it:
/// `$PHOECORD_DATA`, else `$XDG_DATA_HOME/phoecord` (an absolute one only, as the XDG spec and the
/// `dirs` crate want), else `$HOME/.local/share/phoecord`. The loader runs inside the client, which
/// `phoecord launch` started with its own environment, so both ends read the same variables.
pub fn linux_data_dir(
    phoecord_data: Option<OsString>,
    xdg_data_home: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    let set = |v: Option<OsString>| v.filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = set(phoecord_data) {
        return Some(d);
    }
    // Absolute the Linux way, whatever OS runs the tests.
    let base = match set(xdg_data_home).filter(|p| p.to_string_lossy().starts_with('/')) {
        Some(xdg) => xdg,
        None => set(home)?.join(".local").join("share"),
    };
    Some(base.join("phoecord"))
}

/// PhoeCord's data folder on macOS (P.89), as the proxy finds it: `$PHOECORD_DATA`, else
/// `$HOME/Library/Application Support/phoecord`.
pub fn mac_data_dir(phoecord_data: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let set = |v: Option<OsString>| v.filter(|v| !v.is_empty()).map(PathBuf::from);
    set(phoecord_data).or_else(|| {
        set(home).map(|h| {
            h.join("Library")
                .join("Application Support")
                .join("phoecord")
        })
    })
}

/// [`linux_data_dir`] (or [`mac_data_dir`] on macOS) from this process's environment.
pub fn data_dir_from_env() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        return mac_data_dir(std::env::var_os("PHOECORD_DATA"), std::env::var_os("HOME"));
    }
    linux_data_dir(
        std::env::var_os("PHOECORD_DATA"),
        std::env::var_os("XDG_DATA_HOME"),
        std::env::var_os("HOME"),
    )
}

/// Default location: from the `LOCALAPPDATA` environment variable on Windows, in PhoeCord's data
/// folder on Linux.
pub fn default_log_path() -> Option<PathBuf> {
    // The unit tests run on a developer's PC: their lines stay out of its real log.
    if cfg!(test) {
        let dir = std::env::temp_dir().join("phoecord-loader-tests");
        return Some(dir.join("loader.log"));
    }
    if cfg!(any(target_os = "linux", target_os = "macos")) {
        return data_dir_from_env().map(|d| d.join("loader.log"));
    }
    log_path(phoecord_core::portable::local_app_data())
}

/// One line: `[<unix seconds>.<millis>] [pid <pid>] <message>`.
pub fn format_line(now: SystemTime, pid: u32, msg: &str) -> String {
    let d = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    format!(
        "[{}.{:03}] [pid {pid}] {msg}\n",
        d.as_secs(),
        d.subsec_millis()
    )
}

/// Appends a line, creating the folder and file if needed.
pub fn append(path: &Path, msg: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    f.write_all(format_line(SystemTime::now(), std::process::id(), msg).as_bytes())
}

/// Logger that never fails the caller: a log problem must not affect the client.
pub struct Logger(Option<PathBuf>);

impl Logger {
    pub fn new(path: Option<PathBuf>) -> Logger {
        Logger(path)
    }

    pub fn from_env() -> Logger {
        Logger(default_log_path())
    }

    pub fn log(&self, msg: &str) {
        if let Some(p) = &self.0 {
            let _ = append(p, msg);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn mac_data_dir_is_application_support_unless_set() {
        use super::mac_data_dir;
        assert_eq!(
            mac_data_dir(None, Some("/Users/u".into())),
            Some(std::path::PathBuf::from(
                "/Users/u/Library/Application Support/phoecord"
            ))
        );
        assert_eq!(
            mac_data_dir(Some("/x".into()), Some("/Users/u".into())),
            Some(std::path::PathBuf::from("/x"))
        );
        assert_eq!(mac_data_dir(Some("".into()), None), None);
    }

    use super::*;
    use std::time::Duration;

    #[test]
    fn path_layout() {
        assert_eq!(
            log_path(Some("C:/Users/x/AppData/Local".into())),
            Some(PathBuf::from(
                "C:/Users/x/AppData/Local/PhoeCord/loader.log"
            ))
        );
        assert_eq!(log_path(None), None);
        assert_eq!(log_path(Some("".into())), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_linux_data_folder_follows_the_proxy_s() {
        let d = |p: Option<&str>, x: Option<&str>, h: Option<&str>| {
            linux_data_dir(p.map(Into::into), x.map(Into::into), h.map(Into::into))
        };
        assert_eq!(
            d(None, None, Some("/home/u")),
            Some(PathBuf::from("/home/u/.local/share/phoecord"))
        );
        assert_eq!(
            d(None, Some("/data/xdg"), Some("/home/u")),
            Some(PathBuf::from("/data/xdg/phoecord"))
        );
        assert_eq!(
            d(None, Some("relative/xdg"), Some("/home/u")),
            Some(PathBuf::from("/home/u/.local/share/phoecord")),
            "a relative XDG_DATA_HOME is ignored"
        );
        assert_eq!(
            d(Some("/tmp/pc"), Some("/data/xdg"), Some("/home/u")),
            Some(PathBuf::from("/tmp/pc"))
        );
        assert_eq!(d(None, None, None), None);
        assert_eq!(d(Some(""), Some(""), Some("")), None);
    }

    #[test]
    fn line_format() {
        let t = UNIX_EPOCH + Duration::from_millis(1_700_000_000_042);
        assert_eq!(format_line(t, 7, "hi"), "[1700000000.042] [pid 7] hi\n");
    }

    #[test]
    fn appends_and_creates_folders() {
        let dir = std::env::temp_dir().join(format!("phoecord-log-test-{}", std::process::id()));
        let path = dir.join("PhoeCord").join("loader.log");
        let log = Logger::new(Some(path.clone()));
        log.log("one");
        log.log("two");
        let text = fs::read_to_string(&path).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.lines().next().unwrap().ends_with("one"));
    }
}
