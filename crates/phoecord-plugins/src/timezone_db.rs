//! TimezoneDB: show the local time of the people you talk to (Vencord userplugin: TimezoneDB).
//!
//! Ported from the TimezoneDB plugin for Vencord (https://wiki.vencord.dev/article/TimezoneDB,
//! Vencord pull request 376; GPL-3.0-or-later, Copyright (c) 2022 AAGaming and contributors). The
//! plugin keeps a timezone per user in two places: a list of your own (`/phoecord timezone`,
//! saved in the plugin's store, always wins) and the public TimezoneDB service, where people set
//! their own zone (the browser's zone, after signing in with Discord). Vencord shows the local
//! time on profiles and next to message timestamps.
//!
//! Here: `MESSAGE_CREATE` notes who wrote each message; the first time an author is seen their zone
//! is asked from the service (`GET /api/user/{id}`, answer
//! `{"userId": "1", "timezoneId": "Europe/Berlin", "timezone": "+1"}`, 404 for a user who set none), the answer is kept for an hour and a failure pauses the lookups
//! for five minutes. The header clock is the author's local time, `◷ 14:05`, placed after the
//! author's name by the loader's row hook (`phoecord_loader::hooks::row_ui`, from
//! [`shared_zones`]), in-process transport only, like MessageLatency's clock.
//!
//! needs: the profile popout line and the user context menu entry; the service's sign-in (to
//! set your own zone) stays on its web page.
//!
//! Switching it on: `[plugins.timezone_db] enabled = true`. Settings: `showInMessages` (true),
//! `use24Hour` (true), `lookUp` (true; off keeps to your own list and never calls the service).

use crate::bounded::Bounded;
use crate::commands::{FnCmd, Subcommand};
use crate::header_marks::{HeaderMark, Mark, author_names};
use crate::state::Shared;
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Val, Verdict};
use std::time::{Duration, Instant};

const PLUGIN_ID: &str = "timezone_db";
const API_HOST: &str = "timezonedb.catvibers.me";
const KV_OVERRIDES: &str = "overrides";
/// How long a looked-up zone (or "none") is trusted.
const TTL: Duration = Duration::from_secs(3600);
/// How long the service is left alone after a failed call.
const PAUSE: Duration = Duration::from_secs(300);
/// Authors whose zone is kept, and messages whose author is remembered.
const ZONES: usize = 2048;
const MESSAGES: usize = 4096;
const GREY: u32 = 0x949BA4;

/// The clock text of `zone` (an IANA name) at `now`: `14:05`, or `2:05 PM` when `h24` is off.
/// `None` for a name the zone database does not know.
fn clock_text(zone: &str, now: jiff::Timestamp, h24: bool) -> Option<String> {
    let tz = jiff::tz::TimeZone::get(zone).ok()?;
    let t = jiff::ZonedDateTime::new(now, tz);
    let (h, m) = (t.hour(), t.minute());
    Some(if h24 {
        format!("{h:02}:{m:02}")
    } else {
        let (h12, am) = (if h % 12 == 0 { 12 } else { h % 12 }, h < 12);
        format!("{h12}:{m:02} {}", if am { "AM" } else { "PM" })
    })
}

/// A zone name as the service and the command write it: trimmed, and known to the database.
fn valid_zone(name: &str) -> Option<String> {
    let name = name.trim();
    let tz = jiff::tz::TimeZone::get(name).ok()?;
    // `get` is case-insensitive; keep the database's own spelling.
    tz.iana_name().map(str::to_string)
}

/// The zone in the service's answer, `timezoneId`. Its `timezone` field is only the current UTC
/// offset (`+1`), which would go stale at the next clock change.
fn zone_of(body: &Val) -> Option<String> {
    valid_zone(body.str_at(&["timezoneId"])?)
}

/// A user id from what was typed: `123`, `<@123>` or `<@!123>`.
fn user_id(text: &str) -> Option<u64> {
    text.trim()
        .trim_start_matches("<@")
        .trim_end_matches('>')
        .trim_start_matches('!')
        .parse()
        .ok()
}

