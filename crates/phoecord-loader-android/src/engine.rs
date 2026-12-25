//! The plugin engine as it runs on Android: which plugins, which settings, which folder.

use std::path::Path;
use std::sync::Arc;

use phoecord_core::EventKind;
use phoecord_plugin_runtime::Chain;
use phoecord_plugins::message_logger::{MessageLogger, PLUGIN_ID as MESSAGE_LOGGER};
use phoecord_plugins::no_track::NoTrack;
use phoecord_transport::Engine;
use phoecord_transport::config::Config;
use phoecord_transport::host::{NoNetwork, Shared};

use crate::{counts, log};

/// NoTrack and MessageLogger, with their files in `<files>/phoecord/plugins`. NoTrack is on by
/// default; MessageLogger is switched on here until there are switches (5.2.3). Every other
/// setting is its default.
///
/// MessageLogger has marks of its own that no interface shows, so it writes "Deleted" and the
/// earlier versions into the message's text. Phoenix's own message cache stays closed to it
/// (`phoenix_store::set_data_dir`): a second SQLite in the process that opens and closes that
/// file takes away the locks Discord's SQLite holds on it, since a process's `fcntl` locks end
/// with the first descriptor closed.
pub fn new(files: &Path) -> anyhow::Result<Engine> {
    let shared = Shared::with_network_and_notifier(
        files.join("phoecord").join("plugins"),
        Arc::new(NoNetwork),
        Box::new(|title, _| log::line(&format!("notice: {title}"))),
    );
    phoecord_plugins::register_strings(&shared.strings);
    // Left unset, the engine asks the way a desktop is asked.
    shared.set_os_language(Some("en".into()));
    let chain = Chain::new(vec![
        Box::new(NoTrack::new()),
        Box::new(MessageLogger::new()),
    ]);
    let mut config = Config::default();
    config.set_enabled(MESSAGE_LOGGER, true)?;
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
        let engine = new(&files).unwrap();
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
        assert!(!files.exists(), "nothing is written for a new message");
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
}
