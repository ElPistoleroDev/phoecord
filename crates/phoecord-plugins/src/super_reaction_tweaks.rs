//! SuperReactionTweaks: the reaction picker opens with Super Reaction on
//! (Vencord: SuperReactionTweaks, P.45), and every reaction you add can be a super one.
//!
//! Ported from Vencord `src/plugins/superReactionTweaks/index.ts` (GPL-3.0-or-later, Copyright (c)
//! 2023 Vendicated, ant0n, FieryFlames and contributors), its `superReactByDefault` setting. The
//! loader does that part (`phoecord_loader::hooks::super_reaction`, Windows x64): a new reaction
//! picker of a user with Nitro starts with the toggle on. Switching the plugin on or off needs a
//! client restart for it.
//!
//! Third-party code (EUPL-1.2): see LICENSES/. (`alwaysSuper`)
//!
//! **`alwaysSuper`** (off by default, applies at once, every system). Wherever a reaction is added (the picker, the hover bar, the quick reactions, a
//! click on a reaction that is there, `+:emoji:`), the client asks Discord with
//! `PUT /channels/{c}/messages/{m}/reactions/{e}/@me`, `type=1` for a super one. The plugin sends
//! that request itself as `type=1` and tells the client it is done. The client has drawn a normal
//! reaction by then, and Discord's own event adds the super one, so the client is also told that
//! the normal one is gone. When Discord refuses (none left, not allowed there) or the host's
//! limits do, the client's own request goes on and adds a normal reaction; after a refusal no
//! super one is tried for [`PAUSE`]. One request each, never repeated: the plugin's own does
//! not come back to it.
//!
//! Only with Nitro, as `READY`, `USER_UPDATE` or, when neither was seen, one `GET /users/@me` said
//! of the account that reacts. It runs before FakeNitro, so it reads the real tier.
//!
//! Not ported: the limit on Super Reaction animations playing at once. No such limit has been
//! located in the desktop client.
//!
//! `[plugins.super_reaction_tweaks]`, off by default.

use phoecord_core::plugin::HostResponse;
use phoecord_core::route::query_pairs;
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Val, Verdict};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub const PLUGIN_ID: &str = "super_reaction_tweaks";
/// How long after a refusal reactions stay normal: each would cost a request for nothing.
const PAUSE: Duration = Duration::from_secs(60);

/// What is known of one account.
#[derive(Clone, Copy, Default)]
struct Account {
    /// Whether it has Nitro; `None` until something said.
    nitro: Option<bool>,
    /// When Discord last refused it a super reaction.
    refused: Option<Instant>,
}

pub struct SuperReactionTweaks {
    manifest: Manifest,
    accounts: Mutex<HashMap<u64, Account>>,
}

/// The reaction a request adds for the user: channel, message and the emoji as the route has it.
fn added<'a>(method: &str, route: &'a str) -> Option<(u64, u64, &'a str)> {
    if method != "PUT" {
        return None;
    }
    let path = route.split('?').next().unwrap_or(route);
    match path.trim_matches('/').split('/').collect::<Vec<_>>()[..] {
        [
            "channels",
            channel,
            "messages",
            message,
            "reactions",
            emoji,
            "@me",
        ] if !emoji.is_empty() => Some((channel.parse().ok()?, message.parse().ok()?, emoji)),
        _ => None,
    }
}

/// Whether the query already asks for a super reaction.
fn is_super(query: &str) -> bool {
    query_pairs(query)
        .iter()
        .any(|(k, v)| k == "type" && v == "1")
}

/// `route` with the client's query, `type` set to a super reaction.
fn super_route(route: &str, query: &str) -> String {
    let path = route.split('?').next().unwrap_or(route);
    let kept = query
        .split('&')
        .filter(|pair| !pair.is_empty() && pair.split('=').next() != Some("type"));
    let query: Vec<&str> = kept.chain(["type=1"]).collect();
    format!("{path}?{}", query.join("&"))
}

/// The event that takes the client's normal reaction back: `emoji` as the route has it
/// (`name:id`, or the emoji itself, percent-encoded).
fn normal_gone(me: u64, guild: Option<u64>, (channel, message, emoji): (u64, u64, &str)) -> Val {
    // The path form of `query_pairs`: a `+` there is a plus.
    let name = query_pairs(&emoji.replace('+', "%2B"))
        .into_iter()
        .next()
        .map_or_else(String::new, |(name, _)| name);
    let (name, id) = match name.rsplit_once(':') {
        Some((name, id)) if id.parse::<u64>().is_ok() => (name.to_string(), Val::Str(id.into())),
        _ => (name, Val::Null),
    };
    let mut emoji = Val::map();
    emoji.set("id", id);
    emoji.set("name", Val::Str(name));
    let mut d = Val::map();
    d.set("user_id", Val::Str(me.to_string()));
    d.set("channel_id", Val::Str(channel.to_string()));
    d.set("message_id", Val::Str(message.to_string()));
    if let Some(guild) = guild {
        d.set("guild_id", Val::Str(guild.to_string()));
    }
    d.set("emoji", emoji);
    d.set("burst", Val::Bool(false));
    d.set("type", Val::Int(0));
    let mut frame = Val::map();
    frame.set("op", Val::Int(0));
    frame.set("t", Val::Str("MESSAGE_REACTION_REMOVE".into()));
    frame.set("d", d);
    frame
}

