//! The plugin engine as it runs on Android: which plugins, which settings, which folder.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use phoecord_android_bridge::{Asks, Bridge, Names};
use phoecord_android_ui::Paint;
use phoecord_core::{EventKind, Plugin};
use phoecord_plugin_runtime::Chain;
use phoecord_plugins::commands::{Commands, PluginInfo, Subcommand};
use phoecord_plugins::late;
use phoecord_plugins::message_logger::{MessageLogger, PLUGIN_ID as MESSAGE_LOGGER, shared_marks};
use phoecord_plugins::no_track::NoTrack;
use phoecord_plugins::{
    anonymise_file_names, ansi_colors, better_gif_alt_text, better_search, clear_urls,
    client_theme, custom_commands, dearrow, fake_profile_themes, fix_codeblock_gap, fix_embeds,
    fix_images_quality, friend_invites, gif_names, global_badges, history, i_love_spam, image_link,
    keyword_notify, new_guild_settings, no_profile_themes, no_reply_mention,
    normalize_message_links, one_ping_per_dm, relationship_notifier, send_timestamps,
    silent_message_toggle, silent_typing, spotify_share_commands, sticker_paste, translate,
    unindent, valid_reply, valid_user, view_raw, write_uppercase,
};
use phoecord_plugins::{hide_composer_buttons, hide_nitro_clutter};
use phoecord_transport::Engine;
use phoecord_transport::config::Config;
use phoecord_transport::host::Shared;

use crate::{counts, fetch, log, notices};

/// The plugin behind `/phoecord`, the way in when the settings page breaks.
const COMMANDS: &str = "commands";

/// They know whom you block, which servers are new, or the names of your friends only from the
/// gateway's `READY`, which comes when Discord connects. The message box is drawn once.
const NEEDS_READY: [&str; 4] = [
    "hide_composer_buttons",
    "no_blocked_messages",
    "new_guild_settings",
    "relationship_notifier",
];

/// Whether the user is told to close Discord and open it again after switching this one on. For
/// ClientTheme because what is on the screen by then keeps its colours.
fn opens_again(plugin: &str) -> bool {
    NEEDS_READY.contains(&plugin) || plugin == client_theme::PLUGIN_ID
}

/// The plugins whose timers ask Discord (`Host::rest`) or another site something. These run apart
/// from the others (`calls.rs`), and nothing else of any plugin can ask.
const ASKING: [&str; 4] = [BADGES, "new_guild_settings", "valid_reply", "valid_user"];

const BADGES: &str = global_badges::PLUGIN_ID;

/// Whether this timer runs where it may ask. All timers of `late.rs` do, whatever their plugin:
/// they have to run one after the other.
fn asks(plugin: &str, tag: &str) -> bool {
    ASKING.contains(&plugin) || tag.starts_with(late::TAG)
}

/// The network plugins that need nothing the bridge lacks and can be set up here (5.4.2, `docs/phase-5/ai/android-plugins.md`), in the desktop's order (`builtin()`):
/// what reads a text runs behind what changes it.
fn plugins() -> Vec<Box<dyn Plugin>> {
    with_commands().0
}

type OwnCommands = Vec<Box<dyn Subcommand>>;

