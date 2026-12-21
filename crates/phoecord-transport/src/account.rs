//! What PhoeCord knows about the signed-in account, learned from the gateway: your user, your servers
//! and their emoji, which channel belongs to which server, and names for notifications.

use phoecord_core::Val;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Account {
    /// The account of the newest `READY`. The client may hold several accounts (the account
    /// switcher), each with its own gateway connection through the same proxy, so this is only the
    /// fallback for an event whose connection is unknown; an event that knows its connection reads
    /// that connection's account (`ProxyHost::with_session`).
    pub user_id: Option<u64>,
    pub(crate) locales: HashMap<u64, String>,
    /// Every account a `READY` or an `IDENTIFY` token named this run.
    pub known_ids: std::collections::BTreeSet<u64>,
    /// The real Nitro tier (0 = none), before Fake Nitro changes what the client sees.
    pub premium_type: i64,
    pub guild_emojis: HashMap<u64, HashSet<u64>>,
    pub channel_guild: HashMap<u64, u64>,
    pub guild_names: HashMap<u64, String>,
    pub group_names: HashMap<u64, String>,
    pub user_names: HashMap<u64, String>,
    self_actions: HashMap<String, Instant>,
    /// The servers the client's last `IDENTIFY` held in its cache (before `full_ready` emptied
    /// them): the ones `READY` is expected to carry.
    pub cached_guilds: Vec<u64>,
    /// The servers a `READY` or a `GUILD_CREATE` carried this session.
    pub seen_guilds: HashSet<u64>,
}

/// The account a user token belongs to: the first segment of a user token is the base64 of the
/// account's id (digits). `None` for a token of another shape or garbage.
pub fn token_user_id(token: &str) -> Option<u64> {
    let first = token.trim().split('.').next()?;
    if first.is_empty() || first.len() > 32 {
        return None;
    }
    let (mut bits, mut have) = (0u32, 0u32);
    let mut out = Vec::new();
    for c in first.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(v);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
            bits &= (1 << have) - 1;
        }
    }
    if out.is_empty() || !out.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(&out)
        .ok()?
        .parse()
        .ok()
        .filter(|&id| id > 0)
}

fn display_name(u: &Val) -> Option<String> {
    u.str_at(&["global_name"])
        .or_else(|| u.str_at(&["username"]))
        .map(str::to_string)
}

impl Account {
    pub fn is_me(&self, id: Option<u64>) -> bool {
        id.is_some() && id == self.user_id
    }

    pub fn name_of(&self, user: u64) -> String {
        self.user_names
            .get(&user)
            .cloned()
            .unwrap_or_else(|| format!("user {user}"))
    }

    fn user(&mut self, u: &Val) {
        if let (Some(id), Some(name)) = (u.id_at(&["id"]), display_name(u)) {
            self.user_names.insert(id, name);
        }
    }

    fn guild(&mut self, g: &Val) {
        let Some(id) = g.id_at(&["id"]) else { return };
        self.seen_guilds.insert(id);
        if let Some(name) = g
            .str_at(&["name"])
            .or_else(|| g.str_at(&["properties", "name"]))
        {
            self.guild_names.insert(id, name.to_string());
        }
        if let Some(emojis) = g.get("emojis") {
            self.guild_emojis.insert(
                id,
                emojis
                    .as_list()
                    .iter()
                    .filter_map(|e| e.id_at(&["id"]))
                    .collect(),
            );
        }
        for key in ["channels", "threads"] {
            for c in g.get(key).map(Val::as_list).unwrap_or_default() {
                if let Some(cid) = c.id_at(&["id"]) {
                    self.channel_guild.insert(cid, id);
                }
            }
        }
    }

