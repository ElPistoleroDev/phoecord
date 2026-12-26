//! `apksigner` of the Android SDK, only for a keystore we can't use ourselves (`key.rs`). It is
//! looked for on `PATH` first, then in the newest build-tools of the SDK that `ANDROID_HOME` or
//! `ANDROID_SDK_ROOT` points at, and it needs Java.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use anyhow::{Context, ensure};

use crate::key::{ALIAS, PASSWORD};

const APKSIGNER: &str = if cfg!(windows) {
    "apksigner.bat"
} else {
    "apksigner"
};

/// Android 9, the oldest version Phase 5 supports.
pub(crate) const MIN_SDK: &str = "28";

/// `apksigner` and the keystore it signs with.
pub struct ApkSigner {
    tool: PathBuf,
    keystore: PathBuf,
}

impl ApkSigner {
    pub fn find(keystore: &Path) -> anyhow::Result<Self> {
        Ok(Self {
            tool: find_tool(APKSIGNER)?,
            keystore: keystore.to_owned(),
        })
    }

    /// Writes `aligned`, signed, to `signed`, and checks the signature.
    pub fn sign(&self, aligned: &Path, signed: &Path) -> anyhow::Result<()> {
        // Only v2, as in `sign.rs`.
        run(Command::new(&self.tool)
            .arg("sign")
            .arg("--ks")
            .arg(&self.keystore)
            .args(["--ks-key-alias", ALIAS])
            .args(["--ks-pass", &format!("pass:{PASSWORD}")])
            .args(["--min-sdk-version", MIN_SDK])
            .args(["--v1-signing-enabled", "false"])
            .args(["--v2-signing-enabled", "true"])
            .args(["--v3-signing-enabled", "false"])
            .args(["--v4-signing-enabled", "false"])
            .arg("--out")
            .args([signed, aligned]))?;
        self.verify(signed).map(drop)
    }

    /// What `apksigner` says about the certificates of an APK whose signature it takes.
    pub fn verify(&self, apk: &Path) -> anyhow::Result<String> {
        run(Command::new(&self.tool)
            .args(["verify", "--print-certs", "--min-sdk-version", MIN_SDK])
            .arg(apk))
    }
}

/// Runs a tool quietly and returns what it printed.
pub(crate) fn run(command: &mut Command) -> anyhow::Result<String> {
    // Named by its program alone: the arguments hold the keystore password.
    let program = PathBuf::from(command.get_program());
    let output = command
        .output()
        .with_context(|| format!("running {}", program.display()))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    ensure!(
        output.status.success(),
        "{} failed ({}): {stdout}{}",
        program.display(),
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(stdout)
}

pub(crate) fn find_tool(name: &str) -> anyhow::Result<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = env::split_paths(&path)
        // An empty or relative entry means the current directory, never a place to run
        // programs from.
        .filter(|dir| dir.is_absolute())
        .collect();
    dirs.extend(newest_first(
        ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
            .into_iter()
            .filter_map(env::var_os)
            .filter(|root| !root.is_empty())
            .flat_map(|root| subdirs(&Path::new(&root).join("build-tools")))
            .collect(),
    ));
    find_in(&dirs, name)
}

fn find_in(dirs: &[PathBuf], name: &str) -> anyhow::Result<PathBuf> {
    dirs.iter()
        .map(|dir| dir.join(name))
        .find(|tool| tool.is_file())
        .with_context(|| {
            format!(
                "{name} not found on PATH or in build-tools under ANDROID_HOME or \
                 ANDROID_SDK_ROOT; install the Android SDK build-tools (35 or newer), for example \
                 `sdkmanager \"build-tools;36.0.0\"`, and set ANDROID_HOME to the SDK folder"
            )
        })
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect()
}

/// Sorts build-tools folders by the version in their name, newest first; a folder whose name is
/// not a version is left out.
fn newest_first(dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut versions: Vec<_> = dirs
        .into_iter()
        .filter_map(|dir| Some((version(dir.file_name()?.to_str()?)?, dir)))
        .collect();
    versions.sort_by(|(a, _), (b, _)| b.cmp(a));
    versions.into_iter().map(|(_, dir)| dir).collect()
}

/// `36.0.0` or `36.0.0-rc1`, as something that compares by number. The second part is the
/// release candidate, with a final release above all of its candidates.
fn version(name: &str) -> Option<(Vec<u32>, u32)> {
    let (numbers, candidate) = match name.split_once("-rc") {
        Some((numbers, candidate)) => (numbers, candidate.parse().ok()?),
        None => (name, u32::MAX),
    };
    let numbers = numbers
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<Vec<u32>>>()?;
    Some((numbers, candidate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        let sorted = newest_first(
            [
                "9.0.0",
                "35.0.0",
                "36.0.0-rc2",
                "36.0.0",
                "notes",
                "36.0.0-rc10",
                "100.0.1",
                "35.0.1",
            ]
            .map(|name| Path::new("build-tools").join(name))
            .to_vec(),
        );
        let names: Vec<_> = sorted
            .iter()
            .map(|dir| dir.file_name().unwrap().to_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "100.0.1",
                "36.0.0",
                "36.0.0-rc10",
                "36.0.0-rc2",
                "35.0.1",
                "35.0.0",
                "9.0.0"
            ]
        );
    }

    #[test]
    fn the_first_folder_that_has_the_tool_wins() {
        let root = env::temp_dir().join(format!("phoecord-patcher-sdk-{}", std::process::id()));
        let dirs = ["empty", "first", "second"].map(|name| root.join(name));
        for dir in &dirs {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(dirs[1].join("tool"), "").unwrap();
        fs::write(dirs[2].join("tool"), "").unwrap();
        assert_eq!(find_in(&dirs, "tool").unwrap(), dirs[1].join("tool"));

        let error = find_in(&dirs, "missing").unwrap_err().to_string();
        assert!(error.contains("missing not found"), "{error}");
        assert!(error.contains("ANDROID_HOME"), "{error}");
        fs::remove_dir_all(&root).unwrap();
    }
}
