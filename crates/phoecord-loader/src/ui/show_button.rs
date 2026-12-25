//! `[plugins.<id>] showButton`: whether a plugin's own button is shown (FakeDeafen's,
//! Translate's and VoiceMessages' in the chat bar, GameActivityToggle's and VoiceTimeMachine's in
//! the account panel). On by default but for [`OFF_BY_DEFAULT`]. Read when the buttons are set up
//! and again after each edit of the settings page, so its switch applies at once. A change written
//! into `config.toml` by hand applies at the next start.

use phoecord_transport::config::Config;
use std::collections::BTreeSet;
use std::sync::{PoisonError, RwLock};

/// The plugins whose settings have `showButton`.
pub const PLUGINS: &[&str] = &[
    "fake_deafen",
    "game_activity_toggle",
    "translate",
    "voice_messages",
    "voice_time_machine",
];

/// Those whose button is shown only with `showButton = true`.
const OFF_BY_DEFAULT: &[&str] = &["translate", "voice_messages"];

static OFF: RwLock<BTreeSet<String>> = RwLock::new(BTreeSet::new());

/// Whether the button of `plugin` is off with `config`.
pub fn off_in(config: &Config, plugin: &str) -> bool {
    let shown = config
        .plugins
        .get(plugin)
        .and_then(|t| t.get("showButton"))
        .and_then(toml::Value::as_bool);
    !shown.unwrap_or(!OFF_BY_DEFAULT.contains(&plugin))
}

/// Takes the switches of `config`.
pub fn apply(config: &Config) {
    *OFF.write().unwrap_or_else(PoisonError::into_inner) = PLUGINS
        .iter()
        .filter(|id| off_in(config, id))
        .map(|id| id.to_string())
        .collect();
}

/// Whether the button of `plugin` is switched off now.
pub fn off(plugin: &str) -> bool {
    OFF.read()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(plugin)
}

/// Held by the tests that change which buttons are off: they share it.
#[cfg(test)]
pub static TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    fn config(text: &str) -> Config {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn the_switch_or_the_default_decides_and_each_apply_replaces_the_last() {
        let _alone = TEST.lock().unwrap_or_else(PoisonError::into_inner);
        for plugin in PLUGINS {
            let by_default = OFF_BY_DEFAULT.contains(plugin);
            assert_eq!(off_in(&Config::default(), plugin), by_default);
            let off = config(&format!("[plugins.{plugin}]\nshowButton = false"));
            assert!(off_in(&off, plugin));
            let on = config(&format!("[plugins.{plugin}]\nshowButton = true"));
            assert!(!off_in(&on, plugin));
        }
        apply(&config("[plugins.fake_deafen]\nshowButton = false"));
        assert!(off("fake_deafen") && !off("game_activity_toggle"));
        apply(&config(
            "[plugins.game_activity_toggle]\nshowButton = false",
        ));
        assert!(!off("fake_deafen") && off("game_activity_toggle"));
        apply(&Config::default());
        assert!(!off("fake_deafen") && !off("game_activity_toggle") && off("translate"));
        apply(&config("[plugins.translate]\nshowButton = true"));
        assert!(!off("translate"));
        apply(&Config::default());
    }

    #[test]
    fn every_listed_plugin_has_the_switch_on_its_card_with_the_same_default() {
        for plugin in PLUGINS {
            let spec = phoecord_plugins::settings::specs(plugin)
                .into_iter()
                .find(|s| s.key == "showButton")
                .unwrap_or_else(|| panic!("{plugin}"));
            let on = !OFF_BY_DEFAULT.contains(plugin);
            assert_eq!(spec.default, phoecord_core::Val::Bool(on), "{plugin}");
        }
    }
}
