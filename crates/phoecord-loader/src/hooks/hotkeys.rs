//! The global hotkeys of the plugins that have one (InstantScreenshare, VoiceTimeMachine): one
//! thread registers them all with Windows (`RegisterHotKey`), follows `config.toml` for each and
//! tells the plugin's part of a press.
//!
//! A hotkey another program has, or one that cannot be read, is said once and tried again at every
//! look: that program may let it go. Two plugins with the same keys: the first keeps them, the
//! second hears that they are taken.

// The thread is Windows x64 only; the rest is tested everywhere.
#![cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]

use phoecord_transport::config::Config;

/// `MOD_ALT`, `MOD_CONTROL`, `MOD_SHIFT` and `MOD_WIN` of `RegisterHotKey`.
pub const ALT: u32 = 1;
pub const CTRL: u32 = 2;
pub const SHIFT: u32 = 4;
pub const WIN: u32 = 8;

/// A global hotkey: `RegisterHotKey`'s modifiers and virtual key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub mods: u32,
    pub vk: u32,
}

/// Reads `ctrl+alt+shift+g`: any of Ctrl, Alt, Shift and Win with one letter, digit or F1 to F24,
/// in any case and with spaces. `None` for anything else, and for a key that would be taken from
/// typing: a letter or digit needs Ctrl, Alt or Win, F1 to F12 any modifier.
pub fn parse_hotkey(text: &str) -> Option<Hotkey> {
    let (mut mods, mut vk) = (0, None);
    for part in text.split('+') {
        let part = part.trim().to_ascii_lowercase();
        let modifier = match part.as_str() {
            "ctrl" | "control" => CTRL,
            "alt" => ALT,
            "shift" => SHIFT,
            "win" | "super" | "meta" => WIN,
            _ => 0,
        };
        if modifier != 0 {
            mods |= modifier;
            continue;
        }
        let key = match part.as_bytes() {
            [c] if c.is_ascii_alphanumeric() => u32::from(c.to_ascii_uppercase()),
            [b'f', digits @ ..] if (1..=2).contains(&digits.len()) => {
                let n: u32 = part[1..].parse().ok().filter(|n| (1..=24).contains(n))?;
                0x70 + n - 1
            }
            _ => return None,
        };
        if vk.replace(key).is_some() {
            return None;
        }
    }
    let vk = vk?;
    let enough = match vk {
        0x70..=0x7B => mods != 0,
        0x7C.. => true,
        _ => mods & (CTRL | ALT | WIN) != 0,
    };
    enough.then_some(Hotkey { mods, vk })
}

/// A plugin's part.
pub trait Feature: Send {
    /// The plugin's id, for the log.
    fn id(&self) -> &'static str;
    /// Takes the settings of `config`, at first and whenever the file changed; the hotkey wanted
    /// now, empty for none.
    fn follow(&mut self, config: &Config) -> String;
    /// The hotkey was pressed. On the hotkeys' thread: it must not wait for anything.
    fn pressed(&mut self);
    /// `hotkey` is taken or not valid; said once until it changes.
    fn refused(&mut self, hotkey: &str);
}

/// Windows' side.
pub trait Registry {
    fn register(&mut self, id: i32, key: Hotkey) -> bool;
    fn unregister(&mut self, id: i32);
}

struct Slot {
    feature: Box<dyn Feature>,
    hotkey: String,
    held: bool,
    refused: bool,
}

/// The features, each with its own hotkey id: its place, from 1.
#[derive(Default)]
pub struct Table {
    slots: Vec<Slot>,
}

impl Table {
    pub fn add(&mut self, feature: Box<dyn Feature>) {
        self.slots.push(Slot {
            feature,
            hotkey: String::new(),
            held: false,
            refused: false,
        });
    }

    /// Gives `config` to every feature; a hotkey that changed is let go.
    pub fn follow(&mut self, config: &Config, registry: &mut dyn Registry) {
        for (id, slot) in (1..).zip(&mut self.slots) {
            let hotkey = slot.feature.follow(config).trim().to_string();
            if hotkey != slot.hotkey {
                if std::mem::take(&mut slot.held) {
                    registry.unregister(id);
                }
                slot.refused = false;
                slot.hotkey = hotkey;
            }
        }
    }

