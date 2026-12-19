//! Translate: translate messages with Google Translate (Vencord: Translate), data part.
//!
//! Ported from Vencord `src/plugins/translate/` (GPL-3.0-or-later, Copyright (c) 2023 Vendicated
//! and contributors; authors Ven, AshtonMemer, koish1). Vencord translates a message you pick
//! (context menu, hover button; the result shows under the message as "Translated from …") and,
//! with `autoTranslate`, every message you send. The language pairs are `receivedInput` /
//! `receivedOutput` (default `auto` → `en`) and `sentInput` / `sentOutput` (`auto` → `en`).
//!
//! Here, through `Host::fetch_with` to Google's endpoint that Vencord uses
//! (`translate-pa.googleapis.com`, with Vencord's public key):
//!
//! - `autoTranslate` (or `/phoecord autotranslate`, which flips it and keeps the choice in the
//!   plugin's kv store) rewrites the `content` of `POST /channels/{id}/messages` with the sent
//!   pair; when translating fails the message goes out as written and a notification says why;
//! - `/phoecord translate text:<text>` or `message:<id or link>` shows the translation (received
//!   pair, or `to` / `from`) with "Translated from …", as a message only you see.
//!
//! Not ported: DeepL and Kagi (`service`). DeepL needs an `Authorization` header and Kagi a
//! `Cookie`, and `Host::fetch_with` refuses both; with those services set the plugin uses Google,
//! as Vencord does when the DeepL key is missing.
//!
//! The message menu has Vencord's "Translate": it translates that one message (received pair).
//!
//! # For a UI (task 2.4.9)
//!
//! [`Translations`] says what goes under a message: [`Translations::get`] by message id gives a
//! [`MessageTranslation`] for one translated from the menu or by `/phoecord translate message:`,
//! while it is being translated or after it failed, and for one of your own that
//! `autoTranslate` sent (its text is the translation already). [`Translations::dismiss`] is
//! Vencord's "Dismiss". An edit that changes the text drops the entry. The built-in plugin fills
//! [`shared_translations`], only while it is on; at most 2000 messages are kept. While rows show
//! translations in this process ([`Translations::show_in_rows`]) the menu entry adds nothing to
//! the chat; otherwise its answer is shown as a message only you see.
//!
//! A button translates a message by delivering this plugin's `translate` menu action for it
//! (`UiEvent::MenuAction`). There is no chat bar button (removed 2026-12-13, owner's ruling): the
//! channel menu's `auto_translate` (`UiEvent::ChannelMenuAction`) flips auto-translate.
//!
//! # The window (task 2.4.10)
//!
//! The channel menu's "Translate Settings" opens Vencord's window as a modal (where the host
//! draws modals): whether auto-translate is on, with a button to flip it, and the four languages
//! as fields. A field left empty keeps its language; a typed one (a code like `de` or a name like
//! `German`) is kept in the plugin's kv store as `lang.<setting>` and wins over the setting, as
//! `autoTranslate`'s kv entry does. An unknown language is told in a notification and not kept.
//!
//! Not ported: translating only the selected text.

use crate::commands::{
    Invocation, Kept, Subcommand, invocation, is_interaction, kept_answer, local_message,
    message_ref, snowflake_arg,
};
use crate::music_rich_presence::encode_component;
use crate::state::{Bounded, dispatch_data};
use phoecord_core::plugin::HostResponse;
use phoecord_core::route::message_route_channel;
use phoecord_core::{
    ButtonTone, Event, EventKind, Host, Manifest, MenuEntry, MenuKind, Modal, ModalButton,
    ModalItem, Plugin, UiEvent, Val, Verdict,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

const PLUGIN_ID: &str = "translate";
const HOST: &str = "translate-pa.googleapis.com";
/// Vencord's "some google API key".
const GOOGLE_KEY: &str = "AIzaSyDLEeFI5OtFBwYBIoK_jj5m32rZK5CkCXA";
const KV_AUTO: &str = "autoTranslate";
const MENU_TRANSLATE: &str = "translate";
/// The channel menu's "Auto-translate my messages", which flips `autoTranslate` (as
/// `/phoecord autotranslate` does).
pub const MENU_AUTO_TRANSLATE: &str = "auto_translate";
/// The channel menu entry that opens the window (2.4.10).
pub const MENU_WINDOW: &str = "translate_window";
/// The window's modal id and its buttons.
const WINDOW: &str = "settings";
const WINDOW_SAVE: &str = "save";
const WINDOW_AUTO: &str = "auto";
const WINDOW_CLOSE: &str = "close";
/// The language settings the window edits: (setting, default, label key).
const LANGUAGES: [(&str, &str, &str); 4] = [
    ("receivedInput", "auto", "setting-received-input"),
    ("receivedOutput", "en", "setting-received-output"),
    ("sentInput", "auto", "setting-sent-input"),
    ("sentOutput", "en", "setting-sent-output"),
];
const MESSAGES: usize = 2_000;
/// Auto-translated sends whose message id has not come back yet.
const PENDING: usize = 64;
/// Messages whose channel is kept, for a row's "Translate" button (2.4.9): a few screens of
/// history in every channel visited.
const CHANNELS: usize = 20_000;
/// Messages whose text is kept, so Translate can skip the REST round trip on a click.
const CONTENTS: usize = 4_000;
/// How many users' nicks are kept for resolving mentions.
const USERS: usize = 20_000;

/// What goes under a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MessageTranslation {
    /// Asked for, not answered yet.
    Translating,
    Translated {
        text: String,
        /// The language's English name, or its code when the table has none.
        source_language: String,
    },
    /// Your own message, translated before it was sent: its text is the translation.
    Sent {
        /// What you wrote.
        original: String,
        source_language: String,
    },
    /// `error` is the service's or the network's, or why there was nothing to translate.
    Failed { error: String },
}

struct Entry {
    /// The message text this is about; `None` when it could not be read.
    about: Option<String>,
    shown: MessageTranslation,
}

#[derive(Clone)]
struct Pending {
    channel: u64,
    /// The text as sent, and what you wrote.
    sent: String,
    original: String,
    source_language: String,
}

struct Messages {
    entries: Bounded<u64, Entry>,
    /// By the nonce of the send.
    pending: Bounded<u64, Pending>,
    /// The channel of each message seen, by its id.
    channels: Bounded<u64, u64>,
    /// The text of each message seen (created, edited, or in history), by its id: what
    /// Translate translates without asking the REST API for the message again.
    contents: Bounded<u64, String>,
    /// Each user seen in a message's mentions or author, by id: the nick that replaces a
    /// `<@id>` mention in the translated text.
    users: Bounded<u64, String>,
}

/// The translations by message id: the model a UI reads.
pub struct Translations {
    messages: Mutex<Messages>,
    /// How many UIs (in-process or subscribed loaders over IPC) show them under the messages.
    in_rows: AtomicUsize,
    generation: Mutex<u64>,
    changed: Condvar,
}

