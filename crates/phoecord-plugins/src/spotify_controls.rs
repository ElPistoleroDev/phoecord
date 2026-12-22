//! SpotifyControls: the Spotify track you are listening to, as a player above the account panel
//! (Vencord: SpotifyControls).
//!
//! Vencord draws a player with the cover, the title, the artists, a progress bar and
//! shuffle / previous / pause / next / repeat buttons. This plugin only knows *what is playing*: it reads your own
//! Spotify activity from the gateway: the presence the client sends (`op 3`, where the client
//! puts the Spotify activity it builds itself), `PRESENCE_UPDATE` of your user, and the
//! sessions of `SESSIONS_REPLACE`. The gateway does not echo your own presence back as a
//! `PRESENCE_UPDATE`, so without `op 3` the card waited for a `SESSIONS_REPLACE` (#544) and keeps the track in a note ([`shared_player`]) that a UI hook in the
//! same process draws (Phoenix, [`phoecord_loader`'s `hooks::spotify_player`]). The progress is
//! computed from the activity's timestamps, so nothing is polled.
//!
//! **The buttons** (shuffle, previous, play or pause, next, repeat) reach the plugin as a
//! [`UiEvent::PlayerAction`]. As in Vencord, the plugin takes the Spotify token Discord holds
//! for the user (`GET /users/@me/connections/spotify/{id}/access-token`, through the client's
//! session) and calls Spotify's player API with it. [`Host::fetch_with`] carries that
//! `Authorization: Bearer` for this plugin and `api.spotify.com` only (`phoecord_transport`'s
//! `BEARER_GRANT`); every other plugin and host is still refused it. Seeking by a click on the
//! bar is not done.
//!
//! Only this client's user counts: an activity in someone else's `PRESENCE_UPDATE` is ignored.
//! Through the proxy (#544) the loader's observer runs its own copy of this plugin, which keeps
//! the note from `SESSIONS_REPLACE` (it sees no sent presence), and a button click goes to the
//! proxy's copy over the loader pipe; that copy calls Spotify.

use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, UiEvent, Val, Verdict};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PLUGIN_ID: &str = "spotify_controls";
/// How long after a track's end its card stays while no new activity came, in milliseconds
/// (the next track's presence arrives a moment late).
const GRACE_MS: u64 = 5_000;
/// How long a Spotify token is kept before Discord is asked for a new one (they last an hour).
const TOKEN_LIFE: Duration = Duration::from_secs(30 * 60);
const API: &str = "https://api.spotify.com/v1/me/player";
/// Gateway opcode of a presence update the client sends.
const PRESENCE: i64 = 3;

/// What is playing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    /// The artists, `Artist A, Artist B`.
    pub artists: String,
    /// The album's name, when the activity names it.
    pub album: Option<String>,
    /// The cover, an `https` link on Spotify's image host; `None` without one.
    pub cover: Option<String>,
    /// Unix milliseconds.
    pub start_ms: u64,
    pub end_ms: u64,
}

impl Track {
    /// The track's length in whole seconds.
    pub fn length_secs(&self) -> u64 {
        self.end_ms.saturating_sub(self.start_ms) / 1000
    }

    /// How far into the track it is at `now_ms` (unix milliseconds), in whole seconds, never past
    /// its length.
    pub fn position_secs(&self, now_ms: u64) -> u64 {
        (now_ms.saturating_sub(self.start_ms) / 1000).min(self.length_secs())
    }
}

/// The track you are playing now.
#[derive(Default)]
pub struct Player {
    /// With the account whose presence or sessions named it.
    track: Mutex<Option<(Option<u64>, Track)>>,
}

impl Player {
    fn lock(&self) -> MutexGuard<'_, Option<(Option<u64>, Track)>> {
        self.track.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The track, unless it ended more than a few seconds before `now_ms`.
    pub fn now_playing(&self, now_ms: u64) -> Option<Track> {
        self.lock()
            .as_ref()
            .map(|(_, t)| t.clone())
            .filter(|t| now_ms <= t.end_ms.saturating_add(GRACE_MS))
    }

    /// [`Player::now_playing`] at this moment.
    pub fn current(&self) -> Option<Track> {
        self.now_playing(unix_ms())
    }

    /// Forgets the track: nothing plays, or the plugin was switched off.
    pub fn stop(&self) {
        *self.lock() = None;
    }

    /// What `account` plays now. That it plays nothing says nothing of the client's other
    /// account, whose Spotify the track may be from.
    fn set(&self, account: Option<u64>, track: Option<Track>) {
        update(&mut self.lock(), account, track);
    }
}