/// [`plugins`] with the `/phoecord` commands some of them have.
fn with_commands() -> (Vec<Box<dyn Plugin>>, OwnCommands) {
    let gif_names = gif_names::GifNames::new();
    let (no_blocked_messages, block_keywords) = history::filters();
    let friend_invites = friend_invites::FriendInvites::new();
    let custom_commands = custom_commands::CustomCommands::new();
    let spotify_share_commands = spotify_share_commands::SpotifyShareCommands::new();
    let keyword_notify = keyword_notify::KeywordNotify::new();
    let silent = silent_message_toggle::SilentMessageToggle::new();
    let client_theme = client_theme::ClientTheme::new();
    let translate = translate::Translate::new();
    let view_raw = view_raw::ViewRaw::new();
    // The settings page cannot take a text yet.
    let mut commands = vec![
        gif_names.command(),
        block_keywords.command(),
        keyword_notify.command(),
        keyword_notify.list_command(),
        silent.command(),
        client_theme.command(Paint::themes().map(|(id, _)| id).collect()),
    ];
    commands.extend(friend_invites.commands());
    commands.extend(custom_commands.commands());
    commands.extend(spotify_share_commands.commands());
    let plugins: Vec<Box<dyn Plugin>> = vec![
        Box::new(NoTrack::new()),
        Box::new(sticker_paste::StickerPaste::new()),
        Box::new(silent_typing::SilentTyping::new()),
        Box::new(clear_urls::ClearUrls::new()),
        Box::new(unindent::Unindent::new()),
        // `entries.rs` and the gate of its entries read the shared marks. No window could ask
        // before all is cleared.
        Box::new(MessageLogger::with_marks(shared_marks()).clearing_one()),
        Box::new(i_love_spam::ILoveSpam::new()),
        Box::new(no_blocked_messages),
        Box::new(block_keywords),
        Box::new(fix_embeds::FixEmbeds::new()),
        Box::new(fake_profile_themes::FakeProfileThemes::new()),
        Box::new(no_profile_themes::NoProfileThemes::new()),
        Box::new(global_badges::GlobalBadges::on_android()),
        Box::new(no_reply_mention::NoReplyMention::new()),
        Box::new(normalize_message_links::NormalizeMessageLinks::new()),
        Box::new(ansi_colors::AnsiColors::new()),
        Box::new(send_timestamps::SendTimestamps::new()),
        Box::new(dearrow::Dearrow::new()),
        Box::new(write_uppercase::WriteUppercase::new()),
        Box::new(gif_names),
        Box::new(friend_invites),
        Box::new(custom_commands),
        Box::new(spotify_share_commands),
        Box::new(better_search::BetterSearch::new()),
        Box::new(valid_user::ValidUser::new()),
        Box::new(valid_reply::ValidReply::new()),
        Box::new(new_guild_settings::NewGuildSettings::new()),
        Box::new(silent),
        Box::new(anonymise_file_names::AnonymiseFileNames::new()),
        Box::new(keyword_notify),
        Box::new(relationship_notifier::RelationshipNotifier::new()),
        Box::new(one_ping_per_dm::OnePingPerDm::new()),
        Box::new(better_gif_alt_text::BetterGifAltText::new()),
        Box::new(fix_codeblock_gap::FixCodeblockGap::new()),
        Box::new(image_link::ImageLink::new()),
        Box::new(fix_images_quality::FixImagesQuality::new()),
        // Not from the traffic: `colors.rs` does it.
        Box::new(client_theme),
        Box::new(translate),
        Box::new(view_raw),
        // Switches only: `hide.rs` does their work.
        Box::new(hide_composer_buttons::HideComposerButtons::new()),
        Box::new(hide_nitro_clutter::HideNitroClutter::new()),
    ];
    (plugins, commands)
}

/// A plugin as `/phoecord plugins` lists it here, where some do less than their text says.
fn listed(plugin: &dyn Plugin) -> PluginInfo {
    let mut info = PluginInfo::of(plugin);
    // The bridge reads the gateway from the start, so no other switch waits for a new connection.
    info.gateway = opens_again(&info.id);
    let here = match info.id.as_str() {
        "no_track" => {
            "Block Discord's own analytics. Crash reports and the statistics of the Google and \
             AppsFlyer libraries still go out on Android"
        }
        "one_ping_per_dm" => {
            "Only the first unread message of a DM pings while Discord is open. Push \
             notifications come as before"
        }
        "block_keywords" => {
            "Hide messages that contain words you choose. Add them with /phoecord blockword"
        }
        "keyword_notify" => {
            "Notify you when someone says one of your keywords in a server you watch, while \
             Discord runs. Add them with /phoecord keyword. A server or channel may be missing \
             its name"
        }
        "relationship_notifier" => {
            "Notify you when you're unfriended or removed from a server or group, while Discord \
             runs: what happens while it is closed is not told. A server may be shown by its \
             number instead of its name"
        }
        "silent_message_toggle" => {
            "Send messages without notifications: the next one after /phoecord silent, or all of \
             them with the option on its page"
        }
        "translate" => {
            "Translate a message: hold it and tap Translate message. Only you see the answer, below the \
             chat. Google gets the text of that message"
        }
        "view_raw" => {
            "Show a message as Discord sends it (JSON): hold it and tap View Raw. Only you see \
             the answer, below the chat"
        }
        "hide_composer_buttons" => {
            "Hide the gift button beside the message box, and the others there you choose"
        }
        "hide_nitro_clutter" => {
            "Hide Shop and Quests in Discord's settings. Discord's other offers are still there"
        }
        BADGES => {
            "Show PhoeCord's badges in the profiles of people who asked for one. The list comes \
             from GitHub, once an hour at most"
        }
        "fix_images_quality" => {
            "Load attached images as they were uploaded, once the option on its page is on. They \
             load slower and use more data"
        }
        client_theme::PLUGIN_ID => {
            "Discord in a colour you choose, or in the colours of a PhoeCord theme. For Discord's \
             own theme Dark: the others stay as they are. /phoecord clienttheme takes any colour"
        }
        _ => return info,
    };
    info.description = here.into();
    info
}

