//! CollapsibleUI: hides parts of Discord's window by a button in the title bar or a key, and
//! brings them back (BetterDiscord: CollapsibleUI and Hide Channels; Vencord's plugin request
//! #79).
//!
//! No code of those is used: they set CSS classes on Discord's DOM. On Phoenix the loader does it
//! (`phoecord_loader::hooks::collapsible_ui`) with element rules of its own on top of the
//! theme's, and with the client's own widths of the two lists at the left. This plugin is the
//! switch, the settings and the one thing that comes from the gateway: whether you are in a call
//! ([`in_call`]), in which the panel with "Disconnect" and mute stays on screen. It runs where the
//! loader reads it, in the client's process (in-process or as the observer behind the proxy).
//! Traffic is never changed.
//!
//! `[plugins.collapsible_ui]`, off by default. One switch per part ([`Part::setting`]), on while
//! it is hidden: the button and the keys write them, so what is hidden is kept over restarts and
//! can be brought back from PhoeCord's window too. `showOnHover` (on): a hidden server or channel
//! list comes back while the pointer is at the window's left edge. One key per part
//! ([`Part::key_setting`]) and `keyAll`, `ctrl+shift+b` for the channel list and empty else.

use crate::call_timer::{Call, CallTimer};
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Verdict};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

/// The plugin's id, which the loader's hook asks the config about.
pub const PLUGIN_ID: &str = "collapsible_ui";
/// The setting that shows a hidden list while the pointer is at the window's edge.
pub const SHOW_ON_HOVER: &str = "showOnHover";
/// The setting with the key that hides everything, or shows it when something is hidden.
pub const KEY_ALL: &str = "keyAll";
/// The channel list's key when the setting is not there: Discord and PhoeCord have nothing on it.
pub const DEFAULT_CHANNELS_KEY: &str = "ctrl+shift+b";

/// A part of the window that can be hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Servers,
    Channels,
    /// The member list, a DM's profile and the friends page's "Active Now".
    Members,
    UserPanel,
    /// Gift, GIF, sticker, emoji and apps in the message box, and PhoeCord's own there.
    MessageButtons,
    /// Back, forward, inbox and help in the title bar.
    TitleButtons,
}

impl Part {
    /// In the order the menu and the settings list them.
    pub const ALL: [Part; 6] = [
        Part::Servers,
        Part::Channels,
        Part::Members,
        Part::UserPanel,
        Part::MessageButtons,
        Part::TitleButtons,
    ];

    /// The setting that is on while the part is hidden.
    pub const fn setting(self) -> &'static str {
        match self {
            Part::Servers => "servers",
            Part::Channels => "channels",
            Part::Members => "members",
            Part::UserPanel => "userPanel",
            Part::MessageButtons => "messageButtons",
            Part::TitleButtons => "titleButtons",
        }
    }

    /// The setting with the part's key.
    pub const fn key_setting(self) -> &'static str {
        match self {
            Part::Servers => "keyServers",
            Part::Channels => "keyChannels",
            Part::Members => "keyMembers",
            Part::UserPanel => "keyUserPanel",
            Part::MessageButtons => "keyMessageButtons",
            Part::TitleButtons => "keyTitleButtons",
        }
    }

    /// The part's key when the setting is not there.
    pub const fn default_key(self) -> &'static str {
        match self {
            Part::Channels => DEFAULT_CHANNELS_KEY,
            _ => "",
        }
    }
}

/// Your own voice state, for the loader.
#[derive(Default)]
pub struct Voice {
    call: Arc<Call>,
    /// A gateway session was seen to begin, so "in no call" is known and not only unheard of.
    known: AtomicBool,
}

impl Voice {
    /// Whether you are in a call here; `None` when nothing was seen yet.
    pub fn in_call(&self) -> Option<bool> {
        match self.call.elapsed() {
            Some(_) => Some(true),
            None => self.known.load(Ordering::Acquire).then_some(false),
        }
    }
}