impl Default for Translations {
    fn default() -> Self {
        Translations {
            messages: Mutex::new(Messages {
                entries: Bounded::new(MESSAGES),
                pending: Bounded::new(PENDING),
                channels: Bounded::new(CHANNELS),
                contents: Bounded::new(CONTENTS),
                users: Bounded::new(USERS),
            }),
            in_rows: AtomicUsize::new(0),
            generation: Mutex::new(0),
            changed: Condvar::new(),
        }
    }
}

impl Translations {
    fn lock(&self) -> MutexGuard<'_, Messages> {
        self.messages.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self, message: u64) -> Option<MessageTranslation> {
        self.lock().entries.get(&message).map(|e| e.shown.clone())
    }

    /// The messages with something under them, in no particular order.
    pub fn ids(&self) -> Vec<u64> {
        self.lock().entries.keys().copied().collect()
    }

    /// The channel of a message the client was sent (created, edited, or in a page of
    /// history), while it is among the last [`CHANNELS`] seen: what a row's "Translate" button
    /// needs to deliver the menu entry's click.
    pub fn channel_of(&self, message: u64) -> Option<u64> {
        self.lock().channels.get(&message).copied()
    }

    /// The text of `message`, when it is among the last [`CONTENTS`] seen.
    pub fn content_of(&self, message: u64) -> Option<String> {
        self.lock().contents.get(&message).cloned()
    }

    /// Keeps the text of `message` for a later click without a REST round trip.
    fn remember_content(&self, message: u64, content: &str) {
        self.lock().contents.insert(message, content.to_string());
    }

    /// Notes the channel and text of `message`, and the names of its mentions.
    fn seen(&self, message: &Val) {
        if let (Some(id), Some(channel)) = (message.id_at(&["id"]), message.id_at(&["channel_id"]))
        {
            let content = message_content(message);
            let changed = {
                let mut messages = self.lock();
                if let Some(text) = content {
                    messages.contents.insert(id, text);
                }
                for user in message
                    .get("mentions")
                    .map(Val::as_list)
                    .unwrap_or_default()
                {
                    remember_user(&mut messages.users, user);
                }
                if let Some(author) = message.get("author") {
                    remember_user(&mut messages.users, author);
                }
                if messages.channels.get(&id) == Some(&channel) {
                    false
                } else {
                    messages.channels.insert(id, channel);
                    true
                }
            };
            if changed {
                self.bump();
            }
        }
    }

    /// `text` with each known `<@id>` / `<@!id>` mention replaced by `@nick`. Unknown
    /// mentions stay as they are.
    fn display_text(&self, text: &str) -> String {
        let messages = self.lock();
        resolve_mentions(text, |id| messages.users.get(&id).cloned())
    }

    /// Takes what is under `message` away.
    pub fn dismiss(&self, message: u64) {
        let removed = self.lock().entries.remove(&message).is_some();
        if removed {
            self.bump();
        }
    }

    /// Says that a UI (in this process, or a loader subscribed over IPC) now shows these under
    /// the messages.
    pub fn show_in_rows(&self) {
        self.in_rows.fetch_add(1, Ordering::AcqRel);
    }

    /// A subscribed UI that showed the translations is gone.
    pub fn rows_gone(&self) {
        let mut now = self.in_rows.load(Ordering::Acquire);
        while now > 0 {
            match self.in_rows.compare_exchange_weak(
                now,
                now - 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(seen) => now = seen,
            }
        }
    }

    fn in_rows(&self) -> bool {
        self.in_rows.load(Ordering::Acquire) > 0
    }

    fn bump(&self) {
        *self.generation.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.changed.notify_all();
    }

    /// How many changes there were so far.
    pub fn generation(&self) -> u64 {
        *self.generation.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Waits up to `limit` for a change after generation `seen`; returns the generation then.
    pub fn wait_changed(&self, seen: u64, limit: Duration) -> u64 {
        let guard = self.generation.lock().unwrap_or_else(|e| e.into_inner());
        let (guard, _) = self
            .changed
            .wait_timeout_while(guard, limit, |g| *g == seen)
            .unwrap_or_else(|e| e.into_inner());
        *guard
    }

    /// Snapshot of all current translations, for syncing to a subscribed loader.
    pub fn all(&self) -> Vec<(u64, MessageTranslation)> {
        self.lock()
            .entries
            .iter()
            .map(|(id, e)| (*id, e.shown.clone()))
            .collect()
    }

    /// Snapshot of all known message channel IDs, for syncing to a subscribed loader.
    pub fn all_channels(&self) -> Vec<(u64, u64)> {
        self.lock()
            .channels
            .iter()
            .map(|(id, ch)| (*id, *ch))
            .collect()
    }

    /// Inserts or replaces a translation pushed from the proxy.
    pub fn put(&self, message: u64, shown: MessageTranslation) {
        self.set(message, None, shown);
    }

    /// Records a message's channel ID pushed from the proxy.
    pub fn put_channel(&self, message: u64, channel: u64) {
        let mut messages = self.lock();
        if messages.channels.get(&message) != Some(&channel) {
            messages.channels.insert(message, channel);
        }
    }

    /// Clears all translations pushed from the proxy (before a `reset` snapshot).
    pub fn clear(&self) {
        let mut messages = self.lock();
        if !messages.entries.is_empty() {
            messages.entries.clear();
            drop(messages);
            self.bump();
        }
    }

    fn set(&self, message: u64, about: Option<&str>, shown: MessageTranslation) {
        let about = about.map(str::to_string);
        self.lock().entries.insert(message, Entry { about, shown });
        self.bump();
    }

    fn sending(&self, nonce: u64, pending: Pending) {
        self.lock().pending.insert(nonce, pending);
    }

    /// A message the server named: one of yours that was auto-translated gets its entry.
    fn named(&self, message: &Val) {
        let (Some(nonce), Some(id)) = (message.id_at(&["nonce"]), message.id_at(&["id"])) else {
            return;
        };
        let inserted = {
            let mut messages = self.lock();
            let ours = messages.pending.get(&nonce).is_some_and(|p| {
                message.id_at(&["channel_id"]) == Some(p.channel)
                    && message.str_at(&["content"]) == Some(&p.sent)
            });
            if ours && let Some(p) = messages.pending.remove(&nonce) {
                let shown = MessageTranslation::Sent {
                    original: p.original,
                    source_language: p.source_language,
                };
                let about = Some(p.sent);
                messages.entries.insert(id, Entry { about, shown });
                true
            } else {
                false
            }
        };
        if inserted {
            self.bump();
        }
    }

    /// An update: a changed text makes what is under the message wrong. One without text (an
    /// embed update) changes nothing.
    fn updated(&self, message: &Val) {
        let (Some(id), Some(now)) = (message.id_at(&["id"]), message_content(message)) else {
            return;
        };
        self.lock().contents.insert(id, now.clone());
        let removed = {
            let mut messages = self.lock();
            let stale = messages
                .entries
                .get(&id)
                .is_some_and(|e| e.about.as_deref() != Some(&now));
            if stale {
                messages.entries.remove(&id).is_some()
            } else {
                false
            }
        };
        if removed {
            self.bump();
        }
    }
}

