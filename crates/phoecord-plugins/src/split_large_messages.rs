//! SplitLargeMessages: a message over your limit goes out as several.
//!
//! PhoeCord's own code; the idea is an old one of other client mods. Phoenix checks the length
//! when you press Enter and shows "Your message is too long" instead of sending. The loader
//! (`phoecord_loader::hooks::send_limit`, Windows and Linux) lets a text through that check when
//! it fits in [`max_parts`] messages; everything else is here, on the traffic:
//!
//! - `POST /channels/{id}/messages` with more than your limit (2000, 4000 with Nitro) keeps the
//!   first part ([`text::split`]) with its reply, files, stickers and nonce, so the client's own
//!   copy of the message becomes that part;
//! - once Discord answered, the other parts follow one after another, `delayMs` after each
//!   answer, with the flags of the message and nonces of their own. The client gets them as it
//!   gets every message of yours from another device;
//! - who was mentioned in one part is not pinged again by the next ones;
//! - a 429 waits as long as Discord says. Any other refusal stops: a notification says how many
//!   parts are missing, and their text is shown in the chat as a message only you see.
//!
//! In a channel with slow mode nothing is sent and a notification says why, unless your
//! permissions there are known to skip it. The same for a text that needs more parts than
//! allowed. The client then keeps the message as one that failed, with its text.
//!
//! It runs after every plugin that changes what you send, so it cuts the text they made.

pub mod text;

use crate::character_counter::{count, limit_for};
use crate::commands::local_message;
use crate::permissions_viewer::{MANAGE_MESSAGES, shared_permissions};
use crate::rmcord::{now_ms, retry_in};
use crate::state::Shared;
use phoecord_core::plugin::HostResponse;
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, TIMER_EVENT, Val, Verdict};
use regex::Regex;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::LazyLock;

pub const PLUGIN_ID: &str = "split_large_messages";

/// The setting: the pause after each part, in milliseconds.
pub const SETTING_DELAY: &str = "delayMs";
/// The setting: the most messages one text becomes.
pub const SETTING_MAX: &str = "maxParts";
pub const DELAY: i64 = 500;
pub const MAX_PARTS: i64 = 5;
/// `maxParts` goes no higher than this.
const MOST_PARTS: i64 = 10;
const MOST_DELAY: i64 = 10_000;

/// The timers' tag; the job's number follows.
const NEXT: &str = "next:";
/// The longest wait taken from a 429; Discord asks for more only when something is wrong.
const MAX_WAIT_MS: u64 = 120_000;
/// How long the first part's answer is waited for.
const STALE_MS: i64 = 10 * 60_000;
/// "Slowmode is active", which Discord answers as a 429 too.
const SLOW_MODE_CODE: i64 = 20016;
const DISCORD_EPOCH_MS: i64 = 1_420_070_400_000;
/// `SUPPRESS_EMBEDS` and `SUPPRESS_NOTIFICATIONS`: what of the flags every part has.
const KEPT_FLAGS: i64 = (1 << 2) | (1 << 12);
const MANAGE_CHANNELS: u8 = 4;
const BYPASS_SLOWMODE: u8 = 52;
/// The most ids of one kind `allowed_mentions` takes.
const MAX_IDS: usize = 100;

/// `maxParts` as it is used, for the value in the config.
pub fn max_parts(setting: Option<i64>) -> usize {
    setting.unwrap_or(MAX_PARTS).clamp(1, MOST_PARTS) as usize
}

/// How many messages `text` becomes under `limit`; `None` when more than `max`.
pub fn parts_of(text: &str, limit: usize, max: usize) -> Option<usize> {
    text::split(text, limit, max).map(|p| p.len())
}

/// The mentions of a text: users, roles, and whether it has `@everyone` or `@here`.
#[derive(Clone, Debug, Default, PartialEq)]
struct Mentions {
    users: HashSet<String>,
    roles: HashSet<String>,
    everyone: bool,
}

static MENTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<@(?:(&)|!)?(\d+)>|@(?:everyone|here)\b").expect("a constant pattern")
});

impl Mentions {
    fn of(text: &str) -> Mentions {
        let mut out = Mentions::default();
        for m in MENTION.captures_iter(text) {
            match (m.get(1), m.get(2)) {
                (Some(_), Some(id)) => drop(out.roles.insert(id.as_str().into())),
                (None, Some(id)) => drop(out.users.insert(id.as_str().into())),
                _ => out.everyone = true,
            }
        }
        out
    }

