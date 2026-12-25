//! TextReplace: your own find/replace rules applied to the messages you send (Vencord: TextReplace).
//!
//! Ported from Vencord `src/plugins/textReplace/index.tsx` (GPL-3.0-or-later, Copyright (c) 2023
//! Vendicated and contributors; authors AutumnVN, TheKodeToad). `applyRules` and `stringToRegex`
//! are translated one to one; the settings editor and the rule tester are UI (Phase 2).
//!
//! Settings (`[plugins.text_replace]`), Vencord's names in snake_case. Each is a list of tables
//! with `find`, `replace`, `only_if_includes` (optional) and `name` (ignored):
//! - `string_rules`: plain text find/replace (every occurrence).
//! - `regex_rules`: `find` is a regex, written `pattern` or `/pattern/flags`. Without flags it is
//!   global (like Vencord); with flags it is global only when they contain `g`.
//!
//! Differences from Vencord, all caused by the regex engine: rules use the Rust `regex` crate, so
//! JavaScript-only syntax (look-around, back-references) makes a rule invalid; the flag `y` is
//! unsupported (rule invalid), `u` and `v` are accepted and ignored. An invalid rule is skipped and
//! logged once. `$1`, `$<name>`, `$&`, `` $` ``, `$'` and `$$` in `replace` work as in JavaScript.
//!
//! Vencord applies the rules on send only; this plugin also applies them to message edits, as the
//! task asked. Messages in Vencord's rule-sharing channel are left alone, as in Vencord.

use phoecord_core::route::message_route_channel;
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Val, Verdict};
use regex::{Captures, Regex, RegexBuilder};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// Plugin id in `config.toml` and manifests.
pub const PLUGIN_ID: &str = "text_replace";
/// Setting key for plain string replacement rules.
pub const STRING_RULES: &str = "string_rules";
/// Setting key for regex replacement rules.
pub const REGEX_RULES: &str = "regex_rules";
const STRING_RULES_CAMEL: &str = "stringRules";
const REGEX_RULES_CAMEL: &str = "regexRules";
const REGEX_SIZE_LIMIT: usize = 1 << 20;
/// Maximum byte length of transformed output to prevent exponential rule expansion.
pub const MAX_OUTPUT: usize = 16 * 1024;

/// Vencord's `#textreplace-rules` channel: rules are shared there, applying them would be messy.
const RULES_CHANNEL: u64 = 1102784112584040479;

pub struct TextReplace {
    manifest: Manifest,
    /// Problems already logged.
    reported: Mutex<HashSet<String>>,
    compiled: Mutex<CompiledRules>,
}

impl TextReplace {
    pub fn new() -> TextReplace {
        TextReplace {
            manifest: {
                let mut m = Manifest::new(
                    PLUGIN_ID,
                    "TextReplace",
                    env!("CARGO_PKG_VERSION"),
                    "Replace text in the messages you send",
                );
                m.authors = vec!["Cheterin Group".into()];
                m.vencord = Some("TextReplace".into());
                m
            },
            reported: Mutex::new(HashSet::new()),
            compiled: Mutex::new(CompiledRules::default()),
        }
    }
}

impl Default for TextReplace {
    fn default() -> Self {
        Self::new()
    }
}

/// `POST /channels/{id}/messages` (send) and `PATCH /channels/{id}/messages/{id}` (edit).
pub(crate) fn is_message_send(method: &str, route: &str) -> bool {
    let seg: Vec<&str> = route.trim_matches('/').split('/').collect();
    matches!(
        (method, seg.as_slice()),
        ("POST", ["channels", _, "messages"]) | ("PATCH", ["channels", _, "messages", _])
    )
}

/// One rule of either list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub find: String,
    pub replace: String,
    pub only_if_includes: String,
}

fn rules(host: &dyn Host, key: &str, alias: &str) -> Vec<Rule> {
    let Some(list) = host.setting(key).or_else(|| host.setting(alias)) else {
        return Vec::new();
    };
    let text = |r: &Val, k: &str| r.get(k).and_then(Val::as_str).unwrap_or("").to_string();
    list.as_list()
        .iter()
        .map(|r| {
            let only_if_includes = match text(r, "only_if_includes") {
                s if s.is_empty() => text(r, "onlyIfIncludes"),
                s => s,
            };
            Rule {
                find: text(r, "find"),
                // Vencord: `replace.replaceAll("\\n", "\n")`.
                replace: text(r, "replace").replace("\\n", "\n"),
                only_if_includes,
            }
        })
        .collect()
}