fn shared_voice() -> Arc<Voice> {
    static SHARED: OnceLock<Arc<Voice>> = OnceLock::new();
    SHARED.get_or_init(Arc::default).clone()
}

/// Whether you are in a call in this client; `None` when the plugin saw no session begin.
pub fn in_call() -> Option<bool> {
    shared_voice().in_call()
}

pub struct CollapsibleUi {
    manifest: Manifest,
    voice: Arc<Voice>,
    /// CallTimer's reading of your own voice state, which leaves out your other devices.
    follower: CallTimer,
}

impl CollapsibleUi {
    pub fn new() -> CollapsibleUi {
        CollapsibleUi::with_voice(shared_voice())
    }

    /// A plugin that notes your voice state in `voice`.
    pub fn with_voice(voice: Arc<Voice>) -> CollapsibleUi {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "CollapsibleUI",
            env!("CARGO_PKG_VERSION"),
            "Hide the server list, channel list, member list, user panel and extra buttons by a button in the title bar or a key",
        );
        m.layers = vec![phoecord_core::Layer::Ui];
        m.authors = vec!["Cheterin Group".into()];
        CollapsibleUi {
            manifest: m,
            follower: CallTimer::with_call(voice.call.clone()),
            voice,
        }
    }
}

impl Default for CollapsibleUi {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for CollapsibleUi {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        matches!(event, EventKind::Dispatch { name } if matches!(*name, "READY" | "VOICE_STATE_UPDATE"))
    }

    fn wants_gateway(&self) -> bool {
        true
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        let ready = matches!(event, Event::Dispatch { name: "READY", .. });
        let verdict = self.follower.on_event(host, event);
        if ready {
            self.voice.known.store(true, Ordering::Release);
        }
        verdict
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Cfg, j};

    const ME: u64 = 77;

    fn send(p: &CollapsibleUi, h: &mut Cfg, name: &str, d: &str) {
        let mut payload = j(&format!(r#"{{"op":0,"t":"{name}","d":{d}}}"#));
        let before = payload.clone();
        let verdict = p.on_event(
            h,
            Event::Dispatch {
                name,
                payload: &mut payload,
                extra: &mut Vec::new(),
            },
        );
        assert_eq!(verdict, Verdict::Pass);
        assert_eq!(payload, before, "traffic is never changed");
    }

    fn voice(p: &CollapsibleUi, h: &mut Cfg, session: &str, channel: &str) {
        let d = format!(
            r#"{{"user_id":"{ME}","session_id":"{session}","guild_id":"1","channel_id":{channel}}}"#
        );
        send(p, h, "VOICE_STATE_UPDATE", &d);
    }

    #[test]
    fn a_call_is_yours_on_this_client_and_unknown_before_a_session() {
        let note = Arc::new(Voice::default());
        let p = CollapsibleUi::with_voice(note.clone());
        let mut h = Cfg {
            me: Some(ME),
            ..Cfg::default()
        };
        assert_eq!(note.in_call(), None);
        send(
            &p,
            &mut h,
            "READY",
            &format!(r#"{{"session_id":"here","user":{{"id":"{ME}"}}}}"#),
        );
        assert_eq!(note.in_call(), Some(false));
        voice(&p, &mut h, "phone", "\"5\"");
        assert_eq!(note.in_call(), Some(false), "your phone's call");
        voice(&p, &mut h, "here", "\"5\"");
        assert_eq!(note.in_call(), Some(true));
        voice(&p, &mut h, "here", "null");
        assert_eq!(note.in_call(), Some(false));
    }

    #[test]
    fn every_part_has_settings_of_its_own_and_only_the_channel_list_a_key() {
        let mut names: Vec<&str> = Part::ALL
            .iter()
            .flat_map(|p| [p.setting(), p.key_setting()])
            .chain([SHOW_ON_HOVER, KEY_ALL])
            .collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
        let keyed: Vec<Part> = Part::ALL
            .into_iter()
            .filter(|p| !p.default_key().is_empty())
            .collect();
        assert_eq!(keyed, [Part::Channels]);
    }
}
