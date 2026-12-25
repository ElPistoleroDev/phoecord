//! WaitForSlot: tells you when a full voice channel has room again (Equicord: WaitForSlot).
//!
//! The idea is Equicord's `waitForSlot` (GPL-3.0-or-later, Copyright (c) 2025 Vendicated and
//! contributors): "Wait for slot" in a full channel's menu, and a question once there is one. No
//! code of it is used, and it waits for one channel at a time; this keeps a list.
//!
//! **What a user sees.** The menu of a full voice channel has "Tell me when there is room". When
//! someone leaves, or the limit is raised, a card in the window's corner says so with a "Join"
//! button, a sound, and a system notification while Discord is not in front
//! ([`phoecord_core::Modal::as_card`]). **PhoeCord never joins by itself**: only that button does.
//! If the place is taken before you click, the card goes and the wait goes on.
//!
//! **Counting.** Everyone in the channel counts, as in Discord: people who may move members get into
//! a full channel, so there can be more than the limit, and there is room only below it. Stage
//! channels have no such limit and are left out. Who is in a server's channels comes with
//! `READY_SUPPLEMENTAL`, `GUILD_CREATE` and the voice states after them; for a server not told of
//! yet the menu has the entry, and a click says that PhoeCord does not know.
//!
//! **A wait ends** when you join the channel (from anywhere on this account), stop it (the
//! channel's menu, the card, the list or `/phoecord waitslot`), its time is up (`timeLimit`,
//! 120 minutes), the channel or its server is gone, or Discord is started again. Waits are kept in
//! memory only. Each account has its own.

use crate::commands::{
    Invocation, Kept, Subcommand, invocation, is_interaction, kept_answer, snowflake_arg,
};
use crate::outside::{Toast, ToastKind, toast_or_notify};
use crate::state::{VoiceStates, dispatch_data, is_one_of};
use phoecord_core::{
    ButtonTone, Event, EventKind, Host, Manifest, MenuEntry, MenuKind, Modal, ModalButton,
    ModalItem, Plugin, TIMER_EVENT, UiEvent, Val, Verdict,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

pub const PLUGIN_ID: &str = "wait_for_slot";
/// The entries of the channel menu: on a full channel, and the two on one waited for.
pub const MENU_WAIT: &str = "wait_for_slot";
pub const MENU_STOP: &str = "wait_for_slot_stop";
pub const MENU_LIST: &str = "wait_for_slot_list";
pub const TIME_LIMIT: &str = "timeLimit";
/// Minutes.
pub const DEFAULT_TIME_LIMIT: i64 = 120;
const COMMAND: &str = "waitslot";
/// The window of all waits, and a card's id before its channel's.
const LIST: &str = "list";
const CARD: &str = "room:";
const TIMER: &str = "wait:";
/// The most channels waited for at once, all accounts together: each has a timer of its own.
const MOST: usize = 25;
/// A channel people go in and out of calls out loud once in this time; its card shows each time.
const QUIET_MS: u64 = 30_000;

const IDENTIFY: i64 = 2;
const VOICE_STATE_UPDATE: i64 = 4;
/// Discord's channel type for voice (a stage is 13).
const VOICE: i64 = 2;
/// What tells of channels, beside [`VoiceStates::EVENTS`].
const CHANNEL_EVENTS: &[&str] = &["CHANNEL_CREATE", "CHANNEL_UPDATE", "CHANNEL_DELETE"];

/// A voice channel as its server tells of it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Channel {
    guild: u64,
    name: String,
    /// 0: no limit.
    limit: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Wait {
    channel: u64,
    /// The channel's name when last seen: it may be gone when the wait ends.
    name: String,
    /// When it ends (Unix ms); `None`: with Discord.
    until: Option<u64>,
    /// There is room, and the user was told.
    told: bool,
    /// When it last called out loud.
    called: Option<u64>,
}

/// One signed-in account.
#[derive(Default)]
struct Account {
    launch: Option<String>,
    voices: VoiceStates,
    channels: HashMap<u64, Channel>,
    servers: HashMap<u64, String>,
    /// Servers whose voice states were told.
    known: HashSet<u64>,
    waits: Vec<Wait>,
    /// What the client last said about your microphone and sound.
    mute: bool,
    deaf: bool,
}

#[derive(Default)]
struct State {
    accounts: HashMap<u64, Account>,
}

/// The waits and what the menu goes by; shared with the menu gate.
#[derive(Default)]
pub struct Slots {
    state: Mutex<State>,
    /// `(full channels, waited channels)` as the menu gate last had them.
    offered: Mutex<(Vec<u64>, Vec<u64>)>,
}

/// The ones of the built-in plugin.
pub fn shared_slots() -> Arc<Slots> {
    static SHARED: OnceLock<Arc<Slots>> = OnceLock::new();
    SHARED.get_or_init(Arc::default).clone()
}

/// How a channel stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Room {
    /// Not a voice channel, or not one that was told of.
    Gone,
    /// The server has not told who is in its channels.
    Unknown,
    Full,
    Free,
}