/// What a match looks like to a JavaScript replacement string.
struct Match<'a> {
    text: &'a str,
    start: usize,
    end: usize,
    /// The regex and captures, `None` for a string pattern (which has no groups).
    caps: Option<(&'a Regex, &'a Captures<'a>)>,
}

fn floor_char_boundary(s: &str, max: usize) -> usize {
    if max >= s.len() {
        return s.len();
    }
    let mut i = max;
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Appends `s` to `out` up to `limit` bytes. Returns `true` if all of `s` fit.
fn push_capped(out: &mut String, s: &str, limit: usize) -> bool {
    let rem = limit.saturating_sub(out.len());
    if s.len() <= rem {
        out.push_str(s);
        true
    } else {
        out.push_str(&s[..floor_char_boundary(s, rem)]);
        false
    }
}

/// JavaScript's replacement patterns: `$$`, `$&`, `` $` ``, `$'`, `$n`, `$nn`, `$<name>`. Anything
/// else after a `$` stays literal, as in JavaScript.
fn expand(rep: &str, out: &mut String, m: &Match, limit: usize) -> bool {
    let groups = m.caps.map_or(0, |(_, c)| c.len() - 1);
    let b = rep.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if out.len() >= limit {
            return false;
        }
        if b[i] != b'$' || i + 1 >= b.len() {
            let ch = rep[i..].chars().next().unwrap();
            if out.len() + ch.len_utf8() > limit {
                return false;
            }
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        match b[i + 1] {
            b'$' => {
                if !push_capped(out, "$", limit) {
                    return false;
                }
                i += 2;
            }
            b'&' => {
                if !push_capped(out, &m.text[m.start..m.end], limit) {
                    return false;
                }
                i += 2;
            }
            b'`' => {
                if !push_capped(out, &m.text[..m.start], limit) {
                    return false;
                }
                i += 2;
            }
            b'\'' => {
                if !push_capped(out, &m.text[m.end..], limit) {
                    return false;
                }
                i += 2;
            }
            d @ b'0'..=b'9' => {
                let one = (d - b'0') as usize;
                let two = b
                    .get(i + 2)
                    .filter(|c| c.is_ascii_digit())
                    .map(|c| one * 10 + (c - b'0') as usize);
                let (n, len) = match two {
                    Some(n) if (1..=groups).contains(&n) => (n, 3),
                    _ if (1..=groups).contains(&one) => (one, 2),
                    _ => {
                        if !push_capped(out, "$", limit) {
                            return false;
                        }
                        i += 1;
                        continue;
                    }
                };
                if let Some(g) = m.caps.and_then(|(_, c)| c.get(n))
                    && !push_capped(out, g.as_str(), limit)
                {
                    return false;
                }
                i += len;
            }
            b'<' => {
                let name = rep[i + 2..].find('>').map(|e| &rep[i + 2..i + 2 + e]);
                match (name, m.caps) {
                    (Some(name), Some((re, c)))
                        if re.capture_names().flatten().any(|n| n == name) =>
                    {
                        if let Some(g) = c.name(name)
                            && !push_capped(out, g.as_str(), limit)
                        {
                            return false;
                        }
                        i += name.len() + 3;
                    }
                    _ => {
                        if !push_capped(out, "$", limit) {
                            return false;
                        }
                        i += 1;
                    }
                }
            }
            _ => {
                if !push_capped(out, "$", limit) {
                    return false;
                }
                i += 1;
            }
        }
    }
    true
}

/// JavaScript `text.replaceAll(find, replace)` for a string pattern.
/// Returns `(result, truncated)`.
fn replace_all_str(text: &str, find: &str, replace: &str, limit: usize) -> (String, bool) {
    let mut out = String::with_capacity(text.len().min(limit));
    let mut last = 0;
    for (at, found) in text.match_indices(find) {
        if !push_capped(&mut out, &text[last..at], limit) {
            return (out, true);
        }
        let m = Match {
            text,
            start: at,
            end: at + found.len(),
            caps: None,
        };
        if !expand(replace, &mut out, &m, limit) {
            return (out, true);
        }
        last = m.end;
    }
    let fit = push_capped(&mut out, &text[last..], limit);
    (out, !fit)
}

/// Vencord's `stringToRegex` split into pattern and flags: `pattern` or `/pattern/flags`; with no
/// `/flags` the flags are `g`.
fn split_regex(s: &str) -> (&str, &str) {
    let start = usize::from(s.starts_with('/') && s.len() > 1);
    let is_flags = |f: &str| f.chars().all(|c| "gimsuyv".contains(c));
    for (p, c) in s.char_indices() {
        if p > start && c == '/' && is_flags(&s[p + 1..]) {
            return (&s[start..p], &s[p + 1..]);
        }
    }
    (&s[start..], "g")
}

/// Why `find` is not a valid regex rule (`None` when it is empty or valid).
pub fn regex_error(find: &str) -> Option<String> {
    (!find.is_empty()).then(|| compile(find).err()).flatten()
}

/// A compiled regex rule and whether it replaces every match.
fn compile(find: &str) -> Result<(Regex, bool), String> {
    let (pattern, flags) = split_regex(find);
    let mut b = RegexBuilder::new(pattern);
    b.size_limit(REGEX_SIZE_LIMIT);
    for f in flags.chars() {
        match f {
            'i' => b.case_insensitive(true),
            'm' => b.multi_line(true),
            's' => b.dot_matches_new_line(true),
            'g' | 'u' | 'v' => &mut b,
            other => return Err(format!("flag `{other}` is not supported")),
        };
    }
    let re = b.build().map_err(|e| e.to_string())?;
    Ok((re, flags.contains('g')))
}

fn replace_regex(
    text: &str,
    re: &Regex,
    global: bool,
    replace: &str,
    limit: usize,
) -> (String, bool) {
    let mut out = String::with_capacity(text.len().min(limit));
    let mut last = 0;
    for caps in re.captures_iter(text) {
        let whole = caps.get(0).unwrap();
        if !push_capped(&mut out, &text[last..whole.start()], limit) {
            return (out, true);
        }
        let m = Match {
            text,
            start: whole.start(),
            end: whole.end(),
            caps: Some((re, &caps)),
        };
        if !expand(replace, &mut out, &m, limit) {
            return (out, true);
        }
        last = whole.end();
        if !global {
            break;
        }
    }
    let fit = push_capped(&mut out, &text[last..], limit);
    (out, !fit)
}

fn skipped(r: &Rule, content: &str) -> bool {
    r.find.is_empty() || (!r.only_if_includes.is_empty() && !content.contains(&r.only_if_includes))
}

type CachedRegex = Option<Result<(Regex, bool), String>>;

struct CompiledRegex {
    rule: Rule,
    compiled: CachedRegex,
}

/// Cached compiled rules for both runtime rewriting and the live settings tester.
#[derive(Default)]
pub struct CompiledRules {
    string_rules: Vec<Rule>,
    regex_rules: Vec<CompiledRegex>,
}

impl CompiledRules {
    /// Updates cached rules when `string_rules` or `regex_rules` changed, reusing already
    /// compiled regexes for unchanged patterns.
    pub fn update(&mut self, string_rules: Vec<Rule>, regex_rules: Vec<Rule>) {
        if self.string_rules == string_rules
            && self.regex_rules.len() == regex_rules.len()
            && self
                .regex_rules
                .iter()
                .zip(&regex_rules)
                .all(|(c, r)| &c.rule == r)
        {
            return;
        }
        self.string_rules = string_rules;
        let mut prev: HashMap<String, CachedRegex> = self
            .regex_rules
            .drain(..)
            .map(|c| (c.rule.find, c.compiled))
            .collect();
        self.regex_rules = regex_rules
            .into_iter()
            .map(|rule| {
                let compiled = if rule.find.is_empty() {
                    None
                } else {
                    prev.remove(&rule.find)
                        .flatten()
                        .or_else(|| Some(compile(&rule.find)))
                };
                CompiledRegex { rule, compiled }
            })
            .collect();
    }

    /// Cached compilation error for the regex rule at `index`, if any.
    pub fn regex_error(&self, index: usize) -> Option<&str> {
        self.regex_rules
            .get(index)?
            .compiled
            .as_ref()?
            .as_ref()
            .err()
            .map(String::as_str)
    }

    /// Applies the cached rules to `content`, capping expanded output at [`MAX_OUTPUT`] bytes.
    pub fn apply(&self, content: &str, invalid: &mut dyn FnMut(&str, &str)) -> String {
        if content.is_empty() {
            return String::new();
        }
        let mut content = content.to_string();
        let mut capped = false;
        for r in &self.string_rules {
            if skipped(r, &content) {
                continue;
            }
            let (padded, truncated) =
                replace_all_str(&format!(" {content} "), &r.find, &r.replace, MAX_OUTPUT + 2);
            // `.replace(/^\s|\s$/g, "")`: one whitespace character off each end.
            let mut s = padded.as_str();
            if let Some(rest) = s.strip_prefix(char::is_whitespace) {
                s = rest;
            }
            if !truncated && let Some(rest) = s.strip_suffix(char::is_whitespace) {
                s = rest;
            }
            let cut = floor_char_boundary(s, MAX_OUTPUT);
            let over = cut < s.len();
            content = s[..cut].to_string();
            if truncated || over {
                capped = true;
                break;
            }
        }
        if !capped {
            for cr in &self.regex_rules {
                if skipped(&cr.rule, &content) {
                    continue;
                }
                match &cr.compiled {
                    Some(Ok((re, global))) => {
                        let (next, truncated) =
                            replace_regex(&content, re, *global, &cr.rule.replace, MAX_OUTPUT);
                        content = next;
                        if truncated {
                            break;
                        }
                    }
                    Some(Err(e)) => invalid(&cr.rule.find, e),
                    None => {}
                }
            }
        }
        content.trim().to_string()
    }
}

/// Vencord's `applyRules`. `invalid` receives `(find, reason)` for every regex rule that cannot be
/// compiled.
pub fn apply_rules(
    content: &str,
    string_rules: &[Rule],
    regex_rules: &[Rule],
    invalid: &mut dyn FnMut(&str, &str),
) -> String {
    if content.is_empty() {
        return String::new();
    }
    let mut compiled = CompiledRules::default();
    compiled.update(string_rules.to_vec(), regex_rules.to_vec());
    compiled.apply(content, invalid)
}

impl Plugin for TextReplace {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        matches!(event, EventKind::RestRequest { method, route } if is_message_send(method, route))
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        let Event::RestRequest {
            method,
            route,
            body: Some(body),
        } = event
        else {
            return Verdict::Pass;
        };
        if !is_message_send(method, route) || message_route_channel(route) == Some(RULES_CHANNEL) {
            return Verdict::Pass;
        }
        let Some(content) = body.get_mut("content") else {
            return Verdict::Pass;
        };
        let Some(old) = content.as_str() else {
            return Verdict::Pass;
        };
        let (strings, regexes) = (
            rules(host, STRING_RULES, STRING_RULES_CAMEL),
            rules(host, REGEX_RULES, REGEX_RULES_CAMEL),
        );
        let mut problems = Vec::new();
        let new = {
            let mut compiled = self.compiled.lock().unwrap_or_else(|e| e.into_inner());
            compiled.update(strings, regexes);
            compiled.apply(old, &mut |find, why| {
                problems.push(format!(
                    "TextReplace: invalid regex `{find}` skipped: {why}"
                ));
            })
        };
        let changed = new != old;
        if changed {
            *content = content.str_like(&new);
        }
        let mut reported = self.reported.lock().unwrap();
        for p in problems {
            if reported.insert(p.clone()) {
                host.log(&p);
            }
        }
        if changed {
            Verdict::Changed
        } else {
            Verdict::Pass
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Cfg, j};
    use phoecord_plugin_runtime::{Chain, Outcome};

    fn rule(find: &str, replace: &str) -> Rule {
        Rule {
            find: find.into(),
            replace: replace.into(),
            only_if_includes: String::new(),
        }
    }

    fn apply(text: &str, s: &[Rule], r: &[Rule]) -> String {
        apply_rules(text, s, r, &mut |_, _| {})
    }

    #[test]
    fn matches_send_and_edit_only() {
        assert!(is_message_send("POST", "/channels/1/messages"));
        assert!(is_message_send("PATCH", "/channels/1/messages/2"));
        assert!(!is_message_send("GET", "/channels/1/messages"));
        assert!(!is_message_send("POST", "/channels/1/messages/2"));
        assert!(!is_message_send("POST", "/channels/1/typing"));
    }

    #[test]
    fn string_rules_replace_every_occurrence() {
        let s = [rule("teh", "the"), rule("(c)", "©")];
        assert_eq!(apply("teh cat, teh dog (c)", &s, &[]), "the cat, the dog ©");
        // Empty find is skipped; only_if_includes gates a rule.
        let mut gated = rule("a", "b");
        gated.only_if_includes = "zzz".into();
        assert_eq!(apply("aaa", &[rule("", "x"), gated], &[]), "aaa");
        // Whitespace around the message is trimmed.
        assert_eq!(apply("  hi  ", &[], &[]), "hi");
        assert_eq!(apply("a;b", &[rule(";", "\n")], &[]), "a\nb");
        assert_eq!(apply("x", &[rule("x", "$&$&-$$")], &[]), "xx-$");
    }

    #[test]
    fn regex_rules_follow_vencords_flag_rule() {
        // No flags: global.
        assert_eq!(apply("a1 b22", &[], &[rule(r"\d+", "#")]), "a# b#");
        // `/…/i` has flags but no `g`: first match only, case-insensitive.
        assert_eq!(apply("Aa aA", &[], &[rule("/a/i", "x")]), "xa aA");
        assert_eq!(apply("Aa aA", &[], &[rule("/a/gi", "x")]), "xx xx");
        // Groups, named groups, and `$` that is not a group.
        assert_eq!(
            apply("john smith", &[], &[rule(r"(\w+) (\w+)", "$2, $1")]),
            "smith, john"
        );
        assert_eq!(
            apply(
                "2024-05",
                &[],
                &[rule(r"(?P<y>\d+)-(?P<m>\d+)", "$<m>/$<y>")]
            ),
            "05/2024"
        );
        assert_eq!(apply("a", &[], &[rule("a", "$5 $")]), "$5 $");
        // A slash inside the pattern that is not followed by flags belongs to the pattern.
        assert_eq!(apply("a/b", &[], &[rule("a/b", "x")]), "x");
    }

    #[test]
    fn invalid_regex_is_skipped_and_reported() {
        let mut seen = Vec::new();
        let out = apply_rules(
            "keep",
            &[],
            &[
                rule("(unclosed", "x"),
                rule("/a/y", "x"),
                rule("(?<=k)e", "x"),
            ],
            &mut |f, _| seen.push(f.to_string()),
        );
        assert_eq!(out, "keep");
        assert_eq!(seen, ["(unclosed", "/a/y", "(?<=k)e"]);
    }

    fn cfg() -> Cfg {
        Cfg::default()
            .with(
                "string_rules",
                j(r#"[{"name":"","find":"teh","replace":"the","only_if_includes":""}]"#),
            )
            .with(
                "regex_rules",
                j(r#"[{"find":"(bad","replace":"x"},{"find":"\\bcolour\\b","replace":"color"}]"#),
            )
    }

    #[test]
    fn chain_rewrites_send_and_edit_and_logs_invalid_once() {
        let chain = Chain::new(vec![Box::new(TextReplace::new())]);
        let mut h = cfg();
        let mut body = j(r#"{"content":"teh colour","nonce":"1"}"#);
        let out = chain.rest_request(&mut h, "POST", "/channels/9/messages", Some(&mut body));
        assert_eq!(out, Outcome::Changed);
        assert_eq!(body.str_at(&["content"]), Some("the color"));
        assert_eq!(body.str_at(&["nonce"]), Some("1"));

        let mut edit = j(r#"{"content":"teh"}"#);
        let out = chain.rest_request(&mut h, "PATCH", "/channels/9/messages/5", Some(&mut edit));
        assert_eq!(out, Outcome::Changed);
        assert_eq!(edit.str_at(&["content"]), Some("the"));
        // (The runtime also logs a plugin run that took 5 ms or more, "slow: ...": not counted.)
        let logs: Vec<_> = h.logs.iter().filter(|l| !l.starts_with("slow: ")).collect();
        assert_eq!(logs.len(), 1, "{:?}", h.logs);

        let mut same = j(r#"{"content":"fine"}"#);
        let out = chain.rest_request(&mut h, "POST", "/channels/9/messages", Some(&mut same));
        assert_eq!(out, Outcome::Untouched);
        // The rule-sharing channel is left alone.
        let mut shared = j(r#"{"content":"teh"}"#);
        let route = format!("/channels/{RULES_CHANNEL}/messages");
        let out = chain.rest_request(&mut h, "POST", &route, Some(&mut shared));
        assert_eq!(out, Outcome::Untouched);
    }

    #[test]
    fn regex_error_reports_invalid_patterns_and_accepts_empty_or_valid() {
        assert_eq!(regex_error(""), None);
        assert_eq!(regex_error(r"/\d+/gi"), None);
        assert!(regex_error("(unclosed").is_some());
        assert!(regex_error("/a/y").is_some_and(|e| e.contains("flag `y` is not supported")));
    }

    #[test]
    fn rules_fall_back_to_camel_case_only_if_includes() {
        let mut h = Cfg::default().with(
            STRING_RULES,
            j(r#"[{"find":"teh","replace":"the","onlyIfIncludes":"trigger"}]"#),
        );
        let chain = Chain::new(vec![Box::new(TextReplace::new())]);
        let mut skipped = j(r#"{"content":"teh cat"}"#);
        assert_eq!(
            chain.rest_request(&mut h, "POST", "/channels/9/messages", Some(&mut skipped)),
            Outcome::Untouched
        );
        let mut matched = j(r#"{"content":"teh trigger"}"#);
        assert_eq!(
            chain.rest_request(&mut h, "POST", "/channels/9/messages", Some(&mut matched)),
            Outcome::Changed
        );
        assert_eq!(matched.str_at(&["content"]), Some("the trigger"));
    }

    #[test]
    fn chain_reads_camel_case_rule_list_keys() {
        let mut h = Cfg::default()
            .with(
                STRING_RULES_CAMEL,
                j(r#"[{"name":"","find":"teh","replace":"the","onlyIfIncludes":""}]"#),
            )
            .with(
                REGEX_RULES_CAMEL,
                j(r#"[{"find":"\\bcolour\\b","replace":"color"}]"#),
            );
        let chain = Chain::new(vec![Box::new(TextReplace::new())]);
        let mut body = j(r#"{"content":"teh colour"}"#);
        assert_eq!(
            chain.rest_request(&mut h, "POST", "/channels/9/messages", Some(&mut body)),
            Outcome::Changed
        );
        assert_eq!(body.str_at(&["content"]), Some("the color"));

        let mut edit = j(r#"{"content":"teh"}"#);
        assert_eq!(
            chain.rest_request(&mut h, "PATCH", "/channels/9/messages/1", Some(&mut edit)),
            Outcome::Changed
        );
        assert_eq!(edit.str_at(&["content"]), Some("the"));
    }

    #[test]
    fn regex_size_limit_rejects_oversized_pattern() {
        let pattern = "a{1000000}";
        assert!(regex_error(pattern).is_some());
        let mut seen = Vec::new();
        let out = apply_rules("aaa", &[], &[rule(pattern, "b")], &mut |f, _| {
            seen.push(f.to_string())
        });
        assert_eq!(out, "aaa");
        assert_eq!(seen, [pattern]);
    }

    #[test]
    fn apply_rules_caps_exponential_output_growth() {
        let s_rules = vec![rule("a", "aaaa"); 20];
        let out = apply("a", &s_rules, &[]);
        assert_eq!(out.len(), MAX_OUTPUT);
        assert!(out.chars().all(|c| c == 'a'));

        let r_rules = vec![rule("/a/g", "aaaa"); 20];
        let out = apply("a", &[], &r_rules);
        assert_eq!(out.len(), MAX_OUTPUT);
        assert!(out.chars().all(|c| c == 'a'));

        let utf8_rules = vec![rule("🦀", "🦀🦀🦀🦀"); 20];
        let out = apply("🦀", &utf8_rules, &[]);
        assert!(out.len() <= MAX_OUTPUT);
        assert!(out.len() >= MAX_OUTPUT - 3);
        assert!(out.chars().all(|c| c == '🦀'));
    }

    #[test]
    fn compiled_rules_caches_and_updates_errors() {
        let mut cache = CompiledRules::default();
        cache.update(
            vec![rule("a", "b")],
            vec![rule("(bad", "x"), rule("", "y"), rule(r"\d+", "#")],
        );
        assert!(cache.regex_error(0).is_some());
        assert_eq!(cache.regex_error(1), None);
        assert_eq!(cache.regex_error(2), None);
        assert_eq!(cache.regex_error(99), None);

        let mut errs = Vec::new();
        assert_eq!(
            cache.apply("a1", &mut |f, _| errs.push(f.to_string())),
            "b#"
        );
        assert_eq!(errs, ["(bad"]);

        cache.update(vec![rule("a", "b")], vec![rule(r"\d+", "#")]);
        assert_eq!(cache.regex_error(0), None);
        errs.clear();
        assert_eq!(
            cache.apply("a1", &mut |f, _| errs.push(f.to_string())),
            "b#"
        );
        assert!(errs.is_empty());
    }
}