/// The translations of the built-in plugin, which a UI hook in the same process reads.
pub fn shared_translations() -> Arc<Translations> {
    static SHARED: OnceLock<Arc<Translations>> = OnceLock::new();
    SHARED.get_or_init(Arc::default).clone()
}

pub struct Translate {
    manifest: Manifest,
    kept: Kept,
    translations: Arc<Translations>,
    /// What the user typed in the open window's fields, until its button says what to do.
    typed: Mutex<Vec<(String, String)>>,
}

impl Translate {
    pub fn new() -> Translate {
        Translate::with_model(Arc::default())
    }

    /// The plugin, keeping what goes under messages in `translations`.
    pub fn with_model(translations: Arc<Translations>) -> Translate {
        Translate {
            manifest: {
                let mut m = Manifest::new(
                    PLUGIN_ID,
                    "Translate",
                    env!("CARGO_PKG_VERSION"),
                    "Translate messages, and optionally everything you send",
                );
                m.authors = vec!["Cheterin Group".into()];
                m.vencord = Some("Translate".into());
                m.fetch = vec![HOST.into()];
                m.menu = vec![
                    MenuEntry::new(MENU_TRANSLATE, "menu-translate").with_icon("Language"),
                    MenuEntry::new(MENU_AUTO_TRANSLATE, "menu-auto-translate")
                        .with_icon("Language")
                        .in_menu(MenuKind::Channel),
                    MenuEntry::new(MENU_WINDOW, "menu-translate-window")
                        .with_icon("Language")
                        .in_menu(MenuKind::Channel),
                ];
                m
            },
            kept: Kept::default(),
            translations,
            typed: Mutex::new(Vec::new()),
        }
    }

    /// `/phoecord translate` and `/phoecord autotranslate`.
    pub fn commands(&self) -> Vec<Box<dyn Subcommand>> {
        vec![
            kept_answer(
                PLUGIN_ID,
                "translate",
                "Translate a text or a message",
                &self.kept,
            )
            .option("text", "Text to translate", false)
            .option("message", "Message id or link to translate", false)
            .option(
                "to",
                "Language to translate to (default: receivedOutput)",
                false,
            )
            .option(
                "from",
                "Language to translate from (default: receivedInput)",
                false,
            )
            .boxed(),
            kept_answer(
                PLUGIN_ID,
                "autotranslate",
                "Translate your messages before sending: on or off",
                &self.kept,
            )
            .boxed(),
        ]
    }
}

impl Default for Translate {
    fn default() -> Self {
        Self::new()
    }
}

/// A translation: Vencord's `TranslationValue`.
#[derive(Debug, PartialEq)]
pub struct Translation {
    pub source_language: String,
    pub text: String,
}

/// A language setting: the window's choice (kv `lang.<key>`), else the setting, else `default`.
fn setting(host: &dyn Host, key: &str, default: &str) -> String {
    host.kv_get(&format!("lang.{key}"))
        .and_then(|v| v.as_str().map(str::to_string))
        .filter(|s| !s.is_empty())
        .or_else(|| {
            host.setting(key)
                .and_then(|v| v.as_str().map(str::to_string))
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

/// Vencord's `googleTranslate`.
pub fn google(
    host: &mut dyn Host,
    text: &str,
    from: &str,
    to: &str,
) -> Result<Translation, String> {
    let url = format!(
        "https://{HOST}/v1/translate?params.client=gtx&dataTypes=TRANSLATION&key={GOOGLE_KEY}\
         &query.sourceLanguage={}&query.targetLanguage={}&query.text={}",
        encode_component(from),
        encode_component(to),
        encode_component(text)
    );
    match host.fetch_with("GET", &url, &[], None)? {
        HostResponse {
            status: 200..=299,
            body: Some(b),
            ..
        } => {
            let code = b.str_at(&["sourceLanguage"]).unwrap_or("").to_string();
            let text = b
                .str_at(&["translation"])
                .ok_or("no translation in the answer")?
                .to_string();
            let name = language_name(&code).map_or(code, str::to_string);
            Ok(Translation {
                source_language: name,
                text,
            })
        }
        HostResponse { status, .. } => Err(format!("HTTP {status} ({from} -> {to})")),
    }
}

fn language_name(code: &str) -> Option<&'static str> {
    GOOGLE_LANGUAGES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, n)| *n)
}

/// A language as the user typed it: a code or a name ("German"), as Google's code.
fn language_code(typed: &str) -> Option<&'static str> {
    let t = typed.trim();
    GOOGLE_LANGUAGES
        .iter()
        .find(|(c, n)| c.eq_ignore_ascii_case(t) || n.eq_ignore_ascii_case(t))
        .map(|(c, _)| *c)
}

/// Whether sent messages are translated: the command's choice, else the setting.
fn auto_on(host: &dyn Host) -> bool {
    host.kv_get(KV_AUTO)
        .and_then(|v| v.as_bool())
        .or_else(|| host.setting(KV_AUTO).and_then(|v| v.as_bool()))
        .unwrap_or(false)
}

/// Vencord's `getMessageContent`: the content, else a forwarded message's, else an AutoMod
/// alert's text.
fn message_content(m: &Val) -> Option<String> {
    let non_empty = |s: Option<&str>| s.filter(|s| !s.is_empty()).map(str::to_string);
    non_empty(m.str_at(&["content"]))
        .or_else(|| {
            m.get("message_snapshots")
                .and_then(|s| s.as_list().first())
                .and_then(|s| non_empty(s.str_at(&["message", "content"])))
        })
        .or_else(|| {
            m.get("embeds")
                .map(Val::as_list)
                .unwrap_or_default()
                .iter()
                .find(|e| e.str_at(&["type"]) == Some("auto_moderation_message"))
                .and_then(|e| non_empty(e.str_at(&["description"])))
        })
}

/// The name to show for a user object: global name, else username.
fn mention_name(user: &Val) -> Option<String> {
    user.str_at(&["global_name"])
        .filter(|s| !s.is_empty())
        .or_else(|| user.str_at(&["username"]).filter(|s| !s.is_empty()))
        .map(str::to_string)
}

/// Keeps a user's name for later mention resolution.
fn remember_user(users: &mut Bounded<u64, String>, user: &Val) {
    if let (Some(id), Some(name)) = (user.id_at(&["id"]), mention_name(user)) {
        users.insert(id, name);
    }
}

