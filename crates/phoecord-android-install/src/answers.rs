//! Reading what the phone answers. None of it is trusted: numbers are numbers or nothing, and
//! text that is shown is cut and cleaned first.

use crate::command::{ApkPath, END, PACKAGE, Session};

/// Discord has four APKs or so.
const MAX_APKS: usize = 64;

/// The phone itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct About {
    /// Maker and model, to be shown.
    pub name: String,
    /// Android's version as people know it, such as `15`.
    pub android: String,
    /// Its API level; 0 when the phone did not say.
    pub sdk: u32,
    pub arm64: bool,
    /// The serial number; empty when there is none that can be used.
    pub serial: String,
    /// The number Android made up when the phone was set up; empty when it does not tell.
    pub android_id: String,
}

impl About {
    /// What tells this phone from others. Cheap phones share a serial number or have none, so it
    /// is not enough alone. Empty when there is nothing.
    pub fn identity(&self) -> String {
        if self.serial.is_empty() && self.android_id.is_empty() {
            return String::new();
        }
        format!("{}\n{}", self.serial, self.android_id)
    }
}

/// The installed Discord as Android describes it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Version {
    pub code: u64,
    /// Such as `359.24 - Stable`.
    pub name: String,
}

/// Why the phone did not install or uninstall.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The phone's own code, such as `INSTALL_FAILED_USER_RESTRICTED`; empty when it gave none.
    pub code: String,
    /// Its own words, cleaned and cut.
    pub text: String,
}

/// Text of the phone's that can be shown: one line, no control or direction characters, cut.
pub fn clean(text: &str, max: usize) -> String {
    let invisible = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    let words: String = text
        .chars()
        .map(|c| if invisible(c) { ' ' } else { c })
        .collect();
    let words: Vec<&str> = words.split_whitespace().collect();
    words.join(" ").chars().take(max).collect()
}

/// A serial number as ADB and Android use them.
pub fn serial(text: &str) -> Option<&str> {
    let text = text.trim();
    let allowed = |c: char| c.is_ascii_alphanumeric() || "._:-".contains(c);
    (!text.is_empty() && text.len() <= 128 && text.chars().all(allowed)).then_some(text)
}

pub fn about(answer: &str) -> About {
    let mut lines = answer.lines().map(str::trim);
    let mut next = || lines.next().unwrap_or_default();
    let (maker, model) = (clean(next(), 40), clean(next(), 40));
    let name = if model.to_lowercase().starts_with(&maker.to_lowercase()) {
        model
    } else {
        format!("{maker} {model}").trim().to_owned()
    };
    About {
        name,
        android: clean(next(), 20),
        sdk: next().parse().unwrap_or(0),
        arm64: next().split(',').any(|abi| abi.trim() == "arm64-v8a"),
        serial: serial(next()).unwrap_or_default().to_owned(),
        android_id: Some(next())
            .filter(|id| (8..=32).contains(&id.len()))
            .filter(|id| id.chars().all(|c| c.is_ascii_hexdigit()))
            .unwrap_or_default()
            .to_owned(),
    }
}

/// The APKs of the installed Discord; none when it is not installed, `None` when the answer is
/// not one this program can work with, or is cut off.
pub fn paths(answer: &str) -> Option<Vec<ApkPath>> {
    if answer.lines().next_back().map(str::trim) != Some(END) {
        return None;
    }
    let mut paths: Vec<ApkPath> = Vec::new();
    for line in answer
        .lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
    {
        let path = ApkPath::new(line)?;
        let twice = paths
            .iter()
            .any(|seen| seen.name().eq_ignore_ascii_case(path.name()));
        if twice || paths.len() == MAX_APKS {
            return None;
        }
        paths.push(path);
    }
    let based = paths.iter().any(|path| path.name() == "base.apk");
    (paths.is_empty() || based).then_some(paths)
}

/// The version from `dumpsys package`, and whether Discord came with the phone. The lines of our
/// package only: the answer names other packages too, and an older copy that an update hides.
pub fn package(answer: &str) -> Option<(Version, bool)> {
    let ours = format!("Package [{PACKAGE}]");
    let mut lines = answer.lines().map(str::trim);
    lines.find(|line| line.starts_with(&ours))?;
    let (mut code, mut name, mut system) = (None, None, false);
    for line in lines.take_while(|line| !line.starts_with("Package [")) {
        if let Some(rest) = line.strip_prefix("versionCode=") {
            let digits = rest.split(' ').next().unwrap_or_default();
            code = code.or(digits.parse().ok());
        } else if let Some(rest) = line.strip_prefix("versionName=") {
            name = name.or(Some(clean(rest, 40)));
        } else if line.starts_with("flags=[") || line.starts_with("pkgFlags=[") {
            system |= line.split_whitespace().any(|flag| flag == "SYSTEM");
        }
    }
    let version = Version {
        code: code?,
        name: name.unwrap_or_default(),
    };
    Some((version, system))
}

/// Free bytes from `df -k`: the fourth column of the last line.
pub fn space(answer: &str) -> Option<u64> {
    let line = answer.lines().rfind(|line| !line.trim().is_empty())?;
    let blocks: u64 = line.split_whitespace().nth(3)?.parse().ok()?;
    blocks.checked_mul(1024)
}

pub fn number(answer: &str) -> Option<u64> {
    answer.trim().parse().ok()
}

