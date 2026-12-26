//! GlobalBadges: PhoeCord's badges on everyone's profile, and those of other client mods.
//!
//! **PhoeCord's badges.** Whoever wants one asks for it on PhoeCord's Discord server (a button in
//! #badges, [`PAGE`]); nobody is listed without that. The server's bot writes the list, [`LIST`]:
//!
//! ```json
//! {"version": 1, "users": {"<sha256 of phoecord-badge:<user id>, 32 hex digits>": ["user", "developer"]}}
//! ```
//!
//! They go into Discord's own `badges` of the profile answer, beside Discord's ([`own_badge`]).
//! Once, when none of the user's accounts is on the
//! list, a card asks whether they want one.
//!
//! **Other mods' badges** (Vencord, Equicord, Aliucord, BetterDiscord and more; 2.4.23), with
//! `otherMods` on: the list [`API`] of Equibadges, run by the Equicord project (about 2 MB, every
//! user with a badge). Only pictures on the hosts the badge services use ([`ART_HOSTS`],
//! `cdn.discordapp.com`) are taken; Discord's own badges (`mod` = `discord`) are skipped.
//!
//! **Privacy:** each list is downloaded whole through `Host::fetch_with` after the gateway connects
//! and then every [`LIST_MS`] or [`REFRESH_MS`] (after [`RETRY_MS`] when it failed), and matched
//! here: its server sees the IP address, and never whose profile is opened or who the user is.
//!
//! On the way in, other mods' badges go into the answer to `GET /users/{id}/profile` (or `@me`)
//! under a key of our own, [`KEY`]: `name`, `image` and `link` (what a click opens). The profile's
//! section draws them (`phoecord-loader`, `ui::profile`). Not into Discord's `badges`: the client
//! looks for those pictures on Discord's CDN, where most of these are not.
//!
//! **On Android** ([`GlobalBadges::on_android`]) only PhoeCord's own come: nothing there draws
//! [`KEY`] or the card. Android ends apps often, so the list is kept in the plugin's store and
//! asked for again when it is [`LIST_MS`] old, not at each start.
//!
//! Settings (`[plugins.global_badges]`): `otherMods` (`false`); `badgeVault` (`false`): with it also
//! BadgeVault badges, which any user can make for themselves.

use crate::late::Alarm;
use crate::state::Shared;
use phoecord_core::{
    ButtonTone, Event, EventKind, Host, HostResponse, Manifest, Modal, ModalButton, ModalItem,
    Plugin, TIMER_EVENT, UiEvent, Val, Verdict,
};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

pub const PLUGIN_ID: &str = "global_badges";
/// Where other mods' badges are in the profile answer.
pub const KEY: &str = "phoecord_badges";
/// How to get a badge; what a click on one opens.
pub const PAGE: &str = "https://phoecord.dev/badge";
const LIST_HOST: &str = "raw.githubusercontent.com";
const LIST: &str = "https://raw.githubusercontent.com/phoecord/phoecord-badges/main/badges.json";
const LIST_MS: u64 = 60 * 60 * 1000;
const LIST_TAG: &str = "phoecord";

/// PhoeCord's badges: the name in the list, what the profile says and the picture, an emoji of our
/// bot (`assets/badges` in the repository). In the order they are shown.
const KINDS: &[(&str, &str, &str)] = &[
    ("developer", "PhoeCord Developer", "1586160876925227140"),
    ("contributor", "PhoeCord Contributor", "1586160879815102635"),
    ("bug_hunter", "PhoeCord Bug Hunter", "1586160882587668480"),
    ("user", "PhoeCord User", "1586160874018840677"),
];

/// A badge of [`KINDS`] as Discord's own `badges` have them. The client takes a badge's picture from
/// `cdn.discordapp.com/badge-icons/{icon}.png` and resolves the `..`, so an emoji on the same CDN
/// serves (seen live on Windows, Stable 2.0.102170).
fn own_badge(place: usize) -> Val {
    let (kind, name, emoji) = KINDS[place];
    let mut v = Val::map();
    v.set("id", Val::Str(format!("phoecord_{kind}")));
    v.set("description", Val::Str(name.into()));
    v.set("icon", Val::Str(format!("../emojis/{emoji}")));
    v.set("link", Val::Str(PAGE.into()));
    v
}

