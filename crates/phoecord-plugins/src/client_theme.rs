//! ClientTheme: one colour for the whole client (Vencord: ClientTheme).
//!
//! Ported from Vencord `src/plugins/clientTheme/` (GPL-3.0-or-later, Copyright (c) 2023-2025
//! Vendicated and contributors; author Nuckyz), a revival of Discord's old client theme
//! experiment. Vencord rewrites every neutral shade of Discord's stylesheets from the picked
//! colour: each keeps its distance in lightness from the chat background's shade and takes the
//! colour's hue and saturation.
//!
//! Phoenix has no stylesheets: the loader does the same to the client's own palette tokens in the
//! theme engine's structural hook (`phoecord_loader::theme::tint`, `hooks::mana_theme`), over the
//! client's light or dark theme, under `theme.toml`'s own `[colors]`. This plugin is the switch
//! and its setting, and reacts to no traffic.
//!
//! Settings (`[plugins.client_theme]`, off by default): `color` (`"313338"`, six hex digits as
//! Vencord keeps them; a leading `#` is also taken). A change applies while the client runs.
//! Vencord's `resetColor` is a button that sets `color` back to the default: the settings tab's
//! own reset does that here.
//!
//! On Android (5.4.3) `phoecord-loader-android` does it to what Discord draws, `color` may also be
//! the id of one of our themes, and `/phoecord clienttheme color:…` sets it
//! ([`ClientTheme::command`]); the desktop does not have the command.

use crate::commands::{Kept, Subcommand, invocation, is_interaction, kept_answer};
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Val, Verdict};
use std::sync::OnceLock;

pub const PLUGIN_ID: &str = "client_theme";

/// Vencord's default `color`: the old dark chat background.
pub const DEFAULT_COLOR: &str = "313338";

const SUB: &str = "clienttheme";

pub struct ClientTheme {
    manifest: Manifest,
    kept: Kept,
    /// The themes `color` may name, once somebody lists [`ClientTheme::command`].
    themes: OnceLock<Vec<&'static str>>,
}

impl ClientTheme {
    pub fn new() -> ClientTheme {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "ClientTheme",
            env!("CARGO_PKG_VERSION"),
            "Recreation of the old client theme experiment. Add a color to your Discord client theme",
        );
        m.layers = vec![phoecord_core::Layer::Theme];
        m.authors = vec!["Cheterin Group".into()];
        m.vencord = Some("ClientTheme".into());
        ClientTheme {
            manifest: m,
            kept: Kept::default(),
            themes: OnceLock::new(),
        }
    }

    /// `/phoecord clienttheme`, for where `color` cannot be typed into settings (Android).
    /// `themes`: the ids it may be there. Without a call of this the plugin sees no traffic.
    pub fn command(&self, themes: Vec<&'static str>) -> Box<dyn Subcommand> {
        let _ = self.themes.set(themes);
        kept_answer(PLUGIN_ID, SUB, "The colour of ClientTheme", &self.kept)
            .option("color", "six hex digits, or a theme; empty: tell", false)
            .boxed()
    }
}

/// `text` as `color` keeps it, if it is six hex digits.
fn hex(text: &str) -> Option<String> {
    let hex = text.strip_prefix('#').unwrap_or(text);
    let good = hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit());
    good.then(|| hex.to_ascii_lowercase())
}

/// Whether Discord's texts, which stay light, are hard to read on it: a rough measure.
fn is_light(hex: &str) -> bool {
    let rgb = u32::from_str_radix(hex, 16).unwrap_or(0);
    let [_, r, g, b] = rgb.to_be_bytes().map(u32::from);
    r * 299 + g * 587 + b * 114 > 110 * 1000
}