/// `Success: created install session [1234]`
pub fn session(answer: &str) -> Result<Session, Refusal> {
    success(answer)?;
    answer
        .split_once('[')
        .and_then(|(_, rest)| rest.split_once(']'))
        .and_then(|(number, _)| number.parse().ok())
        .map(Session)
        .ok_or_else(|| refusal(answer))
}

/// Whether the package manager says that it did it.
pub fn success(answer: &str) -> Result<(), Refusal> {
    let done = answer
        .lines()
        .any(|line| line.trim().starts_with("Success"));
    if done { Ok(()) } else { Err(refusal(answer)) }
}

/// `Failure [CODE: words]`, `Failure [CODE]`, or anything else it may say.
fn refusal(answer: &str) -> Refusal {
    let text = clean(answer, 300);
    let code = text
        .split_once("Failure [")
        .map(|(_, rest)| {
            rest.chars()
                .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_')
                .take(64)
                .collect()
        })
        .unwrap_or_default();
    Refusal { code, text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_phone() {
        let phone =
            about("Google\nPixel 8\n15\n35\narm64-v8a,armeabi-v7a\n3A021FDH\n0123456789abcdef\n");
        assert_eq!(phone.name, "Google Pixel 8");
        assert_eq!((phone.android.as_str(), phone.sdk), ("15", 35));
        assert!(phone.arm64);
        assert_eq!(phone.serial, "3A021FDH");
        assert_eq!(phone.identity(), "3A021FDH\n0123456789abcdef");
        let nameless = about("a\nb\n15\n35\narm64-v8a\n\nnull\n");
        assert_eq!(nameless.identity(), "");
        assert_eq!(about("OnePlus\nOnePlus 12\n").name, "OnePlus 12");

        let odd = about("\u{202e}x\x1b[31m\ny\nfoo\nbar\narmeabi-v7a\n../../x\n");
        assert_eq!(odd.name, "x [31m y");
        assert_eq!((odd.sdk, odd.arm64, odd.serial.as_str()), (0, false, ""));
        assert_eq!(about("").sdk, 0);
    }

    #[test]
    fn reads_the_paths() {
        let answer =
            "package:/data/app/x==/base.apk\npackage:/data/app/x==/split_config.en.apk\nend\n";
        let found = paths(answer).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].name(), "split_config.en.apk");
        assert_eq!(paths("end\n").unwrap(), []);
        assert!(paths("").is_none());
        assert!(paths(answer.trim_end_matches("end\n")).is_none());
        for bad in [
            "package:/data/app/x/split_a.apk",
            "package:/data/app/x/base.apk\npackage:/data/app/y/base.apk",
            "package:/data/app/x/base.apk\npackage:/data/app/x/split_a'b.apk",
        ] {
            assert!(paths(&format!("{bad}\nend\n")).is_none(), "{bad}");
        }
    }

    const DUMP: &str = "Activity Resolver Table:\n  versionCode=1\n\nPackages:\n  \
        Package [com.discord.other] (1):\n    versionCode=2 minSdk=1\n  \
        Package [com.discord] (2):\n    versionCode=359024 minSdk=28 targetSdk=35\n    \
        versionName=359.24 - Stable\n    flags=[ HAS_CODE ALLOW_CLEAR_USER_DATA ]\n\
        Hidden system packages:\n  Package [com.discord] (3):\n    versionCode=3\n    \
        flags=[ SYSTEM ]\n";

    #[test]
    fn reads_the_version_of_discord_only() {
        let (version, system) = package(DUMP).unwrap();
        assert_eq!(version.code, 359_024);
        assert_eq!(version.name, "359.24 - Stable");
        assert!(!system);
        let (_, system) = package(&DUMP.replace("[ HAS_CODE", "[ SYSTEM HAS_CODE")).unwrap();
        assert!(system);
        assert!(package("Unable to find package: com.discord").is_none());
        assert!(package("Package [com.discord] (1):\n versionCode=x").is_none());
    }

    #[test]
    fn reads_the_space() {
        let answer = "Filesystem     1K-blocks    Used Available Use% Mounted on\n\
                      /dev/block/dm-5 112000000 9000000 2048 9% /data/user/0\n";
        assert_eq!(space(answer), Some(2048 * 1024));
        assert_eq!(space("df: /data: Permission denied"), None);
        assert_eq!(space("a b c 99999999999999999999"), None);
        assert_eq!(space(""), None);
    }

    #[test]
    fn reads_what_the_package_manager_says() {
        assert_eq!(
            session("Success: created install session [1234567]\n"),
            Ok(Session(1_234_567))
        );
        assert!(session("Success: created install session [x; reboot]").is_err());
        assert_eq!(success("Success\n"), Ok(()));
        let no = success(
            "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE: Existing package com.discord \
             signatures do not match newer version; ignoring!]",
        )
        .unwrap_err();
        assert_eq!(no.code, "INSTALL_FAILED_UPDATE_INCOMPATIBLE");
        assert!(no.text.contains("signatures do not match"));
        assert_eq!(
            success("Failure [DELETE_FAILED_INTERNAL_ERROR]")
                .unwrap_err()
                .code,
            "DELETE_FAILED_INTERNAL_ERROR"
        );
        let odd = success("Exception occurred\njava.lang.SecurityException: no").unwrap_err();
        assert_eq!(odd.code, "");
        assert_eq!(
            odd.text,
            "Exception occurred java.lang.SecurityException: no"
        );
        assert!(success(&"x".repeat(9000)).unwrap_err().text.len() <= 300);
        assert!(success("").is_err());
    }
}
