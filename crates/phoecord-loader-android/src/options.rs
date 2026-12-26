//! The settings of plugins on PhoeCord's page inside Discord's settings (5.4.1): which of them
//! are there, in what words, and what a press makes of their values. The settings themselves,
//! their kinds and defaults are the desktop's (`phoecord_plugins::settings`).

use phoecord_android_ui::{Change, Control, Setting};
use phoecord_core::{SettingKind, SettingSpec, Val};
use phoecord_plugins::client_theme::PLUGIN_ID as CLIENT_THEME;
use phoecord_transport::Engine;
use phoecord_transport::config::Config;

use crate::colors;

/// The page speaks English only, as its other texts do.
const LANG: &str = "en";

/// Whether this is the setting whose values are in [`colors::choices`].
fn is_color(plugin: &str, key: &str) -> bool {
    (plugin, key) == (CLIENT_THEME, colors::SETTING)
}

/// The settings the plugin has here.
fn specs(plugin: &str) -> Vec<SettingSpec> {
    let own = crate::hide::specs(plugin);
    own.unwrap_or_else(|| phoecord_plugins::settings::specs(plugin))
}

/// What does nothing on Android, or harm.
const LEFT_OUT: [(&str, &str); 9] = [
    // There are no rows of ours to fold up.
    ("message_logger", "collapseDeleted"),
    // Nor to put a translation or a button into, and what is sent is not translated.
    ("translate", "replaceText"),
    ("translate", "quickTranslate"),
    ("translate", "showButton"),
    ("translate", "sentInput"),
    ("translate", "sentOutput"),
    // Nor a button of ours at the message box.
    ("silent_typing", "showIcon"),
    // Their pictures are not on Discord's CDN, so they would have to be drawn.
    ("global_badges", "otherMods"),
    ("global_badges", "badgeVault"),
];

/// Choices that mean less here than on the desktop: the setting, its name, and the values left
/// with their names. Any other value the desktop knows does here what the last one does.
type Fewer = (
    &'static str,
    &'static str,
    &'static str,
    [(&'static str, &'static str); 2],
);
const FEWER: [Fewer; 2] = [
    (
        "message_logger",
        "deleteStyle",
        "Deleted messages",
        [
            ("off", "Do not keep"),
            ("overlay", "Keep, marked \"Deleted\""),
        ],
    ),
    (
        "message_logger",
        "editHistory",
        "Edited messages",
        [
            ("off", "Show the last text only"),
            ("link", "Show the earlier texts too"),
        ],
    ),
];

/// The limits plugins keep to in their own code, for numbers that declare none: they are not
/// below 0 anywhere.
const LIMITS: [(&str, &str, i64, i64); 1] = [("anonymise_file_names", "randomised_length", 1, 200)];

const FIXED: &str = "Cannot be changed here yet, only in PhoeCord's config.toml";
/// Texts another way changes.
const ELSEWHERE: [(&str, &str, &str); 3] = [
    (
        "block_keywords",
        "blockedWords",
        "Changed with /phoecord blockword in any chat",
    ),
    (
        "keyword_notify",
        "keywords",
        "Changed with /phoecord keyword in any chat",
    ),
    (
        "keyword_notify",
        "servers",
        "Changed with /phoecord keyword action:watch in a chat of the server",
    ),
];
const EMPTY: &str = "Empty";
/// A long list is cut on the page.
const LONGEST: usize = 300;

/// Whether the setting holds a key or a password, by its name: it is not on the page at all. The
/// same words as the desktop's `is_secret`; no plugin here has one so far.
fn is_secret(key: &str) -> bool {
    let key: String = key.chars().filter(char::is_ascii_alphanumeric).collect();
    let key = key.to_ascii_lowercase();
    [
        "apikey",
        "token",
        "secret",
        "password",
        "passwd",
        "credential",
        "webhook",
        "cookie",
        "authorization",
        "privatekey",
        "sessionid",
    ]
    .iter()
    .any(|word| key.contains(word))
}

fn fewer(plugin: &str, key: &str) -> Option<&'static Fewer> {
    FEWER.iter().find(|f| (f.0, f.1) == (plugin, key))
}

