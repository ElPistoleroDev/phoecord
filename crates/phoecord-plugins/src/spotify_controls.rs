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
//! computed from the activity's timestamps, so nothing is polled while you are visible.
//!
//! **While your status is Invisible** no gateway event names the track: the client then sends no
//! activities and your sessions have none. So the plugin asks Spotify's player API itself (with
//! the token the buttons use) until you are visible again: every [`ASK_PLAYING_MS`] while a track
//! plays, else every [`ASK_IDLE_MS`]. Only the card is told; nothing is sent to Discord. A host
//! that schedules nothing (the loader's observer) does not ask: through the proxy the proxy's copy
//! does, and pushes its answer to the loader (`spotify.sub`).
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

use crate::presence;
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, TIMER_EVENT, UiEvent, Val, Verdict};
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PLUGIN_ID: &str = "spotify_controls";
/// How long after a track's end its card stays while no new activity came, in milliseconds
/// (the next track's presence arrives a moment late).
const GRACE_MS: u64 = 5_000;
/// How long a Spotify token is kept before Discord is asked for a new one (they last an hour).
const TOKEN_LIFE: Duration = Duration::from_secs(30 * 60);
const API: &str = "https://api.spotify.com/v1/me/player";
/// How often Spotify is asked what plays while you are Invisible: during a track (sooner when it
/// ends sooner), and while none plays.
const ASK_PLAYING_MS: u64 = 3_000;
const ASK_IDLE_MS: u64 = 10_000;
/// The first wait after an answer that said nothing; it doubles up to the longest.
const ASK_FAILED_MS: u64 = 10_000;
const ASK_FAILED_MAX_MS: u64 = 5 * 60_000;
/// How long after a button's click Spotify is asked what it changed.
const ASK_CLICKED_MS: u64 = 700;
/// How much later than set a timer may come before it counts as lost (the plugin was off).
const ASK_LATE: Duration = Duration::from_secs(2);
/// The tag of an account's timer: `ask:<account>`.
const ASK_TAG: &str = "ask";
/// Two answers whose track began this close together are the same play: Spotify's progress and the
/// way here are not exact, and the bar must not jump for it.
const SAME_PLAY_MS: u64 = 1_500;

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

impl Track {
    /// Whether `other` is this track in the same play of it.
    fn same_play(&self, other: &Track) -> bool {
        self.start_ms.abs_diff(other.start_ms) < SAME_PLAY_MS
            && self.end_ms.abs_diff(other.end_ms) < SAME_PLAY_MS
            && (&self.title, &self.artists, &self.album, &self.cover)
                == (&other.title, &other.artists, &other.album, &other.cover)
    }

    /// The cover's hash on Spotify's image host, for [`cover_of_hash`].
    pub fn cover_hash(&self) -> Option<&str> {
        self.cover.as_deref()?.strip_prefix(COVERS)
    }
}

/// What Spotify itself said plays, while you are Invisible.
#[derive(Default)]
struct Asked {
    track: Option<(Option<u64>, Track)>,
    /// How many times it changed.
    generation: u64,
}

/// The track you are playing now.
#[derive(Default)]
pub struct Player {
    /// With the account whose presence or sessions named it.
    track: Mutex<Option<(Option<u64>, Track)>>,
    /// Kept apart from `track`: an Invisible account's empty sessions do not end it.
    asked: Mutex<Asked>,
    asked_changed: Condvar,
}

impl Player {
    fn lock(&self) -> MutexGuard<'_, Option<(Option<u64>, Track)>> {
        self.track.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_asked(&self) -> MutexGuard<'_, Asked> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The track, unless it ended more than a few seconds before `now_ms`.
    pub fn now_playing(&self, now_ms: u64) -> Option<Track> {
        let playing = |slot: &Option<(Option<u64>, Track)>| {
            slot.as_ref()
                .map(|(_, t)| t.clone())
                .filter(|t| now_ms <= t.end_ms.saturating_add(GRACE_MS))
        };
        let named = playing(&self.lock());
        named.or_else(|| playing(&self.lock_asked().track))
    }

    /// What Spotify said `account` plays; whether that changed anything.
    pub fn set_asked(&self, account: Option<u64>, track: Option<Track>) -> bool {
        let mut asked = self.lock_asked();
        if let (Some((of, old)), Some(new)) = (&asked.track, &track)
            && *of == account
            && old.same_play(new)
        {
            return false;
        }
        let before = asked.track.is_some();
        let put = track.is_some();
        update(&mut asked.track, account, track);
        let changed = put || before != asked.track.is_some();
        if changed {
            asked.generation += 1;
            self.asked_changed.notify_all();
        }
        changed
    }