/// The plugins of [`plugins`] as the settings page shows them (5.4.1).
pub fn shown() -> &'static [PluginInfo] {
    static SHOWN: OnceLock<Vec<PluginInfo>> = OnceLock::new();
    SHOWN.get_or_init(|| {
        let mut all: Vec<PluginInfo> = plugins().iter().map(|p| listed(&**p)).collect();
        for info in all.iter_mut().filter(|info| info.gateway) {
            info.description = format!("{}. {}", info.description, RESTART[0].1);
        }
        all
    })
}

/// What `/phoecord toggle` says of those in [`NEEDS_READY`], in the place of the desktop's Ctrl+R.
const RESTART: [(&str, &str); 5] = [
    (
        "en",
        "Once on, it starts to work after Discord is closed and opened again.",
    ),
    (
        "ru",
        "После включения заработает, когда закроешь и снова откроешь Discord.",
    ),
    (
        "pl",
        "Po włączeniu zacznie działać, gdy zamkniesz i ponownie otworzysz Discorda.",
    ),
    (
        "es",
        "Una vez activado, empieza a funcionar al cerrar y volver a abrir Discord.",
    ),
    (
        "tr",
        "Açıldıktan sonra, Discord kapatılıp yeniden açılınca çalışmaya başlar.",
    ),
];

fn register_strings(shared: &Shared) {
    phoecord_plugins::register_strings(&shared.strings);
    let commands = phoecord_plugins::I18N.iter().filter(|s| s.0 == COMMANDS);
    for (id, lang, ftl) in commands {
        if let Some((_, restart)) = RESTART.iter().find(|r| r.0 == *lang) {
            // Of two messages with one name the last counts.
            let ftl = format!("{ftl}\ntoggle-reconnect = {restart}\n");
            shared.strings.set(id, lang, &ftl);
        }
    }
}

/// The plugins of [`plugins`], with their files in `<files>/phoecord/plugins`, and `/phoecord
/// plugins` and `/phoecord toggle` to switch them (5.2.3). What is on is kept in
/// `<files>/phoecord/config.toml`; NoTrack, GlobalBadges and MessageLogger are on at first. `all_off` switches
/// them all off there, as the user would, so that they can be switched on again one by one.
///
/// No interface shows the marks of MessageLogger in the rows, so it writes "Deleted" and the
/// earlier versions into the message's text. Phoenix's own message cache stays closed to it
/// (`phoenix_store::set_data_dir`): a second SQLite in the process that opens and closes that
/// file takes away the locks Discord's SQLite holds on it, since a process's `fcntl` locks end
/// with the first descriptor closed.
///
/// `notifier` gets what plugins say through `Host::notify`, on Discord's thread.
pub fn new(
    files: &Path,
    all_off: bool,
    net: Arc<Asks>,
    notifier: impl Fn(&str, &str) + Send + Sync + 'static,
) -> anyhow::Result<Engine> {
    let mut shared = Shared::with_network_and_notifier(
        files.join("phoecord").join("plugins"),
        net,
        Box::new(notifier),
    );
    shared.config_path = files.join("phoecord").join("config.toml");
    // A late update builds on the message as the client has it by then.
    shared.messages = late::saw_frame;
    shared.menu_needs_places = true;
    register_strings(&shared);
    // Left unset, the engine asks the way a desktop is asked.
    shared.set_os_language(Some("en".into()));
    let (mut plugins, own) = with_commands();
    let switches: Vec<PluginInfo> = plugins.iter().map(|p| listed(&**p)).collect();
    let ids: Vec<String> = switches.iter().map(|p| p.id.clone()).collect();
    let commands = own
        .into_iter()
        .fold(Commands::new(switches), Commands::with);
    plugins.push(Box::new(commands));
    let chain = Chain::new(plugins);
    let config = config(&shared, &ids, all_off)?;
    let engine = Engine::new(chain, shared, config);
    engine.chain.set_observer(Some(Arc::new(|run| {
        if let EventKind::RestRequest { route, .. } = run.kind
            && run.verdict.starts_with("reply")
        {
            counts::note_answered(route);
        }
    })));
    Ok(engine)
}

