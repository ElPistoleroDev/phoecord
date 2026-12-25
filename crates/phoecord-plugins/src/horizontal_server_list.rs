//! HorizontalServerList: the server list is a row along the top or the bottom of the window instead
//! of the column at the left.
//!
//! Phoenix draws the list in native code: the loader draws its entries once more, side by side
//! (`phoecord_loader::hooks::server_row`, structural locators
//! `phoecord_sigs::locate::server_row`). This plugin is the switch and its one setting, and reacts
//! to no traffic.
//!
//! Settings (`[plugins.horizontal_server_list]`, off by default), read when the client starts:
//!
//! - `position`: `top` (the default) or `bottom`.

use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Verdict};

pub const PLUGIN_ID: &str = "horizontal_server_list";

/// The values of `position`, the default first.
pub const POSITIONS: [&str; 2] = ["top", "bottom"];

pub struct HorizontalServerList {
    manifest: Manifest,
}

impl HorizontalServerList {
    pub fn new() -> HorizontalServerList {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "HorizontalServerList",
            env!("CARGO_PKG_VERSION"),
            "The server list in a row along the top or the bottom of the window (Phoenix)",
        );
        m.layers = vec![phoecord_core::Layer::Ui];
        m.authors = vec!["Cheterin Group".into()];
        HorizontalServerList { manifest: m }
    }
}

impl Default for HorizontalServerList {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for HorizontalServerList {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The loader draws the row; nothing in the traffic changes.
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
    use phoecord_core::Val;

    #[test]
    fn a_switch_for_the_loader_with_a_place_at_the_top() {
        let p = HorizontalServerList::new();
        assert_eq!(p.manifest().id, PLUGIN_ID);
        assert!(!p.wants(&EventKind::Dispatch {
            name: "GUILD_CREATE"
        }));
        let specs = crate::settings::specs(PLUGIN_ID);
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].key, "position");
        assert_eq!(specs[0].default, Val::Str("top".into()));
    }
}