/// What `/phoecord clienttheme` does and says.
fn manage(host: &mut dyn Host, color: Option<&str>, themes: &[&str]) -> String {
    let theme = |text: &str| themes.contains(&text).then(|| text.to_string());
    let Some(typed) = color else {
        let set = host.setting("color");
        let now = set.as_ref().and_then(Val::as_str).unwrap_or(DEFAULT_COLOR);
        let now = now.trim();
        let now = theme(now).or_else(|| hex(now));
        let now = now.unwrap_or_else(|| DEFAULT_COLOR.into());
        let args = [("color", now.as_str()), ("themes", &themes.join(", "))];
        return host.t("client_theme-now", &args);
    };
    let as_hex = hex(typed);
    let light = as_hex.as_deref().is_some_and(is_light);
    let Some(color) = as_hex.or_else(|| theme(&typed.to_ascii_lowercase())) else {
        return host.t("client_theme-usage", &[("themes", &themes.join(", "))]);
    };
    if let Err(e) = host.set_setting("color", Val::Str(color.clone())) {
        return host.t("client_theme-not-saved", &[("error", &e)]);
    }
    let mut said = host.t("client_theme-set", &[("color", &color)]);
    if light {
        said.push(' ');
        said.push_str(&host.t("client_theme-light", &[]));
    }
    said
}

impl Default for ClientTheme {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for ClientTheme {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The loader recolours the client's palette; nothing in the traffic changes. Only the command
    /// is seen, where there is one.
    fn wants(&self, event: &EventKind) -> bool {
        match event {
            EventKind::RestRequest { method, route } => {
                self.themes.get().is_some() && is_interaction(method, route)
            }
            _ => false,
        }
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        if let Event::RestRequest {
            body: Some(body), ..
        } = event
            && let Some(themes) = self.themes.get()
            && let Some(call) = invocation(body).filter(|call| call.sub == SUB)
        {
            *self.kept.lock() = Some(manage(host, call.get("color"), themes));
        }
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::Args;
    use crate::testutil::Rec;

    #[test]
    fn a_switch_for_the_loader_that_wants_no_traffic() {
        let p = ClientTheme::new();
        assert_eq!(p.manifest().id, PLUGIN_ID);
        assert_eq!(p.manifest().vencord.as_deref(), Some("ClientTheme"));
        assert!(!p.wants(&EventKind::Dispatch {
            name: "MESSAGE_CREATE"
        }));
        assert!(!p.wants(&EventKind::RestResponse {
            method: "GET",
            route: "/users/@me"
        }));
        assert!(!p.wants(&EventKind::RestRequest {
            method: "POST",
            route: "/interactions"
        }));
        let spec = crate::settings::specs(PLUGIN_ID);
        assert_eq!(spec.len(), 1);
        assert_eq!(spec[0].key, "color");
        assert_eq!(
            spec[0].default,
            phoecord_core::Val::Str(DEFAULT_COLOR.into())
        );
    }

    #[test]
    fn the_command_takes_a_colour_or_a_theme() {
        let p = ClientTheme::new();
        let cmd = p.command(vec!["midnight", "system24"]);
        assert!(p.wants(&EventKind::RestRequest {
            method: "POST",
            route: "/interactions"
        }));
        let mut h = Rec::default();
        let mut run = |color: &str| {
            let mut body = Val::from_json(serde_json::json!({
                "type": 2, "channel_id": "10",
                "data": {"name": "phoecord", "options": [{
                    "type": 1, "name": SUB,
                    "options": [{"type": 3, "name": "color", "value": color}],
                }]},
            }));
            let event = Event::RestRequest {
                method: "POST",
                route: "/interactions",
                body: Some(&mut body),
            };
            assert_eq!(p.on_event(&mut h, event), Verdict::Pass);
            let written = h.written.pop();
            if let Some((key, value)) = written.clone() {
                h.settings.insert(key, value);
            }
            let said = cmd.run(&mut h, &Args { options: vec![] });
            (written.map(|(_, v)| v.as_str().unwrap().to_string()), said)
        };
        let (written, said) = run("");
        assert!(written.is_none() && said.contains("`313338`") && said.contains("system24"));
        let (written, said) = run("#1A2B4C");
        assert_eq!(written.as_deref(), Some("1a2b4c"));
        assert!(said.contains("`1a2b4c`") && said.contains("open it again"));
        assert!(!said.contains("light"), "{said}");
        assert!(run("").1.contains("`1a2b4c`"));
        assert_eq!(run("Midnight").0.as_deref(), Some("midnight"));
        assert!(run("ffe0f0").1.contains("light"));
        for wrong in ["12345", "#", "red", "+12345"] {
            let (written, said) = run(wrong);
            assert!(written.is_none() && said.contains("midnight"), "{said}");
        }
    }
}