/// The engine behind the bridge, with Discord as its network.
pub fn bridge(names: Names, files: &Path, all_off: bool) -> anyhow::Result<Bridge> {
    let net = Arc::new(Asks::new(asks).with_fetch(fetch::fetch()));
    let engine = new(files, all_off, net.clone(), notices::put)?;
    Ok(Bridge::with_asks(names, engine, net))
}

/// The saved switches, written back with what this start changes in them. Without a file that can
/// be written the plugins run all the same, and `/phoecord toggle` says why it cannot.
fn config(shared: &Shared, ids: &[String], all_off: bool) -> anyhow::Result<Config> {
    let path = &shared.config_path;
    if path.exists()
        && let Err(e) = Config::load(path)
    {
        log::line(&format!("config.toml cannot be read, starting anew: {e:#}"));
        let _ = std::fs::rename(path, path.with_extension("toml.bad"));
    }
    let edit = |config: &mut Config, first: bool| -> anyhow::Result<()> {
        if first {
            config.set_enabled(MESSAGE_LOGGER, true)?;
        }
        config.set_enabled(COMMANDS, true)?;
        if all_off {
            config.turn_all_off(ids.iter().map(String::as_str))?;
        }
        Ok(())
    };
    let first = !path.exists();
    match shared.persist(|config| edit(config, first).map_err(|e| format!("{e:#}"))) {
        Ok(config) => Ok(config),
        Err(e) => {
            log::line(&format!("config.toml is not kept: {e}"));
            let mut config = Config::default();
            edit(&mut config, true)?;
            Ok(config)
        }
    }
}