/// Why a wait ended without a word from the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Joined,
    Time,
    Gone,
}

/// What came out of a look at the waits.
#[derive(Clone, Debug, PartialEq, Eq)]
enum News {
    Room {
        channel: u64,
        name: String,
        server: Option<String>,
        /// People in it and its limit (0: none any more).
        people: usize,
        limit: u64,
        aloud: bool,
    },
    /// The place is taken again.
    Taken(u64),
    Ended {
        channel: u64,
        name: String,
        why: End,
    },
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn list<'a>(v: &'a Val, key: &str) -> &'a [Val] {
    v.get(key).map(Val::as_list).unwrap_or(&[])
}

impl Account {
    fn observe(&mut self, name: &str, d: &Val) {
        match name {
            "READY" => {
                for guild in list(d, "guilds") {
                    self.server(guild);
                }
            }
            "GUILD_CREATE" => self.server(d),
            // The servers are listed there with their calls, empty or not.
            "READY_SUPPLEMENTAL" => {
                let ids = list(d, "guilds").iter().filter_map(|g| g.id_at(&["id"]));
                self.known.extend(ids);
            }
            "GUILD_DELETE" => {
                if d.get("unavailable").and_then(Val::as_bool) != Some(true)
                    && let Some(id) = d.id_at(&["id"])
                {
                    self.channels.retain(|_, c| c.guild != id);
                    self.known.remove(&id);
                    self.servers.remove(&id);
                }
            }
            "CHANNEL_CREATE" | "CHANNEL_UPDATE" => {
                if let Some(guild) = d.id_at(&["guild_id"]) {
                    self.channel(guild, d);
                }
            }
            "CHANNEL_DELETE" => {
                if let Some(id) = d.id_at(&["id"]) {
                    self.channels.remove(&id);
                }
            }
            _ => {}
        }
        self.voices.observe(name, d);
    }

    /// A server as `READY` and `GUILD_CREATE` tell of it, with all of its channels.
    fn server(&mut self, g: &Val) {
        let Some(id) = g.id_at(&["id"]) else { return };
        let name = g.str_at(&["properties", "name"]);
        if let Some(name) = name.or_else(|| g.str_at(&["name"])) {
            self.servers.insert(id, name.to_string());
        }
        if g.get("voice_states").is_some() {
            self.known.insert(id);
        }
        if g.get("channels").is_some() {
            self.channels.retain(|_, c| c.guild != id);
            for c in list(g, "channels") {
                self.channel(id, c);
            }
        }
    }

    fn channel(&mut self, guild: u64, c: &Val) {
        let Some(id) = c.id_at(&["id"]) else { return };
        if c.get("type").and_then(Val::as_i64) != Some(VOICE) {
            self.channels.remove(&id);
            return;
        }
        let limit = c.get("user_limit").and_then(Val::as_i64).unwrap_or(0);
        let channel = Channel {
            guild,
            name: c.str_at(&["name"]).unwrap_or_default().to_string(),
            limit: u64::try_from(limit).unwrap_or(0),
        };
        self.channels.insert(id, channel);
    }

