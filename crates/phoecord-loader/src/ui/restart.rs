//! Which plugins take effect only after Discord restarts (2.3.24, the tester's report on
//! 0.9.2): their switch is read once, when the loader puts its patches and surfaces into the
//! client at start (`entry.rs`, `hooks::*`), so turning them on or off in the settings section
//! changes nothing until the next start. Vencord asks to restart for a plugin with patches; the
//! Plugins page does the same for these ([`needs_restart`]).
//!
//! A plugin that only works on traffic (FakeDeafen, ClearURLs, ...) is switched live by the
//! engine or the proxy and is not listed. **Keep this list in step with the start-time checks:**
//! a new `config.is_enabled(..)` read at start belongs here.

use crate::hooks::{attachment_size, calls, cdn};
use crate::hooks::{tweaks, voice_join};

/// The plugins of the Plugins page whose switch the loader reads at client start. The loader's
/// own sections that are no plugin (`always_trust`, `picture_hook`, `quick_toggles`, `toolbox`,
/// ...) have no card there and are left out.
pub const AT_START: &[&str] = &[
    // Patches of the client's code (`hooks::tweaks`, `behaviour`, ...).
    tweaks::SPOTIFY_ID,
    tweaks::FORWARD_ID,
    tweaks::COMPOSER_ID,
    tweaks::ROLES_ID,
    tweaks::CALL_IDLE_ID,
    tweaks::PENDING_ID,
    tweaks::MUTED_BADGE_ID,
    tweaks::ANIMATIONS_ID,
    tweaks::ONBOARDING_ID,
    tweaks::ROUND_DOWN_ID,
    tweaks::REACTIONS_ID,
    // FakeNitro's `enableStreamQualityBypass` patches the client's table at start.
    tweaks::FAKE_NITRO_ID,
    // StreamCodecSelector's detour on the voice codec list (`hooks::codecs`).
    crate::hooks::codecs::ID,
    // The detour on the sound commands (`hooks::sounds`) of NotificationVolume and
    // SecretRingToneEnabler; their other settings are live.
    crate::hooks::sounds::ID,
    crate::hooks::sounds::RING_ID,
    // SoundboardToVoice's detour in the voice engine (`hooks::mic_block`); its settings are live.
    phoecord_plugins::soundboard_to_voice::PLUGIN_ID,
    crate::oneko_window::ID,
    calls::ID,
    voice_join::ID,
    attachment_size::ID,
    // Pictures (`hooks::cdn`).
    cdn::ANIMATE_PLUGIN,
    cdn::PLUGINS[0],
    cdn::PLUGINS[1],
    // Surfaces drawn into the client's views, registered at start.
    super::call_timer::ID,
    super::spotify_player::ID,
    super::voice::ID,
    super::avatar_zoom::ID,
    "message_logger",
    "translate",
    "platform_indicators",
    "show_me_your_name",
    "force_owner_crown",
    "role_color_everywhere",
    "irc_colors",
    "user_voice_show",
    "pin_dms",
    "typing_tweaks",
    "no_typing_animation",
    "radial_status",
    "plain_folder_icon",
    "no_system_badge",
    "mention_avatars",
    "typing_indicator",
    "no_f1",
    "gif_paste",
    "super_reaction_tweaks",
    "ctrl_enter_send",
    "composer_select",
    "no_masked_url_paste",
    "view_icons",
    "message_click_actions",
    "show_connections",
    "global_badges",
    "mutual_group_dms",
    "show_hidden_things",
    "better_activities",
    "review_db",
    "permissions_viewer",
    "read_all_notifications_button",
    "server_list_indicators",
    "member_count",
    // Registered on the composer when the loader starts, and not at all while the plugin is off
    // (`hooks::character_counter`, #1154).
    "character_counter",
    // Frame scripts, read when the loader starts (`hooks::frame_scripts`).
    "fix_spotify_embeds",
    // Scripts of embedded pages, added when the loader starts (`hooks::frame_scripts`).
    "better_youtube_embeds",
];

/// Whether switching plugin `id` on or off applies only after Discord restarts.
pub fn needs_restart(id: &str) -> bool {
    AT_START.contains(&id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_plugin_is_a_built_in_one_and_listed_once() {
        let ids: Vec<String> = phoecord_plugins::builtin()
            .iter()
            .map(|p| p.manifest().id.clone())
            .collect();
        for (i, id) in AT_START.iter().enumerate() {
            // An archived plugin stays listed here for the day it comes back.
            let known =
                ids.iter().any(|b| b == id) || phoecord_core::archived::reason(id).is_some();
            assert!(known, "{id} is not a built-in plugin");
            assert!(!AT_START[..i].contains(id), "{id} twice");
        }
    }

    #[test]
    fn the_profile_plugins_are_all_listed() {
        for id in super::super::profile::PLUGINS {
            assert!(needs_restart(id), "{id}");
        }
    }

    #[test]
    fn a_plugin_of_traffic_alone_applies_at_once() {
        // The tester's case on 0.9.2: FakeDeafen is switched live (its fake state is the
        // `/phoecord fakedeafen` command's), so it must not ask for a restart.
        for id in ["fake_deafen", "clear_urls", "no_track"] {
            assert!(!needs_restart(id), "{id}");
        }
    }
}

#[cfg(test)]
mod counter_tests {
    #[test]
    fn the_character_counter_asks_for_a_restart() {
        // #1154: it is registered at start only, so switching it on at run time did nothing.
        assert!(super::needs_restart("character_counter"));
    }
}