    /// What Spotify said plays, and how many times that changed so far.
    pub fn asked(&self) -> (Option<Track>, u64) {
        let asked = self.lock_asked();
        (
            asked.track.as_ref().map(|(_, t)| t.clone()),
            asked.generation,
        )
    }

    /// Waits up to `limit` for what [`Player::asked`] returns to change after generation `seen`.
    pub fn wait_asked(&self, seen: u64, limit: Duration) {
        drop(
            self.asked_changed
                .wait_timeout_while(self.lock_asked(), limit, |a| a.generation == seen),
        );
    }

    /// [`Player::now_playing`] at this moment.
    pub fn current(&self) -> Option<Track> {
        self.now_playing(unix_ms())
    }

    /// Forgets the track: nothing plays, or the plugin was switched off.
    pub fn stop(&self) {
        *self.lock() = None;
        self.set_asked(None, None);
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

    /// The status of `account`'s own session in `list`.
    fn status<'a>(&self, account: Option<u64>, list: &'a Val) -> Option<&'a str> {
        let known = self.lock();
        let own = known.get(&account?)?;
        list.as_list()
            .iter()
            .find(|s| s.str_at(&["session_id"]) == Some(own.as_str()))?
            .str_at(&["status"])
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

/// Where Spotify's covers are.
const COVERS: &str = "https://i.scdn.co/image/";

/// The cover's link from its hash; `None` for anything that is not one.
pub fn cover_of_hash(hash: &str) -> Option<String> {
    (!hash.is_empty() && hash.chars().all(|c| c.is_ascii_alphanumeric()))
        .then(|| format!("{COVERS}{hash}"))
}

/// The cover's link: Spotify's activities name it `spotify:<hash>`.
fn cover_url(large_image: &str) -> Option<String> {
    cover_of_hash(large_image.strip_prefix("spotify:")?)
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

/// The track in an answer of Spotify's `GET /me/player` that came at `now_ms`; `None` while it is
/// paused, or plays something that is no track (an advert).
fn track_of_answer(body: &Val, now_ms: u64) -> Option<Track> {
    (body.at(&["is_playing"]).and_then(Val::as_bool) == Some(true)).then_some(())?;
    let item = body.at(&["item"])?;
    let length = number(item.at(&["duration_ms"])?).filter(|&ms| ms > 0)?;
    let start_ms = now_ms.saturating_sub(number(body.at(&["progress_ms"])?)?);
    let text = |path: &[&str]| item.str_at(path).filter(|s| !s.is_empty());
    let artists: Vec<&str> = item
        .at(&["artists"])
        .map(Val::as_list)
        .unwrap_or_default()
        .iter()
        .filter_map(|a| a.str_at(&["name"]))
        .collect();
    // Largest first, 640, 300 and 64 pixels wide: the middle one is enough for the card.
    let images = item
        .at(&["album", "images"])
        .map(Val::as_list)
        .unwrap_or_default();
    Some(Track {
        title: text(&["name"])?.to_string(),
        artists: artists.join(", "),
        album: text(&["album", "name"]).map(str::to_string),
        cover: images
            .get(1)
            .or(images.first())
            .and_then(|i| i.str_at(&["url"]))
            .and_then(|url| cover_of_hash(url.strip_prefix(COVERS)?)),
        start_ms,
        end_ms: start_ms.saturating_add(length),
    })
}

/// The first Spotify track among `activities`.
fn track_in(activities: Option<&Val>) -> Option<Track> {
    activities?.as_list().iter().find_map(track_of)
}

/// An Invisible account, whose track Spotify is asked for.
#[derive(Default)]
struct Asking {
    /// When its timer comes; `None` when none could be set.
    due: Option<Instant>,
    /// A question is on its way.
    now: bool,
    /// Questions without an answer since the last one with.
    failed: u32,
}

/// Why Spotify did not say what plays, and how long it wants to be left alone.
struct Unanswered {
    why: String,
    wait_ms: u64,
}

fn ask_tag(account: Option<u64>) -> String {
    format!("{ASK_TAG}:{}", account.unwrap_or_default())
}

pub struct SpotifyControls {
    manifest: Manifest,
    player: Arc<Player>,
    sessions: Sessions,
    /// The Spotify token of each account of the client.
    tokens: Mutex<HashMap<Option<u64>, (String, Instant)>>,
    /// The accounts that are Invisible.
    asking: Mutex<HashMap<Option<u64>, Asking>>,
    /// The status in the last identify, which does not say whose it is: its `READY` does.
    signing_in: Mutex<Option<String>>,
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
            asking: Mutex::default(),
            signing_in: Mutex::default(),
        }
    }

