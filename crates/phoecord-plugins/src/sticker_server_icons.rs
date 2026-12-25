//! StickerServerIcons: the server icons of the sticker picker, which Discord leaves empty.
//!
//! The client builds an icon's address out of an address, not out of the icon's hash, and gets no
//! picture. The loader gives it the hash (`phoecord_loader::hooks::sticker_server_icons`, where
//! the cause is written down). This plugin is the switch, and reacts to no traffic.
//!
//! No settings (`[plugins.sticker_server_icons]`, off by default). Read when the client starts:
//! turning it on or off needs a client restart. Canary 2.0.102213 has the bug fixed: there it
//! changes nothing.

use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Verdict};

pub const PLUGIN_ID: &str = "sticker_server_icons";

pub struct StickerServerIcons {
    manifest: Manifest,
}

impl StickerServerIcons {
    pub fn new() -> StickerServerIcons {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "StickerServerIcons",
            env!("CARGO_PKG_VERSION"),
            "Discord's sticker picker shows the server icons it leaves empty (Phoenix)",
        );
        m.layers = vec![phoecord_core::Layer::Ui];
        m.authors = vec!["Cheterin Group".into()];
        StickerServerIcons { manifest: m }
    }
}

impl Default for StickerServerIcons {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for StickerServerIcons {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The loader draws the folder; nothing in the traffic changes.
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
    fn a_switch_for_the_loader_that_wants_no_traffic() {
        let p = StickerServerIcons::new();
        assert_eq!(p.manifest().id, PLUGIN_ID);
        assert!(p.manifest().vencord.is_none());
        assert!(!p.wants(&EventKind::Dispatch {
            name: "GUILD_CREATE"
        }));
        assert!(crate::settings::specs(PLUGIN_ID).is_empty());
    }
}