/// The settings of `plugin` that are on the page, in the desktop's order.
fn shown(plugin: &str) -> Vec<SettingSpec> {
    let mut all = specs(plugin);
    all.retain(|spec| {
        !LEFT_OUT.contains(&(plugin, spec.key.as_str()))
            && !is_secret(&spec.key)
            && spec.problem().is_none()
    });
    for spec in &mut all {
        if let Some(fewer) = fewer(plugin, &spec.key) {
            spec.options = fewer.3.map(|(value, _)| Val::Str(value.into())).to_vec();
        }
        if is_color(plugin, &spec.key) {
            // A text on the desktop.
            spec.kind = SettingKind::Choice;
            let values = colors::choices().map(|(value, _)| Val::Str(value.into()));
            spec.options = values.collect();
        }
        if plugin == "fix_embeds" {
            // It stands for the text of another setting, which wins without it as well.
            spec.options.retain(|o| o.as_str() != Some("custom"));
        }
        if spec.kind == SettingKind::Number {
            let own = LIMITS.iter().find(|l| (l.0, l.1) == (plugin, &spec.key));
            spec.min = spec.min.or(Some(own.map_or(0, |l| l.2) as f64));
            spec.max = spec.max.or(own.map(|l| l.3 as f64));
        }
    }
    all
}

/// What the plugin uses: the value in `config`, or the default for none and for one of another
/// kind, as on the desktop.
fn value(config: &Config, plugin: &str, spec: &SettingSpec) -> Val {
    let set = config.plugins.get(plugin).and_then(|t| t.get(&spec.key));
    let set = set.and_then(|v| Some(Val::from_json(serde_json::to_value(v).ok()?)));
    let desktop = specs(plugin).into_iter().find(|s| s.key == spec.key);
    let (kind, options) = desktop.map_or((spec.kind, Vec::new()), |s| (s.kind, s.options));
    let set = set.filter(|v| kind.accepts(v, &options));
    spec.clamped(&set.unwrap_or_else(|| spec.default.clone()))
}

