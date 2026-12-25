//! The command line, and the checks on its files that need nothing but their names.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use anyhow::{Context, bail, ensure};

pub const USAGE: &str = "usage: phoecord-android-patcher --loader <libpcl.so> --out <folder> \
                         [--keystore <path>] <base.apk> <split.apk>...";

#[derive(Debug, PartialEq)]
pub struct Args {
    pub loader: PathBuf,
    /// The folder the results go to, each under its input's file name.
    pub out: PathBuf,
    /// Absent: the default one, see `sign::default_keystore`.
    pub keystore: Option<PathBuf>,
    pub apks: Vec<PathBuf>,
}

impl Args {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> anyhow::Result<Self> {
        let mut loader = None;
        let mut out = None;
        let mut keystore = None;
        let mut apks = Vec::new();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .map(PathBuf::from)
                    .with_context(|| format!("{} needs a value\n{USAGE}", arg.display()))
            };
            match arg.to_str() {
                Some("--loader") => loader = Some(value()?),
                Some("--out") => out = Some(value()?),
                Some("--keystore") => keystore = Some(value()?),
                Some(flag) if flag.starts_with("--") => bail!("unknown flag {flag}\n{USAGE}"),
                _ => apks.push(PathBuf::from(arg)),
            }
        }
        ensure!(!apks.is_empty(), "no APK given\n{USAGE}");
        Ok(Self {
            loader: loader.with_context(|| format!("--loader is missing\n{USAGE}"))?,
            out: out.with_context(|| format!("--out is missing\n{USAGE}"))?,
            keystore,
            apks,
        })
    }
}

/// The file name of every input, which its result keeps. Names that differ only in case count as
/// the same, because on Windows and macOS they are the same file.
pub fn file_names(apks: &[PathBuf]) -> anyhow::Result<Vec<&OsStr>> {
    let mut names: Vec<&OsStr> = Vec::new();
    for apk in apks {
        let name = apk
            .file_name()
            .with_context(|| format!("{} is not a file", apk.display()))?;
        ensure!(
            !names.iter().any(|seen| seen.eq_ignore_ascii_case(name)),
            "two inputs are named {}; their results would overwrite each other",
            name.display()
        );
        names.push(name);
    }
    Ok(names)
}

/// The one input that holds the library to patch, given which of them do.
pub fn only_target(apks: &[PathBuf], holds: &[bool], entry: &str) -> anyhow::Result<usize> {
    let hits: Vec<usize> = (0..apks.len()).filter(|&i| holds[i]).collect();
    match hits[..] {
        [one] => Ok(one),
        [] => bail!("none of the inputs holds {entry}; is the config.arm64_v8a split among them?"),
        _ => bail!(
            "{entry} is in more than one input: {}",
            hits.iter()
                .map(|&i| apks[i].display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Refuses an output that is one of the files being read, however the two paths are written.
pub fn refuse_overwrite(outputs: &[PathBuf], inputs: &[&Path]) -> anyhow::Result<()> {
    for output in outputs {
        // One that does not exist yet can't be an input.
        let Ok(real) = output.canonicalize() else {
            continue;
        };
        for input in inputs {
            ensure!(
                input.canonicalize().ok().as_ref() != Some(&real),
                "{} would overwrite the input {}; choose another --out folder",
                output.display(),
                input.display()
            );
        }
    }
    Ok(())
}

/// The command that installs the results: all of them at once, as Android wants a split app.
pub fn install_command(outputs: &[PathBuf]) -> String {
    let mut command = "adb install-multiple".to_owned();
    for output in outputs {
        command.push_str(&format!(" \"{}\"", output.display()));
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> anyhow::Result<Args> {
        Args::parse(args.iter().map(OsString::from))
    }

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn parses_base_and_splits() {
        let args = parse(&["--loader", "l.so", "base.apk", "--out", "o", "arm.apk"]).unwrap();
        assert_eq!(
            args,
            Args {
                loader: "l.so".into(),
                out: "o".into(),
                keystore: None,
                apks: paths(&["base.apk", "arm.apk"]),
            }
        );
        let args = parse(&["--loader", "l", "--out", "o", "--keystore", "k", "a"]).unwrap();
        assert_eq!(args.keystore, Some("k".into()));
    }

    #[test]
    fn refuses_a_bad_command_line() {
        for (args, want) in [
            (&["--out", "o", "a.apk"][..], "--loader is missing"),
            (&["--loader", "l", "a.apk"], "--out is missing"),
            (&["--loader", "l", "--out", "o"], "no APK given"),
            (&["a.apk", "--loader", "l", "--out"], "--out needs a value"),
            (&["--sign", "a.apk"], "unknown flag --sign"),
        ] {
            let error = parse(args).unwrap_err().to_string();
            assert!(error.contains(want), "{error}");
        }
    }

    #[test]
    fn refuses_two_inputs_of_one_name() {
        assert_eq!(
            file_names(&paths(&["a/base.apk", "a/arm.apk"])).unwrap(),
            ["base.apk", "arm.apk"]
        );
        assert!(file_names(&paths(&["a/base.apk", "b/base.apk"])).is_err());
        assert!(file_names(&paths(&["a/base.apk", "b/Base.APK"])).is_err());
        assert!(file_names(&paths(&["a/.."])).is_err());
    }

    #[test]
    fn wants_exactly_one_target() {
        let apks = paths(&["base.apk", "arm.apk"]);
        assert_eq!(only_target(&apks, &[false, true], "x.so").unwrap(), 1);
        let none = only_target(&apks, &[false, false], "x.so").unwrap_err();
        assert!(none.to_string().contains("none of the inputs holds x.so"));
        let both = only_target(&apks, &[true, true], "x.so").unwrap_err();
        assert!(both.to_string().contains("base.apk, arm.apk"));
    }

    #[test]
    fn refuses_to_overwrite_an_input() {
        let dir = std::env::temp_dir().join(format!("phoecord-patcher-cli-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let input = dir.join("base.apk");
        std::fs::write(&input, "").unwrap();

        // The same file by another path.
        let same = dir.join("out").join("..").join("base.apk");
        assert!(refuse_overwrite(&[same], &[&input]).is_err());
        let new = dir.join("out").join("base.apk");
        refuse_overwrite(std::slice::from_ref(&new), &[&input]).unwrap();
        // A result of an earlier run may be replaced.
        std::fs::write(&new, "").unwrap();
        refuse_overwrite(&[new], &[&input]).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn install_command_names_every_result() {
        assert_eq!(
            install_command(&paths(&["my out/base.apk", "arm.apk"])),
            "adb install-multiple \"my out/base.apk\" \"arm.apk\""
        );
    }
}
