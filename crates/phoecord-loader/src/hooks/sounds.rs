//! The client's own sounds, changed on their way to the thread that plays them:
//! NotificationVolume (P.103).
//!
//! Phoenix asks its sound thread for a sound with a command built on the caller's stack and one
//! `send` function (`phoecord_sigs::locate::sounds`). The detour on `send` looks at the command's
//! tag: a one-shot sound (`Play`) or the looped call tone (`Ring`) has its volume, the `f32` the
//! client asks for, multiplied by the share of its [`Kind`] before the original runs. Every other
//! command (stopping a sound, soundboard sounds, soundmoji, the settings page's previews) and
//! voice and video are passed on as they are.
//!
//! A sound is never made louder: a share is 0 to 100 percent, and a volume that is not a number
//! from 0 to 1, as the client clamps it, is left alone.
//!
//! Windows x64 and Linux x86-64. `[plugins.notification_volume]`, off by default: `enabled` is
//! read when the client starts, the shares again after each edit of the settings page.

use phoecord_sigs::locate::sounds::SoundCommands;
use phoecord_transport::config::Config;
use std::sync::atomic::{AtomicU8, Ordering};

/// The plugin's table in `config.toml`.
pub const ID: &str = "notification_volume";

/// What a sound is for; each kind has its own volume setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A new message or a mention, in any sound pack.
    Notification,
    /// The tone of a call, incoming or outgoing.
    Call,
    /// The rest: joining and leaving, muting, streams, push to talk.
    Other,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Notification, Kind::Call, Kind::Other];

    /// The kind of the sound `name`, with or without its `sounds/`: `message1`, `lofi_message1`,
    /// `halloween_call_calling`, `user_join`.
    pub fn of(name: &str) -> Kind {
        let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
        if has(&["call_ringing", "call_calling"]) {
            Kind::Call
        } else if has(&["message", "mention"]) {
            Kind::Notification
        } else {
            Kind::Other
        }
    }

    /// The setting with this kind's share; the first is Vencord's own.
    pub fn setting(self) -> &'static str {
        match self {
            Kind::Notification => "notificationVolume",
            Kind::Call => "callVolume",
            Kind::Other => "otherVolume",
        }
    }
}

/// The percent of the client's volume each [`Kind`] plays at.
static SHARES: [AtomicU8; 3] = [const { AtomicU8::new(100) }; 3];

/// The share `config` sets for `kind`: 0 to 100, and 100 without a number or with the plugin off.
pub fn share_in(config: &Config, kind: Kind) -> u8 {
    if !config.is_enabled(ID) {
        return 100;
    }
    let value = config
        .plugins
        .get(ID)
        .and_then(|t| t.get(kind.setting()))
        .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)));
    match value {
        Some(v) if v.is_finite() => v.round().clamp(0.0, 100.0) as u8,
        _ => 100,
    }
}

/// Takes the shares of `config`.
pub fn apply(config: &Config) {
    for kind in Kind::ALL {
        SHARES[kind as usize].store(share_in(config, kind), Ordering::Relaxed);
    }
}

fn share(kind: Kind) -> u8 {
    SHARES[kind as usize].load(Ordering::Relaxed)
}

/// `volume` at `percent` of itself; `None` to leave it: at 100, and when it is no volume the
/// client would ask for.
pub fn scaled(volume: f32, percent: u8) -> Option<f32> {
    ((0.0..=1.0).contains(&volume) && percent < 100).then(|| volume * f32::from(percent) / 100.0)
}

/// The most a command is long.
const COMMAND: usize = 0x80;

/// Whether the offsets of `at` lie inside a command, where their fields can be.
pub fn fits(at: &SoundCommands) -> bool {
    let field = |offset: usize, len: usize, align: usize| {
        offset >= 8 && offset.is_multiple_of(align) && offset + len <= COMMAND
    };
    field(at.play.name, 24, 8)
        && field(at.play.volume, 4, 4)
        && field(at.ring.name, 16, 8)
        && field(at.ring.volume, 4, 4)
        && at.play.tag != at.ring.tag
}

/// Longer than any sound's name.
const MOST_NAME: usize = 128;

/// The text of `len` bytes at `ptr`.
///
/// # Safety
/// When `ptr` is not null, `len` bytes at it must be readable for as long as the text is used.
unsafe fn text<'a>(ptr: *const u8, len: usize) -> Option<&'a str> {
    if ptr.is_null() || len > MOST_NAME {
        return None;
    }
    // SAFETY: the caller's contract.
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(ptr, len) }).ok()
}

