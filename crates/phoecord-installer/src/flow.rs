//! Flow (experimental, `docs/BYPASS.md`): putting the flow service with its driver on this PC and
//! taking it off again. The setup window and the CLI call these; both ask for administrator rights
//! once and wait for the answer.
//!
//! The package comes from the release of the running version and is signed like an update
//! ([`crate::update`]). What is checked here is checked again by the elevated `phoecord-flow.exe`, in
//! the protected folder ([`phoecord_flow::setup`]): this side runs with the user's rights, and so may
//! something that wants to change the files.
//!
//! A PhoeCord update leaves an installed Flow alone and it goes on working: the pipe's messages only
//! ever get new optional fields, and the strategies are the ones the service names. When this version
//! carries a newer Flow, [`outdated`] says so, and [`install`] replaces the old one (one more
//! administrator question, so never by itself).

use crate::update::{self, Fetch};
use anyhow::{Context, Result, bail};
use phoecord_flow::package;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What is asked for the list and the signature, and for the package (about 2 MB).
const SMALL_LIMIT: Duration = Duration::from_secs(30);
const PACKAGE_LIMIT: Duration = Duration::from_secs(5 * 60);
/// Where the files of a release are, instead of GitHub (a local mirror for tests; the signature
/// counts all the same).
const URL_ENV: &str = "PHOECORD_FLOW_URL";

/// The version of the installed flow service, `None` when it is not installed. Reads one small file.
pub fn installed() -> Option<String> {
    Some(installed_in(&root()?)?.0)
}

/// An older Flow is installed than this version carries. It works, but should be replaced.
pub fn outdated() -> bool {
    root()
        .and_then(|r| installed_in(&r))
        .is_some_and(|(_, revision)| revision < phoecord_flow::table::table().revision)
}

fn installed_in(root: &Path) -> Option<(String, u32)> {
    let text = std::fs::read_to_string(root.join(phoecord_flow::VERSION_FILE)).ok()?;
    phoecord_flow::parse_version(&text)
}

#[cfg(windows)]
fn root() -> Option<PathBuf> {
    phoecord_flow::win::root()
}

#[cfg(not(windows))]
fn root() -> Option<PathBuf> {
    None
}

/// The release files, each with its own time limit.
struct FlowFetch;

impl Fetch for FlowFetch {
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        let time = if limit >= package::ZIP_LIMIT {
            PACKAGE_LIMIT
        } else {
            SMALL_LIMIT
        };
        update::http_get(url, limit, time)
    }
}

// Elsewhere nothing installs it.
#[cfg_attr(not(windows), allow(dead_code))]
struct Package {
    sums: Vec<u8>,
    sig: Vec<u8>,
    zip: Vec<u8>,
    /// `phoecord-flow.exe` out of `zip`.
    exe: Vec<u8>,
}

/// Fetches the package of `version` from `base` and checks it.
fn fetch(
    fetch: &dyn Fetch,
    base: &str,
    key: &str,
    version: &str,
    table: &phoecord_flow::table::Table,
    progress: &dyn Fn(u8),
) -> Result<Package> {
    let name = package::asset_name(version);
    let get = |file: &str, limit| {
        fetch
            .get(&format!("{base}/{file}"), limit)
            .context("Flow could not be downloaded from PhoeCord's release")
    };
    let sums = get(package::SUMS, package::SUMS_LIMIT)?;
    let sig = get(package::SUMS_SIG, package::SIG_LIMIT)?;
    progress(10);
    // Before the big file: a release without Flow says so at once.
    package::signed_hash(key, &sums, &sig, version)?;
    let zip = get(&name, package::ZIP_LIMIT)?;
    progress(60);
    package::verify(key, &sums, &sig, &zip, version)?;
    let exe = package::unpack(&zip, table)?
        .remove(phoecord_flow::EXE)
        .context("the package has no service")?;
    Ok(Package {
        sums,
        sig,
        zip,
        exe,
    })
}

fn base_url(version: &str) -> String {
    std::env::var(URL_ENV).unwrap_or_else(|_| {
        let site = update::site_url().unwrap_or_else(|| {
            env!("CARGO_PKG_REPOSITORY")
                .trim_end_matches('/')
                .to_string()
        });
        format!("{site}/releases/download/v{version}")
    })
}

/// Fetches PhoeCord's own signed flow package, checks it and installs the service, or replaces the
/// one that is there. `progress` gets 0 to 100. Every step has a time limit. The error is one short
/// text for the user.
pub fn install(progress: &dyn Fn(u8)) -> Result<()> {
    if phoecord_core::portable::current().is_some() {
        bail!("the portable PhoeCord does not install a driver on this PC");
    }
    on_windows::ready()?;
    progress(0);
    let version = phoecord_flow::VERSION;
    let p = fetch(
        &FlowFetch,
        &base_url(version),
        package::key(),
        version,
        phoecord_flow::table::table(),
        progress,
    )?;
    on_windows::install(&p, version, progress)
}

