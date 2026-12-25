//! A volume typed as a number (`exactVolume`, on with VolumeBooster).
//!
//! The menu of someone in voice shows "Volume: 137%", and "Stream volume: 80%" while they stream;
//! a click opens a small window with a number field and buttons for 50, 100, 150 and 200 %.
//!
//! **The value is Discord's own.** It is written where the slider writes it, the account's
//! `audio_context_settings`, as the client does it: the settings are read, only that field is sent
//! back with their version, and a refusal because they changed meanwhile starts over. Then the
//! client is told with the update the gateway sends for a change made on another device, and on
//! that it sets its slider and the running call. So the volume holds after a rejoin and a restart,
//! and is there on the other devices. No more than 200 % is ever sent; what is above stays on this
//! computer as a slider's boost does (`Boosted`).
//!
//! **Percent.** The slider's percent is not the number Discord keeps: it keeps how loud the sound
//! is made, and the slider follows the ear. What is typed and shown is the slider's percent
//! ([`kept`], [`slider`]: the client's own two formulas), so 50 here is 50 there.
//!
//! **The slider's own late upload.** The client sends a moved slider some seconds later, all
//! volumes at once. One moved before a volume was typed must not undo it: an entry of an upload
//! older than the typed volume gets the typed one ([`Levels::newer`]).

use super::{Boosted, PLUGIN_ID, ROUTE, SYNCED_MAX, base64, proto};
use crate::commands::{Invocation, Kept, Subcommand, kept_answer, snowflake_arg};
use crate::state::{Shared, Users, VoiceStates, is_one_of};
use phoecord_core::{ButtonTone, CloseReason, Host, Modal, ModalButton, ModalItem, UiEvent, Val};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SETTING: &str = "exactVolume";
/// The entries of the user menu: the person's volume and their stream's.
pub const MENU_USER: &str = "volume";
pub const MENU_STREAM: &str = "stream_volume";
pub(super) const COMMAND: &str = "volume";
const WINDOW: &str = "volume";
const FIELD: &str = "percent";
/// The button that takes the typed number; the others are named after their percent.
const TYPED: &str = "typed";
const CLOSE: &str = "close";
const PRESETS: [u32; 4] = [50, 100, 150, 200];
/// What the client plays someone at until told otherwise.
const DEFAULT: f32 = 100.0;
/// How often the settings are read again when another device changes them meanwhile.
const TRIES: usize = 3;
/// How long an upload may still carry a slider edit made before a volume was typed.
const PENDING_MS: u64 = 120_000;
/// Whether this system's client can be made to play above 200 % (the loader's part).
const RAISED: bool = cfg!(all(windows, target_arch = "x86_64"));

/// `audio_context_settings` and `versions` of the settings, and `data_version` in the latter.
const AUDIO: u64 = 16;
const VERSIONS: u64 = 1;
const DATA_VERSION: u64 = 3;

/// Where the names for the window's title come from: friends, and people in voice.
pub(super) const NAMES: &[&str] = &["READY", "VOICE_STATE_UPDATE", "RELATIONSHIP_ADD"];

/// Whose sound: `user` or `stream` in the settings and in the store of boosted volumes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sound {
    User,
    Stream,
}

impl Sound {
    fn name(self) -> &'static str {
        match self {
            Sound::User => "user",
            Sound::Stream => "stream",
        }
    }

    fn of_name(name: &str) -> Option<Sound> {
        [Sound::User, Sound::Stream]
            .into_iter()
            .find(|s| s.name() == name)
    }

    fn of_entry(entry: &str) -> Option<Sound> {
        match entry {
            MENU_USER => Some(Sound::User),
            MENU_STREAM => Some(Sound::Stream),
            _ => None,
        }
    }

    /// The number of its map in `audio_context_settings`.
    fn map(self) -> u64 {
        match self {
            Sound::User => 1,
            Sound::Stream => 2,
        }
    }

    fn key(self, user: u64) -> String {
        format!("{}:{user}", self.name())
    }
}