/// Replaces each known `<@id>` or `<@!id>` mention in `text` with `@name`. Unknown mentions
/// stay as they are.
fn resolve_mentions(text: &str, lookup: impl Fn(u64) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("<@") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let digits = after.strip_prefix('!').unwrap_or(after);
        let len = digits.bytes().take_while(u8::is_ascii_digit).count();
        if len > 0 && digits[len..].starts_with('>') {
            let token = &rest[at..rest.len() - digits.len() + len + 1];
            let id = digits[..len].parse::<u64>().ok();
            match id.and_then(&lookup) {
                Some(name) => {
                    out.push('@');
                    out.push_str(&name);
                }
                None => out.push_str(token),
            }
            rest = &digits[len + 1..];
            continue;
        }
        out.push('<');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

/// The command's answer: the translation with "Translated from …", or why there is none.
fn answer(host: &dyn Host, result: Result<Translation, String>) -> String {
    match result {
        Ok(tr) => host.t(
            "translate-result",
            &[("text", &tr.text), ("language", &tr.source_language)],
        ),
        Err(e) => host.t("translate-failed", &[("error", &e)]),
    }
}

/// A page of a channel's messages.
fn is_history(method: &str, route: &str) -> bool {
    let seg: Vec<&str> = route.trim_matches('/').split('/').collect();
    method == "GET" && matches!(seg.as_slice(), ["channels", _, "messages"])
}

fn is_send(method: &str, route: &str) -> bool {
    let seg: Vec<&str> = route.trim_matches('/').split('/').collect();
    method == "POST" && matches!(seg.as_slice(), ["channels", _, "messages"])
}

impl Translate {
    /// Flips `autoTranslate` (kept in the kv store); the new value.
    fn flip_auto(&self, host: &mut dyn Host) -> bool {
        let on = !auto_on(host);
        host.kv_set(KV_AUTO, Val::Bool(on));
        on
    }

    /// The window: auto-translate's state and the four languages ([`MENU_WINDOW`]).
    fn window(&self, host: &mut dyn Host) {
        self.typed_now().clear();
        let auto = if auto_on(host) {
            "window-auto-on"
        } else {
            "window-auto-off"
        };
        let mut modal = Modal::new(WINDOW, host.t("window-title", &[]))
            .text(host.t(auto, &[]))
            .with(ModalItem::Muted(host.t("window-hint", &[])));
        for (key, default, label) in LANGUAGES {
            let now = setting(host, key, default);
            let name = language_name(&now).unwrap_or(&now).to_string();
            let label = format!("{} ({name})", host.t(label, &[]));
            modal = modal.field(key, label);
        }
        let modal = modal
            .button(
                ModalButton::new(WINDOW_SAVE, host.t("window-save", &[])).tone(ButtonTone::Primary),
            )
            .button(ModalButton::new(
                WINDOW_AUTO,
                host.t("menu-auto-translate", &[]),
            ))
            .button(ModalButton::new(WINDOW_CLOSE, host.t("window-close", &[])));
        if let Err(e) = host.open_modal(modal) {
            host.log(&format!("translate: no window ({e})"));
            let body = host.t("window-not-here", &[]);
            host.notify("Translate", &body);
        }
    }

    fn typed_now(&self) -> MutexGuard<'_, Vec<(String, String)>> {
        self.typed.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The window's "Save": keeps each typed language, tells the unknown ones.
    fn save(&self, host: &mut dyn Host) {
        let typed = std::mem::take(&mut *self.typed_now());
        for (field, value) in typed {
            if !LANGUAGES.iter().any(|(key, ..)| *key == field) {
                continue;
            }
            match language_code(&value) {
                // Only the source may be "detect".
                Some(code) if code != "auto" || field.ends_with("Input") => {
                    host.kv_set(&format!("lang.{field}"), Val::Str(code.into()));
                }
                _ => {
                    let body = host.t("translate-bad-language", &[("language", value.trim())]);
                    host.notify("Translate", &body);
                }
            }
        }
    }

    fn run(&self, host: &mut dyn Host, inv: &Invocation) -> String {
        if inv.sub == "autotranslate" {
            let on = self.flip_auto(host);
            return host.t(
                if on {
                    "translate-auto-on"
                } else {
                    "translate-auto-off"
                },
                &[],
            );
        }
        let pair = |key: &str, default: &str, typed: Option<&str>| match typed {
            Some(t) => language_code(t)
                .map(str::to_string)
                .ok_or_else(|| t.to_string()),
            None => Ok(setting(host, key, default)),
        };
        let (from, to) = match (
            pair("receivedInput", "auto", inv.get("from")),
            pair("receivedOutput", "en", inv.get("to")),
        ) {
            (Ok(f), Ok(t)) => (f, t),
            (Err(bad), _) | (_, Err(bad)) => {
                return host.t("translate-bad-language", &[("language", &bad)]);
            }
        };
        let result = match (inv.get("text"), inv.get("message")) {
            (Some(text), _) => google(host, text, &from, &to),
            (None, Some(m)) => {
                let Some((linked, id)) = message_ref(m) else {
                    return host.t("translate-bad-message", &[]);
                };
                let channel = inv
                    .get("channel")
                    .and_then(snowflake_arg)
                    .or(linked)
                    .or(inv.channel_id);
                let Some(channel) = channel else {
                    return host.t("translate-bad-message", &[]);
                };
                match self.translate_message(host, channel, id, &from, &to) {
                    Some(result) => result,
                    None => return host.t("translate-no-text", &[]),
                }
            }
            (None, None) => return host.t("translate-need-text", &[]),
        };
        answer(host, result)
    }

    /// Translates message `id` of `channel` and keeps what goes under it. `None` when it has no
    /// text that can be read.
    fn translate_message(
        &self,
        host: &mut dyn Host,
        channel: u64,
        id: u64,
        from: &str,
        to: &str,
    ) -> Option<Result<Translation, String>> {
        let channel = if channel != 0 {
            channel
        } else {
            self.translations.channel_of(id).unwrap_or(0)
        };
        self.translations
            .set(id, None, MessageTranslation::Translating);
        let raw = match self.translations.content_of(id) {
            Some(text) => text,
            None => {
                let page = host.rest(
                    "GET",
                    &format!("/channels/{channel}/messages?limit=1&around={id}"),
                    None,
                );
                let found = match page {
                    Ok(HostResponse {
                        status: 200..=299,
                        body: Some(b),
                        ..
                    }) => b
                        .as_list()
                        .iter()
                        .find(|m| m.id_at(&["id"]) == Some(id))
                        .and_then(message_content),
                    _ => None,
                };
                let Some(text) = found else {
                    let error = host.t("translate-no-text", &[]);
                    let failed = MessageTranslation::Failed { error };
                    self.translations.set(id, None, failed);
                    return None;
                };
                self.translations.remember_content(id, &text);
                text
            }
        };
        let text = self.translations.display_text(&raw);
        let result = google(host, &text, from, to);
        let shown = match &result {
            Ok(tr) => MessageTranslation::Translated {
                text: tr.text.clone(),
                source_language: tr.source_language.clone(),
            },
            Err(error) => MessageTranslation::Failed {
                error: error.clone(),
            },
        };
        self.translations.set(id, Some(&raw), shown);
        Some(result)
    }

    /// The menu's "Translate". Without rows that show it, the answer goes into the chat.
    fn clicked(&self, host: &mut dyn Host, channel: u64, id: u64) {
        let (from, to) = (
            setting(host, "receivedInput", "auto"),
            setting(host, "receivedOutput", "en"),
        );
        let result = self.translate_message(host, channel, id, &from, &to);
        if self.translations.in_rows() {
            return;
        }
        let text = match result {
            Some(result) => answer(host, result),
            None => host.t("translate-no-text", &[]),
        };
        host.emit_dispatch(local_message(channel, &text));
    }

    /// `autoTranslate` on a message you send; whether it changed.
    fn outgoing(&self, host: &mut dyn Host, route: &str, body: &mut Val) -> bool {
        if !auto_on(host) {
            return false;
        }
        let Some(text) = body
            .str_at(&["content"])
            .filter(|t| !t.trim().is_empty())
            .map(str::to_string)
        else {
            return false;
        };
        let (from, to) = (
            setting(host, "sentInput", "auto"),
            setting(host, "sentOutput", "en"),
        );
        match google(host, &text, &from, &to) {
            Ok(tr) => {
                if let (Some(nonce), Some(channel)) =
                    (body.id_at(&["nonce"]), message_route_channel(route))
                {
                    self.translations.sending(
                        nonce,
                        Pending {
                            channel,
                            sent: tr.text.clone(),
                            original: text,
                            source_language: tr.source_language,
                        },
                    );
                }
                let new = body.get("content").expect("checked").str_like(&tr.text);
                body.set("content", new);
                true
            }
            Err(e) => {
                let title = host.t("translate-auto-failed-title", &[]);
                host.notify(&title, &e);
                false
            }
        }
    }
}

impl Plugin for Translate {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        match event {
            EventKind::RestRequest { method, route } => {
                is_interaction(method, route) || is_send(method, route)
            }
            EventKind::RestResponse { method, route } => {
                is_send(method, route) || is_history(method, route)
            }
            EventKind::Dispatch { name } => {
                matches!(*name, "MESSAGE_CREATE" | "MESSAGE_UPDATE")
            }
            EventKind::Ui { name } => matches!(
                *name,
                "menu_action"
                    | "channel_menu_action"
                    | "modal_field"
                    | "modal_action"
                    | "modal_closed"
            ),
            _ => false,
        }
    }

    /// For the ids of auto-translated messages and edits of translated ones.
    fn wants_gateway(&self) -> bool {
        true
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        match event {
            Event::Ui(UiEvent::MenuAction {
                entry: MENU_TRANSLATE,
                channel_id,
                message_id,
            }) => self.clicked(host, channel_id, message_id),
            Event::Ui(UiEvent::ChannelMenuAction {
                entry: MENU_AUTO_TRANSLATE,
                ..
            }) => {
                self.flip_auto(host);
            }
            Event::Ui(UiEvent::ChannelMenuAction {
                entry: MENU_WINDOW, ..
            }) => self.window(host),
            Event::Ui(UiEvent::ModalField {
                modal: WINDOW,
                field,
                value,
            }) => self.typed_now().push((field.into(), value.into())),
            Event::Ui(UiEvent::ModalAction {
                modal: WINDOW,
                action,
            }) => match action {
                WINDOW_SAVE => self.save(host),
                WINDOW_AUTO => {
                    // The languages typed so far are kept too; the window reopens with both.
                    self.save(host);
                    self.flip_auto(host);
                    self.window(host);
                }
                _ => self.typed_now().clear(),
            },
            Event::Ui(UiEvent::ModalClosed { modal: WINDOW, .. }) => self.typed_now().clear(),
            Event::Dispatch { name, payload, .. } => match name {
                "MESSAGE_CREATE" => {
                    self.translations.seen(dispatch_data(payload));
                    self.translations.named(dispatch_data(payload))
                }
                "MESSAGE_UPDATE" => {
                    self.translations.seen(dispatch_data(payload));
                    self.translations.updated(dispatch_data(payload))
                }
                _ => {}
            },
            Event::RestResponse {
                method,
                route,
                status: 200..=299,
                body,
            } if is_send(method, route) => self.translations.named(body),
            Event::RestResponse {
                method,
                route,
                status: 200..=299,
                body,
            } if is_history(method, route) => {
                for message in body.as_list() {
                    self.translations.seen(message);
                }
            }
            Event::RestRequest {
                method,
                route,
                body: Some(body),
            } => {
                if is_send(method, route) {
                    if self.outgoing(host, route, body) {
                        return Verdict::Changed;
                    }
                } else if is_interaction(method, route)
                    && let Some(inv) = invocation(body)
                    && (inv.sub == "translate" || inv.sub == "autotranslate")
                {
                    let answer = self.run(host, &inv);
                    *self.kept.lock() = Some(answer);
                }
            }
            _ => {}
        }
        Verdict::Pass
    }
}