    /// Asks Windows for each hotkey that is wanted and not held.
    pub fn register(&mut self, registry: &mut dyn Registry, log: &dyn Fn(&str)) {
        for (id, slot) in (1..).zip(&mut self.slots) {
            if slot.held || slot.hotkey.is_empty() {
                continue;
            }
            let name = slot.feature.id();
            let key = &slot.hotkey;
            slot.held = parse_hotkey(key).is_some_and(|k| registry.register(id, k));
            if slot.held {
                log(&format!("{name}: hotkey {key} on"));
            } else if !std::mem::replace(&mut slot.refused, true) {
                log(&format!("{name}: hotkey {key} is taken or not valid"));
                slot.feature.refused(key);
            }
        }
    }

    /// Hotkey `id` was pressed.
    pub fn pressed(&mut self, id: usize) {
        let slot = id.checked_sub(1).and_then(|i| self.slots.get_mut(i));
        if let Some(slot) = slot.filter(|s| s.held) {
            slot.feature.pressed();
        }
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub use win::add;

#[cfg(all(windows, target_arch = "x86_64"))]
mod win {
    use super::{Feature, Hotkey, Registry, Table};
    use phoecord_transport::config::Config;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};
    use std::time::SystemTime;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetMessageW, MSG, SetTimer, WM_HOTKEY, WM_TIMER,
    };

    /// How often the config is looked at, in milliseconds.
    const LOOK_EVERY: u32 = 2_000;

    /// The features the thread has not taken up yet, and whether it runs.
    static NEW: Mutex<(Vec<Box<dyn Feature>>, bool)> = Mutex::new((Vec::new(), false));

    /// Adds `feature`, whose settings are in the file `config`; the first one starts the thread.
    /// `false` when there is none.
    pub fn add(feature: Box<dyn Feature>, config: PathBuf, log: fn(&str)) -> bool {
        let mut new = NEW.lock().unwrap_or_else(PoisonError::into_inner);
        if !new.1 {
            new.1 = std::thread::Builder::new()
                .name("phoecord-hotkeys".into())
                .spawn(move || run(&config, log))
                .is_ok();
        }
        if new.1 {
            new.0.push(feature);
        }
        new.1
    }

