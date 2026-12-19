//! Which parts of a plugin cannot run on the Discord build at hand (#1154).
//!
//! A plugin that draws into the client needs views of it to be wrapped, and on a build where a
//! locator misses that wrap stays off while the plugin's switch says "on". The loader writes the
//! wraps it could not put ([`Status`], `parts-off.json` of the data folder) and this module maps
//! them to plugins: [`REQUIRES`] is the one table, next to nothing else to keep in step. The
//! plugin list of the command line and the Plugins page both read it.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The file in the data folder.
pub const FILE: &str = "parts-off.json";

/// One part a plugin needs from the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub plugin: &'static str,
    /// The signature of the view wrap (`View::signature`) the part needs.
    pub view: &'static str,
    /// The name of the part for the user: the suffix of `phoenix-parts-*` in the bundles.
    pub label: &'static str,
    /// The plugin does nothing without it (otherwise only a part of the plugin goes missing).
    pub whole: bool,
}

/// Plugin → the client parts it needs. **A plugin that draws into the member list, the video
/// player, ... belongs here.**
pub const REQUIRES: &[Part] = &[
    Part {
        plugin: "platform_indicators",
        view: "member_row_render",
        label: "member-list",
        whole: true,
    },
    Part {
        plugin: "user_voice_show",
        view: "member_row_render",
        label: "member-list",
        whole: false,
    },
    Part {
        plugin: "role_color_everywhere",
        view: "member_row_render",
        label: "member-list",
        whole: false,
    },
    Part {
        plugin: "picture_in_picture",
        view: "video_player_render",
        label: "video-player",
        whole: false,
    },
];

/// The wraps the loader could not put on this build.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    /// The client's version the wraps were tried on.
    pub build: String,
    /// Signatures of the views that are off.
    pub off: Vec<String>,
}

/// What is off for one plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// The plugin is on but does nothing on this build.
    Inactive { build: String, labels: Vec<String> },
    /// Some part of the plugin is off.
    Partly { labels: Vec<String> },
}

impl State {
    /// The labels (`phoenix-parts-*` suffixes) of the missing parts.
    pub fn labels(&self) -> &[String] {
        match self {
            State::Inactive { labels, .. } | State::Partly { labels } => labels,
        }
    }
}

/// What is off for `plugin` under `status`, `None` when all it needs is there.
pub fn state(plugin: &str, status: &Status) -> Option<State> {
    let off: Vec<&Part> = REQUIRES
        .iter()
        .filter(|p| p.plugin == plugin && status.off.iter().any(|v| v == p.view))
        .collect();
    if off.is_empty() {
        return None;
    }
    let mut labels: Vec<String> = Vec::new();
    for p in &off {
        if !labels.iter().any(|l| l == p.label) {
            labels.push(p.label.to_string());
        }
    }
    Some(if off.iter().any(|p| p.whole) {
        State::Inactive {
            build: status.build.clone(),
            labels,
        }
    } else {
        State::Partly { labels }
    })
}

pub fn path(data: &Path) -> PathBuf {
    data.join(FILE)
}

/// Writes `status` for the command line; a failure only means no hint is shown.
pub fn write(data: &Path, status: &Status) {
    if let Ok(text) = serde_json::to_string(status) {
        let _ = std::fs::create_dir_all(data);
        let _ = std::fs::write(path(data), text);
    }
}

/// What the loader last wrote, `None` before the first start or when the file is unreadable.
pub fn read(data: &Path) -> Option<Status> {
    serde_json::from_slice(&std::fs::read(path(data)).ok()?).ok()
}

static CURRENT: OnceLock<Status> = OnceLock::new();

/// Makes `status` the one of the running client (once, at the loader's start).
pub fn set_current(status: Status) {
    let _ = CURRENT.set(status);
}

/// The running client's, empty outside the loader.
pub fn current() -> Option<&'static Status> {
    CURRENT.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(off: &[&str]) -> Status {
        Status {
            build: "2.0.101989".into(),
            off: off.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn nothing_off_says_nothing() {
        assert_eq!(state("platform_indicators", &status(&[])), None);
        assert_eq!(state("clear_urls", &status(&["member_row_render"])), None);
    }

    #[test]
    fn a_plugin_that_is_only_that_part_is_inactive() {
        assert_eq!(
            state("platform_indicators", &status(&["member_row_render"])),
            Some(State::Inactive {
                build: "2.0.101989".into(),
                labels: vec!["member-list".into()]
            })
        );
    }

    #[test]
    fn a_plugin_with_other_parts_is_partly_off() {
        assert_eq!(
            state("picture_in_picture", &status(&["video_player_render"])),
            Some(State::Partly {
                labels: vec!["video-player".into()]
            })
        );
        assert!(matches!(
            state("user_voice_show", &status(&["member_row_render"])),
            Some(State::Partly { .. })
        ));
    }

    #[test]
    fn the_file_round_trips() {
        let dir = std::env::temp_dir().join(format!("phoecord-parts-{}", std::process::id()));
        let s = status(&["video_player_render"]);
        write(&dir, &s);
        assert_eq!(read(&dir), Some(s));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(read(&dir), None);
    }

    #[test]
    fn every_listed_plugin_is_a_built_in_one() {
        let ids: Vec<String> = phoecord_plugins::builtin()
            .iter()
            .map(|p| p.manifest().id.clone())
            .collect();
        for p in REQUIRES {
            assert!(ids.iter().any(|i| i == p.plugin), "{}", p.plugin);
        }
    }
}