    fn people(&self, channel: u64) -> usize {
        self.voices.in_channel(channel).len()
    }

    fn room(&self, id: u64, people: usize) -> Room {
        match self.channels.get(&id) {
            None => Room::Gone,
            Some(c) if c.limit == 0 => Room::Free,
            Some(c) if !self.known.contains(&c.guild) => Room::Unknown,
            Some(c) if people as u64 >= c.limit => Room::Full,
            Some(_) => Room::Free,
        }
    }

    /// Looks at the waits after something changed.
    fn look(&mut self, me: u64, now: u64) -> Vec<News> {
        if self.waits.is_empty() {
            return Vec::new();
        }
        let mine = self.voices.channel_of(me);
        let mut news = Vec::new();
        let mut waits = std::mem::take(&mut self.waits);
        waits.retain_mut(|wait| {
            let channel = wait.channel;
            let people = self.people(channel);
            let room = self.room(channel, people);
            if let Some(c) = self.channels.get(&channel) {
                wait.name.clone_from(&c.name);
            }
            let why = if mine == Some(channel) {
                Some(End::Joined)
            } else if room == Room::Gone {
                Some(End::Gone)
            } else if wait.until.is_some_and(|until| until <= now) {
                Some(End::Time)
            } else {
                None
            };
            if let Some(why) = why {
                let name = wait.name.clone();
                news.push(News::Ended { channel, name, why });
                return false;
            }
            match room {
                Room::Free if !wait.told => {
                    let aloud = wait
                        .called
                        .is_none_or(|at| now.saturating_sub(at) >= QUIET_MS);
                    wait.told = true;
                    if aloud {
                        wait.called = Some(now);
                    }
                    let c = &self.channels[&channel];
                    news.push(News::Room {
                        channel,
                        name: c.name.clone(),
                        server: self.servers.get(&c.guild).cloned(),
                        people,
                        limit: c.limit,
                        aloud,
                    });
                }
                Room::Full if wait.told => {
                    wait.told = false;
                    news.push(News::Taken(channel));
                }
                _ => {}
            }
            true
        });
        self.waits = waits;
        news
    }

    /// The channels whose menu offers to wait: full ones, and limited ones of a server PhoeCord
    /// does not know the calls of (the click says so).
    fn offers(&self, me: u64) -> impl Iterator<Item = u64> {
        let mine = self.voices.channel_of(me);
        self.channels
            .iter()
            .filter(|(_, c)| c.limit != 0)
            .map(|(id, _)| *id)
            .filter(move |id| Some(*id) != mine && !self.waits(*id))
            .filter(|id| matches!(self.room(*id, self.people(*id)), Room::Full | Room::Unknown))
    }

    fn waits(&self, channel: u64) -> bool {
        self.waits.iter().any(|w| w.channel == channel)
    }
}

impl Slots {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn offered(&self) -> MutexGuard<'_, (Vec<u64>, Vec<u64>)> {
        self.offered.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The channels whose menu has [`MENU_WAIT`].
    pub fn full(&self) -> Vec<u64> {
        self.offered().0.clone()
    }

    /// The channels whose menu has [`MENU_STOP`] and [`MENU_LIST`].
    pub fn waited(&self) -> Vec<u64> {
        self.offered().1.clone()
    }

    /// Works out both again; whether one changed.
    fn refresh(&self) -> bool {
        let (mut full, mut waited) = (Vec::new(), Vec::new());
        {
            let st = self.lock();
            for (me, account) in &st.accounts {
                full.extend(account.offers(*me));
                waited.extend(account.waits.iter().map(|w| w.channel));
            }
        }
        for ids in [&mut full, &mut waited] {
            ids.sort_unstable();
            ids.dedup();
        }
        let mut offered = self.offered();
        let new = (full, waited);
        let changed = *offered != new;
        *offered = new;
        changed
    }
}

/// `timeLimit` in milliseconds; `None`: until Discord is started again.
fn time_limit(host: &dyn Host) -> Option<u64> {
    let minutes = host.setting(TIME_LIMIT).and_then(|v| v.as_i64());
    // A timer lasts a day at most.
    let minutes = minutes.unwrap_or(DEFAULT_TIME_LIMIT).clamp(0, 24 * 60);
    (minutes > 0).then(|| minutes.unsigned_abs() * 60_000)
}