/// The card that asks whether the user wants a badge.
const ASK: &str = "ask";
/// Set in the plugin's store once it was shown.
const ASKED: &str = "asked";
/// The last list in the plugin's store: when it came and what it said.
const KEPT: &str = "list";
/// After the start, so that it does not come up while Discord is still loading.
const ASK_MS: u64 = 30 * 1000;
/// How often a client that cannot show it yet is tried.
const ASK_TRIES: u32 = 10;

const HOST: &str = "badges.equicord.org";
const API: &str = "https://badges.equicord.org/users";
const REFRESH_MS: u64 = 6 * 60 * 60 * 1000;
const RETRY_MS: u64 = 30 * 1000;
const TAG: &str = "refresh";
const ART_HOSTS: &[&str] = &[
    "*.equicord.org",
    "badges.vencord.dev",
    "gb.obamabot.me",
    "nekocord.dev",
    "codeberg.org",
    "paicord.llsc12.me",
];
const PROVIDERS: &[(&str, &str)] = &[
    ("aliucord", "Aliucord"),
    ("equicord", "Equicord"),
    ("nekocord", "Nekocord"),
    ("raincord", "Raincord"),
    ("replugged", "Replugged"),
    ("reviewdb", "ReviewDB"),
    ("vencord", "Vencord"),
    ("enmity", "Enmity"),
    ("velocity", "Velocity"),
    ("aero", "Aero"),
    ("goosemod", "GooseMod"),
    ("vendroidenhanced", "Vendroid Enhanced"),
    ("paicord", "Paicord"),
    ("revenge", "Revenge"),
    ("betterdiscord", "BetterDiscord"),
    ("record", "ReCord"),
    ("bunny", "Bunny"),
];
/// Words that make a badge name a role, which reads better with the mod's name in front.
const ROLES: &[&str] = &[
    "contributor",
    "early user",
    "developer",
    "dev",
    "donor",
    "donator",
    "staff",
    "team",
];

#[derive(Clone, Debug, PartialEq, Eq)]
struct Badge {
    /// The mod's short name, lower case.
    kind: String,
    /// The mod's display name.
    source: String,
    name: String,
    uri: String,
}

impl Badge {
    fn display_name(&self) -> String {
        if is_role(&self.name)
            && !self
                .name
                .to_ascii_lowercase()
                .starts_with(&self.source.to_ascii_lowercase())
        {
            format!("{} {}", self.source, self.name)
        } else {
            self.name.clone()
        }
    }

    fn to_val(&self) -> Val {
        shown(&self.display_name(), &self.uri, &self.uri)
    }
}

/// One badge of [`KEY`].
fn shown(name: &str, image: &str, link: &str) -> Val {
    let mut v = Val::map();
    v.set("name", Val::Str(name.into()));
    v.set("image", Val::Str(image.into()));
    v.set("link", Val::Str(link.into()));
    v
}

/// `user` as PhoeCord's list names them: who is on it cannot be read off it, only asked for a
/// known id.
fn list_key(user: u64) -> String {
    let hash = Sha256::digest(format!("phoecord-badge:{user}"));
    hash[..16].iter().map(|b| format!("{b:02x}")).collect()
}

fn now_ms() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| d.as_millis() as u64)
}

/// The list kept in the store and how long it is still new enough, if it is.
fn kept_list(kept: &Val, now: u64) -> Option<(HashMap<String, Vec<usize>>, u64)> {
    let at = u64::try_from(kept.get("at")?.as_i64()?).ok()?;
    let left = LIST_MS.checked_sub(now.checked_sub(at)?)?;
    Some((parse_list(kept.get("list")?)?, left))
}

/// The users of PhoeCord's list with the places of their badges in [`KINDS`]; a badge this version
/// does not know is left out. `None`: it is no such list.
fn parse_list(list: &Val) -> Option<HashMap<String, Vec<usize>>> {
    let Val::Map(users) = list.get("users")? else {
        return None;
    };
    let users = users.iter().filter_map(|(key, kinds)| {
        let has = |kind: &str| kinds.as_list().iter().any(|k| k.as_str() == Some(kind));
        let places: Vec<usize> = (0..KINDS.len()).filter(|&i| has(KINDS[i].0)).collect();
        Some((key.as_str()?.to_owned(), places))
    });
    Some(users.collect())
}

