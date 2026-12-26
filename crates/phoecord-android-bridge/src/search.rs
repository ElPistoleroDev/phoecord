//! What some requests of the app's look like, for the log: which route they take and which fields
//! they have, never what is in them. They are message searches, which BetterSearch rests on, and
//! the last messages of private channels (`route::is_preload`), whose form is read in the
//! community's documentation and not seen (5.4.2).

use std::collections::BTreeSet;
use std::sync::Mutex;

use phoecord_core::Val;
use serde_json::Value;

/// No more forms than this are told: a search has a handful.
const MOST: usize = 24;
/// No search is longer.
const MAX_BODY: usize = 64 * 1024;

/// Whether `route` searches messages, in any form.
pub fn is_search(route: &str) -> bool {
    let mut parts = route.split('/');
    parts.any(|p| p == "messages") && parts.any(|p| p.starts_with("search"))
}

/// A name of Discord's own: small letters and lines. Anything else may be an id or a text.
fn name(text: &str) -> &str {
    let own = |b: u8| b.is_ascii_lowercase() || matches!(b, b'_' | b'-' | b'@');
    let known = (1..=32).contains(&text.len()) && text.bytes().all(own);
    if known { text } else { "?" }
}

/// The names in `value` and what kind of thing each holds.
fn kinds(value: &Value, depth: u8) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(_) => "bool".into(),
        Value::Number(_) => "number".into(),
        Value::String(_) => "text".into(),
        Value::Array(_) | Value::Object(_) if depth == 0 => "...".into(),
        Value::Array(list) => {
            let kinds: BTreeSet<String> = list.iter().map(|v| kinds(v, depth - 1)).collect();
            format!("[{}]", Vec::from_iter(kinds).join(" | "))
        }
        Value::Object(map) => {
            let fields = map.iter();
            let fields: BTreeSet<String> = fields
                .map(|(key, value)| format!("{} {}", name(key), kinds(value, depth - 1)))
                .collect();
            format!("{{{}}}", Vec::from_iter(fields).join(", "))
        }
    }
}

/// The form of a search: method, route, names in the query and in the body.
pub fn form(method: &str, route: &str, query: Option<&str>, body: &[u8]) -> String {
    let route: Vec<&str> = route.split('/').skip(1).map(name).collect();
    let mut form = format!("{method} /{}", route.join("/"));
    let pairs = query.unwrap_or_default().split('&');
    let keys: BTreeSet<&str> = pairs
        .filter(|pair| !pair.is_empty())
        .map(|pair| name(pair.split('=').next().unwrap_or_default()))
        .collect();
    if !keys.is_empty() {
        form += &format!(", query {}", Vec::from_iter(keys).join(" "));
    }
    if !body.is_empty() {
        let json = (body.len() <= MAX_BODY).then(|| serde_json::from_slice(body).ok());
        let kinds = json.flatten().map(|v| kinds(&v, 6));
        form += &format!(", body {}", kinds.as_deref().unwrap_or("not read"));
    }
    form
}

/// The form of an answer that lists messages: the names in all of them together, and `known` if
/// it is what plugins are shown.
pub fn list_form(body: &[u8]) -> String {
    let Ok(value) = serde_json::from_slice::<Value>(body) else {
        return "not read".into();
    };
    let known = phoecord_core::route::is_preloaded(&Val::from_json(value.clone()));
    let form = match &value {
        Value::Array(list) if list.iter().all(Value::is_object) => {
            let maps = list.iter().filter_map(Value::as_object);
            let names: BTreeSet<&str> = maps.flat_map(|m| m.keys()).map(|key| name(key)).collect();
            format!("[{{{}}}]", Vec::from_iter(names).join(", "))
        }
        other => kinds(other, 3),
    };
    format!("{form}, {}", if known { "known" } else { "not known" })
}

/// The forms seen, each told once.
#[derive(Default)]
pub struct Forms(Mutex<Seen>);

#[derive(Default)]
struct Seen {
    all: BTreeSet<String>,
    new: Vec<String>,
}

impl Forms {
    pub fn saw(&self, form: String) {
        let mut seen = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if seen.all.len() < MOST && seen.all.insert(form.clone()) {
            seen.new.push(form);
        }
    }

    /// Tells `form` only if nothing was told under `key` before.
    pub fn saw_once(&self, key: &str, form: impl FnOnce() -> String) {
        let mut seen = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if seen.all.len() < MOST && seen.all.insert(key.to_string()) {
            seen.new.push(form());
        }
    }

    pub fn take(&self) -> Vec<String> {
        let mut seen = self.0.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut seen.new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_has_names_and_no_values() {
        let body = br#"{"tabs":{"messages":{"content":"my secret","author_id":["123"],"limit":25}},
            "include_nsfw":true,"Some Name":1,"456":null}"#;
        assert_eq!(
            form("POST", "/guilds/789/messages/search/tabs", None, body),
            "POST /guilds/?/messages/search/tabs, body {? null, ? number, include_nsfw bool, \
             tabs {messages {author_id [text], content text, limit number}}}"
        );
        let query = Some("content=my%20secret&author_id=1&author_id=2");
        assert_eq!(
            form("GET", "/channels/5/messages/search", query, b""),
            "GET /channels/?/messages/search, query author_id content"
        );
        assert_eq!(
            form("POST", "/users/@me/messages/search/tabs", None, b"\x1f\x8b"),
            "POST /users/@me/messages/search/tabs, body not read"
        );
    }

    #[test]
    fn an_answer_has_the_names_of_all_its_messages() {
        let one = r#"{"id":"1","channel_id":"2","author":{"id":"3"},"content":"my secret"}"#;
        let two = r#"{"id":"4","channel_id":"5","author":{"id":"3"},"789":1}"#;
        assert_eq!(
            list_form(format!("[{one},{two}]").as_bytes()),
            "[{?, author, channel_id, content, id}], known"
        );
        assert_eq!(list_form(b"[]"), "[{}], known");
        assert_eq!(
            list_form(format!(r#"{{"2":[{one}]}}"#).as_bytes()),
            "{? [{author ..., channel_id text, content text, id text}]}, not known"
        );
        assert_eq!(list_form(b"<html>"), "not read");
        let forms = Forms::default();
        forms.saw_once("a", || "first".into());
        forms.saw_once("a", || unreachable!());
        assert_eq!(forms.take(), ["first"]);
    }

    #[test]
    fn only_searches_of_messages_and_each_form_once() {
        for route in [
            "/guilds/1/messages/search",
            "/users/@me/messages/search/tabs",
            "/channels/1/messages/search-by-something",
        ] {
            assert!(is_search(route), "{route}");
        }
        for route in ["/channels/1/messages", "/gifs/search", "/search/messages"] {
            assert!(!is_search(route), "{route}");
        }
        let forms = Forms::default();
        forms.saw("a".into());
        forms.saw("a".into());
        assert_eq!(forms.take(), ["a"]);
        forms.saw("a".into());
        assert!(forms.take().is_empty());
        (0..100).for_each(|n| forms.saw(n.to_string()));
        assert_eq!(forms.take().len(), MOST - 1);
    }
}