/// The volume Discord keeps for the slider at `percent`: below 100 a power, above it 6 dB for each
/// 100, as in the client (read in Stable 2.0.102170 and Canary 2.0.102213).
fn kept(percent: f32) -> f32 {
    let part = f64::from(percent) / 100.0;
    let kept = if part <= 0.0 {
        0.0
    } else if part < 1.0 {
        part.powf(2.8)
    } else {
        10f64.powf((part - 1.0) * 6.0 / 20.0)
    };
    (kept * 100.0) as f32
}

/// Where the slider is at the volume Discord keeps.
pub fn slider(kept: f32) -> f32 {
    let part = f64::from(kept) / 100.0;
    let percent = if part <= 0.0 {
        0.0
    } else if part < 1.0 {
        part.powf(1.0 / 2.8)
    } else {
        part.log10() * 20.0 / 6.0 + 1.0
    };
    (percent * 100.0) as f32
}

/// What the entries in someone's menu say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// Whether they are known to be in voice, and to stream there.
    pub in_voice: bool,
    pub streaming: bool,
    /// Percent of the slider.
    pub user: u32,
    pub stream: u32,
    /// How many volumes were typed so far: the same percent typed again is news too.
    pub typed: u32,
}

/// One account's volumes and who is in voice where it is.
#[derive(Default)]
struct Account {
    /// As Discord keeps them, by [`Sound::key`].
    volumes: HashMap<String, f32>,
    voice: VoiceStates,
    streaming: HashSet<u64>,
    /// Volumes typed lately, as Discord keeps them, and when (Unix ms).
    typed: HashMap<String, (f32, u64)>,
}

#[derive(Default)]
struct State {
    accounts: HashMap<u64, Account>,
    /// The account whose settings were seen last.
    last: u64,
    on: bool,
    limit: f32,
    typed: u32,
    users: Users,
}

/// The volumes the client has, for the menu's labels.
#[derive(Default)]
pub struct Levels(Mutex<State>);

/// The volumes of the built-in plugin, in the process it runs in.
pub fn shared_levels() -> Arc<Levels> {
    static SHARED: OnceLock<Arc<Levels>> = OnceLock::new();
    SHARED.get_or_init(Arc::default).clone()
}

impl Levels {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the entries are wanted, and the highest volume.
    pub(super) fn allow(&self, on: bool, limit: f32) {
        let mut st = self.lock();
        (st.on, st.limit) = (on, limit);
    }

    /// What the menu of `user` says; `None`: no entries (switched off, or one of your accounts).
    pub fn shown(&self, user: u64) -> Option<Shown> {
        let st = self.lock();
        if !st.on || st.accounts.contains_key(&user) {
            return None;
        }
        // Two accounts of one client may both see them: the one in a call is the one that hears.
        let near = |(id, a): &(&u64, &Account)| {
            let theirs = a.voice.channel_of(user);
            let mine = a.voice.channel_of(**id);
            (
                theirs.is_some() && theirs == mine,
                theirs.is_some(),
                **id == st.last,
            )
        };
        let (_, account) = st.accounts.iter().max_by_key(near)?;
        let percent = |sound: Sound| {
            let volume = account.volumes.get(&sound.key(user));
            slider(volume.map_or(DEFAULT, |v| *v)).round() as u32
        };
        let in_voice = account.voice.channel_of(user).is_some();
        Some(Shown {
            in_voice,
            streaming: in_voice && account.streaming.contains(&user),
            user: percent(Sound::User),
            stream: percent(Sound::Stream),
            typed: st.typed,
        })
    }

    /// Takes the volumes of `account`; `all`: there are no others.
    pub(super) fn learn(&self, account: u64, volumes: Vec<(String, f32)>, all: bool) {
        let mut st = self.lock();
        st.last = account;
        let mine = st.accounts.entry(account).or_default();
        if all {
            mine.volumes.clear();
        }
        mine.volumes.extend(volumes);
    }

    /// The volume typed for `key` when it is newer than an upload's, which was changed at `at`.
    pub(super) fn newer(&self, account: u64, key: &str, at: u64) -> Option<f32> {
        let mut st = self.lock();
        let now = now_ms();
        let typed = &mut st.accounts.get_mut(&account)?.typed;
        typed.retain(|_, (_, when)| now.saturating_sub(*when) < PENDING_MS);
        let &(volume, when) = typed.get(key)?;
        (at <= when).then_some(volume)
    }