#[derive(Clone, Copy)]
struct Opts {
    in_messages: bool,
    h24: bool,
    look_up: bool,
}

impl Opts {
    fn read(host: &dyn Host) -> Opts {
        let flag =
            |k: &str, default: bool| host.setting(k).and_then(|v| v.as_bool()).unwrap_or(default);
        Opts {
            in_messages: flag("showInMessages", true),
            h24: flag("use24Hour", true),
            look_up: flag("lookUp", true),
        }
    }
}

/// What the service said about one user, and when.
struct Found {
    zone: Option<String>,
    at: Instant,
}

struct State {
    /// The user's zones from the service.
    found: Bounded<u64, Found>,
    /// Message id to its author and the names the client may show them under.
    authors: Bounded<u64, (u64, Vec<String>)>,
    /// Your own list, read from the store when a message arrives or a command runs.
    mine: Vec<(u64, String)>,
    paused_until: Option<Instant>,
    h24: bool,
}

impl Default for State {
    fn default() -> Self {
        State {
            found: Bounded::new(ZONES),
            authors: Bounded::new(MESSAGES),
            mine: Vec::new(),
            paused_until: None,
            h24: true,
        }
    }
}

impl State {
    /// The zone to show for `user`: your own entry first, then the service's.
    fn zone_of(&self, user: u64) -> Option<String> {
        self.mine
            .iter()
            .find(|(id, _)| *id == user)
            .map(|(_, z)| z.clone())
            .or_else(|| self.found.get(&user)?.zone.clone())
    }
}

fn read_mine(host: &dyn Host) -> Vec<(u64, String)> {
    let Some(Val::Map(fields)) = host.kv_get(KV_OVERRIDES) else {
        return Vec::new();
    };
    let mut out: Vec<(u64, String)> = fields
        .iter()
        .filter_map(|(k, v)| Some((k.as_str()?.parse().ok()?, v.as_str()?.to_string())))
        .collect();
    out.sort();
    out
}

fn write_mine(host: &mut dyn Host, mine: &[(u64, String)]) {
    let map = mine
        .iter()
        .map(|(id, zone)| (Val::Str(id.to_string()), Val::Str(zone.clone())))
        .collect();
    host.kv_set(KV_OVERRIDES, Val::Map(map));
}

/// The header clocks of the built-in plugin, which the loader's row hook reads.
#[derive(Clone, Default)]
pub struct Zones(Shared<State>);

impl Zones {
    /// What message `id`'s header gets: its author's local time now.
    pub fn of_message(&self, id: u64) -> Option<HeaderMark> {
        self.of_message_at(id, jiff::Timestamp::now())
    }

    fn of_message_at(&self, id: u64, now: jiff::Timestamp) -> Option<HeaderMark> {
        let st = self.0.lock();
        let (author, names) = st.authors.get(&id)?;
        let text = clock_text(&st.zone_of(*author)?, now, st.h24)?;
        Some(HeaderMark {
            names: names.clone(),
            mark: Mark {
                text: format!("\u{25F7} {text}"),
                color: GREY,
            },
        })
    }
}

pub fn shared_zones() -> Zones {
    static SHARED: std::sync::OnceLock<Shared<State>> = std::sync::OnceLock::new();
    Zones(SHARED.get_or_init(Shared::default).clone())
}

pub struct TimezoneDb {
    manifest: Manifest,
    state: Shared<State>,
}

impl TimezoneDb {
    pub fn new() -> TimezoneDb {
        TimezoneDb::with_state(Shared::default())
    }

    /// The built-in plugin, sharing its zones with [`shared_zones`].
    pub fn builtin() -> TimezoneDb {
        TimezoneDb::with_state(shared_zones().0)
    }

    fn with_state(state: Shared<State>) -> TimezoneDb {
        TimezoneDb {
            manifest: {
                let mut m = Manifest::new(
                    PLUGIN_ID,
                    "TimezoneDB",
                    env!("CARGO_PKG_VERSION"),
                    "Shows the local time of the people you talk to",
                );
                m.authors = vec!["Cheterin Group".into()];
                m.fetch = vec![API_HOST.into()];
                m
            },
            state,
        }
    }