    fn private_channel(&mut self, c: &Val) {
        let Some(id) = c.id_at(&["id"]) else { return };
        if c.at(&["type"]).and_then(Val::as_i64) != Some(3) {
            return;
        }
        for r in c.get("recipients").map(Val::as_list).unwrap_or_default() {
            self.user(r);
        }
        let name = c
            .str_at(&["name"])
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                let names: Vec<String> = c
                    .get("recipients")
                    .map(Val::as_list)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(display_name)
                    .collect();
                if names.is_empty() {
                    "a group DM".into()
                } else {
                    names.join(", ")
                }
            });
        self.group_names.insert(id, name);
    }

    /// Update from a gateway dispatch, before plugins see it.
    pub fn track(&mut self, t: &str, d: &Val) {
        match t {
            "READY" => {
                self.seen_guilds.clear();
                if let Some(u) = d.get("user") {
                    self.user_id = u.id_at(&["id"]);
                    self.known_ids.extend(self.user_id);
                    if let Some(id) = self.user_id {
                        self.locales.remove(&id);
                        if let Some(locale) = d
                            .str_at(&["user_settings", "locale"])
                            .or_else(|| u.str_at(&["locale"]))
                        {
                            self.locales.insert(id, locale.to_owned());
                        }
                    }
                    self.premium_type = u.at(&["premium_type"]).and_then(Val::as_i64).unwrap_or(0);
                    self.user(u);
                }
                for u in d.get("users").map(Val::as_list).unwrap_or_default() {
                    self.user(u);
                }
                for g in d.get("guilds").map(Val::as_list).unwrap_or_default() {
                    self.guild(g);
                }
                for c in d
                    .get("private_channels")
                    .map(Val::as_list)
                    .unwrap_or_default()
                {
                    self.private_channel(c);
                }
                for r in d.get("relationships").map(Val::as_list).unwrap_or_default() {
                    if let Some(u) = r.get("user") {
                        self.user(u);
                    }
                }
            }
            "GUILD_CREATE" | "GUILD_UPDATE" => self.guild(d),
            "GUILD_EMOJIS_UPDATE" => {
                if let Some(g) = d.id_at(&["guild_id"]) {
                    let ids = d.get("emojis").map(Val::as_list).unwrap_or_default();
                    self.guild_emojis
                        .insert(g, ids.iter().filter_map(|e| e.id_at(&["id"])).collect());
                }
            }
            "CHANNEL_CREATE" | "CHANNEL_UPDATE" | "THREAD_CREATE" | "THREAD_UPDATE"
            | "MESSAGE_CREATE" => {
                let cid = if t == "MESSAGE_CREATE" {
                    d.id_at(&["channel_id"])
                } else {
                    d.id_at(&["id"])
                };
                match (cid, d.id_at(&["guild_id"])) {
                    (Some(c), Some(g)) => {
                        self.channel_guild.insert(c, g);
                    }
                    _ if t.starts_with("CHANNEL") => self.private_channel(d),
                    _ => {}
                }
                if let Some(a) = d.get("author") {
                    self.user(a);
                }
            }
            "THREAD_LIST_SYNC" => {
                let g = d.id_at(&["guild_id"]);
                for th in d.get("threads").map(Val::as_list).unwrap_or_default() {
                    if let (Some(c), Some(g)) =
                        (th.id_at(&["id"]), g.or_else(|| th.id_at(&["guild_id"])))
                    {
                        self.channel_guild.insert(c, g);
                    }
                }
            }
            "RELATIONSHIP_ADD" => {
                if let Some(u) = d.get("user") {
                    self.user(u);
                }
            }
            "USER_UPDATE" if self.is_me(d.id_at(&["id"])) => {
                if let (Some(id), Some(locale)) = (self.user_id, d.str_at(&["locale"])) {
                    self.locales.insert(id, locale.to_owned());
                }
                if let Some(p) = d.at(&["premium_type"]).and_then(Val::as_i64) {
                    self.premium_type = p;
                }
                self.user(d);
            }
            _ => {}
        }
    }

    /// Remember things you did yourself, so notifications don't report your own actions.
    pub fn record_request(&mut self, method: &str, route: &str, body: Option<&Val>) {
        let seg: Vec<&str> = route.trim_matches('/').split('/').collect();
        let key = match (method, seg.as_slice()) {
            ("DELETE", ["users", "@me", "relationships", id]) => Some(format!("friend:{id}")),
            ("PUT", ["users", "@me", "relationships", id])
                if body.and_then(|b| b.at(&["type"])).and_then(Val::as_i64) == Some(2) =>
            {
                Some(format!("friend:{id}"))
            }
            ("DELETE", ["users", "@me", "guilds", id]) | ("DELETE", ["guilds", id]) => {
                Some(format!("guild:{id}"))
            }
            ("POST", ["guilds", id, "delete"]) => Some(format!("guild:{id}")),
            ("DELETE", ["channels", id]) => Some(format!("group:{id}")),
            _ => None,
        };
        if let Some(k) = key {
            self.self_actions.insert(k, Instant::now());
        }
        self.self_actions
            .retain(|_, t| t.elapsed() < Duration::from_secs(120));
    }

    pub fn did_myself(&self, key: &str) -> bool {
        self.self_actions
            .get(key)
            .is_some_and(|t| t.elapsed() < Duration::from_secs(60))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(s: &str) -> Val {
        Val::from_json(serde_json::from_str(s).unwrap())
    }

    #[test]
    fn learns_from_ready() {
        let mut a = Account::default();
        a.track(
            "READY",
            &j(r#"{"user":{"id":"1","username":"me","premium_type":0},
                  "guilds":[{"id":"10","properties":{"name":"Ember"},"emojis":[{"id":"100"}],"channels":[{"id":"11"}]}],
                  "private_channels":[{"id":"20","type":3,"name":"","recipients":[{"id":"2","username":"bo"}]}],
                  "relationships":[{"id":"3","type":1,"user":{"id":"3","username":"x","global_name":"Ex"}}]}"#),
        );
        assert!(a.is_me(Some(1)));
        assert_eq!(a.channel_guild.get(&11), Some(&10));
        assert!(a.guild_emojis[&10].contains(&100));
        assert_eq!(a.guild_names[&10], "Ember");
        assert_eq!(a.group_names[&20], "bo");
        assert_eq!(a.name_of(3), "Ex");
    }

    #[test]
    fn remembers_own_actions() {
        let mut a = Account::default();
        a.record_request("DELETE", "/users/@me/guilds/55", None);
        assert!(a.did_myself("guild:55"));
        assert!(!a.did_myself("guild:56"));
    }
}

#[cfg(test)]
mod token_tests {
    use super::token_user_id;

    #[test]
    fn a_user_token_names_its_account() {
        // base64("1219803151180370021"), then the usual dotted tail.
        assert_eq!(
            token_user_id("MTIxOTgwMzE1MTE4MDM3MDAyMQ.GabcDe.secretsecret"),
            Some(1219803151180370021)
        );
        assert_eq!(token_user_id("MTIz.x.y"), Some(123));
        assert_eq!(token_user_id(""), None);
        assert_eq!(token_user_id("not a token"), None);
        // Valid base64, but not digits.
        assert_eq!(token_user_id("aGVsbG8.x.y"), None);
    }
}