    fn note_typed(&self, account: u64, key: &str, volume: f32, at: u64) {
        let mut st = self.lock();
        st.typed = st.typed.wrapping_add(1);
        let mine = st.accounts.entry(account).or_default();
        mine.typed.insert(key.to_string(), (volume, at));
    }

    fn forget_typed(&self, account: u64, key: &str) {
        if let Some(mine) = self.lock().accounts.get_mut(&account) {
            mine.typed.remove(key);
        }
    }

    /// Learns who is in voice, who streams and what people are called.
    pub(super) fn observe(&self, account: u64, name: &str, d: &Val) {
        let voice = is_one_of(name, VoiceStates::EVENTS);
        let users = is_one_of(name, NAMES);
        if !voice && !users {
            return;
        }
        let mut st = self.lock();
        if users {
            st.users.observe(name, d);
        }
        if voice {
            let mine = st.accounts.entry(account).or_default();
            mine.voice.observe(name, d);
            each_state(name, d, &mut |vs| {
                let Some(user) = vs.id_at(&["user_id"]) else {
                    return;
                };
                if vs.get("self_stream").and_then(Val::as_bool) == Some(true) {
                    mine.streaming.insert(user);
                } else {
                    mine.streaming.remove(&user);
                }
            });
            let Account {
                voice, streaming, ..
            } = mine;
            streaming.retain(|user| voice.channel_of(*user).is_some());
        }
    }

    fn name(&self, user: u64) -> Option<String> {
        self.lock().users.name(user).map(str::to_string)
    }
}

/// The voice states a dispatch of [`VoiceStates::EVENTS`] carries.
fn each_state(name: &str, d: &Val, f: &mut dyn FnMut(&Val)) {
    let list = |v: &Val, key: &str, f: &mut dyn FnMut(&Val)| {
        v.get(key)
            .map(Val::as_list)
            .unwrap_or(&[])
            .iter()
            .for_each(f);
    };
    match name {
        "READY" | "READY_SUPPLEMENTAL" => {
            for guild in d.get("guilds").map(Val::as_list).unwrap_or(&[]) {
                list(guild, "voice_states", f);
            }
        }
        "VOICE_STATE_UPDATE" => f(d),
        "PASSIVE_UPDATE_V2" => list(d, "updated_voice_states", f),
        _ => list(d, "voice_states", f),
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// `exactVolume`, on by default.
pub(super) fn on(host: &dyn Host) -> bool {
    host.setting(SETTING).and_then(|v| v.as_bool()) != Some(false)
}

/// The highest percent that may be typed.
pub(super) fn limit(host: &dyn Host) -> f32 {
    let multiplier = match host.setting("multiplier") {
        Some(Val::Float(f)) => Some(f as f32),
        Some(v) => v.as_i64().map(|n| n as f32),
        None => None,
    };
    limit_of(multiplier, RAISED)
}

/// Where the slider is at the ceiling the loader raises (`ui::voice` there): the volume Discord
/// keeps may be 200 times `multiplier`, 1 to 10.
fn limit_of(multiplier: Option<f32>, raised: bool) -> f32 {
    if !raised {
        return SYNCED_MAX;
    }
    let times = multiplier.filter(|m| m.is_finite()).unwrap_or(2.0);
    slider(SYNCED_MAX * times.clamp(1.0, 10.0)).floor()
}

/// A typed percent: `137`, `137%`, `137.5`, `137,5`.
fn parse(text: &str) -> Option<f32> {
    let text = text.trim().trim_end_matches('%').trim().replace(',', ".");
    let plain = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let percent: f32 = plain.then(|| text.parse().ok()).flatten()?;
    // More than the menu shows is of no use.
    Some((percent * 10.0).round() / 10.0).filter(|p| p.is_finite())
}

fn number(percent: f32) -> String {
    format!("{percent}")
}

/// The message `number` of `buf`, repeats joined as protobuf merges them.
fn message(buf: &[u8], number: u64) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for f in proto::fields(buf)? {
        if f.number == number && f.wire == proto::LEN {
            out.extend_from_slice(f.data);
        }
    }
    Some(out)
}

fn data_version(settings: &[u8]) -> Option<i64> {
    let versions = message(settings, VERSIONS)?;
    let fields = proto::fields(&versions)?;
    let field = fields
        .iter()
        .rfind(|f| f.number == DATA_VERSION && f.wire == proto::VARINT)?;
    let version = proto::varint(field.data, &mut 0)?;
    i64::try_from(version).ok().filter(|v| *v > 0)
}

/// `AudioContextSetting` with this volume, changed `now`; the rest (muted, soundboard) as it was.
fn changed(setting: &[u8], volume: f32, now: u64) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(setting.len() + 14);
    for field in proto::fields(setting)? {
        if field.number != 2 && field.number != 3 {
            out.extend_from_slice(field.raw);
        }
    }
    proto::put_varint(&mut out, (2 << 3) | proto::FIXED32);
    out.extend_from_slice(&volume.to_le_bytes());
    proto::put_varint(&mut out, (3 << 3) | proto::FIXED64);
    out.extend_from_slice(&now.to_le_bytes());
    Some(out)
}

