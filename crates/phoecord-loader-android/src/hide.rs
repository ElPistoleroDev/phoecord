//! 5.4.3: HideComposerButtons and HideNitroClutter. Which views of Discord's they can leave out,
//! and what is asked of `phoecord_android_ui::Hidden`, which does it.
//!
//! A place is one line in [`PLACES`]. Only ids that were seen in the app belong there: a wrong one
//! hides nothing, or something else.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, PoisonError};

use phoecord_android_ui::{Hidden, Spot};
use phoecord_core::{SettingKind, SettingSpec, Val};
use phoecord_plugins::hide_nitro_clutter::PLUGIN_ID as NITRO;
use phoecord_transport::config::Config;

use crate::log;

const COMPOSER: &str = "hide_composer_buttons";

struct Place {
    plugin: &'static str,
    /// The setting that hides it, with its default. The desktop's where it has the same thing.
    key: &'static str,
    default: bool,
    /// The setting's name, in the plugin's own strings.
    label: &'static str,
    spot: Spot,
}

const fn place(
    (plugin, key, default): (&'static str, &'static str, bool),
    label: &'static str,
    id: &'static str,
) -> Place {
    Place {
        plugin,
        key,
        default,
        label,
        spot: Spot {
            id,
            in_settings: false,
        },
    }
}

const fn row(key: &'static str, default: bool, label: &'static str, id: &'static str) -> Place {
    let mut row = place((NITRO, key, default), label, id);
    row.spot.in_settings = true;
    row
}

/// Read from Android's accessibility tree on 359.24. Left out on purpose: the text field
/// (`composer`), `send`, and "Manage Subscriptions", where somebody ends a subscription.
const PLACES: [Place; 8] = [
    place((COMPOSER, "gift", true), "hide-gift", "composer.gift"),
    place(
        (COMPOSER, "voice", false),
        "hide-voice",
        "Record Voice Message",
    ),
    place(
        (COMPOSER, "expressions", false),
        "hide-expressions",
        "composer.expressions",
    ),
    place(
        (COMPOSER, "attachments", false),
        "hide-attachments",
        "composer.attachments",
    ),
    row("shop", true, "hide-shop", "Shop"),
    row("quests", true, "hide-quests", "Quests"),
    // Things one has paid for are managed there.
    row("boost", false, "hide-boost", "Server Boost"),
    row(
        "giftInventory",
        false,
        "hide-gift-inventory",
        "Gift Inventory",
    ),
];

/// The settings of `plugin`, if it is one of the two: other places than on the desktop.
pub fn specs(plugin: &str) -> Option<Vec<SettingSpec>> {
    let places = PLACES.iter().filter(|place| place.plugin == plugin);
    let spec = |place: &Place| {
        let default = Val::Bool(place.default);
        SettingSpec::new(place.key, SettingKind::Bool, default, place.label)
    };
    let specs: Vec<_> = places.map(spec).collect();
    (!specs.is_empty()).then_some(specs)
}

/// What the user hides now.
pub fn wanted(config: &Config) -> Vec<Spot> {
    let on = |place: &&Place| {
        let table = config.plugins.get(place.plugin);
        let set = table.and_then(|t| t.get(place.key)?.as_bool());
        config.is_enabled(place.plugin) && set.unwrap_or(place.default)
    };
    PLACES.iter().filter(on).map(|place| place.spot).collect()
}

#[derive(Default)]
pub struct Hiding(Mutex<Hidden>);

impl Hiding {
    /// Asks [`Hidden`] something and logs what it has to say. `None` after a panic, which must
    /// not take the drawing with it.
    fn ask<R>(&self, ask: impl FnOnce(&mut Hidden) -> R) -> Option<R> {
        let asked = catch_unwind(AssertUnwindSafe(|| {
            let mut hidden = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let result = ask(&mut hidden);
            (result, hidden.take_log())
        }));
        let Ok((result, lines)) = asked else {
            log::line("hide: panic");
            return None;
        };
        for line in lines {
            log::line(&line);
        }
        Some(result)
    }

    /// From now on views can be hidden; `names` as `view_names` gives them.
    pub fn start(&self, names: &[String]) {
        if let Some(Err(e)) = self.ask(|hidden| hidden.set_names(names)) {
            log::line(&format!("hide: nothing can be hidden: {e}"));
        }
    }

    /// The batch to send instead of `batch`; `None` to send it as it came.
    pub fn on_ops(&self, guest: Option<i64>, batch: &[u8], wanted: &[Spot]) -> Option<Vec<u8>> {
        let changed = self.ask(|hidden| hidden.on_ops(guest, batch, wanted));
        if changed.is_none() {
            self.failed(guest);
        }
        changed.flatten()
    }

    /// Java did not get what [`Hiding::on_ops`] gave.
    pub fn failed(&self, guest: Option<i64>) {
        self.ask(|hidden| hidden.failed(guest));
    }

    pub fn closed(&self, guest: i64) {
        self.ask(|hidden| hidden.closed(guest));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_hidden_is_what_the_settings_say() {
        let mut config = Config::default();
        let ids = |config: &Config| -> Vec<&str> {
            wanted(config).into_iter().map(|spot| spot.id).collect()
        };
        assert!(ids(&config).is_empty(), "off at first");
        config.set_enabled(COMPOSER, true).unwrap();
        assert_eq!(ids(&config), ["composer.gift"]);
        config.set_enabled(NITRO, true).unwrap();
        assert_eq!(ids(&config), ["composer.gift", "Shop", "Quests"]);
        let mut set = |plugin, key, on: bool| {
            config.set_plugin_setting(plugin, key, on.into()).unwrap();
        };
        set(COMPOSER, "gift", false);
        set(COMPOSER, "voice", true);
        set(NITRO, "boost", true);
        assert_eq!(
            ids(&config),
            ["Record Voice Message", "Shop", "Quests", "Server Boost"]
        );
        config.set_enabled(COMPOSER, false).unwrap();
        assert_eq!(ids(&config), ["Shop", "Quests", "Server Boost"]);
    }

    #[test]
    fn what_must_stay_is_no_place_and_rows_go_only_from_settings() {
        for place in &PLACES {
            let id = place.spot.id;
            assert!(!["composer", "send", "Manage Subscriptions"].contains(&id));
            assert_eq!(place.spot.in_settings, place.plugin == NITRO, "{id}");
        }
    }

    /// The desktop's switches of the same name mean the same thing.
    #[test]
    fn defaults_are_the_desktops() {
        for place in &PLACES {
            let desktop = phoecord_plugins::settings::specs(place.plugin);
            if let Some(spec) = desktop.iter().find(|spec| spec.key == place.key) {
                assert_eq!(spec.default, Val::Bool(place.default), "{}", place.key);
            }
        }
    }
}