/// Turns the volume in `command` down to its kind's share.
///
/// # Safety
/// `command` must be a live command of the client, laid out as `at` says, and `at` must [`fits`].
pub unsafe fn turn_down(at: &SoundCommands, command: *mut u8) {
    if command.is_null() {
        return;
    }
    // SAFETY: every command opens with its tag, and the offsets of a `Play` and a `Ring` are
    // read only in one of that tag.
    unsafe {
        let word = |offset: usize| command.add(offset).cast::<usize>().read_unaligned();
        let tag = command.cast::<u64>().read_unaligned();
        let (kind, volume) = if tag == at.ring.tag {
            (Kind::Call, at.ring.volume)
        } else if tag == at.play.tag {
            // A `String`: capacity, pointer, length.
            let name = text(word(at.play.name + 8) as *const u8, word(at.play.name + 16));
            let Some(name) = name.and_then(|n| n.strip_prefix("sounds/")) else {
                return;
            };
            (Kind::of(name), at.play.volume)
        } else {
            return;
        };
        let volume = command.add(volume).cast::<f32>();
        if let Some(turned) = scaled(volume.read_unaligned(), share(kind)) {
            volume.write_unaligned(turned);
        }
    }
}

#[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
pub use install::prepare_configured;

#[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
mod install {
    use super::{ID, Kind};
    use crate::hook::{HookError, HookSet};
    use crate::log::Logger;
    use phoecord_sigs::locate::sounds::SoundCommands;
    use phoecord_transport::config::Config;
    use std::panic::{self, AssertUnwindSafe};
    use std::sync::OnceLock;

    /// `fn(command: *mut Command)`; the return register is passed on, whatever it holds.
    type SendFn = unsafe extern "C-unwind" fn(*mut u8) -> usize;

    struct State {
        original: usize,
        at: SoundCommands,
    }

    static STATE: OnceLock<State> = OnceLock::new();

    /// Prepares the detour in `set` when `config` switches a plugin of this module on, from the
    /// structural `sounds` target of the client at `base`, and takes the shares. Logs why not;
    /// returns what to log once the set is installed.
    ///
    /// # Safety
    /// `base` must be the load address of the image the structural locators ran on.
    pub unsafe fn prepare_configured(
        log: &Logger,
        set: &mut HookSet,
        base: usize,
        config: &Config,
    ) -> Option<String> {
        if !config.is_enabled(ID) || crate::hooks::skip::skipped("sounds") {
            return None;
        }
        let found = match crate::structural::current().map(|s| &s.targets.sounds) {
            Some(Ok(found)) => *found,
            Some(Err(e)) => {
                log.log(&format!("{ID}: off ({e})"));
                return None;
            }
            None => {
                log.log(&format!("{ID}: off (no structural locators on this build)"));
                return None;
            }
        };
        if !super::fits(&found) {
            log.log(&format!(
                "{ID}: off (no sound command has this layout: {found:x?})"
            ));
            return None;
        }
        super::apply(config);
        let at = SoundCommands {
            send: base + found.send,
            ..found
        };
        // SAFETY: the sender is the unique match of its locator in this image, with the layout
        // the locator read from the functions that build the commands, checked above.
        if let Err(e) = unsafe { prepare(set, at) } {
            log.log(&format!("{ID}: not installed ({e})"));
            return None;
        }
        let shares = Kind::ALL.map(|kind| format!("{} {}%", kind.setting(), super::share(kind)));
        Some(format!(
            "{ID}: on (sender rva {:#x}, {})",
            found.send,
            shares.join(", ")
        ))
    }

    /// Prepares the detour over the sound commands' sender; the caller installs the set.
    ///
    /// # Safety
    /// `at.send` (absolute) must be the sender located in this image and the rest of `at` the
    /// layout read there, which [`super::fits`].
    pub(super) unsafe fn prepare(set: &mut HookSet, at: SoundCommands) -> Result<(), HookError> {
        // SAFETY: forwarded from the caller; `send` takes the sender's one argument.
        let hook = unsafe { set.add(at.send as *const (), send as SendFn as *const ()) }?;
        let _ = STATE.set(State {
            original: hook.original() as usize,
            at,
        });
        Ok(())
    }