    /// Takes out what the message's own `allowed_mentions` does not let ping.
    fn only(mut self, allowed: Option<&Val>) -> Mentions {
        let Some(allowed) = allowed.filter(|a| a.get("parse").is_some()) else {
            return self;
        };
        let ids = |key: &str| -> Vec<&str> {
            let list = allowed.get(key).map(Val::as_list).unwrap_or(&[]);
            list.iter().filter_map(Val::as_str).collect()
        };
        let parse = ids("parse");
        let keep = |kind: &str, set: &mut HashSet<String>| {
            if !parse.contains(&kind) {
                let named = ids(kind);
                set.retain(|id| named.contains(&id.as_str()));
            }
        };
        keep("users", &mut self.users);
        keep("roles", &mut self.roles);
        self.everyone &= parse.contains(&"everyone");
        self
    }

    /// Takes out what `seen` has, then adds the rest to it.
    fn fresh(mut self, seen: &mut Mentions) -> Mentions {
        self.users.retain(|id| seen.users.insert(id.clone()));
        self.roles.retain(|id| seen.roles.insert(id.clone()));
        self.everyone &= !seen.everyone;
        seen.everyone |= self.everyone;
        self
    }

    /// The `allowed_mentions` that pings these alone.
    fn allowed(&self) -> Val {
        let list = |set: &HashSet<String>| {
            let mut ids: Vec<_> = set.iter().take(MAX_IDS).cloned().collect();
            ids.sort_unstable();
            Val::List(ids.into_iter().map(Val::Str).collect())
        };
        let mut out = Val::map();
        let everyone = self.everyone.then(|| Val::Str("everyone".into()));
        out.set("parse", Val::List(everyone.into_iter().collect()));
        out.set("users", list(&self.users));
        out.set("roles", list(&self.roles));
        out
    }
}

/// The parts that follow a message's first one.
struct Job {
    id: u64,
    channel: u64,
    /// The bodies still to send, without nonces.
    rest: VecDeque<Val>,
    /// All parts, the first included.
    all: usize,
    since: i64,
}

#[derive(Default)]
struct State {
    /// Each account's `premium_type`.
    tiers: HashMap<u64, i64>,
    /// Waiting for the answer to the first part, by the account and its nonce.
    waiting: HashMap<(Option<u64>, String), Job>,
    /// Being sent, by the job's number.
    sending: HashMap<u64, Job>,
    jobs: u64,
}

pub struct SplitLargeMessages {
    manifest: Manifest,
    state: Shared<State>,
}

impl SplitLargeMessages {
    pub fn new() -> SplitLargeMessages {
        let mut manifest = Manifest::new(
            PLUGIN_ID,
            "SplitLargeMessages",
            env!("CARGO_PKG_VERSION"),
            "Send a message that is too long as several messages",
        );
        manifest.layers = vec![phoecord_core::Layer::Network, phoecord_core::Layer::Ui];
        manifest.authors = vec!["Cheterin Group".into()];
        SplitLargeMessages {
            manifest,
            state: Shared::default(),
        }
    }

    /// The message limit of the account the event came from. The tier FakeNitro remembers comes
    /// first: what this plugin sees of the account is then the faked one.
    fn limit(&self, host: &dyn Host) -> usize {
        let Some(me) = host.self_id() else {
            return limit_for(None);
        };
        let own = self.state.lock().tiers.get(&me).copied();
        let real = crate::fake_nitro_view::shared_view().real_premium(me);
        limit_for(real.or(own))
    }

    /// The first part takes the message's place in `body`; the others wait for its answer.
    fn first(&self, host: &mut dyn Host, channel: u64, body: &mut Val) -> Verdict {
        let Some(content) = body.str_at(&["content"]) else {
            return Verdict::Pass;
        };
        let limit = self.limit(host);
        if count(content) <= limit {
            return Verdict::Pass;
        }
        let max = max_parts(number(host, SETTING_MAX));
        let Some(mut parts) = text::split(content, limit, max) else {
            let args = [("max", &*max.to_string())];
            return refuse(host, "split-large-messages-too-many", &args);
        };
        if parts.len() < 2 {
            return Verdict::Pass;
        }
        if slow_mode(host, channel) {
            return refuse(host, "split-large-messages-slow-mode", &[]);
        }
        let first = parts.remove(0);
        let nonce = match body.get("nonce").and_then(id_text) {
            Some(nonce) => nonce,
            None => {
                let nonce = new_nonce(0);
                body.set("nonce", Val::Str(nonce.clone()));
                nonce
            }
        };
        let allowed = body.get("allowed_mentions");
        let mut seen = Mentions::of(&first).only(allowed);
        let flags = body.get("flags").and_then(Val::as_i64).unwrap_or(0) & KEPT_FLAGS;
        let rest = parts
            .iter()
            .map(|part| {
                let mut b = Val::map();
                b.set("content", Val::Str(part.clone()));
                b.set("tts", Val::Bool(false));
                b.set("flags", Val::Int(flags));
                let pings = Mentions::of(part).only(allowed).fresh(&mut seen);
                b.set("allowed_mentions", pings.allowed());
                b
            })
            .collect::<VecDeque<_>>();
        body.set("content", Val::Str(first));
        let account = host.self_id();
        let mut st = self.state.lock();
        let now = now_ms();
        st.waiting.retain(|_, j| now < j.since + STALE_MS);
        st.jobs += 1;
        let job = Job {
            id: st.jobs,
            channel,
            all: rest.len() + 1,
            rest,
            since: now,
        };
        st.waiting.insert((account, nonce), job);
        Verdict::Changed
    }

