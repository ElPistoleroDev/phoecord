//! FakeDeafen's layouts (P.98) on real Phoenix executables, offline: the voice row's flags and the
//! voice menu's. Runs only when `PHOECORD_PHOENIX_EXE` names one or more local `Discord.exe` files
//! (separated like `PATH`); client binaries never go into the repository.

#![cfg(all(feature = "file", desktop_locators))]

use phoecord_sigs::{
    file::BinaryFile,
    index::{Index, Isa},
    table::voice,
};

#[test]
fn the_voice_rows_flags_are_decoded_on_the_given_builds() {
    let Some(paths) = std::env::var_os("PHOECORD_PHOENIX_EXE") else {
        eprintln!("PHOECORD_PHOENIX_EXE is not set: nothing to check");
        return;
    };
    for path in std::env::split_paths(&paths) {
        let name = path.display().to_string();
        let data = std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let parsed = BinaryFile::parse(&name, &data).unwrap_or_else(|e| panic!("{e}"));
        let ix = Index::new(parsed.image(), Isa::X86_64 { win64: true });
        let row = voice::voice_row(&ix);
        eprintln!("{name}: {row:x?}, menu {:x?}", voice::voice_menu(&ix));
        let row = row.unwrap_or_else(|e| panic!("{name}: {e}"));
        // As decoded by hand on Stable 2.0.101652 and 2.0.101989 and Canary 2.0.102037.
        assert_eq!((row.self_mute, row.self_deaf), (0x71, 0x72), "{name}");
        assert!(row.last < 0x100, "{name}: {row:x?}");
    }
}