    fn lock_asking(&self) -> MutexGuard<'_, HashMap<Option<u64>, Asking>> {
        self.asking.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The account's status is now `status`: Spotify is asked while it is Invisible.
    fn status(&self, host: &mut dyn Host, account: Option<u64>, status: Option<&str>) {
        match status {
            Some("invisible" | "offline") => {
                let mut all = self.lock_asking();
                let mine = all.entry(account).or_default();
                if !mine.now && mine.due.is_none_or(|due| due + ASK_LATE < Instant::now()) {
                    Self::ask_in(host, mine, account, 0);
                }
            }
            // Before the client knows its own status it says `unknown`.
            None | Some("unknown" | "") => {}
            Some(_) => {
                if self.lock_asking().remove(&account).is_some() {
                    host.cancel_schedule(&ask_tag(account));
                    self.player.set_asked(account, None);
                }
            }
        }
    }

    /// Sets the account's next question.
    fn ask_in(host: &mut dyn Host, mine: &mut Asking, account: Option<u64>, ms: u64) {
        let tag = ask_tag(account);
        host.cancel_schedule(&tag);
        mine.due = host
            .schedule_as_event(ms, &tag)
            .is_ok()
            .then(|| Instant::now() + Duration::from_millis(ms));
    }

    /// Asks Spotify what plays, keeps the answer and sets the next question. No lock is held
    /// meanwhile: the client's own presence would wait for the answer.
    fn ask(&self, host: &mut dyn Host) {
        let account = host.self_id();
        match self.lock_asking().get_mut(&account) {
            Some(mine) if !mine.now => mine.now = true,
            _ => return,
        }
        let answer = self.playing(host);
        let mut all = self.lock_asking();
        // Visible again meanwhile: the gateway names the track.
        let Some(mine) = all.get_mut(&account) else {
            return;
        };
        mine.now = false;
        let wait = match &answer {
            Ok(track) => {
                mine.failed = 0;
                track.as_ref().map_or(ASK_IDLE_MS, |t| {
                    let left = t.end_ms.saturating_sub(unix_ms());
                    left.saturating_add(ASK_CLICKED_MS).min(ASK_PLAYING_MS)
                })
            }
            Err(no) => {
                if mine.failed == 0 {
                    host.log(&format!("spotify_controls: what plays: {}", no.why));
                }
                let wait = ASK_FAILED_MS << mine.failed.min(5);
                mine.failed = mine.failed.saturating_add(1);
                wait.min(ASK_FAILED_MAX_MS).max(no.wait_ms)
            }
        };
        Self::ask_in(host, mine, account, wait);
        // Without an answer the last track stays until it ends.
        if let Ok(track) = answer {
            self.player.set_asked(account, track);
        }
    }