/// `audio_context_settings` with the volume of `user` in the map of `sound`; every other entry
/// byte for byte. `None` if it does not parse.
fn with_volume(audio: &[u8], sound: Sound, user: u64, volume: f32, now: u64) -> Option<Vec<u8>> {
    let mut found = false;
    let mut out = proto::map_messages(audio, |n| n == sound.map(), &mut |_, entry| {
        if proto::fixed64(entry, 1)? != user {
            return Some(entry.to_vec());
        }
        found = true;
        let setting = message(entry, 2)?;
        entry_of(user, &changed(&setting, volume, now)?)
    })?;
    if !found {
        let entry = entry_of(user, &changed(&[], volume, now)?)?;
        proto::put_message(&mut out, sound.map(), &entry);
    }
    Some(out)
}

fn entry_of(user: u64, setting: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(setting.len() + 12);
    proto::put_varint(&mut out, (1 << 3) | proto::FIXED64);
    out.extend_from_slice(&user.to_le_bytes());
    proto::put_message(&mut out, 2, setting);
    Some(out)
}

/// The base64 settings of an answer.
fn settings_of(body: Option<&Val>) -> Option<Vec<u8>> {
    base64::decode(body?.str_at(&["settings"])?)
}

/// Sets the volume of `user`, as Discord keeps it, on the event's account; `Err` says what to tell the user.
fn set(
    host: &mut dyn Host,
    levels: &Levels,
    sound: Sound,
    user: u64,
    volume: f32,
) -> Result<(), String> {
    let me = host.self_id().unwrap_or(0);
    let key = sound.key(user);
    let now = now_ms();
    // Before the request: the gateway may tell of the change before its answer is here.
    let mut boosted = Boosted::load(host);
    let before = boosted.clone();
    boosted.note(key.clone(), volume);
    if boosted != before {
        boosted.save(host);
    }
    levels.note_typed(me, &key, volume, now);
    let done = send(host, sound, user, volume, now);
    let update = match done {
        Ok(update) => update,
        Err(why) => {
            if boosted != before {
                before.save(host);
            }
            levels.forget_typed(me, &key);
            return Err(why);
        }
    };
    levels.learn(me, vec![(key, volume)], false);
    host.emit_dispatch(update_event(&boosted, &update));
    Ok(())
}