    /// Discord's answer to a sent message: the first part of one of ours?
    fn answered(&self, host: &mut dyn Host, status: u16, body: &Val) {
        if !(200..300).contains(&status) {
            return;
        }
        let Some(nonce) = body.get("nonce").and_then(id_text) else {
            return;
        };
        let id = {
            let mut st = self.state.lock();
            let Some(job) = st.waiting.remove(&(host.self_id(), nonce)) else {
                return;
            };
            let id = job.id;
            st.sending.insert(id, job);
            id
        };
        let ms = delay(host);
        self.after(host, id, ms);
    }

    /// Sends the job's next part in `ms`.
    fn after(&self, host: &mut dyn Host, id: u64, ms: u64) {
        if let Err(e) = host.schedule_as_event(ms, &format!("{NEXT}{id}")) {
            self.stop(host, id, &e);
        }
    }

    /// Sends the next part of job `id`. The state is not held while Discord is asked.
    fn step(&self, host: &mut dyn Host, id: u64) {
        let (route, body) = {
            let mut st = self.state.lock();
            let Some(job) = st.sending.get_mut(&id) else {
                return;
            };
            let Some(body) = job.rest.front_mut() else {
                st.sending.remove(&id);
                return;
            };
            // Set once: a part tried again after a 429 is the same message.
            if body.get("nonce").is_none() {
                body.set("nonce", Val::Str(new_nonce(id)));
            }
            (format!("/channels/{}/messages", job.channel), body.clone())
        };
        match host.rest("POST", &route, Some(&body)) {
            Ok(r) if (200..300).contains(&r.status) => {
                let more = {
                    let mut st = self.state.lock();
                    let Some(job) = st.sending.get_mut(&id) else {
                        return;
                    };
                    job.rest.pop_front();
                    let more = !job.rest.is_empty();
                    if !more {
                        st.sending.remove(&id);
                    }
                    more
                };
                if more {
                    let ms = delay(host);
                    self.after(host, id, ms);
                }
            }
            Ok(r) => match wait_of(&r) {
                Some(ms) => self.after(host, id, ms),
                None => self.stop(host, id, &format!("status {}", r.status)),
            },
            Err(e) => match retry_in(&e) {
                Some(secs) => self.after(host, id, (secs.max(0.0) * 1000.0) as u64 + 50),
                None => self.stop(host, id, &e),
            },
        }
    }

    /// Gives job `id` up: says how many parts are missing and shows their text in the chat, to
    /// the user alone.
    fn stop(&self, host: &mut dyn Host, id: u64, why: &str) {
        let Some(job) = self.state.lock().sending.remove(&id) else {
            return;
        };
        let (missing, all) = (job.rest.len(), job.all);
        host.log(&format!(
            "split large messages: stopped, {missing} of {all} parts not sent ({why})"
        ));
        let (missing, all) = (missing.to_string(), all.to_string());
        let args = [("missing", &*missing), ("all", &*all)];
        let title = host.t("split-large-messages-title", &[]);
        let said = host.t("split-large-messages-stopped", &args);
        host.notify(&title, &said);
        let left = job.rest.iter().filter_map(|b| b.str_at(&["content"]));
        let left = left.collect::<Vec<_>>().join("\n");
        host.emit_dispatch(local_message(job.channel, &format!("{said}\n\n{left}")));
    }
}

impl Default for SplitLargeMessages {
    fn default() -> Self {
        Self::new()
    }
}

fn number(host: &dyn Host, key: &str) -> Option<i64> {
    match host.setting(key)? {
        Val::Float(f) => Some(f as i64),
        v => v.as_i64(),
    }
}

fn delay(host: &dyn Host) -> u64 {
    let ms = number(host, SETTING_DELAY).unwrap_or(DELAY);
    ms.clamp(0, MOST_DELAY) as u64
}

/// An id as text, sent as a string or a number.
fn id_text(v: &Val) -> Option<String> {
    v.as_str()
        .map(str::to_owned)
        .or_else(|| v.snowflake().map(|n| n.to_string()))
        .filter(|s| !s.is_empty())
}