/// Whether the user object says Nitro (any tier); `None` when it does not say.
fn nitro_of(user: &Val) -> Option<bool> {
    match user.get("premium_type")? {
        Val::Null => Some(false),
        tier => tier.as_i64().map(|tier| tier > 0),
    }
}

impl SuperReactionTweaks {
    pub fn new() -> SuperReactionTweaks {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "SuperReactionTweaks",
            env!("CARGO_PKG_VERSION"),
            "The reaction picker opens with Super Reaction on",
        );
        m.layers = vec![phoecord_core::Layer::Ui, phoecord_core::Layer::Network];
        m.authors = vec!["FieryFlames".into(), "ant0n".into()];
        m.vencord = Some("SuperReactionTweaks".into());
        SuperReactionTweaks {
            manifest: m,
            accounts: Mutex::default(),
        }
    }

    fn accounts(&self) -> MutexGuard<'_, HashMap<u64, Account>> {
        self.accounts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether `me` can send a super reaction now, asking Discord once when nothing told of Nitro.
    fn can(&self, host: &mut dyn Host, me: u64) -> bool {
        let known = self.accounts().get(&me).copied().unwrap_or_default();
        if known.refused.is_some_and(|at| at.elapsed() < PAUSE) {
            return false;
        }
        if let Some(nitro) = known.nitro {
            return nitro;
        }
        let Ok(HostResponse {
            status: 200..=299,
            body: Some(user),
            ..
        }) = host.rest("GET", "/users/@me", None)
        else {
            return false;
        };
        let nitro = user.id_at(&["id"]) == Some(me) && nitro_of(&user) == Some(true);
        self.accounts().entry(me).or_default().nitro = Some(nitro);
        nitro
    }

    /// Adds the reaction of the request `route` as a super one; `Pass` leaves it to the client.
    fn react(&self, host: &mut dyn Host, route: &str, at: (u64, u64, &str)) -> Verdict {
        let query = host.request_query().unwrap_or_default();
        let on = host.setting("alwaysSuper").and_then(|v| v.as_bool()) == Some(true);
        let Some(me) = host.self_id().filter(|_| on && !is_super(&query)) else {
            return Verdict::Pass;
        };
        if !self.can(host, me) {
            return Verdict::Pass;
        }
        match host.rest("PUT", &super_route(route, &query), None) {
            Ok(HostResponse {
                status: status @ 200..=299,
                ..
            }) => {
                let guild = host.channel_guild(at.0);
                host.emit_dispatch(normal_gone(me, guild, at));
                Verdict::Reply { status, body: None }
            }
            Ok(HostResponse { status, .. }) => {
                // 404 (the message is gone) and 429 say nothing of the user's super reactions.
                if matches!(status, 400..=403) {
                    self.accounts().entry(me).or_default().refused = Some(Instant::now());
                }
                host.log(&format!(
                    "a super reaction was refused (HTTP {status}): a normal one goes out"
                ));
                Verdict::Pass
            }
            Err(e) => {
                host.log(&format!("no super reaction ({e}): a normal one goes out"));
                Verdict::Pass
            }
        }
    }
}

impl Default for SuperReactionTweaks {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for SuperReactionTweaks {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        match event {
            EventKind::RestRequest { method, route } => added(method, route).is_some(),
            EventKind::Dispatch { name } => matches!(*name, "READY" | "USER_UPDATE"),
            _ => false,
        }
    }