fn as_text(value: &Val) -> String {
    match value {
        Val::Str(s) => s.clone(),
        Val::Int(n) => n.to_string(),
        Val::Float(n) => n.to_string(),
        Val::List(items) => items.iter().map(as_text).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}

/// A number as whole as the buttons make it.
fn whole(value: &Val) -> i64 {
    match value {
        Val::Float(n) => n.floor() as i64,
        value => value.as_i64().unwrap_or(0),
    }
}

/// How far a button goes from `n`: a press each for small numbers, and not a hundred of them for
/// large ones.
fn step(n: i64) -> i64 {
    match n {
        ..10 => 1,
        10..50 => 5,
        50..200 => 10,
        200.. => 50,
    }
}

fn beside(n: i64, more: bool) -> i64 {
    if more {
        let step = step(n);
        (n / step).saturating_add(1).saturating_mul(step)
    } else {
        // Down the same way it came up.
        let n = n.saturating_sub(1);
        n / step(n) * step(n)
    }
}

/// The settings of `plugin` as they are now.
pub fn of(engine: &Engine, plugin: &str) -> Vec<Setting> {
    let t = |key: &str| engine.shared.strings.t(plugin, LANG, key, &[]);
    let config = engine.cfg();
    let describe = |spec: SettingSpec| {
        let now = value(&config, plugin, &spec);
        let fewer = fewer(plugin, &spec.key);
        let control = match spec.kind {
            SettingKind::Bool => Control::Switch(now.as_bool() == Some(true)),
            SettingKind::Choice => {
                let chosen = spec.options.iter().position(|o| *o == now);
                Control::Choice {
                    options: match fewer {
                        Some(fewer) => fewer.3.map(|(_, name)| name.into()).to_vec(),
                        None if is_color(plugin, &spec.key) => {
                            colors::choices().map(|(_, name)| name).collect()
                        }
                        None => (spec.options.iter())
                            .map(|o| option_text(&t, &spec.label, &as_text(o)))
                            .collect(),
                    },
                    chosen: chosen.or(fewer.map(|f| f.3.len() - 1)),
                }
            }
            SettingKind::Number => {
                let at = |limit: Option<f64>| limit.is_some_and(|l| l == whole(&now) as f64);
                Control::Number {
                    value: as_text(&now),
                    less: !at(spec.min),
                    more: !at(spec.max),
                }
            }
            // `SettingKind` may grow: what is not known is only shown.
            _ => {
                let text = as_text(&now).replace('\n', ", ");
                let mut value: String = text.chars().take(LONGEST).collect();
                if value.is_empty() {
                    value = EMPTY.into();
                }
                let other = (ELSEWHERE.iter()).find(|e| (e.0, e.1) == (plugin, &*spec.key));
                Control::Fixed {
                    value,
                    note: other.map_or(FIXED, |e| e.2).into(),
                }
            }
        };
        Setting {
            label: match fewer {
                Some(fewer) => fewer.2.into(),
                None if is_color(plugin, &spec.key) => colors::LABEL.into(),
                None => t(&spec.label),
            },
            key: spec.key,
            control,
        }
    };
    shown(plugin).into_iter().map(describe).collect()
}

/// An option's name: the plugin's own words under `<label>-option-<value>`, else the value, as on
/// the desktop.
fn option_text(t: &dyn Fn(&str) -> String, label: &str, value: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let end: String = (value.chars())
        .map(|c| if plain(c) { c } else { '-' })
        .collect();
    let key = format!("{label}-option-{end}");
    let text = t(&key);
    if text == key { value.into() } else { text }
}

/// The value `change` gives the setting; `None` when it is not on the page or cannot be changed
/// so.
pub fn changed(config: &Config, plugin: &str, key: &str, change: Change) -> Option<Val> {
    let spec = shown(plugin).into_iter().find(|s| s.key == key)?;
    match (spec.kind, change) {
        (SettingKind::Bool, Change::Switch(on)) => Some(Val::Bool(on)),
        (SettingKind::Choice, Change::Choose(at)) => spec.options.get(at).cloned(),
        (SettingKind::Number, Change::Less | Change::More) => {
            let now = whole(&value(config, plugin, &spec));
            let new = beside(now, change == Change::More);
            Some(spec.clamped(&Val::Int(new)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calls::Plugins;
    use phoecord_android_bridge::{Bridge, Names};
    use phoecord_android_ui::Plugin;
    use std::path::{Path, PathBuf};

    struct Files(PathBuf);

    impl Files {
        fn new(name: &str) -> Files {
            let name = format!("phoecord-options-{name}-{}", std::process::id());
            let files = Files(std::env::temp_dir().join(name));
            let _ = std::fs::remove_dir_all(&files.0);
            files
        }

        fn bridge(&self) -> Bridge {
            let table = "\nNetworking\nNetworking.request\n@http\n@ws\nid\nmethod\nurl\nheaders\n\
                         status\nevent";
            let path: &Path = &self.0;
            crate::engine::bridge(Names::from_table(table).unwrap(), path, false).unwrap()
        }
    }

    impl Drop for Files {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn control(bridge: &Bridge, plugin: &str, key: &str) -> Control {
        let settings = of(bridge.engine(), plugin);
        let setting = settings.into_iter().find(|s| s.key == key);
        setting.expect(key).control
    }

    #[test]
    fn every_setting_has_words_and_every_button_changes_it() {
        let files = Files::new("all");
        let bridge = files.bridge();
        let mut fixed = Vec::new();
        let plugins: Vec<Plugin> = bridge.list();
        for plugin in &plugins {
            for setting in &plugin.settings {
                let name = format!("{} {}", plugin.id, setting.key);
                assert!(!setting.label.contains("setting-"), "{name}");
                assert!(!setting.label.contains("(restart)"), "{name}");
                let set = |change| {
                    bridge.change(&plugin.id, &setting.key, change).unwrap();
                    control(&bridge, &plugin.id, &setting.key)
                };
                match &setting.control {
                    Control::Switch(on) => {
                        assert_eq!(set(Change::Switch(!on)), Control::Switch(!on), "{name}");
                    }
                    Control::Choice { options, chosen } => {
                        assert!(chosen.is_some() && options.len() > 1, "{name}");
                        assert!(options.iter().all(|o| !o.contains("setting-")), "{name}");
                        for n in 0..options.len() {
                            let now = set(Change::Choose(n));
                            let chosen = Some(n);
                            assert!(
                                matches!(now, Control::Choice { chosen: c, .. } if c == chosen),
                                "{name} {n}"
                            );
                        }
                        let past = Change::Choose(options.len());
                        assert!(bridge.change(&plugin.id, &setting.key, past).is_err());
                    }
                    Control::Number { value, .. } => {
                        let Control::Number { value: new, .. } = set(Change::More) else {
                            panic!("{name}");
                        };
                        assert!(
                            new.parse::<i64>().unwrap() > value.parse().unwrap(),
                            "{name}"
                        );
                    }
                    Control::Fixed { .. } => {
                        fixed.push(name.clone());
                        let change = Change::Switch(true);
                        assert!(bridge.change(&plugin.id, &setting.key, change).is_err());
                    }
                }
            }
        }
        // What waits for a way to type, for the docs.
        let texts = [
            "clear_urls extra_rules",
            "message_logger ignoreUsers",
            "message_logger ignoreChannels",
            "message_logger ignoreGuilds",
            "block_keywords blockedWords",
            "fix_embeds customTwitterDomain",
            "fix_embeds customInstagramDomain",
            "fix_embeds customTiktokDomain",
            "fix_embeds customRules",
            "no_reply_mention user_list",
            "no_reply_mention role_list",
            "write_uppercase skipWords",
            "anonymise_file_names consistent",
            "anonymise_file_names prefix",
            "keyword_notify keywords",
            "keyword_notify servers",
            "translate receivedInput",
            "translate receivedOutput",
        ];
        assert_eq!(fixed, texts);
        for (plugin, key) in LEFT_OUT {
            assert!(specs(plugin).iter().any(|s| s.key == key), "{key}");
            assert!(bridge.change(plugin, key, Change::Switch(true)).is_err());
        }
        assert!(
            bridge
                .change("no_track", "enabled", Change::Switch(false))
                .is_err()
        );
    }

    #[test]
    fn a_change_is_used_at_once_and_kept() {
        let files = Files::new("kept");
        let bridge = files.bridge();
        bridge.switch("write_uppercase", true).unwrap();
        let sent = |bridge: &Bridge| {
            let json = serde_json::json!({"content": "one\ntwo"});
            let mut body = Some(Val::from_json(json));
            let engine = bridge.engine();
            engine.on_request("POST", "/channels/10/messages", &mut body);
            body.unwrap().str_at(&["content"]).map(String::from)
        };
        assert_eq!(sent(&bridge).as_deref(), Some("One\ntwo"));
        let key = phoecord_plugins::write_uppercase::EVERY_LINE;
        let on = Change::Switch(true);
        bridge.change("write_uppercase", key, on).unwrap();
        assert_eq!(sent(&bridge).as_deref(), Some("One\nTwo"));
        drop(bridge);
        assert_eq!(sent(&files.bridge()).as_deref(), Some("One\nTwo"));
    }

    #[test]
    fn limits_and_what_was_written_by_hand() {
        let files = Files::new("hand");
        std::fs::create_dir_all(files.0.join("phoecord")).unwrap();
        let written = r#"
            [plugins.message_logger]
            enabled = true
            deleteStyle = "text"
            daysToKeep = 1
            ignoreUsers = "12 34"
            [plugins.anonymise_file_names]
            randomised_length = 500
            method = "nonsense"
        "#;
        std::fs::write(files.0.join("phoecord/config.toml"), written).unwrap();
        let bridge = files.bridge();
        let logger = |key| control(&bridge, "message_logger", key);
        let number = |value: &str, less, more| Control::Number {
            value: value.into(),
            less,
            more,
        };
        // "Red text" of the desktop: kept, as here.
        assert!(matches!(
            logger("deleteStyle"),
            Control::Choice {
                chosen: Some(1),
                ..
            }
        ));
        assert!(matches!(logger("ignoreUsers"), Control::Fixed { value, .. } if value == "12 34"));
        assert!(matches!(logger("ignoreGuilds"), Control::Fixed { value, .. } if value == EMPTY));
        assert_eq!(logger("daysToKeep"), number("1", true, true));
        for _ in 0..2 {
            bridge
                .change("message_logger", "daysToKeep", Change::Less)
                .unwrap();
        }
        assert_eq!(logger("daysToKeep"), number("0", false, true));

        let files = |key| control(&bridge, "anonymise_file_names", key);
        assert_eq!(files("randomised_length"), number("200", true, false));
        assert!(matches!(
            files("method"),
            Control::Choice {
                chosen: Some(0),
                ..
            }
        ));
    }

    #[test]
    fn a_number_goes_up_and_down_the_same_way() {
        let mut up = vec![0];
        while up.last().unwrap() < &300 {
            up.push(beside(*up.last().unwrap(), true));
        }
        assert_eq!(up[..12], [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 15]);
        assert_eq!(up[up.len() - 4..], [190, 200, 250, 300]);
        for pair in up.windows(2) {
            assert_eq!(beside(pair[1], false), pair[0]);
        }
        // One typed by hand between two steps.
        assert_eq!((beside(33, true), beside(33, false)), (35, 30));
        assert!(beside(i64::MAX, true) > 0);
    }

    #[test]
    fn keys_and_passwords_are_known_by_their_names() {
        assert!(is_secret("tenorApiKey") && is_secret("session_id"));
        assert!(!is_secret("ignoreUsers"));
        // Of a plugin that has one, on the desktop only.
        assert!(
            specs("music_rich_presence")
                .iter()
                .any(|s| is_secret(&s.key))
        );
        assert!(
            !shown("music_rich_presence")
                .iter()
                .any(|s| is_secret(&s.key))
        );
    }
}
