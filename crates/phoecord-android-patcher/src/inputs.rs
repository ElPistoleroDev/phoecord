//! The checks on the input files that need nothing but their names.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail, ensure};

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
                "{} would overwrite the input {}; choose another output folder",
                output.display(),
                input.display()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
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
        let dir =
            std::env::temp_dir().join(format!("phoecord-patcher-inputs-{}", std::process::id()));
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
}