    fn wants_gateway(&self) -> bool {
        true
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        match event {
            Event::RestRequest { method, route, .. } => match added(method, route) {
                Some(at) => self.react(host, route, at),
                None => Verdict::Pass,
            },
            Event::Dispatch { name, payload, .. } => {
                let d = crate::state::dispatch_data(payload);
                let user = if name == "READY" {
                    d.get("user")
                } else {
                    Some(d)
                };
                if let Some(user) = user
                    && let Some(id) = user.id_at(&["id"])
                    && let Some(nitro) = nitro_of(user)
                {
                    let mut accounts = self.accounts();
                    let account = accounts.entry(id).or_default();
                    if account.nitro != Some(nitro) {
                        *account = Account {
                            nitro: Some(nitro),
                            refused: None,
                        };
                    }
                }
                Verdict::Pass
            }
            _ => Verdict::Pass,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Rec, as_account, j};

    const ROUTE: &str = "/channels/1/messages/9/reactions/party:555/@me";
    const SUPER: &str =
        "PUT /channels/1/messages/9/reactions/party:555/@me?location=Message&type=1";

    fn host() -> Rec {
        Rec {
            self_id: Some(7),
            query: Some("location=Message&type=0".into()),
            ..Rec::default()
        }
        .with("alwaysSuper", Val::Bool(true))
    }

    fn answered(status: u16) -> Rec {
        let (method, route) = SUPER.split_once(' ').unwrap();
        host().answer(method, route, status, "null")
    }

    fn with_tier(tier: &str) -> SuperReactionTweaks {
        let p = SuperReactionTweaks::new();
        let d = format!(r#"{{"user":{{"id":"7","premium_type":{tier}}}}}"#);
        as_account(&p, 7, "READY", &d);
        p
    }

    fn react(p: &SuperReactionTweaks, h: &mut Rec, route: &str) -> Verdict {
        let method = "PUT";
        assert!(p.wants(&EventKind::RestRequest { method, route }));
        let body = None;
        p.on_event(
            h,
            Event::RestRequest {
                method,
                route,
                body,
            },
        )
    }

    #[test]
    fn only_your_own_added_reaction_is_met() {
        assert_eq!(added("PUT", ROUTE), Some((1, 9, "party:555")));
        assert_eq!(added("DELETE", ROUTE), None);
        for route in [
            "/channels/1/messages/9/reactions/party:555/8",
            "/channels/1/messages/9/reactions/party:555",
            "/channels/1/messages/9/reactions/party:555/@me/x",
            "/channels/1/messages/9",
            "/channels/x/messages/9/reactions/a/@me",
        ] {
            assert_eq!(added("PUT", route), None, "{route}");
        }
    }

    #[test]
    fn a_reaction_goes_out_once_as_a_super_one_and_the_normal_one_is_taken_back() {
        let (p, mut h) = (with_tier("2"), answered(204));
        let reply = Verdict::Reply {
            status: 204,
            body: None,
        };
        assert_eq!(react(&p, &mut h, ROUTE), reply);
        assert_eq!(h.rest_calls, [(SUPER.to_string(), None)]);
        assert_eq!(
            h.dispatched,
            [j(
                r#"{"op":0,"t":"MESSAGE_REACTION_REMOVE","d":{"user_id":"7","channel_id":"1",
                "message_id":"9","emoji":{"id":"555","name":"party"},"burst":false,"type":0}}"#
            )]
        );
        let (_, _, emoji) =
            added("PUT", "/channels/1/messages/9/reactions/%F0%9F%91%8D/@me").unwrap();
        let gone = normal_gone(7, Some(3), (1, 9, emoji));
        assert_eq!(gone.str_at(&["d", "emoji", "name"]), Some("👍"));
        assert_eq!(gone.at(&["d", "emoji", "id"]), Some(&Val::Null));
        assert_eq!(gone.str_at(&["d", "guild_id"]), Some("3"));
    }

    #[test]
    fn off_without_nitro_or_super_already_the_request_is_the_clients() {
        let passes = |p: &SuperReactionTweaks, mut h: Rec| {
            assert_eq!(react(p, &mut h, ROUTE), Verdict::Pass);
            assert!(h.rest_calls.is_empty() && h.dispatched.is_empty());
        };
        passes(&with_tier("0"), answered(204));
        passes(&with_tier("null"), answered(204));
        let off = answered(204).with("alwaysSuper", Val::Bool(false));
        passes(&with_tier("2"), off);
        let mut already = answered(204);
        already.query = Some("type=1".into());
        passes(&with_tier("2"), already);
    }

    #[test]
    fn a_refused_one_leaves_the_normal_reaction_and_a_pause() {
        let (p, mut h) = (with_tier("2"), answered(403));
        assert_eq!(react(&p, &mut h, ROUTE), Verdict::Pass);
        assert!(h.dispatched.is_empty());
        assert_eq!(react(&p, &mut h, ROUTE), Verdict::Pass);
        assert_eq!(h.rest_calls.len(), 1, "not tried again at once");
        // The message is gone, or the host's limits: the next one is tried again.
        let (p, mut h) = (with_tier("2"), answered(404));
        react(&p, &mut h, ROUTE);
        h.rest_refused = Some("rate limited".into());
        assert_eq!(react(&p, &mut h, ROUTE), Verdict::Pass);
        h.rest_refused = None;
        react(&p, &mut h, ROUTE);
        assert_eq!(h.rest_calls.len(), 2);
    }

    #[test]
    fn an_account_nothing_told_of_is_asked_about_once() {
        let p = SuperReactionTweaks::new();
        let mut h =
            answered(204).answer("GET", "/users/@me", 200, r#"{"id":"7","premium_type":0}"#);
        assert_eq!(react(&p, &mut h, ROUTE), Verdict::Pass);
        assert_eq!(react(&p, &mut h, ROUTE), Verdict::Pass);
        assert_eq!(h.rest_calls.len(), 1);
        // Nitro bought: the client is told, and so is the plugin.
        as_account(&p, 7, "USER_UPDATE", r#"{"id":"7","premium_type":2}"#);
        assert!(matches!(react(&p, &mut h, ROUTE), Verdict::Reply { .. }));
        // Another account's reactions go by its own tier.
        as_account(&p, 8, "READY", r#"{"user":{"id":"8","premium_type":0}}"#);
        h.self_id = Some(8);
        assert_eq!(react(&p, &mut h, ROUTE), Verdict::Pass);
    }
}
