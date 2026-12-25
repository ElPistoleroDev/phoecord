//! The Android event table on real builds, offline. Runs only when `PHOECORD_PHOENIX_ANDROID` names
//! one or more local `libapp.so` files (separated like `PATH`): client binaries never go into the
//! repository.

#![cfg(feature = "file")]

use phoecord_sigs::{android_events, file::BinaryFile};

#[test]
fn the_event_table_is_found_on_the_given_android_builds() {
    let Some(paths) = std::env::var_os("PHOECORD_PHOENIX_ANDROID") else {
        eprintln!("PHOECORD_PHOENIX_ANDROID is not set: nothing to check");
        return;
    };
    for path in std::env::split_paths(&paths) {
        let name = path.display().to_string();
        let data = std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let parsed = BinaryFile::parse(&name, &data).unwrap_or_else(|e| panic!("{e}"));
        let events =
            android_events::events(parsed.image()).unwrap_or_else(|e| panic!("{name}: {e}"));
        eprintln!("{name}: {} events", events.len());
        for needed in android_events::NEEDED {
            let event = events.iter().find(|event| event.name == needed).unwrap();
            eprintln!(
                "  {needed}: slot {:#x}, handler {:#x}",
                event.slot, event.handler
            );
        }
    }
}