    /// The service's zone for `user`, from the cache or the network; `None` when unknown, paused
    /// or the lookup failed.
    fn look_up(&self, host: &mut dyn Host, user: u64) -> Option<String> {
        {
            let st = self.state.lock();
            if let Some(f) = st.found.get(&user)
                && f.at.elapsed() < TTL
            {
                return f.zone.clone();
            }
            if st.paused_until.is_some_and(|t| Instant::now() < t) {
                return None;
            }
        }
        let url = format!("https://{API_HOST}/api/user/{user}");
        let zone = match host.fetch_with("GET", &url, &[("Accept", "application/json")], None) {
            Ok(r) if r.status == 200 => r.body.as_ref().and_then(zone_of),
            // The user set no zone.
            Ok(r) if r.status == 404 => None,
            Ok(r) => {
                host.log(&format!("TimezoneDB answered {}", r.status));
                self.pause();
                return None;
            }
            Err(e) => {
                host.log(&format!("TimezoneDB: {e}"));
                self.pause();
                return None;
            }
        };
        self.state.lock().found.put(
            user,
            Found {
                zone: zone.clone(),
                at: Instant::now(),
            },
        );
        zone
    }

    fn pause(&self) {
        self.state.lock().paused_until = Some(Instant::now() + PAUSE);
    }

    /// The `/phoecord timezone` command. Register it with `Commands::with`.
    pub fn command(&self) -> Box<dyn Subcommand> {
        let plugin = TimezoneDb {
            manifest: self.manifest.clone(),
            state: self.state.clone(),
        };
        FnCmd::new(
            PLUGIN_ID,
            "timezone",
            "Show or set the timezone of a user (your own list wins over TimezoneDB)",
            move |host, args| {
                let mine = read_mine(host);
                plugin.state.lock().mine = mine.clone();
                let Some(typed) = args.get("user") else {
                    if mine.is_empty() {
                        return "No timezones of your own yet. `/phoecord timezone user:<id> \
                                zone:Europe/Berlin` sets one, `zone:clear` removes it."
                            .into();
                    }
                    let now = jiff::Timestamp::now();
                    let h24 = Opts::read(host).h24;
                    let mut out = format!("**{} timezones of your own**", mine.len());
                    for (id, zone) in &mine {
                        let time = clock_text(zone, now, h24).unwrap_or_default();
                        out.push_str(&format!("\n- <@{id}> {zone} ({time})"));
                    }
                    return out;
                };
                let Some(user) = user_id(typed) else {
                    return "`user` must be a user id or a mention.".into();
                };
                if let Some(zone) = args.get("zone") {
                    let mut mine = mine;
                    if zone.trim().eq_ignore_ascii_case("clear") {
                        mine.retain(|(id, _)| *id != user);
                        write_mine(host, &mine);
                        plugin.state.lock().mine = mine;
                        return format!("Removed the timezone of <@{user}>.");
                    }
                    let Some(zone) = valid_zone(zone) else {
                        return format!(
                            "`{}` is not a timezone name. Use one like `Europe/Berlin` or `America/New_York`.",
                            zone.trim()
                        );
                    };
                    mine.retain(|(id, _)| *id != user);
                    mine.push((user, zone.clone()));
                    mine.sort();
                    write_mine(host, &mine);
                    plugin.state.lock().mine = mine;
                    return format!("<@{user}> is now in {zone}.");
                }
                let opts = Opts::read(host);
                let own = mine.iter().find(|(id, _)| *id == user).map(|(_, z)| z.clone());
                let (zone, from) = match own {
                    Some(z) => (Some(z), "your list"),
                    None if opts.look_up => (plugin.look_up(host, user), "TimezoneDB"),
                    None => (None, "your list"),
                };
                match zone {
                    Some(z) => format!(
                        "<@{user}>: {z}, {} now (from {from}).",
                        clock_text(&z, jiff::Timestamp::now(), opts.h24).unwrap_or_default()
                    ),
                    None => format!("No timezone known for <@{user}>."),
                }
            },
        )
        .option("user", "User id or mention", false)
        .option(
            "zone",
            "Timezone name, like Europe/Berlin, or clear",
            false,
        )
        .boxed()
    }
}