fn is_role(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    ROLES.iter().any(|term| {
        lower.match_indices(term).any(|(at, _)| {
            let before = at.checked_sub(1).map_or(b' ', |i| bytes[i]);
            let after = bytes.get(at + term.len()).copied().unwrap_or(b' ');
            !before.is_ascii_alphanumeric() && !after.is_ascii_alphanumeric()
        })
    })
}

fn allowed_art(uri: &str) -> bool {
    let lower = uri.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("https://") else {
        return false;
    };
    let host = &rest[..rest.find(['/', ':', '?', '#']).unwrap_or(rest.len())];
    !host.is_empty()
        && (host == "cdn.discordapp.com"
            || ART_HOSTS.iter().any(|a| match a.strip_prefix('*') {
                Some(suffix) => host.ends_with(suffix),
                None => host == *a,
            }))
}

/// The badges of one user's entries in the list.
fn parse(entries: &[Val]) -> Vec<Badge> {
    let mut seen = HashSet::new();
    entries
        .iter()
        .filter_map(|e| {
            let kind = e.str_at(&["mod"])?.trim().to_ascii_lowercase();
            if kind.is_empty() || kind == "discord" {
                return None;
            }
            let name = e.str_at(&["tooltip"])?.trim().to_string();
            let uri = e.str_at(&["badge"]).unwrap_or("").trim().to_string();
            if name.is_empty() || !allowed_art(&uri) || !seen.insert(uri.clone()) {
                return None;
            }
            let source = PROVIDERS
                .iter()
                .find(|(k, _)| *k == kind)
                .map_or_else(|| kind.clone(), |(_, n)| (*n).to_string());
            Some(Badge {
                kind,
                source,
                name,
                uri,
            })
        })
        .collect()
}

#[derive(Default)]
struct State {
    /// PhoeCord's list, once it came.
    ours: Option<HashMap<String, Vec<usize>>>,
    ours_pending: Alarm,
    /// Other mods' badges.
    users: HashMap<u64, Vec<Badge>>,
    /// A refresh of them is scheduled or running.
    pending: Alarm,
    /// How often the card was tried at this start; `None` before the first login.
    ask_tries: Option<u32>,
}

/// The user of `GET /users/{id or @me}/profile`.
fn profile_user(method: &str, route: &str, me: Option<u64>) -> Option<u64> {
    if method != "GET" {
        return None;
    }
    let id = route
        .trim_end_matches('/')
        .strip_prefix("/users/")?
        .strip_suffix("/profile")?;
    if id == "@me" { me } else { id.parse().ok() }
}

pub struct GlobalBadges {
    manifest: Manifest,
    state: Shared<State>,
    android: bool,
}

impl GlobalBadges {
    pub fn new() -> GlobalBadges {
        GlobalBadges {
            manifest: {
                let mut m = Manifest::new(
                    PLUGIN_ID,
                    "GlobalBadges",
                    env!("CARGO_PKG_VERSION"),
                    "PhoeCord badges on profiles, and badges from other client mods if you want them",
                );
                m.layers = vec![phoecord_core::Layer::Network, phoecord_core::Layer::Ui];
                m.authors = vec!["Cheterin Group".into()];
                m.fetch = vec![LIST_HOST.into(), HOST.into()];
                m
            },
            state: Shared::default(),
            android: false,
        }
    }

    /// PhoeCord's own badges only, no card, and the list kept over restarts.
    pub fn on_android() -> GlobalBadges {
        let mut plugin = GlobalBadges::new();
        plugin.manifest.fetch = vec![LIST_HOST.into()];
        plugin.android = true;
        plugin
    }

    /// Whether other mods' badges are asked for.
    fn others(&self, host: &dyn Host) -> bool {
        !self.android && setting(host, "otherMods")
    }

    fn schedule(&self, host: &mut dyn Host, after_ms: u64) {
        let mut st = self.state.lock();
        if !st.pending.is_set() && host.schedule(after_ms, TAG).is_ok() {
            st.pending.set(after_ms);
        }
    }

    fn schedule_list(&self, host: &mut dyn Host, after_ms: u64) {
        let mut st = self.state.lock();
        if !st.ours_pending.is_set() && host.schedule(after_ms, LIST_TAG).is_ok() {
            st.ours_pending.set(after_ms);
        }
    }

