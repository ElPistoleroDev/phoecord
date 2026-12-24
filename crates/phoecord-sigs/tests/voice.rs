//! FakeDeafen's layouts (P.98) on real Phoenix executables, offline: the voice row's flags and the
//! voice menu's, and the layer CallTimer's card is drawn on in the new channel list. Runs only when `PHOECORD_PHOENIX_EXE` names one or more local `Discord.exe` files
//! (separated like `PATH`), or `PHOECORD_PHOENIX_ELF` Linux ones (`bin/discord-phoenix`); client
//! binaries never go into the repository.

#![cfg(all(feature = "file", desktop_locators))]

use phoecord_sigs::{
    file::BinaryFile,
    index::{Index, Isa},
    table::{voice, voice_over},
};

/// Checks the layouts on each file `var` names; `menu` is what the voice menu's flag has to be.
fn on_builds(var: &str, isa: Isa, menu: Option<usize>) {
    let Some(paths) = std::env::var_os(var) else {
        eprintln!("{var} is not set: nothing to check");
        return;
    };
    for path in std::env::split_paths(&paths) {
        let name = path.display().to_string();
        let data = std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let parsed = BinaryFile::parse(&name, &data).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(parsed.desktop_isa(), Some(isa), "{name}");
        let ix = Index::new(parsed.image(), isa);
        let row = voice::voice_row(&ix);
        let flag = voice::voice_menu(&ix);
        let list = voice::list_row(&ix, &row);
        let channel = voice::voice_menu_channel(&ix);
        eprintln!("{name}: {row:x?}, menu {flag:x?}, list row {list:x?}, channel {channel:x?}");
        let over = voice_over::voice_row_over(&ix);
        eprintln!("  over {over:x?}");
        let row = row.unwrap_or_else(|e| panic!("{name}: {e}"));
        // As decoded by hand on Stable 2.0.101652 and 2.0.101989 and Canary 2.0.102037, and on
        // Linux 2.0.101989 and 2.0.102037.
        assert_eq!((row.self_mute, row.self_deaf), (0x71, 0x72), "{name}");
        assert!(row.last < 0x80, "{name}: {row:x?}");
        // A Windows build with the new channel list has the layer over its rows, as decoded by
        // hand on Stable 2.0.102170.
        if list.is_ok() && isa == (Isa::X86_64 { win64: true }) {
            assert_eq!(over.map(|over| over.user), Ok(0x70), "{name}");
        }
        // Told by their options, seen live on Windows Stable 2.0.102170.
        if list.is_ok() {
            assert_eq!(channel, Ok(0x70), "{name}");
        }
        if menu.is_some() {
            assert_eq!(flag.ok(), menu, "{name}");
        }
    }
}

#[test]
fn the_voice_rows_flags_are_decoded_on_the_given_builds() {
    // Not every Windows build names the voice menu where it is looked for (not 2.0.101652).
    on_builds("PHOECORD_PHOENIX_EXE", Isa::X86_64 { win64: true }, None);
}

#[test]
fn the_voice_rows_flags_are_decoded_on_the_given_linux_builds() {
    on_builds(
        "PHOECORD_PHOENIX_ELF",
        Isa::X86_64 { win64: false },
        Some(0xb6),
    );
}