    /// What Spotify says plays now.
    fn playing(&self, host: &mut dyn Host) -> Result<Option<Track>, Unanswered> {
        let answer = self
            .api(host, "GET", "")
            .map_err(|why| Unanswered { why, wait_ms: 0 })?;
        match answer.status {
            200 => Ok(answer
                .body
                .as_ref()
                .and_then(|b| track_of_answer(b, unix_ms()))),
            // No device plays.
            204 => Ok(None),
            status => Err(Unanswered {
                why: format!("Spotify answered {status}"),
                wait_ms: answer
                    .headers
                    .iter()
                    .find(|(name, _)| name == "retry-after")
                    .and_then(|(_, secs)| secs.parse::<u64>().ok())
                    .map_or(0, |secs| secs.min(3_600) * 1_000),
            }),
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
        if connections.status != 200 {
            return Err(format!(
                "Discord did not say what is linked (status {})",
                connections.status
            ));
        }
        let linked = connections
            .body
            .as_ref()
            .map(|b| b.as_list())
            .unwrap_or_default();
        let id = linked
            .iter()
            .find(|c| c.str_at(&["type"]) == Some("spotify"))
            .ok_or_else(|| format!("no Spotify account is linked ({} others)", linked.len()))?
            .str_at(&["id"])
            // One path segment: escaped, and never one that means a folder.
            .filter(|id| !matches!(*id, "" | "." | ".."))
            .map(crate::outside::encode_uri_component)
            .ok_or("the linked Spotify account has no usable id")?;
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
                name: "READY" | "PRESENCE_UPDATE" | "SESSIONS_REPLACE" | TIMER_EVENT
            } | EventKind::Ui {
                name: "player_action"
            } | EventKind::Send {
                op: presence::IDENTIFY | presence::PRESENCE
            }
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
            // Invisible, the click's effect comes with the next answer only.
            let account = host.self_id();
            if let Some(mine) = self.lock_asking().get_mut(&account)
                && !mine.now
            {
                Self::ask_in(host, mine, account, ASK_CLICKED_MS);
            }
            return Verdict::Pass;
        }
        // The presence this client sends: an update without `activities` changes nothing.
        if let Event::Send { op, payload } = event {
            let sent = presence::presence(payload);
            let status = sent.and_then(|p| p.str_at(&["status"]));
            if op == presence::IDENTIFY {
                *self
                    .signing_in
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = status.map(str::to_string);
            } else {
                let account = host.self_id();
                if let Some(activities) = sent.and_then(|p| p.at(&["activities"])) {
                    self.player.set(account, track_in(Some(activities)));
                }
                self.status(host, account, status);
            }
            return Verdict::Pass;
        }
        if let Event::Dispatch { name, payload, .. } = event
            && let Some(d) = payload.get("d")
        {
            match name {
                TIMER_EVENT => {
                    let tag = d.str_at(&["tag"]);
                    if tag.is_some_and(|t| t.split(':').next() == Some(ASK_TAG)) {
                        self.ask(host);
                    }
                }
                "READY" => {
                    self.sessions.ready(d);
                    let identify = self
                        .signing_in
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take();
                    let account = d.id_at(&["user", "id"]);
                    let session = d
                        .at(&["sessions"])
                        .and_then(|list| self.sessions.status(account, list));
                    self.status(host, account, session.or(identify.as_deref()));
                }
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
                    let account = self.sessions.account(host, d);
                    self.player.set(account, track);
                    self.status(host, account, self.sessions.status(account, d));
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

    const PLAYER: &str = "GET https://api.spotify.com/v1/me/player";

    /// Spotify's answer 50 s into a track of 200 s.
    const PLAYS: &str = r#"{"is_playing":true,"progress_ms":50000,"item":{"name":"Hidden",
        "duration_ms":200000,"artists":[{"name":"A"},{"name":"B"}],
        "album":{"name":"Album","images":[{"url":"https://i.scdn.co/image/big1"},
            {"url":"https://i.scdn.co/image/mid2"},{"url":"https://i.scdn.co/image/low3"}]}}}"#;

    /// The account's timer comes.
    fn timer(p: &SpotifyControls, h: &mut Rec) {
        let mut payload = Rec::timer_frame("ask:7");
        assert!(p.wants(&EventKind::Dispatch { name: TIMER_EVENT }));
        p.on_event(
            h,
            Event::Dispatch {
                name: TIMER_EVENT,
                payload: &mut payload,
                extra: &mut Vec::new(),
            },
        );
    }