    /// Downloads PhoeCord's list.
    fn refresh_list(&self, host: &mut dyn Host) {
        self.state.lock().ours_pending.clear();
        if self.android {
            // Two timers may have come at once after the phone slept.
            host.cancel_schedule(LIST_TAG);
            let kept = host.kv_get(KEPT);
            if let Some((list, left)) = kept.and_then(|kept| kept_list(&kept, now_ms())) {
                self.state.lock().ours = Some(list);
                return self.schedule_list(host, left);
            }
        }
        let list = match host.fetch_with("GET", LIST, &[("Accept", "application/json")], None) {
            Ok(HostResponse {
                status: 200..=299,
                body: Some(b),
                ..
            }) => match parse_list(&b) {
                Some(list) => {
                    if self.android {
                        let mut kept = Val::map();
                        kept.set("at", Val::Int(now_ms() as i64));
                        kept.set("list", b);
                        host.kv_set(KEPT, kept);
                    }
                    Ok(list)
                }
                None => Err("not a badge list".to_owned()),
            },
            Ok(HostResponse { status, .. }) => Err(format!("HTTP {status}")),
            Err(e) => Err(e),
        };
        match list {
            Ok(list) => {
                self.state.lock().ours = Some(list);
                self.schedule_list(host, LIST_MS);
            }
            Err(why) => {
                host.log(&format!("PhoeCord's badge list: {why}"));
                // The last one stays. A server that is away is not asked twice a minute for hours.
                self.schedule_list(host, 10 * RETRY_MS);
            }
        }
    }

    /// Asks once whether the user wants a badge, when none of their accounts has one.
    fn ask(&self, host: &mut dyn Host) {
        if host.kv_get(ASKED).is_some() {
            return;
        }
        let mine = host.self_ids();
        let known = {
            let st = self.state.lock();
            st.ours
                .as_ref()
                .map(|list| mine.iter().any(|&id| list.contains_key(&list_key(id))))
        };
        if known == Some(true) {
            return host.kv_set(ASKED, Val::Bool(true));
        }
        // Without the list it is not known whether they have one already.
        let shown = known.is_some() && !mine.is_empty() && {
            let text = |key: &str| host.t(key, &[]);
            let card = Modal::new(ASK, text("global_badges-ask-title"))
                .with(ModalItem::Text(text("global_badges-ask")))
                .with(ModalItem::Muted(text("global_badges-ask-note")))
                .button(ModalButton::new("close", "").tone(ButtonTone::Corner))
                .button(ModalButton::new("no", text("global_badges-ask-no")))
                .button(
                    ModalButton::new("get", text("global_badges-ask-get"))
                        .tone(ButtonTone::Primary),
                )
                .as_card(false);
            host.open_modal(card).is_ok()
        };
        if shown {
            return host.kv_set(ASKED, Val::Bool(true));
        }
        let again = {
            let mut st = self.state.lock();
            let tries = st.ask_tries.get_or_insert(0);
            *tries += 1;
            *tries < ASK_TRIES
        };
        if again {
            let _ = host.schedule(ASK_MS, ASK);
        }
    }

    fn refresh(&self, host: &mut dyn Host) {
        self.state.lock().pending.clear();
        if !self.others(host) {
            return;
        }
        let list = match host.fetch_with("GET", API, &[("Accept", "application/json")], None) {
            Ok(HostResponse {
                status: 200..=299,
                body: Some(b),
                ..
            }) => b,
            Ok(HostResponse { status, .. }) => {
                host.log(&format!("badge list: HTTP {status}"));
                return self.schedule(host, RETRY_MS);
            }
            Err(e) => {
                host.log(&format!("badge list: {e}"));
                return self.schedule(host, RETRY_MS);
            }
        };
        let users: HashMap<u64, Vec<Badge>> = match list.get("users") {
            Some(Val::Map(m)) => m
                .iter()
                .filter_map(|(k, v)| {
                    let id = k.as_str()?.parse().ok()?;
                    let badges = parse(v.as_list());
                    (!badges.is_empty()).then_some((id, badges))
                })
                .collect(),
            _ => HashMap::new(),
        };
        if users.is_empty() {
            return self.schedule(host, RETRY_MS);
        }
        host.log(&format!("badge list: {} users with badges", users.len()));
        self.state.lock().users = users;
        self.schedule(host, REFRESH_MS);
    }
}