    /// What tells one version of the config file from another.
    fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
        let meta = std::fs::metadata(path).ok()?;
        Some((meta.modified().ok()?, meta.len()))
    }

    /// The hotkeys of this thread, without a window.
    struct Thread;

    impl Registry for Thread {
        fn register(&mut self, id: i32, key: Hotkey) -> bool {
            // SAFETY: a hotkey of this thread, without a window.
            unsafe {
                RegisterHotKey(std::ptr::null_mut(), id, key.mods | MOD_NOREPEAT, key.vk) != 0
            }
        }

        fn unregister(&mut self, id: i32) {
            // SAFETY: this thread registered it.
            unsafe { UnregisterHotKey(std::ptr::null_mut(), id) };
        }
    }

    fn run(config: &Path, log: fn(&str)) {
        let mut table = Table::default();
        let mut seen = None;
        // SAFETY: a timer of this thread, without a window or a callback.
        unsafe { SetTimer(std::ptr::null_mut(), 0, LOOK_EVERY, None) };
        loop {
            let new = std::mem::take(&mut NEW.lock().unwrap_or_else(PoisonError::into_inner).0);
            let added = !new.is_empty();
            new.into_iter().for_each(|f| table.add(f));
            let file = stamp(config);
            // A file that cannot be read keeps the settings in force.
            if (added || file != seen)
                && let Ok(cfg) = Config::load(config)
            {
                seen = file;
                table.follow(&cfg, &mut Thread);
            }
            table.register(&mut Thread, &log);
            let mut msg = MSG::default();
            loop {
                // SAFETY: this thread's own queue. 0 is WM_QUIT, -1 an error: both end it, and
                // Windows gives the hotkeys back with the thread.
                if unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } <= 0 {
                    return;
                }
                match msg.message {
                    WM_HOTKEY => table.pressed(msg.wParam),
                    WM_TIMER => break,
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    /// The desktop: who has which keys, 0 for another program.
    #[derive(Default)]
    struct Desktop(HashMap<(u32, u32), i32>);

    impl Registry for Desktop {
        fn register(&mut self, id: i32, key: Hotkey) -> bool {
            let place = (key.mods, key.vk);
            let free = !self.0.contains_key(&place);
            if free {
                self.0.insert(place, id);
            }
            free
        }
        fn unregister(&mut self, id: i32) {
            self.0.retain(|_, of| *of != id);
        }
    }

    /// Reads its hotkey from its plugin's table and notes what it is told.
    struct Fake(&'static str, Arc<Mutex<Vec<String>>>);

    impl Feature for Fake {
        fn id(&self) -> &'static str {
            self.0
        }
        fn follow(&mut self, config: &Config) -> String {
            let table = config.plugins.get(self.0);
            let key = table.and_then(|t| t.get("hotkey"));
            key.and_then(|k| k.as_str()).unwrap_or_default().into()
        }
        fn pressed(&mut self) {
            self.1.lock().unwrap().push(format!("{} pressed", self.0));
        }
        fn refused(&mut self, hotkey: &str) {
            self.1
                .lock()
                .unwrap()
                .push(format!("{} refused {hotkey}", self.0));
        }
    }

    fn two() -> (Table, Arc<Mutex<Vec<String>>>) {
        let said = Arc::<Mutex<Vec<String>>>::default();
        let mut table = Table::default();
        table.add(Box::new(Fake("a", said.clone())));
        table.add(Box::new(Fake("b", said.clone())));
        (table, said)
    }

    fn config(a: &str, b: &str) -> Config {
        toml::from_str(&format!(
            "[plugins.a]\nhotkey = \"{a}\"\n[plugins.b]\nhotkey = \"{b}\""
        ))
        .unwrap()
    }

    fn take(said: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
        std::mem::take(&mut said.lock().unwrap())
    }

    #[test]
    fn hotkeys_are_read_and_typing_keys_refused() {
        let key = |mods, vk| Some(Hotkey { mods, vk });
        assert_eq!(
            parse_hotkey("ctrl+alt+shift+g"),
            key(CTRL | ALT | SHIFT, 0x47)
        );
        assert_eq!(parse_hotkey(" Win + 7 "), key(WIN, 0x37));
        assert_eq!(parse_hotkey("shift+F9"), key(SHIFT, 0x78));
        assert_eq!(parse_hotkey("f13"), key(0, 0x7C));
        assert_eq!(parse_hotkey("ctrl+f24"), key(CTRL, 0x87));
        for bad in [
            "",
            "g",
            "shift+g",
            "f9",
            "ctrl",
            "ctrl+",
            "ctrl+a+b",
            "ctrl+f25",
            "ctrl+f0",
            "ctrl+f+9",
            "ctrl+é",
            "ctrl+space",
        ] {
            assert_eq!(parse_hotkey(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn two_plugins_have_their_own_hotkeys() {
        let (mut table, said) = two();
        let mut desktop = Desktop::default();
        table.follow(&config("ctrl+alt+g", " ctrl+alt+r "), &mut desktop);
        table.register(&mut desktop, &|_| {});
        table.pressed(1);
        table.pressed(2);
        table.pressed(0);
        table.pressed(3);
        assert_eq!(take(&said), ["a pressed", "b pressed"]);
        // One changes: the other keeps its own.
        table.follow(&config("ctrl+alt+g", "f13"), &mut desktop);
        table.register(&mut desktop, &|_| {});
        assert_eq!(desktop.0, HashMap::from([((3, 0x47), 1), ((0, 0x7C), 2)]));
        // One goes.
        table.follow(&config("", "f13"), &mut desktop);
        table.register(&mut desktop, &|_| {});
        table.pressed(1);
        table.pressed(2);
        assert_eq!(take(&said), ["b pressed"]);
    }

    #[test]
    fn the_same_keys_go_to_the_first_and_the_second_is_told_once() {
        let (mut table, said) = two();
        let mut desktop = Desktop::default();
        let same = config("ctrl+g", "ctrl+g");
        for _ in 0..3 {
            table.follow(&same, &mut desktop);
            table.register(&mut desktop, &|_| {});
        }
        assert_eq!(take(&said), ["b refused ctrl+g"]);
        table.pressed(2);
        assert_eq!(take(&said), [""; 0], "it holds none");
        // Free again: taken at the next look, without a change of the settings.
        table.follow(&config("", "ctrl+g"), &mut desktop);
        table.register(&mut desktop, &|_| {});
        table.pressed(2);
        assert_eq!(take(&said), ["b pressed"]);
    }

    #[test]
    fn a_key_of_another_program_is_said_once_and_taken_when_it_is_free() {
        let (mut table, said) = two();
        let mut desktop = Desktop(HashMap::from([((2, 0x47), 0)]));
        table.follow(&config("ctrl+g", "g"), &mut desktop);
        let log = Mutex::new(Vec::new());
        for _ in 0..3 {
            table.register(&mut desktop, &|l| log.lock().unwrap().push(l.to_string()));
        }
        assert_eq!(take(&said), ["a refused ctrl+g", "b refused g"]);
        assert_eq!(log.lock().unwrap().len(), 2);
        desktop.0.clear();
        table.register(&mut desktop, &|_| {});
        table.pressed(1);
        assert_eq!(take(&said), ["a pressed"]);
    }
}
