//! WebScreenShare (P.104): the resolution, frame rate, encoding hint and sound of your stream,
//! also those Discord's own window does not have.
//!
//! Adapted from Vencord `src/plugins/webScreenShare.browser` (GPL-3.0-or-later, Copyright (c)
//! 2024 Vendicated and contributors; author ThaUnknown). Vencord's is for its web version and
//! draws its own window for each stream; here the choices are the plugin's settings and hold for
//! every stream, started from Discord's window or by InstantScreenshare. Its list of heights and
//! frame rates, its two hints and its rule for the bitrate are kept. "Mute Stream Audio" is
//! [`AUDIO_OFF`]; the choice of a sound device, which a browser on Linux needs, is not taken.
//!
//! The loader does the work where the client itself decides (`phoecord_loader::hooks::
//! web_screen_share`), so the engine and the voice server are told the same. This plugin is the
//! switch and the settings and reacts to no traffic.
//!
//! `[plugins.web_screen_share]`, off by default: `enabled` is read when the client starts, so
//! switching it on needs a client restart. The settings are `resolution`, `fps`, `contentHint`
//! and `streamAudio`, each [`AS_DISCORD`] by default. They are read again after each edit of the
//! settings page and hold from the next stream, or the next change of a running one. Windows x64.

use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Verdict};

pub const PLUGIN_ID: &str = "web_screen_share";

/// In every setting: what Discord's own window says.
pub const AS_DISCORD: &str = "discord";

/// The picture's height, one of [`RESOLUTIONS`].
pub const RESOLUTION: &str = "resolution";
/// The size of what is shared.
pub const SOURCE: &str = "source";
pub const RESOLUTIONS: [&str; 7] = [AS_DISCORD, "480", "720", "1080", "1440", "2160", SOURCE];

/// Frames a second, one of [`RATES`].
pub const FPS: &str = "fps";
pub const RATES: [&str; 5] = [AS_DISCORD, "15", "30", "60", "120"];

/// What to keep when the PC or the network cannot keep up, one of [`HINTS`].
pub const HINT: &str = "contentHint";
/// "Smoother video": the frame rate is kept.
pub const HINT_MOTION: &str = "motion";
/// "Cleaner text": the resolution is kept.
pub const HINT_DETAIL: &str = "detail";
pub const HINTS: [&str; 3] = [AS_DISCORD, HINT_MOTION, HINT_DETAIL];

/// The stream's sound, one of [`AUDIO_CHOICES`].
pub const AUDIO: &str = "streamAudio";
/// All the PC plays but Discord, also when one window is shared.
pub const AUDIO_SYSTEM: &str = "system";
pub const AUDIO_OFF: &str = "off";
pub const AUDIO_CHOICES: [&str; 3] = [AS_DISCORD, AUDIO_SYSTEM, AUDIO_OFF];

pub struct WebScreenShare {
    manifest: Manifest,
}

impl WebScreenShare {
    pub fn new() -> WebScreenShare {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "WebScreenShare",
            env!("CARGO_PKG_VERSION"),
            "Choose the resolution, frame rate, encoding hint and sound of your stream (Phoenix, Windows)",
        );
        m.layers = vec![phoecord_core::Layer::Ui];
        m.authors = vec!["ThaUnknown".into(), "Cheterin Group".into()];
        WebScreenShare { manifest: m }
    }
}

impl Default for WebScreenShare {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for WebScreenShare {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The loader changes what the client asks for; nothing in the traffic changes.
    fn wants(&self, _: &EventKind) -> bool {
        false
    }

    fn on_event(&self, _: &mut dyn Host, _: Event<'_>) -> Verdict {
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_a_switch_only() {
        let p = WebScreenShare::new();
        assert_eq!(p.manifest().id, PLUGIN_ID);
        assert!(!p.wants(&EventKind::Dispatch {
            name: "STREAM_CREATE"
        }));
    }

    #[test]
    fn every_choice_starts_as_discords() {
        assert!(
            [&RESOLUTIONS[..], &RATES, &HINTS, &AUDIO_CHOICES]
                .iter()
                .all(|choices| choices[0] == AS_DISCORD)
        );
    }
}