fn timer(me: u64, channel: u64) -> String {
    format!("{TIMER}{me}:{channel}")
}

fn card(channel: u64) -> String {
    format!("{CARD}{channel}")
}

/// `prefix` and a channel's id.
fn channel_after(text: &str, prefix: &str) -> Option<u64> {
    text.strip_prefix(prefix)?.parse().ok()
}

fn say(host: &mut dyn Host, kind: ToastKind, text: String) {
    let title = host.t("wait_for_slot-title", &[]);
    toast_or_notify(host, &Toast { kind, text, title });
}

pub struct WaitForSlot {
    manifest: Manifest,
    slots: Arc<Slots>,
    kept: Kept,
}

impl WaitForSlot {
    pub fn new() -> WaitForSlot {
        WaitForSlot::with_slots(shared_slots())
    }

    /// With waits of its own, for the tests.
    pub fn with_slots(slots: Arc<Slots>) -> WaitForSlot {
        let mut manifest = Manifest::new(
            PLUGIN_ID,
            "WaitForSlot",
            env!("CARGO_PKG_VERSION"),
            "Tells you when a full voice channel has room again",
        );
        manifest.layers = vec![phoecord_core::Layer::Network, phoecord_core::Layer::Ui];
        manifest.authors = vec!["PhoeCord".into()];
        // Each is drawn only where it fits (`menu_gate`).
        manifest.menu = vec![
            MenuEntry::new(MENU_WAIT, "menu-wait-for-slot")
                .in_menu(MenuKind::Channel)
                .with_icon("Bell"),
            MenuEntry::new(MENU_STOP, "menu-wait-for-slot-stop")
                .in_menu(MenuKind::Channel)
                .with_icon("BellSlash"),
            MenuEntry::new(MENU_LIST, "menu-wait-for-slot-list")
                .in_menu(MenuKind::Channel)
                .with_icon("Clock"),
        ];
        WaitForSlot {
            manifest,
            slots,
            kept: Kept::default(),
        }
    }

    /// `/phoecord waitslot`, also for the systems with no menu entries.
    pub fn command(&self) -> Box<dyn Subcommand> {
        kept_answer(
            PLUGIN_ID,
            COMMAND,
            "Be told when a full voice channel has room",
            &self.kept,
        )
        .option("action", "wait, stop or list (as without it)", false)
        .option("channel", "The voice channel: a mention or an id", false)
        .boxed()
    }

    /// Tells the menu gate when what it goes by changed.
    fn changed(&self) {
        if self.slots.refresh() {
            crate::menu_gate::changed();
        }
    }

    /// Looks at the account's waits and tells what is new.
    fn look(&self, host: &mut dyn Host, me: u64) {
        let news = {
            let mut st = self.slots.lock();
            let account = st.accounts.get_mut(&me);
            account.map_or_else(Vec::new, |a| a.look(me, now_ms()))
        };
        for one in news {
            self.tell(host, me, one);
        }
        self.changed();
    }

    fn tell(&self, host: &mut dyn Host, me: u64, news: News) {
        match news {
            News::Room {
                channel,
                name,
                server,
                people,
                limit,
                aloud,
            } => {
                host.log(if aloud {
                    "there is room"
                } else {
                    "there is room (quietly)"
                });
                let title = host.t("wait_for_slot-room", &[("channel", &name)]);
                let count = if limit == 0 {
                    host.t("wait_for_slot-no-limit", &[])
                } else {
                    let (n, max) = (people.to_string(), limit.to_string());
                    host.t("wait_for_slot-count", &[("count", &n), ("limit", &max)])
                };
                let text = server.map_or(count.clone(), |s| format!("{s} · {count}"));
                let stop = host.t("wait_for_slot-stop", &[]);
                let join = host.t("wait_for_slot-join", &[]);
                let modal = Modal::new(card(channel), title.clone())
                    .text(text.clone())
                    .button(ModalButton::new("close", "").tone(ButtonTone::Corner))
                    .button(ModalButton::new("stop", stop))
                    .button(ModalButton::new("join", join).tone(ButtonTone::Primary))
                    .as_card(aloud);
                // No window can be drawn here: the words alone, without the button.
                if host.open_modal(modal).is_err() && aloud {
                    host.notify(&title, &text);
                }
            }
            News::Taken(channel) => host.close_modal(&card(channel)),
            News::Ended { channel, name, why } => {
                host.close_modal(&card(channel));
                host.cancel_schedule(&timer(me, channel));
                let key = match why {
                    End::Joined => return,
                    End::Time => "wait_for_slot-time-up",
                    End::Gone => "wait_for_slot-gone",
                };
                let text = host.t(key, &[("channel", &name)]);
                say(host, ToastKind::Critical, text);
            }
        }
    }

