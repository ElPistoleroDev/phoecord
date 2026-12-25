//! Import a Vencord user's plugin choices (task 1.2.9). Reads the `settings.json` of Vencord, Vesktop
//! or Equicord and works out which PhoeCord plugins match the Vencord plugins that are switched on.
//! Names are mapped through `Manifest::vencord`; a Vencord setting is copied to the PhoeCord plugin's
//! setting of the same name (or the same name in `snake_case`) when its type fits ([`import`]).

use anyhow::{Context, Result, bail};
use phoecord_core::Val;
use phoecord_core::plugin::{SettingKind, SettingSpec};
use phoecord_proxy::config::{Config, same_setting};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// Where the Vencord family keeps `settings.json`, relative to the OS config directory.
const FOLDERS: &[(&str, &str)] = &[
    ("Vencord", "Vencord"),
    ("Vesktop", "vesktop"),
    ("Equicord", "Equicord"),
    ("Vesktop", "Vesktop"),
];

const TEXT_REPLACE_ID: &str = "text_replace";
const TEXT_REPLACE_KEYS: &[&str] = &["string_rules", "regex_rules"];

/// Candidate `settings.json` files that exist, as `(client name, path)`. `config` is the OS config
/// directory (`%APPDATA%`, `~/.config`, `~/Library/Application Support`); `home` adds the Flatpak
/// location of Vesktop.
pub fn find(config: &Path, home: Option<&Path>) -> Vec<(&'static str, PathBuf)> {
    let mut out: Vec<(&'static str, PathBuf)> = Vec::new();
    for (name, dir) in FOLDERS {
        let p = config.join(dir).join("settings").join("settings.json");
        // `vesktop` and `Vesktop` are the same folder on case-insensitive file systems (Windows,
        // macOS by default): compare real paths so one file is not listed twice.
        if p.is_file() && !out.iter().any(|(_, q)| same_file(q, &p)) {
            out.push((*name, p));
        }
    }
    if let Some(home) = home {
        let p = home.join(".var/app/dev.vencord.Vesktop/config/vesktop/settings/settings.json");
        if p.is_file() {
            out.push(("Vesktop", p));
        }
    }
    out
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Names of the Vencord plugins switched on in a `settings.json` text.
pub fn enabled_plugins(text: &str) -> Result<BTreeSet<String>> {
    let v: serde_json::Value =
        serde_json::from_str(text).context("settings.json is not valid JSON")?;
    let Some(plugins) = v.get("plugins").and_then(|p| p.as_object()) else {
        bail!("settings.json has no \"plugins\" section");
    };
    Ok(plugins
        .iter()
        .filter(|(_, s)| s.get("enabled").and_then(|e| e.as_bool()) == Some(true))
        .map(|(name, _)| name.clone())
        .collect())
}

/// What an import would do.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// PhoeCord plugin ids to switch on.
    pub enable: Vec<String>,
    /// Of those, the ones that were already on.
    pub already_on: Vec<String>,
    /// Vencord plugins that are on but have no PhoeCord counterpart.
    pub unmatched: Vec<String>,
}

/// Match the enabled Vencord plugins against `(id, Manifest::vencord, currently on)` rows.
pub fn plan(enabled: &BTreeSet<String>, known: &[(String, Option<String>, bool)]) -> Plan {
    let mut p = Plan::default();
    let mut matched = BTreeSet::new();
    for (id, vencord, on) in known {
        let Some(v) = vencord else { continue };
        if enabled.contains(v) {
            matched.insert(v.clone());
            if *on {
                p.already_on.push(id.clone());
            } else {
                p.enable.push(id.clone());
            }
        }
    }
    p.unmatched = enabled.difference(&matched).cloned().collect();
    p
}

/// One PhoeCord plugin as the import sees it.
#[derive(Clone, Debug)]
pub struct Known {
    pub id: String,
    pub name: String,
    /// `Manifest::vencord`.
    pub vencord: Option<String>,
    /// Whether the config switches it on now.
    pub on: bool,
    pub settings: Vec<SettingSpec>,
}

/// What importing a `settings.json` would change.
#[derive(Debug, Default, PartialEq)]
pub struct Imported {
    /// `(id, name)` of the plugins to switch on (they are off now).
    pub enable: Vec<(String, String)>,
    /// Names of the matched plugins that were on already.
    pub already_on: Vec<String>,
    /// Vencord plugins that are on and have no PhoeCord counterpart.
    pub unmatched: Vec<String>,
    /// `(plugin id, key, value)` settings to write, for every matched plugin.
    pub settings: Vec<(String, String, toml::Value)>,
    /// Equicord-only TextReplace rules skipped (`scope = "othersMessages"` or `onlyIfNotIncludes`).
    pub skipped_text_replace_rules: usize,
}

/// Vencord plugins that are always on or only exist inside Vencord: not worth listing as missing.
fn is_internal(name: &str) -> bool {
    name.ends_with("API") || matches!(name, "Settings" | "SupportHelper" | "CrashHandler")
}

fn snake(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// The Vencord value as the TOML value of a setting of `spec`'s kind; `None` when the type does
/// not fit (the setting is then skipped).
fn convert(spec: &SettingSpec, v: &serde_json::Value) -> Option<toml::Value> {
    use serde_json::Value as J;
    match (spec.kind, v) {
        (SettingKind::Bool, J::Bool(b)) => Some(toml::Value::Boolean(*b)),
        (SettingKind::Number, J::Number(n)) => {
            if let Some(i) = n.as_i64() {
                Some(toml::Value::Integer(i))
            } else {
                let f = n.as_f64().filter(|f| f.is_finite())?;
                // A whole-number setting does not take a fraction.
                (!matches!(spec.default, Val::Int(_) | Val::Big(_)))
                    .then_some(toml::Value::Float(f))
            }
        }
        (SettingKind::Text, J::String(s)) => Some(toml::Value::String(s.clone())),
        (SettingKind::Choice, v) => spec.options.iter().find_map(|o| match (o, v) {
            (Val::Str(a) | Val::Atom(a), J::String(b)) if a == b => {
                Some(toml::Value::String(b.clone()))
            }
            (Val::Int(a), J::Number(n)) if n.as_i64() == Some(*a) => Some(toml::Value::Integer(*a)),
            (Val::Float(a), J::Number(n)) if n.as_f64() == Some(*a) => Some(toml::Value::Float(*a)),
            (Val::Bool(a), J::Bool(b)) if a == b => Some(toml::Value::Boolean(*a)),
            _ => None,
        }),
        (SettingKind::List, J::Array(items)) => items
            .iter()
            .map(|i| i.as_str().map(|s| toml::Value::String(s.to_string())))
            .collect::<Option<Vec<_>>>()
            .map(toml::Value::Array),
        _ => None,
    }
}

fn str_field(obj: &serde_json::Map<String, serde_json::Value>, key: &str) -> Option<String> {
    match obj.get(key) {
        None | Some(serde_json::Value::Null) => Some(String::new()),
        Some(serde_json::Value::String(s)) => Some(s.clone()),
        _ => None,
    }
}

enum TextReplaceRuleAction {
    Keep(toml::Value),
    SkipBlankOrMalformed,
    SkipEquicordOnly,
}

fn parse_text_replace_rule(item: &serde_json::Value) -> TextReplaceRuleAction {
    let Some(map) = item.as_object() else {
        return TextReplaceRuleAction::SkipBlankOrMalformed;
    };
    let (Some(name), Some(find), Some(replace), Some(only_snake), Some(only_camel)) = (
        str_field(map, "name"),
        str_field(map, "find"),
        str_field(map, "replace"),
        str_field(map, "only_if_includes"),
        str_field(map, "onlyIfIncludes"),
    ) else {
        return TextReplaceRuleAction::SkipBlankOrMalformed;
    };
    let only_if_includes = if only_snake.is_empty() {
        only_camel
    } else {
        only_snake
    };
    if name.is_empty() && find.is_empty() && replace.is_empty() && only_if_includes.is_empty() {
        return TextReplaceRuleAction::SkipBlankOrMalformed;
    }
    let (Some(scope), Some(not_snake), Some(not_camel)) = (
        str_field(map, "scope"),
        str_field(map, "only_if_not_includes"),
        str_field(map, "onlyIfNotIncludes"),
    ) else {
        return TextReplaceRuleAction::SkipBlankOrMalformed;
    };
    if scope == "othersMessages" || !not_snake.is_empty() || !not_camel.is_empty() {
        return TextReplaceRuleAction::SkipEquicordOnly;
    }
    let mut t = toml::Table::new();
    t.insert("name".into(), toml::Value::String(name));
    t.insert("find".into(), toml::Value::String(find));
    t.insert("replace".into(), toml::Value::String(replace));
    t.insert(
        "only_if_includes".into(),
        toml::Value::String(only_if_includes),
    );
    TextReplaceRuleAction::Keep(toml::Value::Table(t))
}

fn convert_text_replace_rules(v: &serde_json::Value) -> (Option<toml::Value>, usize) {
    let Some(items) = v.as_array() else {
        return (None, 0);
    };
    let mut out = Vec::new();
    let mut skipped = 0;
    for item in items {
        match parse_text_replace_rule(item) {
            TextReplaceRuleAction::Keep(t) => out.push(t),
            TextReplaceRuleAction::SkipBlankOrMalformed => {}
            TextReplaceRuleAction::SkipEquicordOnly => skipped += 1,
        }
    }
    (
        (!out.is_empty()).then_some(toml::Value::Array(out)),
        skipped,
    )
}

/// Work out the import of a Vencord `settings.json` text against the PhoeCord plugins. Nothing is
/// switched off; settings of a type that does not fit are skipped without a word.
pub fn import(text: &str, known: &[Known]) -> Result<Imported> {
    let enabled = enabled_plugins(text)?;
    let v: serde_json::Value = serde_json::from_str(text)?;
    let plugins = v.get("plugins");
    let mut out = Imported::default();
    let mut matched = BTreeSet::new();
    for k in known {
        let Some(vn) = &k.vencord else { continue };
        if !enabled.contains(vn) {
            continue;
        }
        matched.insert(vn.clone());
        if k.on {
            out.already_on.push(k.name.clone());
        } else {
            out.enable.push((k.id.clone(), k.name.clone()));
        }
        let Some(obj) = plugins.and_then(|p| p.get(vn)).and_then(|p| p.as_object()) else {
            continue;
        };
        for spec in &k.settings {
            let value = obj.get(&spec.key).or_else(|| {
                obj.iter()
                    .find(|(n, _)| n.as_str() != "enabled" && snake(n) == spec.key)
                    .map(|(_, v)| v)
            });
            if let Some(t) = value.and_then(|v| convert(spec, v)) {
                out.settings.push((k.id.clone(), spec.key.clone(), t));
            }
        }
        if k.id == TEXT_REPLACE_ID {
            for &key in TEXT_REPLACE_KEYS {
                let value = obj.get(key).or_else(|| {
                    obj.iter()
                        .find(|(n, _)| n.as_str() != "enabled" && snake(n) == key)
                        .map(|(_, v)| v)
                });
                if let Some(v) = value {
                    let (converted, skipped) = convert_text_replace_rules(v);
                    out.skipped_text_replace_rules += skipped;
                    if let Some(t) = converted {
                        out.settings.push((k.id.clone(), key.to_string(), t));
                    }
                }
            }
        }
    }
    out.unmatched = enabled
        .difference(&matched)
        .filter(|n| !is_internal(n))
        .cloned()
        .collect();
    Ok(out)
}

fn rule_identity(v: &toml::Value) -> Option<(String, String, String)> {
    let table = v.as_table()?;
    let str_at = |k: &str| {
        table
            .get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let only_if_includes = match str_at("only_if_includes") {
        s if s.is_empty() => str_at("onlyIfIncludes"),
        s => s,
    };
    Some((str_at("find"), str_at("replace"), only_if_includes))
}

fn merge_text_replace_rules(cfg: &mut Config, key: &str, value: &toml::Value) -> Result<()> {
    let Some(incoming) = value.as_array() else {
        return Ok(());
    };
    let existing = cfg
        .plugins
        .get(TEXT_REPLACE_ID)
        .and_then(|table| {
            table.get(key).or_else(|| {
                table
                    .iter()
                    .find(|(k, _)| same_setting(k, key))
                    .map(|(_, v)| v)
            })
        })
        .and_then(|v| v.as_array());
    let mut merged: Vec<toml::Value> = existing.cloned().unwrap_or_default();
    let mut seen: HashSet<(String, String, String)> =
        merged.iter().filter_map(rule_identity).collect();
    let mut added = false;
    for item in incoming {
        if let Some(id) = rule_identity(item)
            && seen.insert(id)
        {
            merged.push(item.clone());
            added = true;
        }
    }
    if added {
        cfg.set_plugin_setting(TEXT_REPLACE_ID, key, toml::Value::Array(merged))?;
    }
    Ok(())
}

/// Write an import into the config: switches plugins on and sets the settings. Keeps every other
/// key; the caller saves.
pub fn apply(cfg: &mut Config, imp: &Imported) -> Result<()> {
    for (id, _) in &imp.enable {
        cfg.set_enabled(id, true)?;
    }
    for (id, key, value) in &imp.settings {
        if id == TEXT_REPLACE_ID && TEXT_REPLACE_KEYS.contains(&key.as_str()) {
            merge_text_replace_rules(cfg, key, value)?;
        } else {
            cfg.set_plugin_setting(id, key, value.clone())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_enabled_plugins_only() {
        let t = r#"{"plugins":{"NoTrack":{"enabled":true},"ClearURLs":{"enabled":false},
            "FakeNitro":{"enabled":true,"x":1},"Settings":{"someKey":1}}}"#;
        let e = enabled_plugins(t).unwrap();
        assert_eq!(e.into_iter().collect::<Vec<_>>(), ["FakeNitro", "NoTrack"]);
    }

    #[test]
    fn bad_files_give_errors() {
        assert!(enabled_plugins("not json").is_err());
        assert!(enabled_plugins("{}").is_err());
    }

    #[test]
    fn plans_by_vencord_name() {
        let enabled: BTreeSet<String> = ["NoTrack", "FakeNitro", "Whatever"]
            .map(String::from)
            .into();
        let known = vec![
            ("no_track".to_string(), Some("NoTrack".to_string()), true),
            (
                "fake_nitro".to_string(),
                Some("FakeNitro".to_string()),
                false,
            ),
            (
                "clear_urls".to_string(),
                Some("ClearURLs".to_string()),
                false,
            ),
            ("message_logger".to_string(), None, false),
        ];
        let p = plan(&enabled, &known);
        assert_eq!(p.enable, ["fake_nitro"]);
        assert_eq!(p.already_on, ["no_track"]);
        assert_eq!(p.unmatched, ["Whatever"]);
    }

    #[test]
    fn finds_settings_files() {
        let dir =
            std::env::temp_dir().join(format!("phoecord-test-vencord-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = dir.join("vesktop/settings");
        std::fs::create_dir_all(&f).unwrap();
        std::fs::write(f.join("settings.json"), "{}").unwrap();
        let found = find(&dir, None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "Vesktop");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn spec(key: &str, kind: SettingKind, default: Val) -> SettingSpec {
        SettingSpec::new(key, kind, default, key)
    }

    fn known(on: bool) -> Vec<Known> {
        let mut choice = spec("mode", SettingKind::Choice, Val::Str("a".into()));
        choice.options = vec![Val::Str("a".into()), Val::Str("b".into())];
        vec![
            Known {
                id: "fake_nitro".into(),
                name: "FakeNitro".into(),
                vencord: Some("FakeNitro".into()),
                on,
                settings: vec![
                    spec("enable_emoji_bypass", SettingKind::Bool, Val::Bool(true)),
                    spec("size", SettingKind::Number, Val::Int(48)),
                    spec("note", SettingKind::Text, Val::Str(String::new())),
                    choice,
                    spec("words", SettingKind::List, Val::List(vec![])),
                ],
            },
            Known {
                id: "no_track".into(),
                name: "NoTrack".into(),
                vencord: Some("NoTrack".into()),
                on: true,
                settings: vec![],
            },
            Known {
                id: "clear_urls".into(),
                name: "ClearURLs".into(),
                vencord: Some("ClearURLs".into()),
                on: false,
                settings: vec![],
            },
        ]
    }

    const SAMPLE: &str = r#"{"plugins":{
        "FakeNitro":{"enabled":true,"enableEmojiBypass":false,"size":64,"note":"hi",
            "mode":"b","words":["x","y"]},
        "NoTrack":{"enabled":true},"ClearURLs":{"enabled":false},
        "MessageLogger":{"enabled":true},"Settings":{"enabled":true},
        "CommandsAPI":{"enabled":true}}}"#;

    #[test]
    fn imports_names_and_settings() {
        let i = import(SAMPLE, &known(false)).unwrap();
        assert_eq!(
            i.enable,
            [("fake_nitro".to_string(), "FakeNitro".to_string())]
        );
        assert_eq!(i.already_on, ["NoTrack"]);
        // Internal Vencord plugins are not reported as missing.
        assert_eq!(i.unmatched, ["MessageLogger"]);
        let get = |k: &str| i.settings.iter().find(|s| s.1 == k).map(|s| s.2.clone());
        assert_eq!(
            get("enable_emoji_bypass"),
            Some(toml::Value::Boolean(false))
        );
        assert_eq!(get("size"), Some(toml::Value::Integer(64)));
        assert_eq!(get("note"), Some(toml::Value::String("hi".into())));
        assert_eq!(get("mode"), Some(toml::Value::String("b".into())));
        assert_eq!(
            get("words"),
            Some(toml::Value::Array(vec!["x".into(), "y".into()]))
        );
    }

    #[test]
    fn already_enabled_is_not_enabled_again() {
        let i = import(SAMPLE, &known(true)).unwrap();
        assert!(i.enable.is_empty());
        assert_eq!(i.already_on, ["FakeNitro", "NoTrack"]);
        assert!(!i.settings.is_empty());
    }

    #[test]
    fn mismatched_setting_types_are_skipped() {
        let t = r#"{"plugins":{"FakeNitro":{"enabled":true,"enable_emoji_bypass":"yes",
            "size":1.5,"note":3,"mode":"zzz","words":["x",1]}}}"#;
        let i = import(t, &known(false)).unwrap();
        assert_eq!(i.enable.len(), 1);
        assert!(i.settings.is_empty(), "{:?}", i.settings);
    }

    #[test]
    fn nothing_is_switched_off_and_other_keys_stay() {
        let mut cfg = Config::default();
        cfg.set_enabled("clear_urls", true).unwrap();
        cfg.set_enabled("fake_nitro", false).unwrap();
        cfg.set_plugin_setting("fake_nitro", "other", toml::Value::Integer(7))
            .unwrap();
        let t = r#"{"plugins":{"FakeNitro":{"enabled":true,"size":10},
            "ClearURLs":{"enabled":false}}}"#;
        let i = import(t, &known(false)).unwrap();
        apply(&mut cfg, &i).unwrap();
        assert!(cfg.is_enabled("fake_nitro"));
        assert!(cfg.is_enabled("clear_urls"));
        assert_eq!(cfg.plugins["fake_nitro"]["other"], toml::Value::Integer(7));
        assert_eq!(cfg.plugins["fake_nitro"]["size"], toml::Value::Integer(10));
    }

    #[test]
    fn snake_case_names_match() {
        assert_eq!(snake("enableEmojiBypass"), "enable_emoji_bypass");
        assert_eq!(snake("size"), "size");
    }

    #[test]
    fn imports_text_replace_rules() {
        let mut known = known(false);
        known.push(Known {
            id: "text_replace".into(),
            name: "TextReplace".into(),
            vencord: Some("TextReplace".into()),
            on: false,
            settings: vec![],
        });
        let t = r#"{"plugins":{"TextReplace":{
            "enabled":true,
            "stringRules":[
                {"find":"brb","replace":"be right back","onlyIfIncludes":"chat","id":"uuid-1","name":"BRB"},
                {"find":"","replace":"","onlyIfIncludes":"","id":"uuid-empty","name":""}
            ],
            "regexRules":[
                {"find":"","replace":"","onlyIfIncludes":"","name":""}
            ]
        }}}"#;
        let i = import(t, &known).unwrap();
        assert_eq!(
            i.enable,
            [("text_replace".to_string(), "TextReplace".to_string())]
        );
        assert_eq!(i.settings.len(), 1);
        assert_eq!(i.settings[0].0, "text_replace");
        assert_eq!(i.settings[0].1, "string_rules");

        let mut cfg = Config::default();
        apply(&mut cfg, &i).unwrap();
        assert!(cfg.is_enabled("text_replace"));
        let arr = cfg.plugins["text_replace"]["string_rules"]
            .as_array()
            .unwrap();
        assert_eq!(arr.len(), 1);
        let row = arr[0].as_table().unwrap();
        assert_eq!(row["name"].as_str(), Some("BRB"));
        assert_eq!(row["find"].as_str(), Some("brb"));
        assert_eq!(row["replace"].as_str(), Some("be right back"));
        assert_eq!(row["only_if_includes"].as_str(), Some("chat"));
        assert!(!row.contains_key("id"));
        assert!(!cfg.plugins["text_replace"].contains_key("regex_rules"));
    }

    #[test]
    fn mismatched_text_replace_rules_are_skipped() {
        let known = vec![Known {
            id: "text_replace".into(),
            name: "TextReplace".into(),
            vencord: Some("TextReplace".into()),
            on: true,
            settings: vec![],
        }];
        let t = r#"{"plugins":{"TextReplace":{
            "enabled":true,
            "stringRules":"not an array",
            "regexRules":[{"find":123,"replace":"x"}]
        }}}"#;
        let i = import(t, &known).unwrap();
        assert!(i.settings.is_empty(), "{:?}", i.settings);
        assert_eq!(i.skipped_text_replace_rules, 0);
    }

    #[test]
    fn import_merges_text_replace_rules_without_overwriting_existing() {
        let known = vec![Known {
            id: "text_replace".into(),
            name: "TextReplace".into(),
            vencord: Some("TextReplace".into()),
            on: true,
            settings: vec![],
        }];
        let mut cfg: Config = toml::from_str(
            r##"
[plugins.text_replace]
enabled = true
stringRules = [
    { find = "brb", replace = "be right back", onlyIfIncludes = "chat" },
]
regex_rules = [
    { name = "Digits", find = "\\d+", replace = "#", only_if_includes = "" },
]
"##,
        )
        .unwrap();
        let t = r#"{"plugins":{"TextReplace":{
            "enabled":true,
            "stringRules":[
                {"name":"BRB","find":"brb","replace":"be right back","onlyIfIncludes":"chat"},
                {"name":"OMW","find":"omw","replace":"on my way","onlyIfIncludes":""}
            ],
            "regexRules":[
                {"name":"Spaces","find":"\\s+","replace":" ","onlyIfIncludes":""}
            ]
        }}}"#;
        let imp = import(t, &known).unwrap();
        apply(&mut cfg, &imp).unwrap();

        let strings = cfg.plugins["text_replace"]["string_rules"]
            .as_array()
            .unwrap();
        assert_eq!(strings.len(), 2);
        assert_eq!(strings[0]["find"].as_str(), Some("brb"));
        assert_eq!(strings[1]["find"].as_str(), Some("omw"));
        assert!(!cfg.plugins["text_replace"].contains_key("stringRules"));

        let regexes = cfg.plugins["text_replace"]["regex_rules"]
            .as_array()
            .unwrap();
        assert_eq!(regexes.len(), 2);
        assert_eq!(regexes[0]["find"].as_str(), Some(r"\d+"));
        assert_eq!(regexes[1]["find"].as_str(), Some(r"\s+"));

        // Re-applying the same import does not duplicate existing rules.
        apply(&mut cfg, &imp).unwrap();
        assert_eq!(
            cfg.plugins["text_replace"]["string_rules"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn skips_equicord_rules_with_others_messages_scope_or_only_if_not_includes() {
        let known = vec![Known {
            id: "text_replace".into(),
            name: "TextReplace".into(),
            vencord: Some("TextReplace".into()),
            on: true,
            settings: vec![],
        }];
        let t = r#"{"plugins":{"TextReplace":{
            "enabled":true,
            "stringRules":[
                {"name":"Mine","find":"a","replace":"b","onlyIfIncludes":"","scope":"myMessages","onlyIfNotIncludes":""},
                {"name":"All","find":"c","replace":"d","onlyIfIncludes":"","scope":"all"},
                {"name":"Other","find":"e","replace":"f","onlyIfIncludes":"","scope":"othersMessages"},
                {"name":"Excluded","find":"g","replace":"h","onlyIfIncludes":"","onlyIfNotIncludes":"no"},
                {"name":"","find":"","replace":"","onlyIfIncludes":"","scope":"othersMessages"}
            ],
            "regexRules":[
                {"name":"ExcludedSnake","find":"x","replace":"y","only_if_not_includes":"skip"}
            ]
        }}}"#;
        let imp = import(t, &known).unwrap();
        assert_eq!(imp.skipped_text_replace_rules, 3);
        assert_eq!(imp.settings.len(), 1);
        let arr = imp.settings[0].2.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["find"].as_str(), Some("a"));
        assert_eq!(arr[1]["find"].as_str(), Some("c"));
    }

    #[test]
    fn malformed_text_replace_rule_does_not_drop_other_rules() {
        let known = vec![Known {
            id: "text_replace".into(),
            name: "TextReplace".into(),
            vencord: Some("TextReplace".into()),
            on: true,
            settings: vec![],
        }];
        let t = r#"{"plugins":{"TextReplace":{
            "enabled":true,
            "stringRules":[
                {"find":123,"replace":"x"},
                {"name":"Valid","find":"teh","replace":"the","onlyIfIncludes":""}
            ]
        }}}"#;
        let imp = import(t, &known).unwrap();
        assert_eq!(imp.skipped_text_replace_rules, 0);
        assert_eq!(imp.settings.len(), 1);
        let arr = imp.settings[0].2.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["find"].as_str(), Some("teh"));
    }
}