impl Default for TimezoneDb {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for TimezoneDb {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        matches!(
            event,
            EventKind::Dispatch {
                name: "MESSAGE_CREATE"
            }
        )
    }

    fn wants_gateway(&self) -> bool {
        true
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        let Event::Dispatch {
            name: "MESSAGE_CREATE",
            payload,
            ..
        } = event
        else {
            return Verdict::Pass;
        };
        let Some(d) = payload.get("d") else {
            return Verdict::Pass;
        };
        let (Some(id), Some(author)) = (d.id_at(&["id"]), d.id_at(&["author", "id"])) else {
            return Verdict::Pass;
        };
        let opts = Opts::read(host);
        if !opts.in_messages || d.at(&["author", "bot"]).and_then(Val::as_bool) == Some(true) {
            return Verdict::Pass;
        }
        {
            let mut st = self.state.lock();
            st.h24 = opts.h24;
            st.mine = read_mine(host);
            st.authors.put(id, (author, author_names(d)));
        }
        let has_own = self.state.lock().mine.iter().any(|(u, _)| *u == author);
        if opts.look_up && !has_own {
            self.look_up(host, author);
        }
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::Args;
    use crate::testutil::{Rec, j};

    fn at(s: &str) -> jiff::Timestamp {
        s.parse().unwrap()
    }

    fn create(p: &TimezoneDb, h: &mut Rec, id: u64, author: u64) {
        let mut frame = j(&format!(
            r#"{{"op":0,"t":"MESSAGE_CREATE","d":{{"id":"{id}","channel_id":"5","content":"hi","author":{{"id":"{author}","username":"ann","global_name":"Ann"}}}}}}"#
        ));
        let mut ex = Vec::new();
        let v = p.on_event(
            h,
            Event::Dispatch {
                name: "MESSAGE_CREATE",
                payload: &mut frame,
                extra: &mut ex,
            },
        );
        assert_eq!(v, Verdict::Pass);
    }

    fn run(p: &TimezoneDb, h: &mut Rec, options: &[(&str, &str)]) -> String {
        p.command().run(
            h,
            &Args {
                options: options
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            },
        )
    }

    const NOW: &str = "2026-12-20T13:05:00Z";

    #[test]
    fn clock_text_in_both_formats_and_with_dst() {
        assert_eq!(
            clock_text("Europe/Berlin", at(NOW), true).as_deref(),
            Some("14:05")
        );
        assert_eq!(
            clock_text("Asia/Tokyo", at(NOW), false).as_deref(),
            Some("10:05 PM")
        );
        // Summer time: Berlin is two hours ahead in July.
        assert_eq!(
            clock_text("Europe/Berlin", at("2026-07-01T00:30:00Z"), true).as_deref(),
            Some("02:30")
        );
        assert_eq!(
            clock_text("Pacific/Auckland", at("2026-12-20T11:00:00Z"), false).as_deref(),
            Some("12:00 AM")
        );
        assert_eq!(clock_text("Not/AZone", at(NOW), true), None);
    }

    #[test]
    fn zone_names_and_answers() {
        assert_eq!(
            valid_zone(" europe/berlin ").as_deref(),
            Some("Europe/Berlin")
        );
        assert_eq!(valid_zone("Mars/Base"), None);
        assert_eq!(
            zone_of(&j(r#"{"timezoneId":"America/New_York"}"#)).as_deref(),
            Some("America/New_York")
        );
        assert_eq!(zone_of(&j(r#"{"timezoneId":"nope"}"#)), None);
        // The service's answer as it is; the offset alone is not a zone.
        assert_eq!(
            zone_of(&j(
                r#"{"userId":"1","timezoneId":"Europe/Berlin","timezone":"+1"}"#
            ))
            .as_deref(),
            Some("Europe/Berlin")
        );
        assert_eq!(zone_of(&j(r#"{"timezone":"+1"}"#)), None);
        assert_eq!(user_id("<@!42>"), Some(42));
        assert_eq!(user_id(" 7 "), Some(7));
        assert_eq!(user_id("bob"), None);
    }

    #[test]
    fn a_message_gets_its_authors_local_time() {
        let p = TimezoneDb::new();
        let url = format!("GET https://{API_HOST}/api/user/77");
        let mut h = Rec::default().answer_fetch(
            "GET",
            &url["GET ".len()..],
            200,
            r#"{"timezoneId":"Europe/Berlin"}"#,
        );
        create(&p, &mut h, 900, 77);
        let zones = Zones(p.state.clone());
        let mark = zones.of_message_at(900, at(NOW)).unwrap();
        assert_eq!(mark.mark.text, "\u{25F7} 14:05");
        assert_eq!(mark.names, ["Ann", "ann"]);
        // The second message of the same author does not ask again.
        create(&p, &mut h, 901, 77);
        assert_eq!(h.fetch_calls.len(), 1);
        assert!(zones.of_message_at(901, at(NOW)).is_some());
        assert!(zones.of_message_at(1, at(NOW)).is_none());
    }

    #[test]
    fn unknown_users_failures_and_bots_show_nothing() {
        let p = TimezoneDb::new();
        let mut h = Rec::default();
        create(&p, &mut h, 900, 77);
        assert!(Zones(p.state.clone()).of_message_at(900, at(NOW)).is_none());
        // A refused call pauses the service: the next author is not asked.
        let q = TimezoneDb::new();
        let mut h = Rec::default().answer_fetch(
            "GET",
            &format!("https://{API_HOST}/api/user/1"),
            500,
            "{}",
        );
        create(&q, &mut h, 10, 1);
        create(&q, &mut h, 11, 2);
        assert_eq!(h.fetch_calls.len(), 1);
        assert!(h.logs.iter().any(|l| l.contains("500")));
        // A switched-off message clock is not even noted.
        let b = TimezoneDb::new();
        let mut h = Rec::default().with("showInMessages", Val::Bool(false));
        create(&b, &mut h, 10, 1);
        assert!(h.fetch_calls.is_empty());
    }

    #[test]
    fn your_own_list_wins_and_needs_no_network() {
        let p = TimezoneDb::new();
        let mut h = Rec::default();
        assert!(
            run(&p, &mut h, &[("user", "<@77>"), ("zone", "asia/tokyo")]).contains("Asia/Tokyo")
        );
        create(&p, &mut h, 900, 77);
        assert!(
            h.fetch_calls.is_empty(),
            "an entry of your own skips the service"
        );
        let mark = Zones(p.state.clone()).of_message_at(900, at(NOW)).unwrap();
        assert_eq!(mark.mark.text, "\u{25F7} 22:05");
        assert!(run(&p, &mut h, &[]).contains("<@77> Asia/Tokyo"));
        assert!(run(&p, &mut h, &[("user", "77")]).contains("from your list"));
        assert!(run(&p, &mut h, &[("user", "77"), ("zone", "clear")]).contains("Removed"));
        assert!(run(&p, &mut h, &[]).contains("No timezones of your own"));
    }

    #[test]
    fn the_command_refuses_bad_input_and_asks_the_service() {
        let p = TimezoneDb::new();
        let mut h = Rec::default().answer_fetch(
            "GET",
            &format!("https://{API_HOST}/api/user/5"),
            200,
            r#"{"timezoneId":"Asia/Kolkata"}"#,
        );
        assert!(run(&p, &mut h, &[("user", "x")]).contains("must be a user id"));
        assert!(
            run(&p, &mut h, &[("user", "5"), ("zone", "Mars/Base")]).contains("not a timezone")
        );
        assert!(run(&p, &mut h, &[("user", "5")]).contains("Asia/Kolkata"));
        let mut off = Rec::default().with("lookUp", Val::Bool(false));
        assert!(run(&p, &mut off, &[("user", "5")]).contains("No timezone known"));
        assert!(off.fetch_calls.is_empty());
        assert_eq!(p.manifest().fetch, [API_HOST]);
    }
}