/// A nonce as the client makes them: a snowflake of now.
fn new_nonce(id: u64) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = (COUNTER.fetch_add(1, Ordering::Relaxed) + id) & 0xfff;
    let ms = (now_ms() - DISCORD_EPOCH_MS).max(0) as u64;
    ((ms << 22) | n).to_string()
}

/// The channel of `POST /channels/{id}/messages`.
fn sent_to(method: &str, route: &str) -> Option<u64> {
    let seg: Vec<&str> = route.trim_matches('/').split('/').collect();
    match (method, seg.as_slice()) {
        ("POST", ["channels", id, "messages"]) => id.parse().ok(),
        _ => None,
    }
}

/// How long a 429 asks to wait; `None` when it is no such answer, or not one to wait for.
fn wait_of(r: &HostResponse) -> Option<u64> {
    if r.status != 429 {
        return None;
    }
    let body = r.body.as_ref();
    if body.and_then(|b| b.get("code")).and_then(Val::as_i64) == Some(SLOW_MODE_CODE) {
        return None;
    }
    let secs = match body.and_then(|b| b.get("retry_after")) {
        Some(Val::Float(f)) => Some(*f),
        Some(v) => v.as_i64().map(|n| n as f64),
        None => None,
    }
    .or_else(|| {
        let (_, v) = r.headers.iter().find(|(k, _)| k == "retry-after")?;
        v.trim().parse().ok()
    })
    .unwrap_or(5.0);
    let ms = (secs.max(0.0) * 1000.0).ceil() as u64 + 250;
    (ms <= MAX_WAIT_MS).then_some(ms)
}

/// Whether the channel makes you wait between messages. Asked only for a message that is about to
/// be split; a channel that cannot be read counts as one without slow mode.
fn slow_mode(host: &mut dyn Host, channel: u64) -> bool {
    let Ok(HostResponse {
        status: 200,
        body: Some(c),
        ..
    }) = host.rest("GET", &format!("/channels/{channel}"), None)
    else {
        return false;
    };
    if c.get("rate_limit_per_user")
        .and_then(Val::as_i64)
        .unwrap_or(0)
        <= 0
    {
        return false;
    }
    let guild = c
        .id_at(&["guild_id"])
        .or_else(|| host.channel_guild(channel));
    let (Some(guild), Some(me)) = (guild, host.self_id()) else {
        return true;
    };
    // A thread has the permissions of its channel.
    let place = match c.get("type").and_then(Val::as_i64) {
        Some(10..=12) => c.id_at(&["parent_id"]).unwrap_or(channel),
        _ => channel,
    };
    let model = shared_permissions();
    ![MANAGE_MESSAGES, MANAGE_CHANNELS, BYPASS_SLOWMODE]
        .iter()
        .any(|bit| model.can(guild, me, place, *bit) == Some(true))
}

/// Refuses the message as Discord refuses one that is too long, so the client keeps it as a
/// failed one, and says why.
fn refuse(host: &mut dyn Host, key: &str, args: &[(&str, &str)]) -> Verdict {
    let (title, text) = (host.t("split-large-messages-title", &[]), host.t(key, args));
    host.notify(&title, &text);
    let mut body = Val::map();
    body.set("code", Val::Int(50035));
    body.set("message", Val::Str(text));
    Verdict::Reply {
        status: 400,
        body: Some(body),
    }
}

impl Plugin for SplitLargeMessages {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        match event {
            EventKind::RestRequest { method, route }
            | EventKind::RestResponse { method, route } => sent_to(method, route).is_some(),
            EventKind::Dispatch { name } => matches!(*name, "READY" | "USER_UPDATE" | TIMER_EVENT),
            _ => false,
        }
    }

    fn wants_gateway(&self) -> bool {
        true
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        match event {
            Event::RestRequest {
                method,
                route,
                body: Some(body),
            } => {
                if let Some(channel) = sent_to(method, route) {
                    return self.first(host, channel, body);
                }
            }
            Event::RestResponse {
                method,
                route,
                status,
                body,
            } if sent_to(method, route).is_some() => self.answered(host, status, body),
            Event::Dispatch { name, payload, .. } => {
                let d = crate::state::dispatch_data(payload);
                if name == TIMER_EVENT {
                    let id = d.str_at(&["tag"]).and_then(|t| t.strip_prefix(NEXT));
                    if let Some(id) = id.and_then(|id| id.parse().ok()) {
                        self.step(host, id);
                    }
                    return Verdict::Pass;
                }
                let user = if name == "READY" {
                    d.get("user")
                } else {
                    Some(d)
                };
                if let Some(user) = user
                    && let Some(id) = user.id_at(&["id"])
                    && (name == "READY" || host.self_ids().contains(&id))
                {
                    let tier = user.get("premium_type").and_then(Val::as_i64).unwrap_or(0);
                    self.state.lock().tiers.insert(id, tier);
                }
            }
            _ => {}
        }
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests;