/// Writes the volume to the account; the settings to tell the client: their version and the
/// volumes.
fn send(
    host: &mut dyn Host,
    sound: Sound,
    user: u64,
    volume: f32,
    now: u64,
) -> Result<Vec<u8>, String> {
    let failed = |host: &dyn Host, why: &str| host.t("volume_booster-failed", &[("error", why)]);
    for _ in 0..TRIES {
        let settings = match host.rest("GET", ROUTE, None) {
            Ok(r) if (200..300).contains(&r.status) => settings_of(r.body.as_ref()),
            Ok(r) => return Err(failed(host, &format!("HTTP {}", r.status))),
            Err(e) => return Err(failed(host, &e)),
        };
        let audio = settings.and_then(|settings| {
            let version = data_version(&settings)?;
            let audio = message(&settings, AUDIO)?;
            let audio = with_volume(&audio, sound, user, volume.min(SYNCED_MAX), now)?;
            Some((version, audio))
        });
        let Some((version, audio)) = audio else {
            return Err(host.t("volume_booster-unreadable", &[]));
        };
        // Discord keeps every top-level field an upload leaves out.
        let mut upload = Vec::new();
        proto::put_message(&mut upload, AUDIO, &audio);
        let capped = proto::rewrite_volumes(&upload, &mut |_, _, volume, _| {
            (volume > SYNCED_MAX).then_some(SYNCED_MAX)
        });
        let Some(upload) = capped else {
            return Err(host.t("volume_booster-unreadable", &[]));
        };
        let mut body = Val::map();
        body.set("settings", Val::Str(base64::encode(&upload)));
        body.set("required_data_version", Val::Int(version));
        let answer = match host.rest("PATCH", ROUTE, Some(&body)) {
            Ok(r) if (200..300).contains(&r.status) => r.body,
            Ok(r) => return Err(failed(host, &format!("HTTP {}", r.status))),
            Err(e) => return Err(failed(host, &e)),
        };
        let stale = answer.as_ref().and_then(|b| b.get("out_of_date"));
        if stale.and_then(Val::as_bool) == Some(true) {
            host.log("the settings changed meanwhile: reading them again");
            continue;
        }
        let versions = settings_of(answer.as_ref()).and_then(|s| message(&s, VERSIONS));
        let mut update = Vec::new();
        if let Some(versions) = versions.filter(|v| !v.is_empty()) {
            proto::put_message(&mut update, VERSIONS, &versions);
        }
        update.extend_from_slice(&upload);
        return Ok(update);
    }
    Err(host.t("volume_booster-busy", &[]))
}

/// The gateway's word for a change of the settings, with the boosted volumes the client has.
fn update_event(boosted: &Boosted, settings: &[u8]) -> Val {
    let restored = proto::rewrite_volumes(settings, &mut |kind, id, _, _| {
        boosted.get(&format!("{kind}:{id}"))
    });
    let mut proto = Val::map();
    proto.set("type", Val::Int(1));
    let settings = restored.as_deref().unwrap_or(settings);
    proto.set("proto", Val::Str(base64::encode(settings)));
    let mut d = Val::map();
    d.set("settings", proto);
    d.set("partial", Val::Bool(true));
    let mut event = Val::map();
    event.set("op", Val::Int(0));
    event.set("s", Val::Null);
    event.set("t", Val::Str("USER_SETTINGS_PROTO_UPDATE".into()));
    event.set("d", d);
    event
}

/// Sets what was typed or clicked; what to tell the user.
fn choose(
    host: &mut dyn Host,
    levels: &Levels,
    sound: Sound,
    user: u64,
    percent: Option<f32>,
) -> Result<String, String> {
    let most = limit(host);
    let Some(percent) = percent.filter(|p| (0.0..=most).contains(p)) else {
        return Err(host.t("volume_booster-bad-number", &[("max", &number(most))]));
    };
    set(host, levels, sound, user, kept(percent))?;
    let key = match sound {
        Sound::User => "volume_booster-set",
        Sound::Stream => "volume_booster-set-stream",
    };
    Ok(host.t(key, &[("percent", &number(percent))]))
}

/// The window's typed number, by the account it is open for.
#[derive(Default)]
pub(super) struct Pages {
    typed: Shared<String>,
}

impl Pages {
    /// A click on one of the two entries.
    pub(super) fn open(&self, host: &mut dyn Host, levels: &Levels, entry: &str, user: u64) {
        let Some(sound) = Sound::of_entry(entry) else {
            return;
        };
        if host.self_ids().contains(&user) {
            return;
        }
        self.typed.lock().clear();
        show(host, levels, sound, user, None);
    }

    pub(super) fn on_modal(&self, host: &mut dyn Host, levels: &Levels, event: UiEvent<'_>) {
        match event {
            UiEvent::ModalField {
                modal: WINDOW,
                field: FIELD,
                value,
            } => *self.typed.lock() = value.chars().take(16).collect(),
            UiEvent::ModalAction {
                modal: WINDOW,
                action,
            } => {
                // An empty field is not sent: the last text goes with this click.
                let typed = std::mem::take(&mut *self.typed.lock());
                let mut parts = action.split(':');
                let (Some(what), Some(sound), Some(user)) = (
                    parts.next(),
                    parts.next().and_then(Sound::of_name),
                    parts.next().and_then(|u| u.parse().ok()),
                ) else {
                    return;
                };
                let percent = parse(if what == TYPED { &typed } else { what });
                let said = choose(host, levels, sound, user, percent);
                show(host, levels, sound, user, Some(said));
            }
            // A window put in place of another says so too, after the new one is there.
            UiEvent::ModalClosed {
                modal: WINDOW,
                reason,
            } if reason != CloseReason::Replaced => self.typed.lock().clear(),
            _ => {}
        }
    }
}