    /// Starts waiting for `channel` on the event's account; what to tell the user.
    fn wait(&self, host: &mut dyn Host, channel: u64) -> Result<String, String> {
        let me = host.self_id().unwrap_or(0);
        let limit = time_limit(host);
        let refused = {
            let mut st = self.slots.lock();
            let all: usize = st.accounts.values().map(|a| a.waits.len()).sum();
            let account = st.accounts.entry(me).or_default();
            let room = account.room(channel, account.people(channel));
            let name = account.channels.get(&channel).map(|c| c.name.clone());
            let name = name.unwrap_or_default();
            let key = if account.waits(channel) {
                Some("wait_for_slot-already")
            } else if account.voices.channel_of(me) == Some(channel) {
                Some("wait_for_slot-inside")
            } else if room != Room::Full {
                Some(match room {
                    Room::Gone => "wait_for_slot-not-voice",
                    Room::Unknown => "wait_for_slot-unknown",
                    _ => "wait_for_slot-has-room",
                })
            } else if all >= MOST {
                Some("wait_for_slot-too-many")
            } else {
                account.waits.push(Wait {
                    channel,
                    name: name.clone(),
                    until: limit.map(|ms| now_ms() + ms),
                    told: false,
                    called: None,
                });
                None
            };
            (key, name)
        };
        self.changed();
        let (key, name) = refused;
        if let Some(key) = key {
            let args = [("channel", name.as_str()), ("max", &MOST.to_string())];
            return Err(host.t(key, &args));
        }
        if let Some(ms) = limit
            && let Err(e) = host.schedule(ms, &timer(me, channel))
        {
            // The time is looked at whenever the server says anything, too.
            host.log(&format!("no timer for the time limit: {e}"));
        }
        Ok(host.t("wait_for_slot-waiting", &[("channel", &name)]))
    }

    /// Stops waiting for `channel`; its name if it was waited for.
    fn stop(&self, host: &mut dyn Host, channel: u64) -> Option<String> {
        let me = host.self_id().unwrap_or(0);
        let gone = {
            let mut st = self.slots.lock();
            let waits = &mut st.accounts.get_mut(&me)?.waits;
            let at = waits.iter().position(|w| w.channel == channel)?;
            waits.remove(at)
        };
        host.cancel_schedule(&timer(me, channel));
        host.close_modal(&card(channel));
        self.changed();
        Some(gone.name)
    }

    /// The "Join" button. The place may be gone since the card was drawn.
    fn join(&self, host: &mut dyn Host, channel: u64) {
        let me = host.self_id().unwrap_or(0);
        let (d, name) = {
            let mut st = self.slots.lock();
            let Some(account) = st.accounts.get_mut(&me) else {
                return;
            };
            let Some(c) = account.channels.get(&channel) else {
                return;
            };
            let free = account.room(channel, account.people(channel)) == Room::Free;
            let mut d = Val::map();
            d.set("guild_id", Val::Str(c.guild.to_string()));
            d.set("channel_id", Val::Str(channel.to_string()));
            d.set("self_mute", Val::Bool(account.mute));
            d.set("self_deaf", Val::Bool(account.deaf));
            (free.then_some(d), c.name.clone())
        };
        match d {
            Some(d) => host.emit_send(VOICE_STATE_UPDATE, d),
            None => {
                let text = host.t("wait_for_slot-taken", &[("channel", &name)]);
                say(host, ToastKind::Critical, text);
            }
        }
    }