/// For tests that give an engine gateway events: MessageLogger keeps one set of marks for the
/// whole process, and an engine clears it at its first event.
#[cfg(test)]
pub fn events_alone() -> std::sync::MutexGuard<'static, ()> {
    static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ALONE.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoecord_core::Val;

    fn new(files: &Path, all_off: bool) -> anyhow::Result<Engine> {
        super::new(files, all_off, Arc::new(Asks::new(asks)), |_, _| {})
    }

    fn dispatch(name: &str, data: serde_json::Value) -> Val {
        Val::from_json(serde_json::json!({"op": 0, "s": 1, "t": name, "d": data}))
    }

    #[test]
    fn a_deleted_message_stays_with_a_text_mark_and_goes_into_the_apps_folder() {
        let _alone = events_alone();
        let files = std::env::temp_dir().join(format!("phoecord-android-{}", std::process::id()));
        let engine = new(&files, false).unwrap();
        assert!(engine.wants_request("POST", "/science"), "NoTrack");
        assert!(engine.wants_gateway(), "MessageLogger");

        engine.on_dispatch(dispatch(
            "MESSAGE_CREATE",
            serde_json::json!({
                "id": "20", "channel_id": "10", "content": "hello",
                "author": {"id": "30", "username": "a"},
                "timestamp": "2026-12-25T00:00:00+00:00",
            }),
        ));
        assert!(
            !files.join("phoecord/plugins").exists(),
            "nothing is written for a new message"
        );
        let deleted = engine.on_dispatch(dispatch(
            "MESSAGE_DELETE",
            serde_json::json!({"id": "20", "channel_id": "10"}),
        ));
        assert!(deleted.changed && !deleted.drop);
        assert_eq!(deleted.payload.str_at(&["t"]), Some("MESSAGE_UPDATE"));
        let text = deleted.payload.str_at(&["d", "content"]).unwrap();
        assert!(text.starts_with("hello\n-# Deleted · "), "{text}");

        let folder = files.join("phoecord/plugins/message_logger");
        let log = std::fs::read_to_string(folder.join("messages.jsonl")).unwrap();
        assert_eq!(log.lines().count(), 1);

        // What it wants later: saving, which writes nothing while `keepAcrossRestarts` is off.
        let due = engine.shared.timers.next_due().unwrap();
        for (account, plugin, tag) in engine.shared.timers.take_due(due) {
            let effects = engine.fire_timer_as(account, &plugin, &tag);
            assert!(effects.locals.is_empty() && effects.frames.is_empty());
        }
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(&files).unwrap();
    }

    #[test]
    fn switches_are_kept_and_two_bad_starts_turn_them_off() {
        let files = std::env::temp_dir().join(format!("phoecord-switches-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&files);
        let on = |engine: &Engine| {
            ["no_track", MESSAGE_LOGGER, COMMANDS].map(|id| engine.cfg().is_enabled(id))
        };
        let engine = new(&files, false).unwrap();
        assert_eq!(on(&engine), [true, true, true]);
        engine
            .shared
            .persist_enabled(MESSAGE_LOGGER, false)
            .unwrap();
        assert_eq!(on(&new(&files, false).unwrap()), [true, false, true]);
        assert_eq!(on(&new(&files, true).unwrap()), [false, false, true]);
        assert_eq!(on(&new(&files, false).unwrap()), [false, false, true]);

        // Of a version that knew only the first two: the others are as on the desktop.
        std::fs::write(
            files.join("phoecord/config.toml"),
            "[plugins.message_logger]\nenabled = false\n",
        )
        .unwrap();
        let engine = new(&files, false).unwrap();
        let enabled = |engine: &Engine| -> Vec<String> {
            let ids = plugins().into_iter().map(|p| p.manifest().id.clone());
            ids.filter(|id| engine.cfg().is_enabled(id)).collect()
        };
        assert_eq!(enabled(&engine), ["no_track", BADGES]);
        // Two bad starts turn it off too, and who switched it off keeps it off.
        assert!(enabled(&new(&files, true).unwrap()).is_empty());
        engine.shared.persist_enabled("no_track", true).unwrap();
        engine.shared.persist_enabled(BADGES, true).unwrap();
        assert_eq!(enabled(&new(&files, false).unwrap()), ["no_track", BADGES]);
        engine.shared.persist_enabled(BADGES, false).unwrap();
        assert_eq!(enabled(&new(&files, false).unwrap()), ["no_track"]);
        // One that was switched on goes off with the rest after two bad starts, and only then.
        engine.shared.persist_enabled("clear_urls", true).unwrap();
        assert_eq!(
            enabled(&new(&files, false).unwrap()),
            ["no_track", "clear_urls"]
        );
        assert!(enabled(&new(&files, true).unwrap()).is_empty());

        std::fs::write(files.join("phoecord/config.toml"), "plugins = 1").unwrap();
        assert_eq!(on(&new(&files, false).unwrap()), [true, true, true]);
        assert!(files.join("phoecord/config.toml.bad").exists());
        assert_eq!(
            enabled(&new(&files, false).unwrap()),
            ["no_track", MESSAGE_LOGGER, BADGES]
        );
        std::fs::remove_dir_all(&files).unwrap();
    }

    /// What `/phoecord <sub> [id]` shows.
    fn run(engine: &Engine, sub: &str, id: &str) -> String {
        run_with(engine, sub, &[("id", id)])
    }

    fn run_with(engine: &Engine, sub: &str, options: &[(&str, &str)]) -> String {
        let option = |(name, value): &(&str, &str)| serde_json::json!({"type": 3, "name": name, "value": value});
        let options: Vec<_> = options.iter().map(option).collect();
        let mut body = Some(Val::from_json(serde_json::json!({
            "type": 2, "channel_id": "10", "nonce": "77",
            "data": {"name": "phoecord", "options": [{"type": 1, "name": sub, "options": options}]},
        })));
        let (_, effects) = engine.on_request("POST", "/interactions", &mut body);
        let config = Config::load(&engine.shared.config_path).unwrap();
        engine.apply(config);
        let shown = effects.locals.last().unwrap();
        shown.str_at(&["d", "content"]).unwrap().to_string()
    }

    #[test]
    fn gif_names_is_off_at_first_and_its_command_fills_its_list() {
        let files = std::env::temp_dir().join(format!("phoecord-gifs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&files);
        let engine = new(&files, false).unwrap();
        let save = [
            ("action", "save"),
            ("name", "cat"),
            ("url", "https://a.com/cat"),
        ];
        let sent = |engine: &Engine| {
            let mut body = Some(Val::from_json(serde_json::json!({"content": ":cat:"})));
            engine.on_request("POST", "/channels/10/messages", &mut body);
            body.unwrap()
                .str_at(&["content"])
                .map(String::from)
                .unwrap()
        };
        let off = run_with(&engine, "gifname", &save);
        assert!(off.contains("gif_names"), "says what is off: {off}");
        assert_eq!(sent(&engine), ":cat:");
        run(&engine, "toggle", "gif_names");
        assert_eq!(run_with(&engine, "gifname", &save), "Saved :cat:.");
        assert_eq!(sent(&engine), "https://a.com/cat");
        // Still there after the next start.
        drop(engine);
        assert_eq!(sent(&new(&files, false).unwrap()), "https://a.com/cat");
        std::fs::remove_dir_all(&files).unwrap();
    }

    #[test]
    fn blockword_fills_the_list_of_block_keywords() {
        let files = std::env::temp_dir().join(format!("phoecord-words-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&files);
        let engine = new(&files, false).unwrap();
        let add = [("action", "add"), ("word", "spoiler")];
        let off = run_with(&engine, "blockword", &add);
        assert!(off.contains("block_keywords"), "says what is off: {off}");
        run(&engine, "toggle", "block_keywords");
        assert_eq!(run_with(&engine, "blockword", &add), "Hidden: `spoiler`");
        let config = Config::load(&files.join("phoecord/config.toml")).unwrap();
        let words = config.plugins["block_keywords"].get("blockedWords");
        assert_eq!(words.and_then(|w| w.as_str()), Some("spoiler"));
        std::fs::remove_dir_all(&files).unwrap();
    }

    #[test]
    fn clienttheme_sets_the_colour_that_is_painted() {
        let files = std::env::temp_dir().join(format!("phoecord-colour-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&files);
        let engine = new(&files, false).unwrap();
        let painted = |engine: &Engine| crate::colors::paint(&engine.cfg());
        let theme = [("color", "midnight")];
        let off = run_with(&engine, "clienttheme", &theme);
        assert!(off.contains("client_theme"), "says what is off: {off}");
        assert_eq!(painted(&engine), None);
        run(&engine, "toggle", "client_theme");
        assert!(painted(&engine).is_some());
        let said = run_with(&engine, "clienttheme", &theme);
        assert!(
            said.contains("`midnight`") && said.contains("open it again"),
            "{said}"
        );
        assert_eq!(painted(&engine), Paint::parse("midnight"));
        run_with(&engine, "clienttheme", &[("color", "#1A2B4C")]);
        assert_eq!(painted(&engine), Paint::parse("1a2b4c"));
        // Two bad starts in a row switch it off with the rest.
        assert_eq!(painted(&new(&files, true).unwrap()), None);
        std::fs::remove_dir_all(&files).unwrap();
    }

    #[test]
    fn keywords_and_lost_friends_become_notices() {
        let _alone = events_alone();
        let files = std::env::temp_dir().join(format!("phoecord-notices-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&files);
        let notices = Arc::new(std::sync::Mutex::new(Vec::new()));
        let kept = notices.clone();
        let notifier = move |title: &str, body: &str| {
            kept.lock().unwrap().push(format!("{title} / {body}"));
        };
        let net = Arc::new(Asks::new(asks));
        let engine = super::new(&files, false, net, notifier).unwrap();
        let take = || std::mem::take(&mut *notices.lock().unwrap());
        for id in ["keyword_notify", "relationship_notifier"] {
            run(&engine, "toggle", id);
        }
        // As a client with a cache gets it: the server without its name.
        engine.on_dispatch(dispatch(
            "READY",
            serde_json::json!({
                "user": {"id": "1", "username": "me"},
                "guilds": [{"id": "10", "data_mode": "partial"}],
                "relationships": [{"id": "3", "type": 1, "user": {"id": "3", "username": "bo"}}],
            }),
        ));
        let message = |id: &str| {
            let author = serde_json::json!({"id": "3", "username": "bo"});
            let data = serde_json::json!({
                "id": id, "guild_id": "10", "channel_id": "20", "content": "a cat", "author": author,
            });
            engine.on_dispatch(dispatch("MESSAGE_CREATE", data));
        };
        let add = [("action", "add"), ("word", "cat")];
        let said = run_with(&engine, "keyword", &add);
        assert!(said.contains("`cat`") && said.contains("No server is watched"));
        message("5");
        assert!(take().is_empty());
        // The page's choice, as a press on it saves it.
        let all = |c: &mut Config| {
            c.set_plugin_setting("keyword_notify", "scope", "all".into())
                .map_err(|e| e.to_string())
        };
        engine.apply(engine.shared.persist(all).unwrap());
        message("6");
        assert_eq!(take(), ["\"cat\" in server 10 / bo: a cat"]);
        assert!(run(&engine, "keywords", "").contains("/channels/10/20/6"));

        let gone = serde_json::json!({"id": "3", "type": 1});
        engine.on_dispatch(dispatch("RELATIONSHIP_REMOVE", gone));
        engine.on_dispatch(dispatch("GUILD_DELETE", serde_json::json!({"id": "10"})));
        let told = take();
        assert_eq!(told[0], "Friend removed / bo is no longer your friend.");
        assert!(told[1].contains("server 10"), "{told:?}");
        std::fs::remove_dir_all(&files).unwrap();
    }

    #[test]
    fn silent_makes_the_next_message_silent_once() {
        let files = std::env::temp_dir().join(format!("phoecord-silent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&files);
        let engine = new(&files, false).unwrap();
        let flags = || {
            let mut body = Some(Val::from_json(serde_json::json!({"content": "hi"})));
            engine.on_request("POST", "/channels/10/messages", &mut body);
            body.unwrap().get("flags").and_then(Val::as_i64)
        };
        assert!(run(&engine, "silent", "").contains("is off"));
        assert_eq!(flags(), None);
        run(&engine, "toggle", "silent_message_toggle");
        assert_eq!(flags(), None, "switched on it does nothing by itself");
        assert!(run(&engine, "silent", "").contains("**on**"));
        assert_eq!((flags(), flags()), (Some(1 << 12), None));
        std::fs::remove_dir_all(&files).unwrap();
    }

    #[test]
    fn the_settings_page_shows_what_the_command_lists() {
        let ids: Vec<&str> = shown().iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids.len(), plugins().len());
        assert!(!ids.contains(&COMMANDS));
        let text = |id| &shown().iter().find(|p| p.id == id).unwrap().description;
        assert!(text("no_track").contains("still go out on Android"));
        for id in NEEDS_READY {
            let restart = text(id);
            assert!(restart.contains("opened again") && !restart.contains(".."));
        }
    }

    #[test]
    fn the_command_lists_and_switches_every_plugin() {
        let files = std::env::temp_dir().join(format!("phoecord-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&files);
        let engine = new(&files, false).unwrap();
        let list = run(&engine, "plugins", "");
        assert!(list.contains("still go out on Android"), "{list}");
        for plugin in plugins() {
            let id = &plugin.manifest().id;
            assert!(list.contains(&format!("`{id}`")), "{id} in {list}");
            let was = engine.cfg().is_enabled(id);
            assert_eq!(
                was,
                ["no_track", MESSAGE_LOGGER, BADGES].contains(&id.as_str()),
                "{id}"
            );
            let said = run(&engine, "toggle", id);
            assert_eq!(engine.cfg().is_enabled(id), !was, "{said}");
            let waits = opens_again(id);
            assert_eq!(said.contains("opened again"), waits, "{said}");
            assert!(!said.contains("Ctrl"), "{said}");
        }
        for (lang, text) in RESTART {
            let said = engine
                .shared
                .strings
                .t(COMMANDS, lang, "toggle-reconnect", &[]);
            assert_eq!(said, text);
            // The rest of the file is still there.
            let on = engine
                .shared
                .strings
                .t(COMMANDS, lang, "toggle-on", &[("id", "x")]);
            assert!(on.contains("`x`"), "{on}");
        }
        std::fs::remove_dir_all(&files).unwrap();
    }
}