/// Puts what `account` plays into `slot`, where one account's silence does not end another's track.
pub(crate) fn update<T>(
    slot: &mut Option<(Option<u64>, T)>,
    account: Option<u64>,
    track: Option<T>,
) {
    match track {
        Some(track) => *slot = Some((account, track)),
        None => {
            slot.take_if(|(of, _)| *of == account || of.is_none() || account.is_none());
        }
    }
}

/// The gateway session of each account, from its `READY`. A `SESSIONS_REPLACE` does not say whose
/// it is, and the loader's observer does not know the connection it came on; the list has the
/// account's own session in it.
#[derive(Default)]
pub(crate) struct Sessions(Mutex<HashMap<u64, String>>);

impl Sessions {
    fn lock(&self) -> MutexGuard<'_, HashMap<u64, String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes the session of a `READY`.
    pub(crate) fn ready(&self, d: &Val) {
        if let (Some(id), Some(session)) = (d.id_at(&["user", "id"]), d.str_at(&["session_id"])) {
            self.lock().insert(id, session.to_string());
        }
    }

    /// Whose sessions `list` holds; the event's account where no `READY` tells.
    pub(crate) fn account(&self, host: &dyn Host, list: &Val) -> Option<u64> {
        let known = self.lock();
        let ours = |session: &Val| {
            let id = session.str_at(&["session_id"])?;
            known.iter().find(|(_, s)| *s == id).map(|(id, _)| *id)
        };
        list.as_list().iter().find_map(ours).or(host.self_id())
    }
}

/// Now, in unix milliseconds.
pub fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The note of the built-in plugin, which a UI hook in the same process reads.
pub fn shared_player() -> Arc<Player> {
    static SHARED: OnceLock<Arc<Player>> = OnceLock::new();
    SHARED.get_or_init(Arc::default).clone()
}

/// The cover's link: Spotify's activities name it `spotify:<hash>`.
fn cover_url(large_image: &str) -> Option<String> {
    let hash = large_image.strip_prefix("spotify:")?;
    (!hash.is_empty() && hash.chars().all(|c| c.is_ascii_alphanumeric()))
        .then(|| format!("https://i.scdn.co/image/{hash}"))
}