/// Google Translate's language codes and names (Vencord's `GoogleLanguages`, from
/// `src/plugins/translate/languages.ts`).
pub const GOOGLE_LANGUAGES: &[(&str, &str)] = &[
    ("auto", "Detect language"),
    ("af", "Afrikaans"),
    ("sq", "Albanian"),
    ("am", "Amharic"),
    ("ar", "Arabic"),
    ("hy", "Armenian"),
    ("as", "Assamese"),
    ("ay", "Aymara"),
    ("az", "Azerbaijani"),
    ("bm", "Bambara"),
    ("eu", "Basque"),
    ("be", "Belarusian"),
    ("bn", "Bengali"),
    ("bho", "Bhojpuri"),
    ("bs", "Bosnian"),
    ("bg", "Bulgarian"),
    ("ca", "Catalan"),
    ("ceb", "Cebuano"),
    ("ny", "Chichewa"),
    ("zh-CN", "Chinese (Simplified)"),
    ("zh-TW", "Chinese (Traditional)"),
    ("co", "Corsican"),
    ("hr", "Croatian"),
    ("cs", "Czech"),
    ("da", "Danish"),
    ("dv", "Dhivehi"),
    ("doi", "Dogri"),
    ("nl", "Dutch"),
    ("en", "English"),
    ("eo", "Esperanto"),
    ("et", "Estonian"),
    ("ee", "Ewe"),
    ("tl", "Filipino"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("fy", "Frisian"),
    ("gl", "Galician"),
    ("ka", "Georgian"),
    ("de", "German"),
    ("el", "Greek"),
    ("gn", "Guarani"),
    ("gu", "Gujarati"),
    ("ht", "Haitian Creole"),
    ("ha", "Hausa"),
    ("haw", "Hawaiian"),
    ("iw", "Hebrew"),
    ("hi", "Hindi"),
    ("hmn", "Hmong"),
    ("hu", "Hungarian"),
    ("is", "Icelandic"),
    ("ig", "Igbo"),
    ("ilo", "Ilocano"),
    ("id", "Indonesian"),
    ("ga", "Irish"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("jw", "Javanese"),
    ("kn", "Kannada"),
    ("kk", "Kazakh"),
    ("km", "Khmer"),
    ("rw", "Kinyarwanda"),
    ("gom", "Konkani"),
    ("ko", "Korean"),
    ("kri", "Krio"),
    ("ku", "Kurdish (Kurmanji)"),
    ("ckb", "Kurdish (Sorani)"),
    ("ky", "Kyrgyz"),
    ("lo", "Lao"),
    ("la", "Latin"),
    ("lv", "Latvian"),
    ("ln", "Lingala"),
    ("lt", "Lithuanian"),
    ("lg", "Luganda"),
    ("lb", "Luxembourgish"),
    ("mk", "Macedonian"),
    ("mai", "Maithili"),
    ("mg", "Malagasy"),
    ("ms", "Malay"),
    ("ml", "Malayalam"),
    ("mt", "Maltese"),
    ("mi", "Maori"),
    ("mr", "Marathi"),
    ("mni-Mtei", "Meiteilon (Manipuri)"),
    ("lus", "Mizo"),
    ("mn", "Mongolian"),
    ("my", "Myanmar (Burmese)"),
    ("ne", "Nepali"),
    ("no", "Norwegian"),
    ("or", "Odia (Oriya)"),
    ("om", "Oromo"),
    ("ps", "Pashto"),
    ("fa", "Persian"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("pa", "Punjabi"),
    ("qu", "Quechua"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("sm", "Samoan"),
    ("sa", "Sanskrit"),
    ("gd", "Scots Gaelic"),
    ("nso", "Sepedi"),
    ("sr", "Serbian"),
    ("st", "Sesotho"),
    ("sn", "Shona"),
    ("sd", "Sindhi"),
    ("si", "Sinhala"),
    ("sk", "Slovak"),
    ("sl", "Slovenian"),
    ("so", "Somali"),
    ("es", "Spanish"),
    ("su", "Sundanese"),
    ("sw", "Swahili"),
    ("sv", "Swedish"),
    ("tg", "Tajik"),
    ("ta", "Tamil"),
    ("tt", "Tatar"),
    ("te", "Telugu"),
    ("th", "Thai"),
    ("ti", "Tigrinya"),
    ("ts", "Tsonga"),
    ("tr", "Turkish"),
    ("tk", "Turkmen"),
    ("ak", "Twi"),
    ("uk", "Ukrainian"),
    ("ur", "Urdu"),
    ("ug", "Uyghur"),
    ("uz", "Uzbek"),
    ("vi", "Vietnamese"),
    ("cy", "Welsh"),
    ("xh", "Xhosa"),
    ("yi", "Yiddish"),
    ("yo", "Yoruba"),
    ("zu", "Zulu"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::Args;
    use crate::testutil::{Rec, j, tr};
    use std::sync::Arc;

    fn url(from: &str, to: &str, text: &str) -> String {
        format!(
            "https://{HOST}/v1/translate?params.client=gtx&dataTypes=TRANSLATION&key={GOOGLE_KEY}\
             &query.sourceLanguage={from}&query.targetLanguage={to}&query.text={text}"
        )
    }

    fn run(p: &Translate, h: &mut Rec, sub: &str, opts: &[(&str, &str)]) -> String {
        let options: Vec<String> = opts
            .iter()
            .map(|(k, v)| {
                format!(
                    r#"{{"type":3,"name":"{k}","value":{}}}"#,
                    serde_json::to_string(v).unwrap()
                )
            })
            .collect();
        let mut body = j(&format!(
            r#"{{"type":2,"channel_id":"9","data":{{"name":"phoecord","options":[{{"type":1,"name":"{sub}","options":[{}]}}]}}}}"#,
            options.join(",")
        ));
        p.on_event(
            h,
            Event::RestRequest {
                method: "POST",
                route: "/interactions",
                body: Some(&mut body),
            },
        );
        let cmds = p.commands();
        cmds.iter()
            .find(|c| c.name() == sub)
            .unwrap()
            .run(h, &Args { options: vec![] })
    }

    #[test]
    fn translates_a_text_and_names_the_source_language() {
        let p = Translate::new();
        let mut h = Rec::default().answer_fetch(
            "GET",
            &url("auto", "en", "Hallo%20Welt"),
            200,
            r#"{"translation":"Hello world","sourceLanguage":"de"}"#,
        );
        assert_eq!(
            run(&p, &mut h, "translate", &[("text", "Hallo Welt")]),
            "Hello world\n-# Translated from German"
        );
        assert!(h.fetch_calls[0].1.is_empty(), "no extra headers");
    }

    #[test]
    fn translates_a_message_by_link_with_typed_languages() {
        let p = Translate::new();
        let mut h = Rec::default()
            .answer(
                "GET",
                "/channels/8/messages?limit=1&around=5",
                200,
                r#"[{"id":"5","content":"","message_snapshots":[{"message":{"content":"Bonjour"}}]}]"#,
            )
            .answer_fetch(
                "GET",
                &url("fr", "ru", "Bonjour"),
                200,
                r#"{"translation":"Привет","sourceLanguage":"fr"}"#,
            );
        let out = run(
            &p,
            &mut h,
            "translate",
            &[
                ("message", "https://discord.com/channels/1/8/5"),
                ("to", "Russian"),
                ("from", "fr"),
            ],
        );
        assert_eq!(out, "Привет\n-# Translated from French");
        assert!(
            run(&p, &mut h, "translate", &[("text", "x"), ("to", "Elvish")]).contains("Elvish")
        );
        assert!(run(&p, &mut h, "translate", &[]).contains("Give"));
    }

    #[test]
    fn auto_translate_rewrites_sent_messages_and_the_command_flips_it() {
        let p = Translate::new();
        let mut h = Rec::default()
            .with("sentOutput", Val::Str("es".into()))
            .answer_fetch(
                "GET",
                &url("auto", "es", "hi"),
                200,
                r#"{"translation":"hola","sourceLanguage":"en"}"#,
            );
        let send = |p: &Translate, h: &mut Rec, text: &str| {
            let mut body = j(&format!(r#"{{"content":"{text}","nonce":"1"}}"#));
            let v = p.on_event(
                h,
                Event::RestRequest {
                    method: "POST",
                    route: "/channels/9/messages",
                    body: Some(&mut body),
                },
            );
            (v, body.str_at(&["content"]).unwrap().to_string())
        };
        assert_eq!(
            send(&p, &mut h, "hi"),
            (Verdict::Pass, "hi".into()),
            "off by default"
        );
        assert_eq!(
            run(&p, &mut h, "autotranslate", &[]),
            "Auto-translate is **on**: your messages are translated before they are sent."
        );
        assert_eq!(send(&p, &mut h, "hi"), (Verdict::Changed, "hola".into()));
        // A failure sends the message as written and says why.
        assert_eq!(send(&p, &mut h, "other"), (Verdict::Pass, "other".into()));
        assert_eq!(h.notes.len(), 1);
        assert!(run(&p, &mut h, "autotranslate", &[]).contains("off"));
    }

    #[test]
    fn the_language_table_is_vencords() {
        assert_eq!(GOOGLE_LANGUAGES.len(), 134);
        assert_eq!(language_name("auto"), Some("Detect language"));
        assert_eq!(language_code("german"), Some("de"));
        assert_eq!(language_code("zh-CN"), Some("zh-CN"));
    }

    fn with_model() -> (Arc<Translations>, Translate) {
        let model = Arc::new(Translations::default());
        let p = Translate::with_model(model.clone());
        (model, p)
    }

    fn translated(text: &str, language: &str) -> Option<MessageTranslation> {
        Some(MessageTranslation::Translated {
            text: text.into(),
            source_language: language.into(),
        })
    }

    /// Answers for message 5 of channel 8 ("Bonjour") and its translation into English.
    fn bonjour() -> Rec {
        Rec::default()
            .answer(
                "GET",
                "/channels/8/messages?limit=1&around=5",
                200,
                r#"[{"id":"5","content":"Bonjour"}]"#,
            )
            .answer_fetch(
                "GET",
                &url("auto", "en", "Bonjour"),
                200,
                r#"{"translation":"Hello","sourceLanguage":"fr"}"#,
            )
    }

    fn click(p: &Translate, h: &mut Rec, message_id: u64) {
        let event = UiEvent::MenuAction {
            entry: MENU_TRANSLATE,
            channel_id: 8,
            message_id,
        };
        assert_eq!(p.on_event(h, Event::Ui(event)), Verdict::Pass);
    }

    fn gateway(p: &Translate, h: &mut Rec, name: &str, d: &str) {
        let mut payload = j(&format!(r#"{{"op":0,"t":"{name}","d":{d}}}"#));
        let event = Event::Dispatch {
            name,
            payload: &mut payload,
            extra: &mut Vec::new(),
        };
        assert_eq!(p.on_event(h, event), Verdict::Pass);
    }

    #[test]
    fn the_channel_menu_entry_flips_auto_translate_and_the_model_shows_it() {
        let (_model, p) = with_model();
        let mut h = Rec::default();
        assert!(
            p.manifest()
                .menu
                .iter()
                .any(|e| e.id == MENU_AUTO_TRANSLATE && e.menu == MenuKind::Channel)
        );
        assert!(p.wants(&EventKind::Ui {
            name: "channel_menu_action"
        }));
        let flip = |p: &Translate, h: &mut Rec| {
            let event = UiEvent::ChannelMenuAction {
                entry: MENU_AUTO_TRANSLATE,
                channel_id: 8,
                guild_id: None,
            };
            assert_eq!(p.on_event(h, Event::Ui(event)), Verdict::Pass);
        };
        flip(&p, &mut h);
        assert_eq!(h.kv_get(KV_AUTO).and_then(|v| v.as_bool()), Some(true));
        // The command and the menu entry share the one switch.
        assert!(run(&p, &mut h, "autotranslate", &[]).contains("off"));
        flip(&p, &mut h);
    }

    #[test]
    fn the_window_shows_the_languages_and_save_keeps_the_typed_ones() {
        let (_model, p) = with_model();
        let mut h = Rec {
            draws_modals: true,
            ..Default::default()
        }
        .with("sentOutput", Val::Str("es".into()));
        for name in ["modal_field", "modal_action", "modal_closed"] {
            assert!(p.wants(&EventKind::Ui { name }), "{name}");
        }
        let ui = |p: &Translate, h: &mut Rec, event: UiEvent<'_>| {
            assert_eq!(p.on_event(h, Event::Ui(event)), Verdict::Pass);
        };
        let open = UiEvent::ChannelMenuAction {
            entry: MENU_WINDOW,
            channel_id: 8,
            guild_id: None,
        };
        ui(&p, &mut h, open);
        let window = h.modals.last().unwrap().clone();
        assert_eq!(window.id, WINDOW);
        let fields: Vec<(String, String)> = window
            .body
            .iter()
            .filter_map(|item| match item {
                ModalItem::Field { id, label } => Some((id.clone(), label.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(fields.len(), 4);
        assert!(fields[3].1.ends_with("(Spanish)"), "{:?}", fields[3]);
        // Typed: a name, a code, an unknown one and "detect" as a target (refused).
        for (field, value) in [
            ("receivedOutput", "German"),
            ("sentInput", "fr"),
            ("receivedInput", "klingon"),
            ("sentOutput", "auto"),
        ] {
            let typed = UiEvent::ModalField {
                modal: WINDOW,
                field,
                value,
            };
            ui(&p, &mut h, typed);
        }
        let save = UiEvent::ModalAction {
            modal: WINDOW,
            action: WINDOW_SAVE,
        };
        ui(&p, &mut h, save);
        assert_eq!(setting(&h, "receivedOutput", "en"), "de");
        assert_eq!(setting(&h, "sentInput", "auto"), "fr");
        assert_eq!(setting(&h, "receivedInput", "auto"), "auto");
        assert_eq!(setting(&h, "sentOutput", "en"), "es");
        assert_eq!(h.notes.len(), 2, "{:?}", h.notes);
        // The switch button flips auto-translate and reopens the window with it.
        let auto = UiEvent::ModalAction {
            modal: WINDOW,
            action: WINDOW_AUTO,
        };
        ui(&p, &mut h, auto);
        assert_eq!(h.modals.len(), 2);
        assert_eq!(
            h.modals[1].body[0],
            ModalItem::Text(tr("", "window-auto-on", &[]))
        );
        // Typing then closing keeps nothing.
        let typed = UiEvent::ModalField {
            modal: WINDOW,
            field: "sentOutput",
            value: "ja",
        };
        ui(&p, &mut h, typed);
        let closed = UiEvent::ModalClosed {
            modal: WINDOW,
            reason: phoecord_core::CloseReason::Outside,
        };
        ui(&p, &mut h, closed);
        ui(&p, &mut h, save);
        assert_eq!(setting(&h, "sentOutput", "en"), "es");
    }

    #[test]
    fn without_modals_the_window_says_where_it_works() {
        let p = Translate::new();
        let mut h = Rec::default();
        let open = UiEvent::ChannelMenuAction {
            entry: MENU_WINDOW,
            channel_id: 8,
            guild_id: None,
        };
        p.on_event(&mut h, Event::Ui(open));
        assert!(h.modals.is_empty());
        assert_eq!(h.notes[0].1, tr("", "window-not-here", &[]));
    }

    #[test]
    fn the_channel_of_each_message_seen_is_kept_for_the_rows_button() {
        let (model, p) = with_model();
        let mut h = Rec::default();
        gateway(
            &p,
            &mut h,
            "MESSAGE_CREATE",
            r#"{"id":"11","channel_id":"8","content":"a"}"#,
        );
        gateway(
            &p,
            &mut h,
            "MESSAGE_UPDATE",
            r#"{"id":"12","channel_id":"9","content":"b"}"#,
        );
        let mut page = j(r#"[{"id":"13","channel_id":"7"},{"id":"14","channel_id":"7"}]"#);
        let event = Event::RestResponse {
            method: "GET",
            route: "/channels/7/messages",
            status: 200,
            body: &mut page,
        };
        assert!(p.wants(&event.kind()));
        p.on_event(&mut h, event);
        assert_eq!(
            [11, 12, 13, 14, 15].map(|id| model.channel_of(id)),
            [Some(8), Some(9), Some(7), Some(7), None]
        );
        assert!(!p.wants(&EventKind::RestResponse {
            method: "GET",
            route: "/channels/7/pins"
        }));
    }

    #[test]
    fn a_message_translated_by_command_is_kept_for_its_row() {
        let (model, p) = with_model();
        let mut h = bonjour();
        run(
            &p,
            &mut h,
            "translate",
            &[("message", "5"), ("channel", "8")],
        );
        // The `run` helper's interaction has channel 9; the link form names its own.
        run(
            &p,
            &mut h,
            "translate",
            &[("message", "https://discord.com/channels/1/8/5")],
        );
        assert_eq!(model.get(5), translated("Hello", "French"));
        // A text is not a message: nothing is kept for it.
        run(&p, &mut h, "translate", &[("text", "Bonjour")]);
        assert_eq!(model.ids().len(), 1);
    }

    #[test]
    fn the_menu_entry_translates_one_message_and_answers_in_chat_without_rows() {
        let (model, p) = with_model();
        assert_eq!(p.manifest().menu[0].id, MENU_TRANSLATE);
        let mut h = bonjour();
        click(&p, &mut h, 5);
        assert_eq!(model.get(5), translated("Hello", "French"));
        let [answer] = &h.dispatched[..] else {
            panic!("one local message: {:?}", h.dispatched);
        };
        assert_eq!(
            answer.str_at(&["d", "content"]),
            Some("Hello\n-# Translated from French")
        );
        // With rows showing translations, nothing is added to the chat.
        model.show_in_rows();
        click(&p, &mut h, 5);
        assert_eq!(h.dispatched.len(), 1);
    }

    #[test]
    fn a_failed_translation_says_why_and_can_be_dismissed() {
        let (model, p) = with_model();
        model.show_in_rows();
        let mut h = Rec::default().answer(
            "GET",
            "/channels/8/messages?limit=1&around=5",
            200,
            r#"[{"id":"5","content":"Bonjour"}]"#,
        );
        click(&p, &mut h, 5);
        let Some(MessageTranslation::Failed { error }) = model.get(5) else {
            panic!("{:?}", model.get(5));
        };
        assert!(error.contains("404"), "{error}");
        // A message that cannot be read at all.
        click(&p, &mut h, 6);
        assert!(matches!(
            model.get(6),
            Some(MessageTranslation::Failed { .. })
        ));
        model.dismiss(5);
        assert_eq!(model.get(5), None);
    }

    #[test]
    fn an_edit_of_the_text_drops_its_translation() {
        let (model, p) = with_model();
        let mut h = bonjour();
        click(&p, &mut h, 5);
        gateway(&p, &mut h, "MESSAGE_UPDATE", r#"{"id":"5","embeds":[]}"#);
        gateway(
            &p,
            &mut h,
            "MESSAGE_UPDATE",
            r#"{"id":"5","content":"Bonjour"}"#,
        );
        assert!(model.get(5).is_some(), "the text is the same");
        gateway(
            &p,
            &mut h,
            "MESSAGE_UPDATE",
            r#"{"id":"5","content":"Salut"}"#,
        );
        assert_eq!(model.get(5), None);
    }

    #[test]
    fn your_auto_translated_message_is_marked_once_the_server_names_it() {
        for from_rest in [false, true] {
            let (model, p) = with_model();
            let mut h = Rec::default()
                .with("autoTranslate", Val::Bool(true))
                .with("sentOutput", Val::Str("es".into()))
                .answer_fetch(
                    "GET",
                    &url("auto", "es", "hi"),
                    200,
                    r#"{"translation":"hola","sourceLanguage":"en"}"#,
                );
            let mut body = j(r#"{"content":"hi","nonce":"777"}"#);
            let event = Event::RestRequest {
                method: "POST",
                route: "/channels/9/messages",
                body: Some(&mut body),
            };
            assert_eq!(p.on_event(&mut h, event), Verdict::Changed);
            assert!(model.ids().is_empty(), "no id yet");
            let created = r#"{"id":"50","channel_id":"9","content":"hola","nonce":"777"}"#;
            if from_rest {
                let mut answer = j(created);
                let event = Event::RestResponse {
                    method: "POST",
                    route: "/channels/9/messages",
                    status: 200,
                    body: &mut answer,
                };
                p.on_event(&mut h, event);
            } else {
                gateway(&p, &mut h, "MESSAGE_CREATE", created);
            }
            assert_eq!(
                model.get(50),
                Some(MessageTranslation::Sent {
                    original: "hi".into(),
                    source_language: "English".into(),
                })
            );
        }
    }

    #[test]
    fn the_events_the_model_needs_are_asked_for() {
        let p = Translate::new();
        assert!(p.wants_gateway());
        for name in ["MESSAGE_CREATE", "MESSAGE_UPDATE"] {
            assert!(p.wants(&EventKind::Dispatch { name }));
        }
        assert!(p.wants(&EventKind::RestResponse {
            method: "POST",
            route: "/channels/9/messages"
        }));
        assert!(p.wants(&EventKind::Ui {
            name: "menu_action"
        }));
    }

    #[test]
    fn mentions_in_a_message_show_the_nick_not_the_id() {
        let model = Translations::default();
        let message = j(r#"{
            "id":"10","channel_id":"9","content":"oi <@123> e <@!456>, ve <@999>",
            "author":{"id":"1","username":"autor","global_name":"Autor"},
            "mentions":[
                {"id":"123","username":"pk","global_name":"pk"},
                {"id":"456","username":"moko","global_name":null}
            ]
        }"#);
        model.seen(&message);
        let text = model.content_of(10).unwrap();
        assert_eq!(model.display_text(&text), "oi @pk e @moko, ve <@999>");
    }
}