    /// The account's waits: the channel's id and a line about it.
    fn lines(&self, host: &dyn Host) -> Vec<(u64, String)> {
        let me = host.self_id().unwrap_or(0);
        let now = now_ms();
        let st = self.slots.lock();
        let Some(account) = st.accounts.get(&me) else {
            return Vec::new();
        };
        let line = |w: &Wait| {
            let mut parts = vec![w.name.clone()];
            if let Some(c) = account.channels.get(&w.channel) {
                parts.extend(account.servers.get(&c.guild).cloned());
                let (n, max) = (account.people(w.channel).to_string(), c.limit.to_string());
                parts.push(host.t("wait_for_slot-count", &[("count", &n), ("limit", &max)]));
            }
            if let Some(until) = w.until {
                let minutes = until.saturating_sub(now).div_ceil(60_000).to_string();
                parts.push(host.t("wait_for_slot-left", &[("minutes", &minutes)]));
            }
            (w.channel, parts.join(" · "))
        };
        account.waits.iter().map(line).collect()
    }

    fn show_list(&self, host: &mut dyn Host) {
        let lines = self.lines(host);
        let title = host.t("wait_for_slot-title", &[]);
        let key = if lines.is_empty() {
            "wait_for_slot-none"
        } else {
            "wait_for_slot-hint"
        };
        let mut m = Modal::new(LIST, title.clone()).with(ModalItem::Muted(host.t(key, &[])));
        for (channel, label) in &lines {
            m = m.with(ModalItem::Entry {
                action: format!("stop:{channel}"),
                label: label.clone(),
                color: None,
                icon: None,
                selected: false,
            });
        }
        if lines.len() > 1 {
            let all = host.t("wait_for_slot-stop-all", &[]);
            m = m.button(ModalButton::new("stop-all", all).keep_open());
        }
        m = m.button(ModalButton::new(
            "close",
            host.t("wait_for_slot-close", &[]),
        ));
        if host.open_modal(m).is_err() {
            let text = self.text_list(host);
            host.notify(&title, &text);
        }
    }

    fn text_list(&self, host: &dyn Host) -> String {
        let lines = self.lines(host);
        if lines.is_empty() {
            return host.t("wait_for_slot-none", &[]);
        }
        let lines: Vec<String> = lines.into_iter().map(|(_, line)| line).collect();
        lines.join("\n")
    }

    fn on_command(&self, host: &mut dyn Host, inv: &Invocation) -> String {
        let action = inv.get("action").unwrap_or("list").to_lowercase();
        if action == "list" {
            return self.text_list(host);
        }
        if action != "wait" && action != "stop" {
            return host.t("wait_for_slot-bad-action", &[]);
        }
        let Some(channel) = inv.get("channel").and_then(snowflake_arg) else {
            return host.t("wait_for_slot-need-channel", &[]);
        };
        if action == "wait" {
            return self.wait(host, channel).unwrap_or_else(|e| e);
        }
        match self.stop(host, channel) {
            Some(name) => host.t("wait_for_slot-stopped", &[("channel", &name)]),
            None => host.t("wait_for_slot-not-waiting", &[]),
        }
    }

    fn stop_and_say(&self, host: &mut dyn Host, channel: u64) {
        if let Some(name) = self.stop(host, channel) {
            let text = host.t("wait_for_slot-stopped", &[("channel", &name)]);
            say(host, ToastKind::Success, text);
        }
    }

