//! The plugin engine as it runs on Android: which plugins, which settings, which folder.

use std::path::Path;
use std::sync::Arc;

use phoecord_core::{EventKind, Plugin};
use phoecord_plugin_runtime::Chain;
use phoecord_plugins::commands::{Commands, PluginInfo};
use phoecord_plugins::message_logger::{MessageLogger, PLUGIN_ID as MESSAGE_LOGGER};
use phoecord_plugins::no_track::NoTrack;
use phoecord_transport::Engine;
use phoecord_transport::config::Config;
use phoecord_transport::host::{NoNetwork, Shared};

use crate::{counts, log};

/// The plugin behind `/phoecord`, the only switch there is here.
const COMMANDS: &str = "commands";

/// NoTrack and MessageLogger, with their files in `<files>/phoecord/plugins`, and `/phoecord
/// plugins` and `/phoecord toggle` to switch them (5.2.3). What is on is kept in
/// `<files>/phoecord/config.toml`; both are on at first. `all_off` switches both off there, as the
/// user would, so that they can be switched on again one by one.
///
/// MessageLogger has marks of its own that no interface shows, so it writes "Deleted" and the
/// earlier versions into the message's text. Phoenix's own message cache stays closed to it
/// (`phoenix_store::set_data_dir`): a second SQLite in the process that opens and closes that
/// file takes away the locks Discord's SQLite holds on it, since a process's `fcntl` locks end
/// with the first descriptor closed.
pub fn new(files: &Path, all_off: bool) -> anyhow::Result<Engine> {
    let mut shared = Shared::with_network_and_notifier(
        files.join("phoecord").join("plugins"),
        Arc::new(NoNetwork),
        Box::new(|title, _| log::line(&format!("notice: {title}"))),
    );
    shared.config_path = files.join("phoecord").join("config.toml");
    phoecord_plugins::register_strings(&shared.strings);
    // Left unset, the engine asks the way a desktop is asked.
    shared.set_os_language(Some("en".into()));
    let mut plugins: Vec<Box<dyn Plugin>> =
        vec![Box::new(NoTrack::new()), Box::new(MessageLogger::new())];
    let switches: Vec<PluginInfo> = plugins
        .iter()
        .map(|p| PluginInfo {
            // The bridge reads the gateway from the start: no switch waits for a reconnect.
            gateway: false,
            ..PluginInfo::of(&**p)
        })
        .collect();
    let ids: Vec<String> = switches.iter().map(|p| p.id.clone()).collect();
    plugins.push(Box::new(Commands::new(switches)));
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

#[cfg(test)]
mod tests {
    use super::*;
    use phoecord_core::Val;

    fn dispatch(name: &str, data: serde_json::Value) -> Val {
        Val::from_json(serde_json::json!({"op": 0, "s": 1, "t": name, "d": data}))
    }

    #[test]
    fn a_deleted_message_stays_with_a_text_mark_and_goes_into_the_apps_folder() {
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

        std::fs::write(files.join("phoecord/config.toml"), "plugins = 1").unwrap();
        assert_eq!(on(&new(&files, false).unwrap()), [true, true, true]);
        assert!(files.join("phoecord/config.toml.bad").exists());
        std::fs::remove_dir_all(&files).unwrap();
    }
}