    unsafe extern "C-unwind" fn send(command: *mut u8) -> usize {
        let Some(state) = STATE.get() else {
            return 0;
        };
        // Nothing may unwind into the client; a sound left as it was is only louder than asked.
        let _ = panic::catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: the client passes the command it just built on its stack.
            unsafe { super::turn_down(&state.at, command) }
        }));
        // SAFETY: stored by `prepare` before the hook was installed; the client's own argument.
        unsafe {
            let original: SendFn = std::mem::transmute(state.original);
            original(command)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoecord_sigs::locate::sounds::{Play, Ring};
    use std::sync::{Mutex, PoisonError};

    /// The shares are the process's: the tests that set them take turns.
    static TURN: Mutex<()> = Mutex::new(());

    /// Stable 2.0.101989's commands.
    const AT: SoundCommands = SoundCommands {
        send: 0,
        play: Play {
            tag: 1 << 63 | 1,
            name: 0x18,
            volume: 0x48,
        },
        ring: Ring {
            tag: 1 << 63,
            name: 0x08,
            volume: 0x18,
        },
    };

    fn config(text: &str) -> Config {
        toml::from_str(text).unwrap()
    }

    /// A command as the client builds it.
    #[repr(C, align(8))]
    struct Command([u8; COMMAND]);

    impl Command {
        fn new(tag: u64, volume_at: usize, volume: f32) -> Command {
            let mut c = Command([0xAA; COMMAND]);
            c.put(0, &tag.to_ne_bytes());
            c.put(volume_at, &volume.to_ne_bytes());
            c
        }

        fn put(&mut self, at: usize, bytes: &[u8]) {
            self.0[at..at + bytes.len()].copy_from_slice(bytes);
        }

        fn play(name: &'static str, volume: f32) -> Command {
            let mut c = Command::new(AT.play.tag, AT.play.volume, volume);
            c.put(AT.play.name + 8, &(name.as_ptr() as usize).to_ne_bytes());
            c.put(AT.play.name + 16, &name.len().to_ne_bytes());
            c
        }

        fn ring(name: Option<&'static str>, volume: f32) -> Command {
            let mut c = Command::new(AT.ring.tag, AT.ring.volume, volume);
            let (ptr, len) = name.map_or((0, 0), |n| (n.as_ptr() as usize, n.len()));
            c.put(AT.ring.name, &ptr.to_ne_bytes());
            c.put(AT.ring.name + 8, &len.to_ne_bytes());
            c
        }

        fn volume(&self, at: usize) -> f32 {
            f32::from_ne_bytes(self.0[at..at + 4].try_into().unwrap())
        }

        /// The command after the detour's change, which touched no byte but the volume's.
        fn sent(mut self, volume_at: usize) -> f32 {
            let before = self.0;
            // SAFETY: the command is live and laid out as `AT` says.
            unsafe { turn_down(&AT, self.0.as_mut_ptr()) };
            for (i, (was, is)) in before.iter().zip(&self.0).enumerate() {
                assert!(
                    was == is || (volume_at..volume_at + 4).contains(&i),
                    "+{i:#x}"
                );
            }
            self.volume(volume_at)
        }
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn a_sound_is_sorted_by_its_name_in_every_sound_pack() {
        for name in ["message1", "message3", "mention2", "lofi_message1"] {
            assert_eq!(Kind::of(name), Kind::Notification, "{name}");
        }
        for name in ["call_ringing", "call_calling", "winter_call_ringing"] {
            assert_eq!(Kind::of(name), Kind::Call, "{name}");
        }
        for name in ["user_join", "mute", "halloween_deafen", "ptt_start"] {
            assert_eq!(Kind::of(name), Kind::Other, "{name}");
        }
    }

    #[test]
    fn a_share_is_a_clamped_percent_and_full_without_the_plugin() {
        let share = |extra: &str| {
            let text = format!("[plugins.notification_volume]\nenabled = true\n{extra}");
            share_in(&config(&text), Kind::Notification)
        };
        assert_eq!(share(""), 100);
        assert_eq!(share("notificationVolume = 20"), 20);
        assert_eq!(share("notificationVolume = 12.6"), 13);
        assert_eq!(share("notificationVolume = 400"), 100);
        assert_eq!(share("notificationVolume = -3"), 0);
        assert_eq!(share("notificationVolume = nan"), 100);
        assert_eq!(share("notificationVolume = \"loud\""), 100);
        assert_eq!(share("callVolume = 5"), 100);
        assert_eq!(share_in(&Config::default(), Kind::Call), 100);
        let off = config("[plugins.notification_volume]\nenabled = false\ncallVolume = 5");
        assert_eq!(share_in(&off, Kind::Call), 100);
    }

    #[test]
    fn a_volume_only_goes_down_and_a_strange_one_is_left() {
        assert_eq!(scaled(0.8, 50), Some(0.4));
        assert_eq!(scaled(1.0, 0), Some(0.0));
        assert_eq!(scaled(0.8, 100), None);
        assert_eq!(scaled(0.8, 200), None);
        for strange in [f32::NAN, f32::INFINITY, -0.5, 1.5, 1e30] {
            assert_eq!(scaled(strange, 50), None);
        }
    }

    #[test]
    fn each_kind_of_sound_plays_at_its_own_share() {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        apply(&config(
            "[plugins.notification_volume]\nenabled = true\nnotificationVolume = 50\n\
             callVolume = 25\notherVolume = 0",
        ));
        let play = |name| Command::play(name, 0.8).sent(AT.play.volume);
        assert!(close(play("sounds/message1"), 0.4));
        assert!(close(play("sounds/user_join"), 0.0));
        assert!(close(play("sounds/halloween_call_calling"), 0.2));
        // Not a sound's name: nothing is known of it, so nothing is changed.
        assert!(close(play("soundboard:12"), 0.8));
        let ring = |name| Command::ring(name, 1.0).sent(AT.ring.volume);
        assert!(close(ring(Some("call_ringing")), 0.25));
        assert!(close(ring(None), 0.25));

        apply(&Config::default());
        assert!(close(
            Command::play("sounds/message1", 0.8).sent(AT.play.volume),
            0.8
        ));
    }

    #[test]
    fn any_other_command_is_passed_on_as_it_is() {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        apply(&config(
            "[plugins.notification_volume]\nenabled = true\nnotificationVolume = 0\n\
             callVolume = 0\notherVolume = 0",
        ));
        for tag in [0, 7, 1 << 63 | 2, 1 << 63 | 7, u64::MAX] {
            let mut c = Command::new(tag, 0x48, 0.5);
            let before = c.0;
            // SAFETY: the command is live; its tag is neither of `AT`'s.
            unsafe { turn_down(&AT, c.0.as_mut_ptr()) };
            assert_eq!(before, c.0, "{tag:#x}");
        }
        apply(&Config::default());
        // SAFETY: a null command is refused.
        unsafe { turn_down(&AT, std::ptr::null_mut()) };
    }

    #[test]
    fn offsets_outside_a_command_are_refused() {
        assert!(fits(&AT));
        let mut at = AT;
        at.play.volume = COMMAND - 2;
        assert!(!fits(&at));
        let mut at = AT;
        at.ring.volume = 0;
        assert!(!fits(&at), "the tag's own place");
        let mut at = AT;
        at.ring.tag = at.play.tag;
        assert!(!fits(&at));
    }

    /// The whole way: a function of the sender's shape, hooked, gets the turned-down command.
    #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
    #[test]
    fn the_hooked_sender_gets_the_volume_turned_down() {
        use std::sync::atomic::AtomicU32;
        static HEARD: AtomicU32 = AtomicU32::new(0);

        #[inline(never)]
        unsafe extern "C-unwind" fn sender(command: *mut u8) -> usize {
            // SAFETY: the test passes a live command.
            let volume = unsafe { command.add(AT.play.volume).cast::<f32>().read_unaligned() };
            HEARD.store(volume.to_bits(), Ordering::SeqCst);
            std::hint::black_box(HEARD.load(Ordering::SeqCst) as usize).wrapping_mul(31) | 1
        }

        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = std::hint::black_box(sender as unsafe extern "C-unwind" fn(*mut u8) -> usize);
        let mut set = crate::hook::HookSet::new();
        // SAFETY: `sender` has the client's sender's signature and `AT`'s layout.
        unsafe {
            install::prepare(
                &mut set,
                SoundCommands {
                    send: entry as usize,
                    ..AT
                },
            )
        }
        .unwrap();
        set.install_all().unwrap();
        apply(&config(
            "[plugins.notification_volume]\nenabled = true\nnotificationVolume = 50",
        ));
        let mut command = Command::play("sounds/message1", 0.6);
        // SAFETY: a live command.
        let returned = unsafe { entry(command.0.as_mut_ptr()) };
        apply(&Config::default());
        let heard = HEARD.load(Ordering::SeqCst);
        assert!(close(f32::from_bits(heard), 0.3));
        assert_eq!(returned, (heard as usize).wrapping_mul(31) | 1);
    }
}