/// Stops and removes the service, the driver and their folder. Nothing installed is not an error,
/// and asks nothing; half of it installed is removed as well.
pub fn uninstall() -> Result<()> {
    remove().map(|_| ())
}

/// As [`uninstall`]; the folder that was removed, `None` when there was nothing.
pub fn remove() -> Result<Option<PathBuf>> {
    on_windows::remove()
}

#[cfg(windows)]
mod on_windows {
    use super::*;
    use phoecord_flow::win::elevate::{self, Failed};
    use phoecord_flow::win::{arm64, host::service_exists, system32};
    use phoecord_flow::{BIN, EXE, Exit, files};
    use std::ffi::{OsStr, OsString};

    pub fn ready() -> Result<()> {
        if arm64() {
            bail!("the driver does not exist for ARM processors");
        }
        Ok(())
    }

    /// Runs the elevated step and turns its answer into words.
    fn elevated(exe: &Path, args: &OsStr) -> Result<()> {
        match elevate::run(exe, args) {
            Ok(0) => Ok(()),
            Ok(code) => bail!(Exit::from_code(code).map_or_else(
                || format!("the administrator step failed (code {code})"),
                |e| e.text().to_string()
            )),
            Err(Failed::Refused) => bail!("the administrator question was declined"),
            Err(Failed::TimedOut) => bail!("the administrator step took too long"),
            Err(Failed::Other(e)) => bail!("the administrator step could not be started: {e}"),
        }
    }

    /// A folder of this install's own, deleted on drop.
    struct Temp(PathBuf);

    impl Temp {
        fn new() -> Result<Temp> {
            use std::hash::{BuildHasher, Hasher};
            // Random per call; a folder that exists is not used.
            let n = std::hash::RandomState::new().build_hasher().finish();
            let dir = std::env::temp_dir().join(format!("phoecord-flow-{n:016x}"));
            std::fs::create_dir(&dir).with_context(|| format!("creating {}", dir.display()))?;
            Ok(Temp(dir))
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub fn install(p: &Package, version: &str, progress: &dyn Fn(u8)) -> Result<()> {
        let dir = Temp::new()?;
        let zip = package::asset_name(version);
        for (name, bytes) in [
            (package::SUMS, &p.sums),
            (package::SUMS_SIG, &p.sig),
            (&zip, &p.zip),
            (EXE, &p.exe),
        ] {
            std::fs::write(dir.0.join(name), bytes).context("writing the package")?;
        }
        let exe = dir.0.join(EXE);
        // Locked, then read again: what runs with administrator rights is what was signed.
        let locked = files::open_locked(&exe).context("opening the service")?;
        let again = files::read_limited(&exe, package::ZIP_LIMIT)?;
        if again != p.exe {
            bail!("the downloaded service was changed by another program");
        }
        progress(70);
        let args = OsString::from(format!("install \"{}\"", dir.0.display()));
        let done = elevated(&exe, &args);
        drop(locked);
        done?;
        if installed().is_none() {
            bail!("Flow is not there after the installation");
        }
        progress(100);
        Ok(())
    }

    pub fn remove() -> Result<Option<PathBuf>> {
        let root = root().context("no Program Files folder")?;
        let there = || root.symlink_metadata().is_ok();
        if !there() && !service_exists() {
            return Ok(None);
        }
        let exe = root.join(BIN).join(EXE);
        let done = if exe.is_file() {
            elevated(&exe, OsStr::new("uninstall"))
        } else {
            // Its own program is gone (an antivirus, a hand): Windows' tools do it.
            let system = system32().context("no System32 folder")?;
            elevated(&system.join("cmd.exe"), &by_hand(&system, &root))
        };
        if there() || service_exists() {
            done?;
            bail!(Exit::Remove.text());
        }
        Ok(Some(root))
    }

    /// Stops and deletes the service (stopping it unloads the driver) and deletes the folder.
    fn by_hand(system: &Path, root: &Path) -> OsString {
        let (s, name) = (system.display(), phoecord_bypass::SERVICE);
        format!(
            "/d /s /c \"\"{s}\\net.exe\" stop {name} /y & \"{s}\\sc.exe\" delete {name} & rd /s /q \"{}\"\"",
            root.display()
        )
        .into()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_fallback_names_the_service_and_the_folder_only() {
            let a = by_hand(
                Path::new(r"C:\Windows\System32"),
                Path::new(r"C:\Program Files\PhoeCord Flow"),
            );
            assert_eq!(
                a.to_str().unwrap(),
                r#"/d /s /c ""C:\Windows\System32\net.exe" stop PhoeCordFlow /y & "C:\Windows\System32\sc.exe" delete PhoeCordFlow & rd /s /q "C:\Program Files\PhoeCord Flow"""#
            );
        }

        #[test]
        fn the_temporary_folder_is_new_and_goes() {
            let a = Temp::new().unwrap();
            let b = Temp::new().unwrap();
            assert_ne!(a.0, b.0);
            let p = a.0.clone();
            drop(a);
            assert!(!p.exists());
        }
    }
}

#[cfg(not(windows))]
mod on_windows {
    use super::*;