    fn on_ui(&self, host: &mut dyn Host, event: UiEvent<'_>) {
        match event {
            UiEvent::ChannelMenuAction {
                entry, channel_id, ..
            } => match entry {
                MENU_WAIT => {
                    let (kind, text) = match self.wait(host, channel_id) {
                        Ok(text) => (ToastKind::Wait, text),
                        Err(text) => (ToastKind::Critical, text),
                    };
                    say(host, kind, text);
                }
                MENU_STOP => self.stop_and_say(host, channel_id),
                MENU_LIST => self.show_list(host),
                _ => {}
            },
            UiEvent::ModalAction {
                modal: LIST,
                action,
            } => {
                if let Some(channel) = channel_after(action, "stop:") {
                    self.stop(host, channel);
                    self.show_list(host);
                } else if action == "stop-all" {
                    for (channel, _) in self.lines(host) {
                        self.stop(host, channel);
                    }
                    self.show_list(host);
                }
            }
            UiEvent::ModalAction { modal, action } => {
                let Some(channel) = channel_after(modal, CARD) else {
                    return;
                };
                match action {
                    "join" => self.join(host, channel),
                    "stop" => self.stop_and_say(host, channel),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// What the client sends: who started (a new one forgets the waits), and your microphone.
    fn on_send(&self, host: &mut dyn Host, op: i64, payload: &Val) {
        let Some(me) = host.self_id() else { return };
        let Some(d) = payload.get("d").filter(|d| matches!(d, Val::Map(_))) else {
            return;
        };
        if op == VOICE_STATE_UPDATE {
            let flag = |key: &str| d.get(key).and_then(Val::as_bool) == Some(true);
            let mut st = self.slots.lock();
            let account = st.accounts.entry(me).or_default();
            (account.mute, account.deaf) = (flag("self_mute"), flag("self_deaf"));
            return;
        }
        let launch = d.str_at(&["properties", "client_launch_id"]);
        let forgotten = {
            let mut st = self.slots.lock();
            let account = st.accounts.entry(me).or_default();
            let launch = launch.map(str::to_string);
            let anew = account.launch.is_some() && account.launch != launch;
            account.launch = launch;
            if anew {
                std::mem::take(&mut account.waits)
            } else {
                Vec::new()
            }
        };
        for wait in &forgotten {
            host.cancel_schedule(&timer(me, wait.channel));
            host.close_modal(&card(wait.channel));
        }
        if !forgotten.is_empty() {
            self.changed();
        }
    }
}

impl Default for WaitForSlot {
    fn default() -> Self {
        Self::new()
    }
}

fn wanted(name: &str) -> bool {
    is_one_of(name, VoiceStates::EVENTS) || is_one_of(name, CHANNEL_EVENTS)
}

impl Plugin for WaitForSlot {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants_gateway(&self) -> bool {
        true
    }

    fn wants(&self, event: &EventKind) -> bool {
        match event {
            EventKind::Dispatch { name } => wanted(name) || *name == TIMER_EVENT,
            EventKind::Send { op } => matches!(*op, IDENTIFY | VOICE_STATE_UPDATE),
            EventKind::RestRequest { method, route } => is_interaction(method, route),
            EventKind::Ui { name } => matches!(*name, "channel_menu_action" | "modal_action"),
            _ => false,
        }
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        match event {
            Event::Dispatch {
                name: TIMER_EVENT,
                payload,
                ..
            } => {
                let tag = payload.str_at(&["d", "tag"]);
                let me = tag
                    .and_then(|t| t.strip_prefix(TIMER)?.split_once(':'))
                    .and_then(|(me, _)| me.parse().ok());
                if let Some(me) = me {
                    self.look(host, me);
                }
            }
            Event::Dispatch { name, payload, .. } if wanted(name) => {
                let me = host.self_id().unwrap_or(0);
                {
                    let mut st = self.slots.lock();
                    let account = st.accounts.entry(me).or_default();
                    account.observe(name, dispatch_data(payload));
                }
                self.look(host, me);
            }
            Event::Send { op, payload } => self.on_send(host, op, payload),
            Event::RestRequest {
                method,
                route,
                body: Some(body),
            } if is_interaction(method, route) => {
                if let Some(inv) = invocation(body)
                    && inv.sub == COMMAND
                {
                    let answer = self.on_command(host, &inv);
                    *self.kept.lock() = Some(answer);
                }
            }
            Event::Ui(event) => self.on_ui(host, event),
            _ => {}
        }
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests;
