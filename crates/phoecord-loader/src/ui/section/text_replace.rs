//! TextReplace rule editor and live tester inside the plugin's settings modal.

use super::{
    ButtonTone, CardTone, Effect, FieldId, Node, Press as SectionPress, Ui, button, card, clamp,
    toned,
};
use phoecord_plugins::text_replace::{
    CompiledRules, PLUGIN_ID, REGEX_RULES, Rule as EngineRule, STRING_RULES,
};
use phoecord_transport::config::{Config, same_setting};
use std::sync::Mutex;

const SUMMARY_MAX: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RuleKind {
    String,
    Regex,
}

impl RuleKind {
    pub fn key(self) -> &'static str {
        match self {
            RuleKind::String => STRING_RULES,
            RuleKind::Regex => REGEX_RULES,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RuleField {
    Name,
    Find,
    Replace,
    OnlyIfIncludes,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Test,
    Search(RuleKind),
    Rule(RuleField),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Press {
    Toggle(RuleKind, usize),
    Add(RuleKind, usize),
    Delete(RuleKind, usize),
    Move {
        kind: RuleKind,
        index: usize,
        up: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Add(RuleKind),
    Delete {
        kind: RuleKind,
        index: usize,
    },
    Move {
        kind: RuleKind,
        index: usize,
        up: bool,
    },
    SetField {
        kind: RuleKind,
        index: usize,
        field: RuleField,
        value: String,
    },
}

impl Edit {
    fn kind(&self) -> RuleKind {
        match self {
            Edit::Add(k)
            | Edit::Delete { kind: k, .. }
            | Edit::Move { kind: k, .. }
            | Edit::SetField { kind: k, .. } => *k,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rule {
    pub name: String,
    pub find: String,
    pub replace: String,
    pub only_if_includes: String,
}

impl Rule {
    pub(crate) fn to_toml(&self) -> toml::Value {
        let mut t = toml::Table::new();
        t.insert("name".into(), toml::Value::String(self.name.clone()));
        t.insert("find".into(), toml::Value::String(self.find.clone()));
        t.insert("replace".into(), toml::Value::String(self.replace.clone()));
        t.insert(
            "only_if_includes".into(),
            toml::Value::String(self.only_if_includes.clone()),
        );
        toml::Value::Table(t)
    }

    fn to_engine(&self) -> EngineRule {
        EngineRule {
            find: self.find.clone(),
            replace: self.replace.replace("\\n", "\n"),
            only_if_includes: self.only_if_includes.clone(),
        }
    }

    fn matches(&self, folded_query: &str) -> bool {
        folded_query.is_empty()
            || [
                &self.name,
                &self.find,
                &self.replace,
                &self.only_if_includes,
            ]
            .iter()
            .any(|s| phoecord_i18n::fold(s).contains(folded_query))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    pub string: Vec<Rule>,
    pub regex: Vec<Rule>,
}

impl Rules {
    pub fn from_config(config: &Config) -> Rules {
        let Some(table) = config.plugins.get(PLUGIN_ID) else {
            return Rules::default();
        };
        Rules {
            string: read_list(table, STRING_RULES),
            regex: read_list(table, REGEX_RULES),
        }
    }

    fn list(&self, kind: RuleKind) -> &[Rule] {
        match kind {
            RuleKind::String => &self.string,
            RuleKind::Regex => &self.regex,
        }
    }
}

fn read_list(table: &toml::Table, key: &str) -> Vec<Rule> {
    let val = table.get(key).or_else(|| {
        table
            .iter()
            .find(|(k, _)| same_setting(k, key))
            .map(|(_, v)| v)
    });
    let Some(items) = val.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let text =
        |t: &toml::Table, k: &str| t.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    items
        .iter()
        .filter_map(|v| v.as_table())
        .map(|t| {
            let only_if_includes = match text(t, "only_if_includes") {
                s if s.is_empty() => text(t, "onlyIfIncludes"),
                s => s,
            };
            Rule {
                name: text(t, "name"),
                find: text(t, "find"),
                replace: text(t, "replace"),
                only_if_includes,
            }
        })
        .collect()
}

pub fn apply_edit(cfg: &mut Config, edit: &Edit) -> Result<(), String> {
    let kind = edit.kind();
    let mut rules = Rules::from_config(cfg);
    let list = match kind {
        RuleKind::String => &mut rules.string,
        RuleKind::Regex => &mut rules.regex,
    };
    match edit {
        Edit::Add(_) => list.push(Rule::default()),
        Edit::Delete { index, .. } => {
            if *index < list.len() {
                list.remove(*index);
            }
        }
        Edit::Move { index, up, .. } => {
            let neighbor = if *up {
                index.checked_sub(1)
            } else {
                index.checked_add(1).filter(|&n| n < list.len())
            };
            if let Some(other) = neighbor
                && *index < list.len()
            {
                list.swap(*index, other);
            }
        }
        Edit::SetField {
            index,
            field,
            value,
            ..
        } => {
            if let Some(rule) = list.get_mut(*index) {
                match field {
                    RuleField::Name => rule.name.clone_from(value),
                    RuleField::Find => rule.find.clone_from(value),
                    RuleField::Replace => rule.replace.clone_from(value),
                    RuleField::OnlyIfIncludes => rule.only_if_includes.clone_from(value),
                }
            }
        }
    }
    let val = toml::Value::Array(list.iter().map(Rule::to_toml).collect());
    cfg.set_plugin_setting(PLUGIN_ID, kind.key(), val)
        .map_err(|e| format!("{e:#}"))
}

#[derive(Default)]
pub(super) struct Editor {
    test_input: String,
    string_search: String,
    regex_search: String,
    /// Only one rule is expanded at a time so GPUI `FieldState` allocations stay bounded.
    expanded: Option<(RuleKind, usize)>,
    compiled: Mutex<CompiledRules>,
}

impl Editor {
    fn search_mut(&mut self, kind: RuleKind) -> &mut String {
        match kind {
            RuleKind::String => &mut self.string_search,
            RuleKind::Regex => &mut self.regex_search,
        }
    }

    fn search(&self, kind: RuleKind) -> &str {
        match kind {
            RuleKind::String => &self.string_search,
            RuleKind::Regex => &self.regex_search,
        }
    }

    pub(super) fn press(&mut self, press: &Press, opening: &mut u64) -> Option<Effect> {
        match *press {
            Press::Toggle(kind, index) => {
                if self.expanded == Some((kind, index)) {
                    self.expanded = None;
                } else {
                    self.expanded = Some((kind, index));
                }
                *opening += 1;
                None
            }
            Press::Add(kind, new_index) => {
                self.search_mut(kind).clear();
                self.expanded = Some((kind, new_index));
                *opening += 1;
                Some(Effect::TextReplace(Edit::Add(kind)))
            }
            Press::Delete(kind, index) => {
                if let Some((ek, ei)) = self.expanded
                    && ek == kind
                {
                    if ei == index {
                        self.expanded = None;
                    } else if ei > index {
                        self.expanded = Some((ek, ei - 1));
                    }
                }
                *opening += 1;
                Some(Effect::TextReplace(Edit::Delete { kind, index }))
            }
            Press::Move { kind, index, up } => {
                let neighbor = if up {
                    index.checked_sub(1)
                } else {
                    Some(index + 1)
                };
                if let (Some(other), Some((ek, ei))) = (neighbor, self.expanded)
                    && ek == kind
                {
                    if ei == index {
                        self.expanded = Some((ek, other));
                    } else if ei == other {
                        self.expanded = Some((ek, index));
                    }
                }
                *opening += 1;
                Some(Effect::TextReplace(Edit::Move { kind, index, up }))
            }
        }
    }

    pub(super) fn typed(&mut self, field: &Field, text: &str) -> Option<Effect> {
        match field {
            Field::Test => {
                self.test_input = text.to_owned();
                None
            }
            Field::Search(kind) => {
                *self.search_mut(*kind) = text.to_owned();
                None
            }
            Field::Rule(rf) => {
                let (kind, index) = self.expanded?;
                Some(Effect::TextReplace(Edit::SetField {
                    kind,
                    index,
                    field: *rf,
                    value: text.to_owned(),
                }))
            }
        }
    }

    pub(super) fn draw(&self, nodes: &mut Vec<Node>, rules: &Rules, ui: Ui<'_>) {
        let plain = |key: &str| ui(key, &[]);

        // Live tester card
        let string_engine: Vec<EngineRule> = rules.string.iter().map(Rule::to_engine).collect();
        let regex_engine: Vec<EngineRule> = rules.regex.iter().map(Rule::to_engine).collect();
        let compiled = self.compiled.lock().unwrap_or_else(|e| e.into_inner());
        let mut compiled = compiled;
        compiled.update(string_engine, regex_engine);
        let output = compiled.apply(&self.test_input, &mut |_, _| {});
        let test_shown = if self.test_input.is_empty() {
            plain("phoenix-text-replace-test-input")
        } else {
            self.test_input.clone()
        };
        let out_shown = if output.is_empty() {
            plain("phoenix-section-empty")
        } else {
            output
        };
        nodes.push(card(vec![
            Node::Heading(plain("phoenix-text-replace-test-title")),
            Node::Muted(plain("phoenix-text-replace-test-hint")),
            Node::Label {
                text: plain("phoenix-text-replace-test-input"),
                reset: None,
            },
            Node::Field {
                id: FieldId::TextReplace(Field::Test),
                value: self.test_input.clone(),
                shown: test_shown,
            },
            Node::Label {
                text: plain("phoenix-text-replace-test-output"),
                reset: None,
            },
            Node::Text(out_shown),
        ]));

        // Simple Replacements and Regex Replacements sections
        for (kind, title_key) in [
            (RuleKind::String, "phoenix-text-replace-string-title"),
            (RuleKind::Regex, "phoenix-text-replace-regex-title"),
        ] {
            self.draw_section(nodes, kind, title_key, rules.list(kind), &compiled, ui);
        }

        nodes.push(Node::NoInput(plain("phoenix-section-read-only")));
    }

    fn draw_section(
        &self,
        nodes: &mut Vec<Node>,
        kind: RuleKind,
        title_key: &str,
        list: &[Rule],
        compiled: &CompiledRules,
        ui: Ui<'_>,
    ) {
        let plain = |key: &str| ui(key, &[]);
        nodes.push(Node::Heading(plain(title_key)));

        let query = self.search(kind);
        let folded = phoecord_i18n::fold(query.trim());
        if !list.is_empty() {
            nodes.push(Node::Field {
                id: FieldId::TextReplace(Field::Search(kind)),
                value: query.to_owned(),
                shown: if query.is_empty() {
                    plain("phoenix-text-replace-search")
                } else {
                    query.to_owned()
                },
            });
        }

        let filtered: Vec<(usize, &Rule)> = list
            .iter()
            .enumerate()
            .filter(|(_, r)| r.matches(&folded))
            .collect();

        if !list.is_empty() && filtered.is_empty() {
            nodes.push(Node::Muted(plain("phoenix-text-replace-no-match")));
        }

        let show_move = query.trim().is_empty() && list.len() > 1;
        for (orig_index, rule) in filtered {
            let expanded = self.expanded == Some((kind, orig_index));
            let err = if kind == RuleKind::Regex {
                compiled.regex_error(orig_index)
            } else {
                None
            };
            let tone = if err.is_some() {
                CardTone::Warning
            } else if expanded {
                CardTone::Active
            } else {
                CardTone::Plain
            };
            let summary = if !rule.name.is_empty() {
                clamp(&rule.name, SUMMARY_MAX)
            } else if !rule.find.is_empty() {
                clamp(&format!("{} → {}", rule.find, rule.replace), SUMMARY_MAX)
            } else {
                ui(
                    "phoenix-text-replace-unnamed",
                    &[("n", &(orig_index + 1).to_string())],
                )
            };
            let arrow = if expanded { "▾" } else { "▸" };
            let mut header_buttons = vec![button(
                format!("{arrow} {summary}"),
                ButtonTone::Plain,
                SectionPress::TextReplace(Press::Toggle(kind, orig_index)),
            )];
            if show_move {
                if orig_index > 0 {
                    header_buttons.push(button(
                        "↑".into(),
                        ButtonTone::Plain,
                        SectionPress::TextReplace(Press::Move {
                            kind,
                            index: orig_index,
                            up: true,
                        }),
                    ));
                }
                if orig_index + 1 < list.len() {
                    header_buttons.push(button(
                        "↓".into(),
                        ButtonTone::Plain,
                        SectionPress::TextReplace(Press::Move {
                            kind,
                            index: orig_index,
                            up: false,
                        }),
                    ));
                }
            }

            let mut children = vec![Node::Buttons(header_buttons)];
            if !expanded {
                if let Some(why) = err {
                    children.push(Node::Alert(ui(
                        "phoenix-text-replace-bad-regex",
                        &[("why", why)],
                    )));
                }
            } else {
                let find_label = if kind == RuleKind::Regex {
                    plain("phoenix-text-replace-find-regex")
                } else {
                    plain("phoenix-text-replace-find")
                };
                for (rf, label, val) in [
                    (
                        RuleField::Name,
                        plain("phoenix-text-replace-name"),
                        &rule.name,
                    ),
                    (RuleField::Find, find_label, &rule.find),
                ] {
                    children.push(Node::Label {
                        text: label.clone(),
                        reset: None,
                    });
                    children.push(Node::Field {
                        id: FieldId::TextReplace(Field::Rule(rf)),
                        value: val.clone(),
                        shown: if val.is_empty() {
                            plain("phoenix-section-empty")
                        } else {
                            val.clone()
                        },
                    });
                }
                if let Some(why) = err {
                    children.push(Node::Alert(ui(
                        "phoenix-text-replace-bad-regex",
                        &[("why", why)],
                    )));
                }
                for (rf, label, val) in [
                    (
                        RuleField::Replace,
                        plain("phoenix-text-replace-replace"),
                        &rule.replace,
                    ),
                    (
                        RuleField::OnlyIfIncludes,
                        plain("phoenix-text-replace-only-if"),
                        &rule.only_if_includes,
                    ),
                ] {
                    children.push(Node::Label {
                        text: label,
                        reset: None,
                    });
                    children.push(Node::Field {
                        id: FieldId::TextReplace(Field::Rule(rf)),
                        value: val.clone(),
                        shown: if val.is_empty() {
                            plain("phoenix-section-empty")
                        } else {
                            val.clone()
                        },
                    });
                }
                children.push(Node::Buttons(vec![button(
                    plain("phoenix-text-replace-delete"),
                    ButtonTone::Danger,
                    SectionPress::TextReplace(Press::Delete(kind, orig_index)),
                )]));
            }
            nodes.push(toned(tone, children));
        }

        nodes.push(Node::Buttons(vec![button(
            plain("phoenix-text-replace-add"),
            ButtonTone::Primary,
            SectionPress::TextReplace(Press::Add(kind, list.len())),
        )]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::section::presses;
    use std::collections::HashSet;

    fn ui(key: &str, vars: &[(&str, &str)]) -> String {
        if vars.is_empty() {
            return key.to_string();
        }
        let args: Vec<String> = vars.iter().map(|(k, v)| format!("{k}={v}")).collect();
        format!("{key}[{}]", args.join(","))
    }

    fn all_texts(nodes: &[Node]) -> Vec<String> {
        let mut out = Vec::new();
        for node in nodes {
            match node {
                Node::Heading(t) | Node::Text(t) | Node::Muted(t) | Node::Alert(t) => {
                    out.push(t.clone())
                }
                Node::Label { text, .. } => out.push(text.clone()),
                Node::Buttons(b) => out.extend(b.iter().map(|b| b.label.clone())),
                Node::Field { value, shown, .. } => out.extend([value.clone(), shown.clone()]),
                Node::Card { children, .. } => out.extend(all_texts(children)),
                _ => {}
            }
        }
        out
    }

    #[test]
    fn config_round_trip_and_camel_case_aliases() {
        let cfg: Config = toml::from_str(
            r##"
[plugins.text_replace]
enabled = true
stringRules = [{ name = "typo", find = "teh", replace = "the", onlyIfIncludes = "cat" }]
regex_rules = [{ find = "\\d+", replace = "#" }]
"##,
        )
        .unwrap();
        let rules = Rules::from_config(&cfg);
        assert_eq!(
            rules.string,
            [Rule {
                name: "typo".into(),
                find: "teh".into(),
                replace: "the".into(),
                only_if_includes: "cat".into(),
            }]
        );
        assert_eq!(
            rules.regex,
            [Rule {
                name: String::new(),
                find: r"\d+".into(),
                replace: "#".into(),
                only_if_includes: String::new(),
            }]
        );

        let mut cfg = cfg;
        apply_edit(
            &mut cfg,
            &Edit::SetField {
                kind: RuleKind::String,
                index: 0,
                field: RuleField::Replace,
                value: "THE".into(),
            },
        )
        .unwrap();
        // Canonical snake_case key written; camelCase alias dropped.
        assert!(cfg.plugins["text_replace"].contains_key("string_rules"));
        assert!(!cfg.plugins["text_replace"].contains_key("stringRules"));
        let reloaded: Config = toml::from_str(&toml::to_string_pretty(&cfg).unwrap()).unwrap();
        assert_eq!(Rules::from_config(&reloaded).string[0].replace, "THE");
    }

    #[test]
    fn add_set_move_and_delete_edits() {
        let mut cfg = Config::default();
        apply_edit(&mut cfg, &Edit::Add(RuleKind::String)).unwrap();
        apply_edit(&mut cfg, &Edit::Add(RuleKind::String)).unwrap();
        apply_edit(
            &mut cfg,
            &Edit::SetField {
                kind: RuleKind::String,
                index: 0,
                field: RuleField::Find,
                value: "first".into(),
            },
        )
        .unwrap();
        apply_edit(
            &mut cfg,
            &Edit::SetField {
                kind: RuleKind::String,
                index: 1,
                field: RuleField::Find,
                value: "second".into(),
            },
        )
        .unwrap();
        apply_edit(
            &mut cfg,
            &Edit::Move {
                kind: RuleKind::String,
                index: 1,
                up: true,
            },
        )
        .unwrap();
        let list = Rules::from_config(&cfg).string;
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].find, "second");
        assert_eq!(list[1].find, "first");

        apply_edit(
            &mut cfg,
            &Edit::Delete {
                kind: RuleKind::String,
                index: 0,
            },
        )
        .unwrap();
        let list = Rules::from_config(&cfg).string;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].find, "first");
    }

    #[test]
    fn search_filters_rules_and_hides_move_buttons() {
        let rules = Rules {
            string: vec![
                Rule {
                    name: "Alpha".into(),
                    find: "a".into(),
                    replace: "b".into(),
                    only_if_includes: String::new(),
                },
                Rule {
                    name: "Beta".into(),
                    find: "c".into(),
                    replace: "d".into(),
                    only_if_includes: String::new(),
                },
            ],
            regex: Vec::new(),
        };
        let mut editor = Editor::default();
        let mut nodes = Vec::new();
        editor.draw(&mut nodes, &rules, &ui);
        let ps = presses(&nodes);
        assert!(ps.contains(&&SectionPress::TextReplace(Press::Move {
            kind: RuleKind::String,
            index: 0,
            up: false
        })));

        assert!(
            editor
                .typed(&Field::Search(RuleKind::String), "beta")
                .is_none()
        );
        let mut filtered = Vec::new();
        editor.draw(&mut filtered, &rules, &ui);
        let ps = presses(&filtered);
        assert!(
            !ps.iter()
                .any(|p| matches!(p, SectionPress::TextReplace(Press::Move { .. })))
        );
        assert!(ps.contains(&&SectionPress::TextReplace(Press::Toggle(
            RuleKind::String,
            1
        ))));
        assert!(!ps.contains(&&SectionPress::TextReplace(Press::Toggle(
            RuleKind::String,
            0
        ))));
    }

    #[test]
    fn live_tester_applies_unescaped_newlines_and_regex_rules() {
        let rules = Rules {
            string: vec![Rule {
                name: String::new(),
                find: ";".into(),
                replace: r"\n".into(),
                only_if_includes: String::new(),
            }],
            regex: vec![Rule {
                name: String::new(),
                find: r"/\d+/gi".into(),
                replace: "#".into(),
                only_if_includes: String::new(),
            }],
        };
        let mut editor = Editor::default();
        assert!(editor.typed(&Field::Test, "a1;b22").is_none());
        let mut nodes = Vec::new();
        editor.draw(&mut nodes, &rules, &ui);
        assert!(all_texts(&nodes).contains(&"a#\nb#".to_string()));
    }

    #[test]
    fn invalid_regex_shows_alert_and_presses_are_unique() {
        let rules = Rules {
            string: vec![Rule::default()],
            regex: vec![
                Rule {
                    name: "Broken".into(),
                    find: "(unclosed".into(),
                    replace: "x".into(),
                    only_if_includes: String::new(),
                },
                Rule {
                    name: "Good".into(),
                    find: "a".into(),
                    replace: "b".into(),
                    only_if_includes: String::new(),
                },
            ],
        };
        let mut editor = Editor::default();
        let mut opening = 0;
        assert!(
            editor
                .press(&Press::Toggle(RuleKind::Regex, 0), &mut opening)
                .is_none()
        );
        assert_eq!(opening, 1);

        let mut nodes = Vec::new();
        editor.draw(&mut nodes, &rules, &ui);
        assert!(
            all_texts(&nodes)
                .iter()
                .any(|t| t.starts_with("phoenix-text-replace-bad-regex["))
        );
        let ps = presses(&nodes);
        let unique: HashSet<&&SectionPress> = ps.iter().collect();
        assert_eq!(unique.len(), ps.len());
    }

    #[test]
    fn expanded_and_opening_track_toggle_add_move_and_delete() {
        let mut editor = Editor::default();
        let mut opening = 0;

        assert!(matches!(
            editor.press(&Press::Add(RuleKind::String, 0), &mut opening),
            Some(Effect::TextReplace(Edit::Add(RuleKind::String)))
        ));
        assert_eq!(editor.expanded, Some((RuleKind::String, 0)));
        assert_eq!(opening, 1);

        assert!(matches!(
            editor.typed(&Field::Rule(RuleField::Find), "hi"),
            Some(Effect::TextReplace(Edit::SetField {
                kind: RuleKind::String,
                index: 0,
                field: RuleField::Find,
                ..
            }))
        ));

        assert!(matches!(
            editor.press(
                &Press::Move {
                    kind: RuleKind::String,
                    index: 0,
                    up: false
                },
                &mut opening
            ),
            Some(Effect::TextReplace(Edit::Move {
                kind: RuleKind::String,
                index: 0,
                up: false
            }))
        ));
        assert_eq!(editor.expanded, Some((RuleKind::String, 1)));
        assert_eq!(opening, 2);

        assert!(matches!(
            editor.press(&Press::Delete(RuleKind::String, 1), &mut opening),
            Some(Effect::TextReplace(Edit::Delete {
                kind: RuleKind::String,
                index: 1
            }))
        ));
        assert_eq!(editor.expanded, None);
        assert_eq!(opening, 3);
    }

    #[test]
    fn live_tester_caps_expanding_output_and_reports_oversized_regex() {
        let rules = Rules {
            string: vec![
                Rule {
                    name: String::new(),
                    find: "a".into(),
                    replace: "aaaa".into(),
                    only_if_includes: String::new(),
                };
                20
            ],
            regex: vec![Rule {
                name: "Huge".into(),
                find: "a{1000000}".into(),
                replace: "b".into(),
                only_if_includes: String::new(),
            }],
        };
        let mut editor = Editor::default();
        editor.typed(&Field::Test, "a");
        let mut nodes = Vec::new();
        editor.draw(&mut nodes, &rules, &ui);
        let texts = all_texts(&nodes);
        assert!(
            texts
                .iter()
                .any(|t| t.len() == phoecord_plugins::text_replace::MAX_OUTPUT)
        );
        assert!(
            texts
                .iter()
                .any(|t| t.starts_with("phoenix-text-replace-bad-regex["))
        );
    }
}