    pub fn ready() -> Result<()> {
        bail!("Flow is for Windows only");
    }

    pub fn install(_: &Package, _: &str, _: &dyn Fn(u8)) -> Result<()> {
        ready()
    }

    pub fn remove() -> Result<Option<PathBuf>> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow_signer as signer;
    use phoecord_flow::table::{PinnedFile, Table};
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::io::Write as _;

    const KEY: &str = phoecord_flow::test_key::PUBLIC;

    struct Fake {
        files: BTreeMap<String, Vec<u8>>,
        asked: RefCell<Vec<String>>,
    }

    impl Fetch for Fake {
        fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
            self.asked.borrow_mut().push(url.to_string());
            let b = self.files.get(url).context("404")?;
            assert!(b.len() as u64 <= limit);
            Ok(b.clone())
        }
    }

    fn table() -> Table {
        Table {
            revision: 1,
            common: vec![],
            strategies: vec![],
            files: vec![PinnedFile {
                name: "winws2.exe".into(),
                sha256: update::sha256_hex(b"winws"),
            }],
        }
    }

    fn release() -> Fake {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (n, b) in [("winws2.exe", &b"winws"[..]), ("phoecord-flow.exe", b"exe")] {
            z.start_file(n, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(b).unwrap();
        }
        let zip = z.finish().unwrap().into_inner();
        let sums = format!(
            "{}  PhoeCord_1.5.0_x64-setup.exe\n{}  phoecord-flow-1.5.0.zip\n",
            "0".repeat(64),
            update::sha256_hex(&zip)
        )
        .into_bytes();
        let sig = signer::sign(phoecord_flow::test_key::SEED, &sums, "phoecord 1.5.0");
        Fake {
            files: [
                ("SHA256SUMS", sums),
                ("SHA256SUMS.minisig", sig),
                ("phoecord-flow-1.5.0.zip", zip),
            ]
            .into_iter()
            .map(|(n, b)| (format!("https://x.test/{n}"), b))
            .collect(),
            asked: RefCell::default(),
        }
    }

    fn get(f: &Fake, key: &str) -> Result<Package> {
        fetch(f, "https://x.test", key, "1.5.0", &table(), &|_| {})
    }

    #[test]
    fn the_signed_package_of_this_version_is_taken() {
        let f = release();
        assert_eq!(get(&f, KEY).unwrap().exe, b"exe");
        assert_eq!(f.asked.borrow().len(), 3);
    }

    #[test]
    fn a_release_that_is_not_signed_right_is_not_even_downloaded() {
        let f = release();
        assert!(get(&f, update::UPDATE_KEY_2).is_err());
        assert_eq!(f.asked.borrow().len(), 2);
        let mut f = release();
        f.files
            .get_mut("https://x.test/phoecord-flow-1.5.0.zip")
            .unwrap()[30] ^= 1;
        assert!(get(&f, KEY).is_err());
        let mut f = release();
        f.files.remove("https://x.test/phoecord-flow-1.5.0.zip");
        assert!(get(&f, KEY).is_err());
    }

    /// Flow has its own small check, since the elevated program must not carry the whole installer.
    /// It and the updater's say the same.
    #[test]
    fn flow_and_the_updater_judge_a_signature_alike() {
        let key = minisign_verify::PublicKey::decode(KEY).unwrap();
        let sums = b"list\n";
        for (seed, comment, version) in [
            (7, "phoecord 1.5.0", "1.5.0"),
            (8, "phoecord 1.5.0", "1.5.0"),
            (7, "phoecord 1.4.0", "1.5.0"),
            (7, "", "1.5.0"),
        ] {
            let sig = signer::sign(seed, sums, comment);
            let v = semver::Version::parse(version).unwrap();
            let updater = update::verify_sums(&key, sums, &sig, &v).is_ok();
            // The list does not name the package: that is what is left to say after the signature.
            let flow =
                package::signed_hash(KEY, sums, &sig, version) == Err(package::Bad::NotListed);
            assert_eq!(updater, flow, "{seed} {comment}");
        }
    }

    #[test]
    fn the_installed_version_is_read_from_its_file() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(installed_in(d.path()), None);
        let f = d.path().join(phoecord_flow::VERSION_FILE);
        std::fs::write(&f, phoecord_flow::version_text("1.5.0", 2)).unwrap();
        assert_eq!(installed_in(d.path()), Some(("1.5.0".into(), 2)));
    }

    #[test]
    fn the_package_comes_from_this_versions_release() {
        if std::env::var_os(URL_ENV).is_none() {
            let u = base_url("1.5.0");
            assert!(
                u.starts_with("https://github.com/") && u.ends_with("/releases/download/v1.5.0")
            );
        }
    }
}