/// A number the gateway sends as an integer or a string.
fn number(v: &Val) -> Option<u64> {
    v.as_i64()
        .and_then(|n| u64::try_from(n).ok())
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

/// The track of a Spotify activity; `None` for any other activity or one without a title or
/// timestamps.
fn track_of(activity: &Val) -> Option<Track> {
    let spotify = activity.at(&["type"]).and_then(Val::as_i64) == Some(2)
        && activity.at(&["name"]).and_then(Val::as_str) == Some("Spotify");
    if !spotify {
        return None;
    }
    let text = |key: &str| {
        activity
            .at(&[key])
            .and_then(Val::as_str)
            .filter(|s| !s.is_empty())
    };
    let start_ms = number(activity.at(&["timestamps", "start"])?)?;
    let end_ms = number(activity.at(&["timestamps", "end"])?)?;
    (end_ms > start_ms).then_some(())?;
    Some(Track {
        title: text("details")?.to_string(),
        artists: text("state").unwrap_or_default().replace("; ", ", "),
        album: activity
            .at(&["assets", "large_text"])
            .and_then(Val::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        cover: activity
            .at(&["assets", "large_image"])
            .and_then(Val::as_str)
            .and_then(cover_url),
        start_ms,
        end_ms,
    })
}

/// The first Spotify track among `activities`.
fn track_in(activities: Option<&Val>) -> Option<Track> {
    activities?.as_list().iter().find_map(track_of)
}

pub struct SpotifyControls {
    manifest: Manifest,
    player: Arc<Player>,
    sessions: Sessions,
    /// The Spotify token of each account of the client.
    tokens: Mutex<HashMap<Option<u64>, (String, Instant)>>,
}

impl SpotifyControls {
    pub fn new() -> SpotifyControls {
        SpotifyControls::with_player(Arc::default())
    }

    /// A plugin that writes its note to `player`.
    pub fn with_player(player: Arc<Player>) -> SpotifyControls {
        let mut manifest = Manifest::new(
            PLUGIN_ID,
            "SpotifyControls",
            env!("CARGO_PKG_VERSION"),
            "Show the Spotify track you are playing above the account panel",
        );
        manifest.layers = vec![phoecord_core::Layer::Ui];
        manifest.authors = vec!["Ven".into(), "adryd".into()];
        manifest.vencord = Some("SpotifyControls".into());
        manifest.fetch = vec!["api.spotify.com".into()];
        SpotifyControls {
            manifest,
            player,
            sessions: Sessions::default(),
            tokens: Mutex::default(),
        }
    }

    /// The Spotify token of the account that clicks: kept for [`TOKEN_LIFE`], else asked of Discord.
    fn token(&self, host: &mut dyn Host, fresh: bool) -> Result<String, String> {
        let account = host.self_id();
        let mut kept = self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        if !fresh
            && let Some((token, since)) = kept.get(&account)
            && since.elapsed() < TOKEN_LIFE
        {
            return Ok(token.clone());
        }
        let connections = host.rest("GET", "/users/@me/connections", None)?;
        let id = connections
            .body
            .as_ref()
            .map(|b| b.as_list())
            .unwrap_or_default()
            .iter()
            .find(|c| c.str_at(&["type"]) == Some("spotify"))
            .and_then(|c| c.str_at(&["id"]))
            .filter(|id| id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
            .ok_or("no Spotify account is linked")?
            .to_string();
        let answer = host.rest(
            "GET",
            &format!("/users/@me/connections/spotify/{id}/access-token"),
            None,
        )?;
        let token = answer
            .body
            .as_ref()
            .and_then(|b| b.str_at(&["access_token"]))
            .ok_or_else(|| format!("no Spotify token (status {})", answer.status))?
            .to_string();
        kept.insert(account, (token.clone(), Instant::now()));
        Ok(token)
    }

    /// One call to Spotify's player API, with a new token once if the first was refused.
    fn api(
        &self,
        host: &mut dyn Host,
        method: &str,
        path: &str,
    ) -> Result<phoecord_core::plugin::HostResponse, String> {
        for fresh in [false, true] {
            let token = self.token(host, fresh)?;
            let auth = format!("Bearer {token}");
            let answer = host.fetch_with(
                method,
                &format!("{API}{path}"),
                &[("Authorization", &auth)],
                None,
            )?;
            if answer.status != 401 {
                return Ok(answer);
            }
        }
        Err("Spotify refused the token".into())
    }

    /// A click on a player button.
    fn control(&self, host: &mut dyn Host, action: &str) -> Result<(), String> {
        let answer = match action {
            "previous" => self.api(host, "POST", "/previous")?,
            "next" => self.api(host, "POST", "/next")?,
            "toggle" => {
                let state = self.api(host, "GET", "")?;
                let playing = state
                    .body
                    .as_ref()
                    .and_then(|b| b.at(&["is_playing"]))
                    .and_then(Val::as_bool)
                    == Some(true);
                let command = if playing { "/pause" } else { "/play" };
                host.log(&format!(
                    "spotify_controls: toggle: player state {} (playing: {playing}), sending {command}",
                    state.status
                ));
                self.api(host, "PUT", command)?
            }
            "shuffle" => {
                let state = self.api(host, "GET", "")?;
                let on = state
                    .body
                    .as_ref()
                    .and_then(|b| b.at(&["shuffle_state"]))
                    .and_then(Val::as_bool)
                    == Some(true);
                self.api(host, "PUT", &format!("/shuffle?state={}", !on))?
            }
            "repeat" => {
                let state = self.api(host, "GET", "")?;
                let now = state
                    .body
                    .as_ref()
                    .and_then(|b| b.str_at(&["repeat_state"]))
                    .unwrap_or("off");
                self.api(host, "PUT", &format!("/repeat?state={}", next_repeat(now)))?
            }
            other => return Err(format!("unknown player action {other:?}")),
        };
        if answer.status / 100 == 2 {
            Ok(())
        } else {
            Err(format!("Spotify answered {}", answer.status))
        }
    }
}

/// What a click on repeat sets, as in Spotify's own button: off, then the context, then the track.
fn next_repeat(now: &str) -> &'static str {
    match now {
        "off" => "context",
        "context" => "track",
        _ => "off",
    }
}

impl Default for SpotifyControls {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for SpotifyControls {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        matches!(
            event,
            EventKind::Dispatch {
                name: "READY" | "PRESENCE_UPDATE" | "SESSIONS_REPLACE"
            } | EventKind::Ui {
                name: "player_action"
            } | EventKind::Send { op: PRESENCE }
        )
    }

    fn wants_gateway(&self) -> bool {
        true
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        if let Event::Ui(UiEvent::PlayerAction { action }) = event {
            if let Err(why) = self.control(host, action) {
                host.log(&format!("spotify_controls: {action}: {why}"));
            }
            return Verdict::Pass;
        }
        // The presence this client sends: an update without `activities` changes nothing.
        if let Event::Send {
            op: PRESENCE,
            payload,
        } = event
        {
            if let Some(activities) = payload.at(&["d", "activities"]) {
                self.player.set(host.self_id(), track_in(Some(activities)));
            }
            return Verdict::Pass;
        }
        if let Event::Dispatch { name, payload, .. } = event
            && let Some(d) = payload.get("d")
        {
            match name {
                "READY" => self.sessions.ready(d),
                "PRESENCE_UPDATE" => {
                    if host.self_id().is_some() && d.id_at(&["user", "id"]) == host.self_id() {
                        self.player
                            .set(host.self_id(), track_in(d.at(&["activities"])));
                    }
                }
                // Your own sessions: the Spotify one is where the activity is.
                "SESSIONS_REPLACE" => {
                    let track = d
                        .as_list()
                        .iter()
                        .find_map(|session| track_in(session.at(&["activities"])));
                    self.player.set(self.sessions.account(host, d), track);
                }
                _ => {}
            }
        }
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Rec, j};

    const SPOTIFY: &str = r#"{"type":2,"name":"Spotify","details":"Song","state":"A; B",
        "timestamps":{"start":1000000,"end":1200000},
        "assets":{"large_image":"spotify:ab67616d","large_text":"Album"}}"#;

    fn dispatch(p: &SpotifyControls, h: &mut Rec, name: &str, d: &str) {
        let mut payload = j(&format!(r#"{{"op":0,"t":"{name}","d":{d}}}"#));
        assert!(p.wants(&EventKind::Dispatch { name }));
        p.on_event(
            h,
            Event::Dispatch {
                name,
                payload: &mut payload,
                extra: &mut Vec::new(),
            },
        );
    }

    fn plugin() -> (SpotifyControls, Arc<Player>, Rec) {
        let player = Arc::new(Player::default());
        let host = Rec {
            self_id: Some(7),
            ..Rec::default()
        };
        (SpotifyControls::with_player(player.clone()), player, host)
    }

    #[test]
    fn your_presence_sets_the_track() {
        let (p, player, mut h) = plugin();
        dispatch(
            &p,
            &mut h,
            "PRESENCE_UPDATE",
            &format!(r#"{{"user":{{"id":"7"}},"activities":[{SPOTIFY}]}}"#),
        );
        let t = player.now_playing(1_050_000).unwrap();
        assert_eq!(t.title, "Song");
        assert_eq!(t.artists, "A, B");
        assert_eq!(t.album.as_deref(), Some("Album"));
        assert_eq!(t.cover.as_deref(), Some("https://i.scdn.co/image/ab67616d"));
        assert_eq!((t.length_secs(), t.position_secs(1_050_000)), (200, 50));
    }

    fn send(p: &SpotifyControls, h: &mut Rec, d: &str) {
        let mut payload = j(&format!(r#"{{"op":3,"d":{d}}}"#));
        assert!(p.wants(&EventKind::Send { op: 3 }));
        p.on_event(
            h,
            Event::Send {
                op: 3,
                payload: &mut payload,
            },
        );
    }

    #[test]
    fn the_presence_the_client_sends_sets_and_clears_the_track() {
        let (p, player, mut h) = plugin();
        send(
            &p,
            &mut h,
            &format!(r#"{{"status":"online","activities":[{SPOTIFY}]}}"#),
        );
        assert_eq!(player.now_playing(1_050_000).unwrap().title, "Song");
        send(&p, &mut h, r#"{"status":"idle"}"#);
        assert!(player.now_playing(1_050_000).is_some());
        send(&p, &mut h, r#"{"status":"online","activities":[]}"#);
        assert!(player.now_playing(1_050_000).is_none());
        assert!(!p.wants(&EventKind::Send { op: 4 }));
    }

    #[test]
    fn someone_elses_presence_does_nothing() {
        let (p, player, mut h) = plugin();
        dispatch(
            &p,
            &mut h,
            "PRESENCE_UPDATE",
            &format!(r#"{{"user":{{"id":"8"}},"activities":[{SPOTIFY}]}}"#),
        );
        assert!(player.now_playing(1_050_000).is_none());
    }

    #[test]
    fn no_activity_clears_the_track() {
        let (p, player, mut h) = plugin();
        dispatch(
            &p,
            &mut h,
            "SESSIONS_REPLACE",
            &format!(r#"[{{"activities":[{SPOTIFY}]}}]"#),
        );
        assert!(player.now_playing(1_050_000).is_some());
        dispatch(
            &p,
            &mut h,
            "PRESENCE_UPDATE",
            r#"{"user":{"id":"7"},"activities":[]}"#,
        );
        assert!(player.now_playing(1_050_000).is_none());
    }

    #[test]
    fn a_track_that_ended_long_ago_is_not_shown() {
        let (p, player, mut h) = plugin();
        dispatch(
            &p,
            &mut h,
            "SESSIONS_REPLACE",
            &format!(r#"[{{"activities":[{SPOTIFY}]}}]"#),
        );
        assert!(player.now_playing(1_200_000 + GRACE_MS).is_some());
        assert!(player.now_playing(1_200_000 + GRACE_MS + 1).is_none());
    }

    #[test]
    fn other_activities_and_broken_ones_are_not_tracks() {
        assert!(track_of(&j(r#"{"type":0,"name":"Game"}"#)).is_none());
        let no_times = r#"{"type":2,"name":"Spotify","details":"S"}"#;
        assert!(track_of(&j(no_times)).is_none());
        let backwards = r#"{"type":2,"name":"Spotify","details":"S",
            "timestamps":{"start":5,"end":5}}"#;
        assert!(track_of(&j(backwards)).is_none());
    }

    fn answer(status: u16, body: &str) -> phoecord_core::plugin::HostResponse {
        let mut r = phoecord_core::plugin::HostResponse::new(status);
        if !body.is_empty() {
            r.body = Some(j(body));
        }
        r
    }

    fn linked() -> (SpotifyControls, Rec) {
        let (p, _, mut h) = plugin();
        h.rest_answers.insert(
            "GET /users/@me/connections".into(),
            answer(
                200,
                r#"[{"type":"github","id":"1"},{"type":"spotify","id":"sp9"}]"#,
            ),
        );
        h.rest_answers.insert(
            "GET /users/@me/connections/spotify/sp9/access-token".into(),
            answer(200, r#"{"access_token":"tok-1"}"#),
        );
        (p, h)
    }

    fn click(p: &SpotifyControls, h: &mut Rec, action: &str) {
        assert!(p.wants(&EventKind::Ui {
            name: "player_action"
        }));
        p.on_event(h, Event::Ui(UiEvent::PlayerAction { action }));
    }

    #[test]
    fn next_calls_spotify_with_discords_token_for_the_linked_account() {
        let (p, mut h) = linked();
        h.fetch_answers.insert(
            "POST https://api.spotify.com/v1/me/player/next".into(),
            answer(204, ""),
        );
        click(&p, &mut h, "next");
        assert_eq!(h.fetch_calls.len(), 1);
        let (call, headers, _) = &h.fetch_calls[0];
        assert_eq!(call, "POST https://api.spotify.com/v1/me/player/next");
        assert_eq!(
            headers,
            &[("Authorization".to_string(), "Bearer tok-1".to_string())]
        );
        assert!(h.logs.is_empty(), "{:?}", h.logs);
        // The token is kept: a second click does not ask Discord again.
        click(&p, &mut h, "next");
        assert_eq!(h.rest_calls.len(), 2);
    }

    #[test]
    fn toggle_pauses_what_plays_and_plays_what_does_not() {
        let (p, mut h) = linked();
        h.fetch_answers.insert(
            "GET https://api.spotify.com/v1/me/player".into(),
            answer(200, r#"{"is_playing":true}"#),
        );
        for path in ["pause", "play"] {
            h.fetch_answers.insert(
                format!("PUT https://api.spotify.com/v1/me/player/{path}"),
                answer(204, ""),
            );
        }
        click(&p, &mut h, "toggle");
        assert_eq!(
            h.fetch_calls[1].0,
            "PUT https://api.spotify.com/v1/me/player/pause"
        );
        h.fetch_answers.insert(
            "GET https://api.spotify.com/v1/me/player".into(),
            answer(204, ""),
        );
        click(&p, &mut h, "toggle");
        assert_eq!(
            h.fetch_calls[3].0,
            "PUT https://api.spotify.com/v1/me/player/play"
        );
    }

    #[test]
    fn shuffle_flips_the_state_and_repeat_cycles_it() {
        let (p, mut h) = linked();
        h.fetch_answers.insert(
            "GET https://api.spotify.com/v1/me/player".into(),
            answer(200, r#"{"shuffle_state":false,"repeat_state":"context"}"#),
        );
        h.fetch_answers.insert(
            "PUT https://api.spotify.com/v1/me/player/shuffle?state=true".into(),
            answer(204, ""),
        );
        h.fetch_answers.insert(
            "PUT https://api.spotify.com/v1/me/player/repeat?state=track".into(),
            answer(204, ""),
        );
        click(&p, &mut h, "shuffle");
        click(&p, &mut h, "repeat");
        assert_eq!(
            h.fetch_calls[1].0,
            "PUT https://api.spotify.com/v1/me/player/shuffle?state=true"
        );
        assert_eq!(
            h.fetch_calls[3].0,
            "PUT https://api.spotify.com/v1/me/player/repeat?state=track"
        );
        assert!(h.logs.is_empty(), "{:?}", h.logs);
        assert_eq!(
            ["off", "context", "track"].map(next_repeat),
            ["context", "track", "off"]
        );
    }

    #[test]
    fn a_refused_token_is_asked_for_again_once_and_a_miss_is_logged() {
        let (p, mut h) = linked();
        h.fetch_answers.insert(
            "POST https://api.spotify.com/v1/me/player/previous".into(),
            answer(401, ""),
        );
        click(&p, &mut h, "previous");
        assert_eq!(h.fetch_calls.len(), 2);
        assert!(h.logs[0].contains("refused the token"), "{:?}", h.logs);
        let (p, _, mut bare) = plugin();
        click(&p, &mut bare, "next");
        assert!(
            bare.logs[0].contains("no Spotify account"),
            "{:?}",
            bare.logs
        );
        assert!(bare.fetch_calls.is_empty());
    }

    #[test]
    fn it_declares_only_spotifys_api_to_fetch() {
        assert_eq!(SpotifyControls::new().manifest().fetch, ["api.spotify.com"]);
    }

    #[test]
    fn a_cover_is_only_ever_spotifys_own_image_host() {
        assert!(cover_url("spotify:ab12").is_some());
        assert!(cover_url("spotify:../x").is_none());
        assert!(cover_url("mp:external/abc").is_none());
    }

    #[test]
    fn each_account_plays_with_its_own_spotify_token() {
        let (p, mut h) = linked();
        let next = "POST https://api.spotify.com/v1/me/player/next";
        h.fetch_answers.insert(next.into(), answer(204, ""));
        h.self_id = Some(101);
        click(&p, &mut h, "next");
        h.self_id = Some(202);
        h.rest_answers.insert(
            "GET /users/@me/connections/spotify/sp9/access-token".into(),
            answer(200, r#"{"access_token":"tok-2"}"#),
        );
        click(&p, &mut h, "next");
        h.self_id = Some(101);
        click(&p, &mut h, "next");
        let sent: Vec<&str> = h.fetch_calls.iter().map(|c| c.1[0].1.as_str()).collect();
        assert_eq!(sent, ["Bearer tok-1", "Bearer tok-2", "Bearer tok-1"]);
        assert_eq!(h.rest_calls.len(), 4, "asked once for each account");
    }

    #[test]
    fn an_account_without_spotify_does_not_end_the_other_ones_track() {
        let (p, player, mut h) = plugin();
        let ready = |id: u64, session: &str| {
            format!(r#"{{"user":{{"id":"{id}"}},"session_id":"{session}"}}"#)
        };
        dispatch(&p, &mut h, "READY", &ready(7, "s7"));
        let playing = format!(r#"[{{"session_id":"s7","activities":[{SPOTIFY}]}}]"#);
        dispatch(&p, &mut h, "SESSIONS_REPLACE", &playing);
        // The second account connects: no Spotify there.
        h.self_id = Some(8);
        dispatch(&p, &mut h, "READY", &ready(8, "s8"));
        let idle = r#"[{"session_id":"s8","activities":[]}]"#;
        dispatch(&p, &mut h, "SESSIONS_REPLACE", idle);
        send(&p, &mut h, r#"{"status":"idle","activities":[]}"#);
        assert!(player.now_playing(1_050_000).is_some());
        // The first one stops, on a host that takes every event for the newest account's.
        let stopped = r#"[{"session_id":"s7","activities":[]}]"#;
        dispatch(&p, &mut h, "SESSIONS_REPLACE", stopped);
        assert!(player.now_playing(1_050_000).is_none());
    }
}