fn setting(host: &dyn Host, key: &str) -> bool {
    host.setting(key).and_then(|v| v.as_bool()) == Some(true)
}

impl Default for GlobalBadges {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for GlobalBadges {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        match event {
            EventKind::Dispatch { name } => *name == "READY" || *name == TIMER_EVENT,
            EventKind::RestResponse { method, route } => {
                *method == "GET" && route.starts_with("/users/") && route.ends_with("/profile")
            }
            EventKind::Ui { name } => *name == "modal_action",
            _ => false,
        }
    }

    fn wants_gateway(&self) -> bool {
        true
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        match event {
            Event::Dispatch { name: "READY", .. } => {
                // Also when a refresh of a list already here fell due with the plugin off.
                self.schedule_list(host, 0);
                if self.others(host) {
                    self.schedule(host, 0);
                }
                let first = self.state.lock().ask_tries.replace(0).is_none();
                if first && !self.android && host.kv_get(ASKED).is_none() {
                    let _ = host.schedule(ASK_MS, ASK);
                }
                Verdict::Pass
            }
            Event::Ui(UiEvent::ModalAction {
                modal: ASK,
                action: "get",
            }) => {
                let title = host.t("global_badges-ask-title", &[]);
                crate::outside::open_or_tell(host, &title, PAGE);
                Verdict::Pass
            }
            Event::Dispatch {
                name: TIMER_EVENT,
                payload,
                ..
            } => {
                let tag = payload
                    .str_at(&["d", "tag"])
                    .or_else(|| payload.str_at(&["tag"]));
                match tag {
                    Some(TAG) => self.refresh(host),
                    Some(LIST_TAG) => self.refresh_list(host),
                    Some(ASK) => self.ask(host),
                    _ => {}
                }
                Verdict::Pass
            }
            Event::RestResponse {
                method,
                route,
                status: 200..=299,
                body,
            } => {
                let Some(user) = profile_user(method, route, host.self_id()) else {
                    return Verdict::Pass;
                };
                let (others, vault) = (self.others(host), setting(host, "badgeVault"));
                let (ours, theirs, no_list, no_others) = {
                    let st = self.state.lock();
                    let ours = st.ours.as_ref().and_then(|l| l.get(&list_key(user)));
                    let ours: Vec<Val> =
                        ours.into_iter().flatten().map(|&i| own_badge(i)).collect();
                    let theirs = st.users.get(&user).filter(|_| others);
                    let theirs: Vec<Val> = theirs
                        .into_iter()
                        .flatten()
                        .filter(|b| vault || b.kind != "badgevault")
                        .map(Badge::to_val)
                        .collect();
                    let no_others = others && st.users.is_empty();
                    (ours, theirs, st.ours.is_none(), no_others)
                };
                // A list never arrived (the plugin, or `otherMods`, was switched on after READY).
                if no_list {
                    self.schedule_list(host, 0);
                }
                if no_others {
                    self.schedule(host, 0);
                }
                if (ours.is_empty() && theirs.is_empty()) || !matches!(body, Val::Map(_)) {
                    return Verdict::Pass;
                }
                if !ours.is_empty() {
                    let mut badges = body
                        .get("badges")
                        .map_or_else(Vec::new, |b| b.as_list().to_vec());
                    badges.extend(ours);
                    body.set("badges", Val::List(badges));
                }
                if !theirs.is_empty() {
                    body.set(KEY, Val::List(theirs));
                }
                Verdict::Changed
            }
            _ => Verdict::Pass,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Rec, j};

    const THEIRS: &str = r#"{"status":200,"users":{
        "5":[{"tooltip":"Vencord Contributor","mod":"vencord","badge":"https://badges.equicord.org/public/badges/vencord.png"},
             {"tooltip":"Cute","mod":"badgevault","badge":"https://gb.obamabot.me/1.png"},
             {"tooltip":"Evil","mod":"x","badge":"https://evil.example/a.png"},
             {"tooltip":"Staff","mod":"discord","badge":"https://cdn.discordapp.com/a.png"},
             {"tooltip":"Dup","mod":"equicord","badge":"https://badges.equicord.org/public/badges/vencord.png"}],
        "6":[{"tooltip":"Donor","mod":"equicord","badge":"https://cdn.discordapp.com/emojis/1.webp"}]}}"#;
    const READY: &str = r#"{"op":0,"t":"READY","d":{}}"#;

    fn ours(users: &[(u64, &str)]) -> String {
        let users = users
            .iter()
            .map(|(id, kinds)| format!("\"{}\":{kinds}", list_key(*id)));
        let users = users.collect::<Vec<_>>().join(",");
        format!(r#"{{"version":1,"users":{{{users}}}}}"#)
    }

    fn ev(p: &GlobalBadges, h: &mut Rec, t: &str, frame: &str) {
        let mut f = j(frame);
        p.on_event(
            h,
            Event::Dispatch {
                name: t,
                payload: &mut f,
                extra: &mut Vec::new(),
            },
        );
    }

    fn timer(p: &GlobalBadges, h: &mut Rec, tag: &str) {
        let frame = Rec::timer_frame(tag).to_json().to_string();
        ev(p, h, TIMER_EVENT, &frame);
    }

    /// What the profile of `route` got: the name of each badge in Discord's row, then of each under
    /// [`KEY`].
    fn names(p: &GlobalBadges, h: &mut Rec, route: &str) -> Vec<String> {
        let mut body = j(r#"{"badges":[{"id":"hypesquad"}]}"#);
        let verdict = p.on_event(
            h,
            Event::RestResponse {
                method: "GET",
                route,
                status: 200,
                body: &mut body,
            },
        );
        let row = body.get("badges").unwrap().as_list();
        assert_eq!(row[0].str_at(&["id"]), Some("hypesquad"), "Discord's first");
        let theirs = body.get(KEY).map(Val::as_list).unwrap_or_default();
        let ours = row[1..].iter().map(|b| b.str_at(&["description"]));
        let names = ours.chain(theirs.iter().map(|b| b.str_at(&["name"])));
        let names: Vec<String> = names.map(|n| n.unwrap().to_owned()).collect();
        assert_eq!(verdict == Verdict::Changed, !names.is_empty());
        names
    }

    fn tags(h: &Rec) -> Vec<&str> {
        h.scheduled.iter().map(|(_, tag)| tag.as_str()).collect()
    }

    #[test]
    fn those_who_asked_for_a_phoecord_badge_have_it_on_their_profile() {
        let list = ours(&[(5, r#"["user","developer","from-the-future"]"#), (6, "[]")]);
        let mut h = Rec::default().answer_fetch("GET", LIST, 200, &list);
        let p = GlobalBadges::new();
        ev(&p, &mut h, "READY", READY);
        assert_eq!(tags(&h), [LIST_TAG, ASK], "nobody else's server is asked");
        timer(&p, &mut h, LIST_TAG);
        assert_eq!(h.scheduled[2], (LIST_MS, LIST_TAG.to_string()));
        assert_eq!(
            names(&p, &mut h, "/users/5/profile"),
            ["PhoeCord Developer", "PhoeCord User"]
        );
        assert!(names(&p, &mut h, "/users/6/profile").is_empty());
        assert!(names(&p, &mut h, "/users/7/profile").is_empty());
        assert_eq!(h.fetch_calls.len(), 1);
    }

    /// The bot that writes the list makes its keys the same way (`phoecord-bot`, `badges.ts`).
    #[test]
    fn the_keys_of_the_list_never_change() {
        assert_eq!(
            list_key(1219803151180370021),
            "ae4b59565b1169799b80ab0065486efd"
        );
    }

    #[test]
    fn a_list_that_failed_is_asked_for_again_and_the_last_one_stays() {
        let mut h = Rec::default();
        let p = GlobalBadges::new();
        assert!(names(&p, &mut h, "/users/5/profile").is_empty());
        assert_eq!(h.scheduled, [(0, LIST_TAG.to_string())]);
        timer(&p, &mut h, LIST_TAG);
        assert_eq!(h.scheduled[1], (10 * RETRY_MS, LIST_TAG.to_string()));
        names(&p, &mut h, "/users/5/profile");
        assert_eq!(h.scheduled.len(), 2, "one timer at a time");
        h = h.answer_fetch("GET", LIST, 200, &ours(&[(5, r#"["user"]"#)]));
        timer(&p, &mut h, LIST_TAG);
        h = h.answer_fetch("GET", LIST, 200, "[]");
        timer(&p, &mut h, LIST_TAG);
        assert_eq!(names(&p, &mut h, "/users/5/profile"), ["PhoeCord User"]);
    }

    #[test]
    fn a_refresh_lost_while_the_plugin_was_off_is_made_up_for() {
        let mut h = Rec::default().with("otherMods", Val::Bool(true));
        let p = GlobalBadges::new();
        ev(&p, &mut h, "READY", READY);
        assert_eq!(tags(&h), [LIST_TAG, TAG, ASK]);
        // Off when they were due: the next login, or a profile, asks again.
        for by_login in [true, false] {
            p.state.lock().pending.lose();
            p.state.lock().ours_pending.lose();
            h.scheduled.clear();
            if by_login {
                ev(&p, &mut h, "READY", READY);
            } else {
                names(&p, &mut h, "/users/5/profile");
            }
            assert_eq!(tags(&h), [LIST_TAG, TAG]);
        }
    }

    #[test]
    fn other_mods_badges_come_only_when_asked_for() {
        let mut h = Rec::default()
            .answer_fetch("GET", LIST, 200, &ours(&[(5, r#"["user"]"#)]))
            .answer_fetch("GET", API, 200, THEIRS);
        h.self_id = Some(6);
        let p = GlobalBadges::new();
        timer(&p, &mut h, LIST_TAG);
        // Switched off since it was scheduled.
        timer(&p, &mut h, TAG);
        assert_eq!(h.fetch_calls.len(), 1);
        h.settings.insert("otherMods".into(), Val::Bool(true));
        names(&p, &mut h, "/users/5/profile");
        assert_eq!(h.scheduled.last().unwrap(), &(0, TAG.to_string()));
        timer(&p, &mut h, TAG);
        assert_eq!(h.scheduled.last().unwrap(), &(REFRESH_MS, TAG.to_string()));
        assert_eq!(
            names(&p, &mut h, "/users/5/profile"),
            ["PhoeCord User", "Vencord Contributor"]
        );
        // A role badge gets its mod's name; @me is the signed-in user.
        assert_eq!(names(&p, &mut h, "/users/@me/profile"), ["Equicord Donor"]);
        h.settings.insert("badgeVault".into(), Val::Bool(true));
        assert_eq!(names(&p, &mut h, "/users/5/profile").len(), 3);
        h.settings.insert("otherMods".into(), Val::Bool(false));
        assert_eq!(names(&p, &mut h, "/users/5/profile"), ["PhoeCord User"]);
    }

    #[test]
    fn the_card_comes_once_and_not_to_those_who_have_a_badge() {
        let host = |users: &[(u64, &str)]| {
            let mut h = Rec::default().answer_fetch("GET", LIST, 200, &ours(users));
            h.self_id = Some(6);
            h.draws_modals = true;
            h
        };
        let mut h = host(&[(5, r#"["user"]"#)]);
        let p = GlobalBadges::new();
        ev(&p, &mut h, "READY", READY);
        // The list is not here yet: later.
        timer(&p, &mut h, ASK);
        assert!(h.modals.is_empty() && h.kv.is_empty());
        assert_eq!(h.scheduled.last().unwrap(), &(ASK_MS, ASK.to_string()));
        timer(&p, &mut h, LIST_TAG);
        timer(&p, &mut h, ASK);
        assert!(h.modals[0].card && h.modals.len() == 1);
        timer(&p, &mut h, ASK);
        assert_eq!(h.modals.len(), 1);
        h.scheduled.clear();
        ev(&GlobalBadges::new(), &mut h, "READY", READY);
        assert_eq!(tags(&h), [LIST_TAG], "nor at the next start");

        let mut h = host(&[(6, r#"["user"]"#)]);
        let p = GlobalBadges::new();
        timer(&p, &mut h, LIST_TAG);
        timer(&p, &mut h, ASK);
        assert!(h.modals.is_empty() && h.kv.contains_key(ASKED));

        // A client that cannot show it is left alone after a while.
        let mut h = host(&[]);
        h.draws_modals = false;
        timer(&p, &mut h, LIST_TAG);
        h.scheduled.clear();
        h.self_id = Some(7);
        (0..ASK_TRIES + 3).for_each(|_| timer(&p, &mut h, ASK));
        assert_eq!(h.scheduled.len(), ASK_TRIES as usize - 1);
        assert!(h.kv.is_empty());
    }

    #[test]
    fn on_android_the_list_is_kept_and_nothing_else_is_asked() {
        let list = ours(&[(5, r#"["user"]"#)]);
        let mut h = Rec::default()
            .answer_fetch("GET", LIST, 200, &list)
            .answer_fetch("GET", API, 200, THEIRS)
            .with("otherMods", Val::Bool(true));
        h.self_id = Some(6);
        let p = GlobalBadges::on_android();
        assert_eq!(p.manifest().fetch, [LIST_HOST]);
        ev(&p, &mut h, "READY", READY);
        assert_eq!(tags(&h), [LIST_TAG], "no card, no other list");
        timer(&p, &mut h, LIST_TAG);
        timer(&p, &mut h, TAG);
        assert_eq!(names(&p, &mut h, "/users/5/profile"), ["PhoeCord User"]);
        // A second timer, and the next start within the hour: the kept one serves.
        timer(&p, &mut h, LIST_TAG);
        let p = GlobalBadges::on_android();
        h.scheduled.clear();
        ev(&p, &mut h, "READY", READY);
        timer(&p, &mut h, LIST_TAG);
        assert_eq!(names(&p, &mut h, "/users/5/profile"), ["PhoeCord User"]);
        let (after, tag) = h.scheduled.last().unwrap();
        assert!(tag == LIST_TAG && *after <= LIST_MS && *after > LIST_MS - 60_000);
        assert_eq!(h.fetch_calls.len(), 1);
        // An hour old, or from a clock that was set back: asked for again.
        for at in [now_ms() - LIST_MS - 1, now_ms() + LIST_MS] {
            let mut kept = h.kv[KEPT].clone();
            kept.set("at", Val::Int(at as i64));
            h.kv.insert(KEPT.into(), kept);
            let asked = h.fetch_calls.len();
            timer(&p, &mut h, LIST_TAG);
            assert_eq!(h.fetch_calls.len(), asked + 1);
        }
    }

    #[test]
    fn a_badge_of_ours_has_all_that_discords_row_reads() {
        for (place, (kind, name, emoji)) in KINDS.iter().enumerate() {
            assert!(emoji.parse::<u64>().is_ok() && name.starts_with("PhoeCord "));
            let badge = own_badge(place);
            let at = |key| badge.str_at(&[key]).unwrap().to_owned();
            assert_eq!(at("id"), format!("phoecord_{kind}"));
            assert_eq!(at("description"), *name);
            assert_eq!(at("icon"), format!("../emojis/{emoji}"));
            assert_eq!(at("link"), PAGE);
        }
        // An answer without the list gets one.
        let mut h = Rec::default().answer_fetch("GET", LIST, 200, &ours(&[(5, r#"["user"]"#)]));
        let p = GlobalBadges::new();
        timer(&p, &mut h, LIST_TAG);
        let mut body = j("{}");
        let answer = Event::RestResponse {
            method: "GET",
            route: "/users/5/profile",
            status: 200,
            body: &mut body,
        };
        assert_eq!(p.on_event(&mut h, answer), Verdict::Changed);
        assert_eq!(body.get("badges").unwrap().as_list().len(), 1);
        assert!(body.get(KEY).is_none());
    }

    #[test]
    fn helpers() {
        assert!(allowed_art("https://cdn.discordapp.com/x.png"));
        assert!(allowed_art("https://a.equicord.org/x.png"));
        assert!(!allowed_art("http://badges.vencord.dev/x.png"));
        assert!(!allowed_art("https://equicord.org.evil/x"));
        assert!(is_role("Early User"));
        assert!(!is_role("Developerish"));
        assert_eq!(profile_user("GET", "/users/@me/profile", None), None);
        assert_eq!(profile_user("GET", "/users/5/profile", None), Some(5));
        assert_eq!(profile_user("GET", "/users/5/notes", None), None);
    }
}