fn show(
    host: &mut dyn Host,
    levels: &Levels,
    sound: Sound,
    user: u64,
    said: Option<Result<String, String>>,
) {
    let name = levels.name(user);
    let title = match (sound, &name) {
        (Sound::User, Some(name)) => host.t("volume_booster-title-of", &[("name", name)]),
        (Sound::User, None) => host.t("volume_booster-title", &[]),
        (Sound::Stream, Some(name)) => host.t("volume_booster-title-stream-of", &[("name", name)]),
        (Sound::Stream, None) => host.t("volume_booster-title-stream", &[]),
    };
    let mut m = Modal::new(WINDOW, title.clone());
    match said.clone() {
        Some(Ok(text)) => m = m.text(text),
        Some(Err(text)) => m = m.with(ModalItem::Alert(text)),
        None => {}
    }
    let most = number(limit(host));
    m = m.field(FIELD, host.t("volume_booster-field", &[("max", &most)]));
    if limit(host) > SYNCED_MAX {
        m = m.with(ModalItem::Muted(host.t("volume_booster-above", &[])));
    }
    let id = |what: &str| format!("{what}:{}:{user}", sound.name());
    for percent in PRESETS {
        let label = host.t(
            "volume_booster-percent",
            &[("percent", &percent.to_string())],
        );
        m = m.button(ModalButton::new(id(&percent.to_string()), label).keep_open());
    }
    // 100 % is what Discord starts everyone at.
    let reset = ModalButton::new(id("100.0"), host.t("volume_booster-reset", &[]));
    let apply = ModalButton::new(id(TYPED), host.t("volume_booster-apply", &[]));
    m = m
        .button(reset.keep_open())
        .button(apply.tone(ButtonTone::Primary).keep_open())
        .button(ModalButton::new(CLOSE, host.t("volume_booster-close", &[])));
    if host.open_modal(m).is_err() {
        let body = match said {
            Some(Ok(text) | Err(text)) => text,
            None => host.t("volume_booster-no-window", &[]),
        };
        host.notify(&title, &body);
    }
}

pub(super) fn command(kept: &Kept) -> Box<dyn Subcommand> {
    kept_answer(PLUGIN_ID, COMMAND, "Set someone's volume to a number", kept)
        .option("user", "The person: a mention or an id", true)
        .option("percent", "The volume in percent; empty shows it", false)
        .option("of", "voice (as without it) or stream", false)
        .boxed()
}

pub(super) fn run_command(host: &mut dyn Host, levels: &Levels, inv: &Invocation) -> String {
    if !on(host) {
        return host.t("volume_booster-off", &[]);
    }
    let Some(user) = inv.get("user").and_then(snowflake_arg) else {
        return host.t("volume_booster-bad-user", &[]);
    };
    if host.self_ids().contains(&user) {
        return host.t("volume_booster-self", &[]);
    }
    let sound = match inv.get("of").map(str::to_lowercase).as_deref() {
        None | Some("voice") => Sound::User,
        Some("stream") => Sound::Stream,
        Some(_) => return host.t("volume_booster-bad-of", &[]),
    };
    let Some(typed) = inv.get("percent") else {
        let me = host.self_id().unwrap_or(0);
        let st = levels.lock();
        let volume = st
            .accounts
            .get(&me)
            .and_then(|a| a.volumes.get(&sound.key(user)));
        let percent = slider(volume.copied().unwrap_or(DEFAULT)).round();
        let percent = number(percent);
        drop(st);
        let key = match sound {
            Sound::User => "volume_booster-is",
            Sound::Stream => "volume_booster-is-stream",
        };
        return host.t(key, &[("percent", &percent)]);
    };
    choose(host, levels, sound, user, parse(typed)).unwrap_or_else(|e| e)
}

#[cfg(test)]
mod tests;