    #[test]
    fn invisible_the_track_is_asked_of_spotify_until_you_are_visible() {
        let (p, mut h) = linked();
        h.fetch_answers.insert(PLAYER.into(), answer(200, PLAYS));
        send(&p, &mut h, r#"{"status":"invisible","activities":[]}"#);
        assert_eq!(h.scheduled, [(0, "ask:7".to_string())]);
        // The same status again sets no second timer.
        send(&p, &mut h, r#"{"status":"invisible","activities":[]}"#);
        assert_eq!(h.scheduled.len(), 1);
        timer(&p, &mut h);
        let t = p.player.current().unwrap();
        assert_eq!((t.title.as_str(), t.artists.as_str()), ("Hidden", "A, B"));
        assert_eq!(t.album.as_deref(), Some("Album"));
        assert_eq!(t.cover.as_deref(), Some("https://i.scdn.co/image/mid2"));
        assert_eq!(t.length_secs(), 200);
        assert!((50..=52).contains(&t.position_secs(unix_ms())));
        assert_eq!(h.scheduled[1].0, ASK_PLAYING_MS);
        // The empty sessions of an Invisible account do not end it.
        dispatch(&p, &mut h, "SESSIONS_REPLACE", r#"[{"activities":[]}]"#);
        assert!(p.player.current().is_some());
        // Nothing of it went to Discord.
        assert!(h.sent.is_empty() && h.dispatched.is_empty());
        // Visible: no more questions, and the gateway names the track again.
        send(&p, &mut h, r#"{"status":"online","activities":[]}"#);
        assert!(p.player.current().is_none());
        assert_eq!(h.cancelled.last().map(String::as_str), Some("ask:7"));
        let asked = h.fetch_calls.len();
        timer(&p, &mut h);
        assert_eq!((h.fetch_calls.len(), h.scheduled.len()), (asked, 2));
    }

    #[test]
    fn a_visible_account_never_asks_spotify() {
        let (p, mut h) = linked();
        for status in ["online", "idle", "dnd", "unknown"] {
            send(
                &p,
                &mut h,
                &format!(r#"{{"status":"{status}","activities":[{SPOTIFY}]}}"#),
            );
        }
        timer(&p, &mut h);
        assert!(h.scheduled.is_empty() && h.fetch_calls.is_empty());
    }

    #[test]
    fn a_client_that_starts_invisible_asks_too() {
        let ready = |sessions: &str| {
            format!(r#"{{"user":{{"id":"7"}},"session_id":"s7","sessions":[{sessions}]}}"#)
        };
        let own = |status: &str| format!(r#"{{"session_id":"s7","status":"{status}"}}"#);
        // Another device of yours says nothing about this one.
        let other = r#"{"session_id":"x","status":"invisible"}"#;
        // Its session in READY tells.
        let (p, _, mut h) = plugin();
        dispatch(&p, &mut h, "READY", &ready(&own("invisible")));
        assert_eq!(h.scheduled.len(), 1);
        // The sessions after it do.
        let (p, _, mut h) = plugin();
        dispatch(&p, &mut h, "READY", &ready(other));
        assert!(h.scheduled.is_empty());
        let list = format!("[{other},{}]", own("invisible"));
        dispatch(&p, &mut h, "SESSIONS_REPLACE", &list);
        assert_eq!(h.scheduled.len(), 1);
        // The identify does, once, where the sessions do not.
        let (p, _, mut h) = plugin();
        let mut identify = j(r#"{"op":2,"d":{"presence":{"status":"invisible"}}}"#);
        p.on_event(
            &mut h,
            Event::Send {
                op: 2,
                payload: &mut identify,
            },
        );
        assert!(h.scheduled.is_empty());
        dispatch(&p, &mut h, "READY", &ready(""));
        assert_eq!(h.scheduled.len(), 1);
    }

    #[test]
    fn paused_adverts_and_silence_show_no_card() {
        let now = 1_000_000;
        assert!(track_of_answer(&j(PLAYS), now).is_some());
        let paused = PLAYS.replace("true", "false");
        assert!(track_of_answer(&j(&paused), now).is_none());
        let advert = r#"{"is_playing":true,"progress_ms":5,"item":null}"#;
        assert!(track_of_answer(&j(advert), now).is_none());
        // A file of your own has no cover on Spotify's host.
        let own_file = PLAYS.replace("https://i.scdn.co/image/", "https://example.com/");
        assert_eq!(track_of_answer(&j(&own_file), now).unwrap().cover, None);
        let (p, mut h) = linked();
        h.fetch_answers.insert(PLAYER.into(), answer(204, ""));
        send(&p, &mut h, r#"{"status":"invisible"}"#);
        timer(&p, &mut h);
        assert!(p.player.current().is_none() && h.logs.is_empty());
        assert_eq!(h.scheduled[1].0, ASK_IDLE_MS);
    }

    #[test]
    fn a_failing_spotify_is_asked_less_and_less_and_logged_once() {
        let (p, mut h) = linked();
        h.fetch_answers.insert(PLAYER.into(), answer(200, PLAYS));
        send(&p, &mut h, r#"{"status":"invisible"}"#);
        timer(&p, &mut h);
        h.fetch_answers.insert(PLAYER.into(), answer(503, ""));
        for _ in 0..7 {
            timer(&p, &mut h);
        }
        let waits: Vec<u64> = h.scheduled[2..].iter().map(|s| s.0 / 1000).collect();
        assert_eq!(waits, [10, 20, 40, 80, 160, 300, 300]);
        assert_eq!(h.logs.len(), 1, "{:?}", h.logs);
        assert!(p.player.current().is_some(), "the last track stays");
        // Told to wait longer, it does.
        let mut busy = answer(429, "");
        busy.headers = vec![("retry-after".into(), "900".into())];
        h.fetch_answers.insert(PLAYER.into(), busy);
        timer(&p, &mut h);
        assert_eq!(h.scheduled.last().unwrap().0, 900_000);
    }

    #[test]
    fn a_click_while_invisible_asks_again_soon() {
        let (p, mut h) = linked();
        click(&p, &mut h, "next");
        assert!(h.scheduled.is_empty(), "visible: the gateway tells");
        send(&p, &mut h, r#"{"status":"invisible"}"#);
        click(&p, &mut h, "next");
        assert_eq!(h.scheduled.last().unwrap().0, ASK_CLICKED_MS);
    }

    #[test]
    fn a_host_without_timers_asks_nothing() {
        // The loader's observer: `schedule` is refused there.
        struct Observer;
        impl Host for Observer {
            fn setting(&self, _: &str) -> Option<Val> {
                None
            }
            fn log(&mut self, message: &str) {
                panic!("{message}");
            }
            fn kv_get(&self, _: &str) -> Option<Val> {
                None
            }
            fn kv_set(&mut self, _: &str, _: Val) {}
            fn self_id(&self) -> Option<u64> {
                Some(7)
            }
            fn notify(&mut self, _: &str, _: &str) {}
            fn emit_send(&mut self, _: i64, _: Val) {}
            fn guild_emojis(&self, _: u64) -> Vec<u64> {
                Vec::new()
            }
            fn channel_guild(&self, _: u64) -> Option<u64> {
                None
            }
        }
        let p = SpotifyControls::new();
        let mut asking = Asking::default();
        SpotifyControls::ask_in(&mut Observer, &mut asking, None, 0);
        assert!(asking.due.is_none());
        p.status(&mut Observer, Some(7), Some("invisible"));
        assert!(p.player.current().is_none());
    }

    #[test]
    fn answers_a_moment_apart_are_the_same_play() {
        let player = Player::default();
        let at = |now: u64| track_of_answer(&j(PLAYS), now);
        assert!(player.set_asked(Some(7), at(1_000_000)));
        let (first, seen) = player.asked();
        assert!(!player.set_asked(Some(7), at(1_000_900)));
        assert_eq!(player.asked(), (first, seen));
        // The same song from the start again is another play.
        assert!(player.set_asked(Some(7), at(1_200_000)));
        // Another account's silence does not end it.
        assert!(!player.set_asked(Some(8), None));
        assert!(player.set_asked(Some(7), None));
        assert!(!player.set_asked(Some(7), None));
        assert_eq!(player.asked().1, seen + 2);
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
    fn an_account_id_of_any_form_is_one_escaped_path_segment() {
        for (id, segment) in [
            ("first.last-1", Some("first.last-1")),
            ("a b/../c?d#e", Some("a%20b%2F..%2Fc%3Fd%23e")),
            ("j\u{f6}rg", Some("j%C3%B6rg")),
            ("..", None),
            ("", None),
        ] {
            let (p, _, mut h) = plugin();
            h.rest_answers.insert(
                "GET /users/@me/connections".into(),
                answer(200, &format!(r#"[{{"type":"spotify","id":"{id}"}}]"#)),
            );
            if let Some(segment) = segment {
                h.rest_answers.insert(
                    format!("GET /users/@me/connections/spotify/{segment}/access-token"),
                    answer(200, r#"{"access_token":"tok-1"}"#),
                );
            }
            let token = p.token(&mut h, false);
            assert_eq!(token.ok().as_deref(), segment.map(|_| "tok-1"), "{id}");
            assert_eq!(h.rest_calls.len(), 1 + usize::from(segment.is_some()));
        }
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
        for (status, body, said) in [
            (200, "[]", "no Spotify account"),
            (500, "", "did not say what is linked (status 500)"),
        ] {
            let (p, _, mut bare) = plugin();
            bare.rest_answers
                .insert("GET /users/@me/connections".into(), answer(status, body));
            click(&p, &mut bare, "next");
            assert!(bare.logs[0].contains(said), "{:?}", bare.logs);
            assert!(bare.fetch_calls.is_empty());
        }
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
