//! WebScreenShare (P.104): the quality and the sound of your stream, changed where the client
//! decides them.
//!
//! Every stream that starts or changes goes through four functions of the client
//! (`phoecord_sigs::locate::stream_policy`), and each has a detour here:
//!
//! - `limit` gets the quality Discord's window asked for. It is handed a copy with the chosen
//!   resolution and frame rate, so the client's own reduction to 720p or 480p still lowers them;
//! - `bitrate` writes the most bits a second for what is left of it, by Discord's rule. For a
//!   chosen size or rate that rule was not made for, it is raised by Vencord's ([`most_bits`]),
//!   and the chosen hint is written here, after everything that sets one;
//! - `start` and `change` take the stream's sound, which is replaced before they run: by none, or
//!   by the process number that the engine takes for everything the PC plays but Discord, as the
//!   client itself names a screen's. That number is the engine's, so it is used only once the
//!   engine loaded here is seen to have that rule (`phoecord_sigs::soundshare`); without it
//!   "system" leaves the sound as it is. The quality works without either of the two.
//!
//! Each stream has one line in `loader.log` with the sound asked for and the sound passed on.
//!
//! What they make goes to the engine and to the voice server alike, so both are told the same. A
//! connection that is no stream (a call and its camera) is left alone, and so is the sound of a
//! camera or capture card that is streamed, which is a microphone's.
//!
//! Who wins: this plugin over the choices of Discord's window, which InstantScreenshare reuses.
//! FakeNitro's `enableStreamQualityBypass` opens choices in that window and is not needed here.
//! StreamCodecSelector chooses the codec and nothing of this. What the engine lowers for the
//! network, the PC or a small viewer comes after all of them.
//!
//! Bounds: the heights and rates are the plugin's lists, anything else in the config is "as
//! Discord"; over 1440p and with "source", whose size is not known here, a chosen rate is at most
//! [`MOST_FPS_LARGE`]; the bitrate is at most [`MOST_BITS`].
//!
//! Windows x64. `[plugins.web_screen_share]`, off by default: `enabled` is read when the client
//! starts, the settings again after each edit of the settings page.

use phoecord_plugins::web_screen_share::{
    AUDIO, AUDIO_OFF, AUDIO_SYSTEM, FPS, HINT, HINT_DETAIL, HINT_MOTION, PLUGIN_ID, RATES,
    RESOLUTION, RESOLUTIONS, SOURCE,
};
use phoecord_sigs::locate::stream_policy::{
    KEEP_BOTH, KEEP_FRAME_RATE, KEEP_RESOLUTION, KIND_CAMERA, QUALITY, SOUND_LIVE, SOUND_SOME,
};
use phoecord_sigs::soundshare::SYSTEM;
use phoecord_transport::config::Config;
use std::sync::atomic::AtomicU8;
use std::sync::{PoisonError, RwLock};

/// WebScreenShare's table in `config.toml`.
pub const ID: &str = PLUGIN_ID;

/// The most bits a second asked for, Vencord's bound.
const MOST_BITS: u32 = 20_000_000;
/// The most frames a second chosen for a picture over 1440p or of an unknown size.
const MOST_FPS_LARGE: u32 = 60;

/// The client's quality of a stream, as `phoecord_sigs::locate::stream_policy` names its fields.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Quality {
    degradation: u32,
    width: u32,
    height: u32,
    fps: u32,
    min_bits: u32,
    first_bits: u32,
    max_bits: u32,
}

const _: () = {
    use phoecord_sigs::locate::stream_policy as at;
    assert!(size_of::<Quality>() == QUALITY);
    assert!(std::mem::offset_of!(Quality, degradation) == at::DEGRADATION);
    assert!(std::mem::offset_of!(Quality, width) == at::WIDTH);
    assert!(std::mem::offset_of!(Quality, height) == at::HEIGHT);
    assert!(std::mem::offset_of!(Quality, fps) == at::FPS);
    assert!(std::mem::offset_of!(Quality, max_bits) == at::MAX_BITRATE);
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Sound {
    #[default]
    AsDiscord,
    System,
    Off,
}

/// The settings; `None` is as Discord.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Choice {
    /// The height, 0 for the source's.
    height: Option<u32>,
    fps: Option<u32>,
    /// The degradation to ask for.
    hint: Option<u32>,
    sound: Sound,
}

static CHOICE: RwLock<Choice> = RwLock::new(Choice {
    height: None,
    fps: None,
    hint: None,
    sound: Sound::AsDiscord,
});

/// What `config` chooses; nothing with the plugin off, and nothing for a value not in the lists.
fn choice_in(config: &Config) -> Choice {
    if !config.is_enabled(ID) {
        return Choice::default();
    }
    let text = |key: &str| {
        let value = config.plugins.get(ID).and_then(|t| t.get(key));
        match value {
            Some(toml::Value::Integer(n)) => n.to_string(),
            Some(toml::Value::String(s)) => s.clone(),
            _ => String::new(),
        }
    };
    let listed = |key: &str, list: &[&str]| {
        let value = text(key);
        list.contains(&value.as_str())
            .then(|| value.parse().ok())
            .flatten()
    };
    Choice {
        height: if text(RESOLUTION) == SOURCE {
            Some(0)
        } else {
            listed(RESOLUTION, &RESOLUTIONS)
        },
        fps: listed(FPS, &RATES),
        hint: match text(HINT).as_str() {
            HINT_MOTION => Some(KEEP_FRAME_RATE),
            HINT_DETAIL => Some(KEEP_RESOLUTION),
            _ => None,
        },
        sound: match text(AUDIO).as_str() {
            AUDIO_SYSTEM => Sound::System,
            AUDIO_OFF => Sound::Off,
            _ => Sound::AsDiscord,
        },
    }
}

/// What is known of the engine's rule for [`SYSTEM`], one of the three below.
#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
static ENGINE: AtomicU8 = AtomicU8::new(ENGINE_UNREAD);
/// The engine is not loaded yet, or not read yet.
const ENGINE_UNREAD: u8 = 0;
/// The engine takes [`SYSTEM`] for everything but Discord.
const ENGINE_KNOWS: u8 = 1;
/// The rule was not found in this engine.
const ENGINE_UNKNOWN: u8 = 2;

/// Takes the settings of `config`: at start and after an edit on the settings page.
pub fn apply(config: &Config) {
    *CHOICE.write().unwrap_or_else(PoisonError::into_inner) = choice_in(config);
}

#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
fn choice() -> Choice {
    *CHOICE.read().unwrap_or_else(PoisonError::into_inner)
}

/// The width the client gives a height: 4:3 up to 480, else 16:9.
fn width_of(height: u32) -> u32 {
    if height <= 480 {
        height * 4 / 3
    } else {
        height * 16 / 9
    }
}

/// `asked` with the chosen size and rate; what else it holds stays.
#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
fn chosen(choice: Choice, asked: Quality) -> Quality {
    let mut quality = asked;
    if let Some(height) = choice.height {
        quality.height = height;
        quality.width = width_of(height);
        // What the client itself asks for with a fixed size and with "Source".
        quality.degradation = if height == 0 {
            KEEP_BOTH
        } else {
            KEEP_FRAME_RATE
        };
    }
    if let Some(fps) = choice.fps {
        let large = quality.height == 0 || quality.height > 1440;
        quality.fps = if large { fps.min(MOST_FPS_LARGE) } else { fps };
    }
    quality
}

/// The most bits a second for a picture: Vencord's 0.08 a pixel, from Discord's own 3.5 or 9
/// Mbit/s to [`MOST_BITS`]. `None` when that is no more than Discord's, or without a known size.
fn most_bits(width: u32, height: u32, fps: u32) -> Option<u32> {
    let own = if height > 720 || fps > 30 {
        9_000_000
    } else {
        3_500_000
    };
    let pixels = u64::from(width) * u64::from(height) * u64::from(fps);
    let bits = u32::try_from(pixels * 8 / 100)
        .unwrap_or(u32::MAX)
        .min(MOST_BITS);
    (bits > own).then_some(bits)
}

/// The quality the client is about to send, `made`, with the bits a second for a chosen size or
/// rate and the chosen hint.
#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
fn finished(choice: Choice, made: Quality) -> Quality {
    let mut quality = made;
    if (choice.height.is_some() || choice.fps.is_some())
        && let Some(bits) = most_bits(made.width, made.height, made.fps)
    {
        quality.max_bits = made.max_bits.max(bits);
    }
    if let Some(hint) = choice.hint {
        quality.degradation = hint;
    }
    quality
}

/// The process whose sound the word `sound` asks for; `None` for no sound.
fn process_of(sound: u64) -> Option<u32> {
    let live = SOUND_SOME | SOUND_LIVE;
    let process = sound as u32;
    (sound & live == live && process != 0).then_some(process)
}

/// The stream's sound in place of the client's `sound`. Sound that is off in Discord stays off.
#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
fn sound(choice: Choice, engine: u8, kind: u8, sound: u64) -> u64 {
    match choice.sound {
        _ if kind == KIND_CAMERA || process_of(sound).is_none() => sound,
        Sound::AsDiscord => sound,
        Sound::System if engine != ENGINE_KNOWS => sound,
        // As the client asks for a screen's.
        Sound::System => SOUND_SOME | SOUND_LIVE | u64::from(SYSTEM),
        // As the client asks for none when a stream stops.
        Sound::Off => 0,
    }
}

/// The log's line for a stream of `kind` whose sound was `asked` and is `passed`.
#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
fn sound_line(choice: Choice, engine: u8, kind: u8, asked: u64, passed: u64) -> String {
    let name = |word| match process_of(word) {
        None => "no sound".to_owned(),
        Some(SYSTEM) => "all but Discord's".to_owned(),
        Some(process) => format!("process {process}"),
    };
    let why = match (choice.sound, engine) {
        (Sound::System, ENGINE_UNREAD) => ", the engine is not read yet",
        (Sound::System, ENGINE_UNKNOWN) => ", the engine's rule was not found",
        _ => "",
    };
    format!(
        "{ID}: the stream's sound: asked {} ({asked:#x}), passed on {} ({passed:#x}); kind {kind}, \
         streamAudio {:?}{why}",
        name(asked),
        name(passed),
        choice.sound
    )
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub use install::prepare_configured;

#[cfg(all(windows, target_arch = "x86_64"))]
mod install {
    use super::{ENGINE, ENGINE_KNOWS, ENGINE_UNKNOWN, ID, Quality};
    use crate::hook::{HookError, HookSet};
    use crate::log::Logger;
    use phoecord_sigs::locate::stream_policy::{StreamPolicy, StreamSound};
    use phoecord_transport::config::Config;
    use std::cell::Cell;
    use std::panic::{self, AssertUnwindSafe};
    use std::sync::atomic::Ordering;
    use std::sync::{Mutex, OnceLock};

    /// `limit` and `bitrate`: `(out, &connection, &quality) -> out`.
    type QualityFn = unsafe extern "C-unwind" fn(*mut Quality, *const u8, *const Quality) -> usize;
    /// `start` and `change`: `(out, &mut connection, source, kind, sound, &quality) -> out`.
    type StreamFn =
        unsafe extern "C-unwind" fn(usize, *const u8, usize, u8, u64, *const Quality) -> usize;

    struct State {
        limit: usize,
        bitrate: usize,
        is_stream: usize,
    }

    /// The client's own `start` and `change`.
    struct SoundState {
        start: usize,
        change: usize,
    }

    static STATE: OnceLock<State> = OnceLock::new();
    /// Set only when the two detours of the sound are in as well.
    static SOUND: OnceLock<SoundState> = OnceLock::new();
    /// The quality last logged: the client asks for the same one several times in a row.
    static LOGGED: Mutex<Option<Quality>> = Mutex::new(None);

    thread_local! {
        /// Whether this thread is in `change`, which goes on to `start` when no stream runs.
        static IN_CHANGE: Cell<bool> = const { Cell::new(false) };
    }

    /// Prepares the detours in `set` when `config` switches the plugin on, from the structural
    /// `stream_policy` layout of the client at `base`, and takes the settings. Logs why not;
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
        if !config.is_enabled(ID) || crate::hooks::skip::skipped("stream_policy") {
            return None;
        }
        let found = match crate::structural::layouts().map(|l| &l.stream_policy) {
            Some(Ok(found)) => found.clone(),
            Some(Err(e)) => {
                log.log(&format!("{ID}: off ({e})"));
                return None;
            }
            None => {
                log.log(&format!("{ID}: off (no structural locators on this build)"));
                return None;
            }
        };
        super::apply(config);
        let before = set.len();
        // SAFETY: the functions are the unique matches of their locator in this image, which also
        // read there what they take.
        if let Err(e) = unsafe { prepare(set, &found.clone().map(|rva| base + rva)) } {
            // The two go in together or not at all; none is live yet.
            let _ = set.roll_back(before);
            log.log(&format!("{ID}: not installed ({e})"));
            return None;
        }
        let before = set.len();
        let sound = found.sound.and_then(|at| {
            let absolute = StreamSound {
                start: base + at.start,
                change: base + at.change,
            };
            // SAFETY: as above.
            match unsafe { prepare_sound(set, absolute) } {
                Ok(()) => Ok(at),
                Err(e) => {
                    // The quality's two stay.
                    let _ = set.roll_back(before);
                    Err(e.to_string())
                }
            }
        });
        let streams = match sound {
            Ok(at) => {
                read_engine();
                format!("streams rva {:#x} and {:#x}", at.start, at.change)
            }
            Err(e) => format!("streamAudio is off: {e}"),
        };
        Some(format!(
            "{ID}: on (quality rva {:#x} and {:#x}, {streams}, {:?})",
            found.limit,
            found.bitrate,
            super::choice()
        ))
    }

    /// Reads the engine's rule for the sound on a thread of its own, once its library is loaded.
    fn read_engine() {
        let read = || {
            let log = Logger::from_env();
            let found = panic::catch_unwind(|| {
                let base = super::super::engine_module::wait_for_engine();
                // SAFETY: a module of this process, pinned.
                let engine = unsafe { super::super::engine_module::read(base) }?;
                phoecord_sigs::soundshare::system_sound(&engine.spans).map(|at| at - base)
            })
            .unwrap_or_else(|_| Err("the search panicked".into()));
            ENGINE.store(
                if found.is_ok() {
                    ENGINE_KNOWS
                } else {
                    ENGINE_UNKNOWN
                },
                Ordering::Relaxed,
            );
            match found {
                Ok(rva) => log.log(&format!("{ID}: the engine's sound rule is at rva {rva:#x}")),
                Err(e) => log.log(&format!("{ID}: streamAudio \"system\" is off ({e})")),
            }
        };
        let thread = std::thread::Builder::new().name("phoecord-soundshare".into());
        if let Err(e) = thread.spawn(read) {
            ENGINE.store(ENGINE_UNKNOWN, Ordering::Relaxed);
            Logger::from_env().log(&format!(
                "{ID}: streamAudio \"system\" is off (no thread: {e})"
            ));
        }
    }

    /// # Safety
    /// `at`'s functions (absolute) must be those of `locate::stream_policy` in this image.
    unsafe fn prepare(set: &mut HookSet, at: &StreamPolicy) -> Result<(), HookError> {
        let mut add = |target: usize, detour: *const ()| {
            // SAFETY: forwarded from the caller; each detour has its target's signature.
            unsafe { set.add(target as *const (), detour) }.map(|hook| hook.original() as usize)
        };
        let state = State {
            limit: add(at.limit, limit as QualityFn as *const ())?,
            bitrate: add(at.bitrate, bitrate as QualityFn as *const ())?,
            is_stream: at.is_stream,
        };
        let _ = STATE.set(state);
        Ok(())
    }

    /// # Safety
    /// As [`prepare`], which came first.
    unsafe fn prepare_sound(set: &mut HookSet, at: StreamSound) -> Result<(), HookError> {
        let mut add = |target: usize, detour: *const ()| {
            // SAFETY: forwarded from the caller; both detours have their target's signature.
            unsafe { set.add(target as *const (), detour) }.map(|hook| hook.original() as usize)
        };
        let state = SoundState {
            start: add(at.start, start as StreamFn as *const ())?,
            change: add(at.change, change as StreamFn as *const ())?,
        };
        let _ = SOUND.set(state);
        Ok(())
    }

    /// Whether `connection` is a stream's.
    ///
    /// # Safety
    /// `connection` is the client's live connection.
    unsafe fn is_stream(state: &State, connection: *const u8) -> bool {
        // SAFETY: the client reads the same byte of it first thing in `limit`.
        unsafe { connection.add(state.is_stream).read() != 0 }
    }

    unsafe extern "C-unwind" fn limit(
        out: *mut Quality,
        connection: *const u8,
        asked: *const Quality,
    ) -> usize {
        let Some(state) = STATE.get() else {
            // Not reachable: set before the hooks are installed. The client's caller needs a
            // quality.
            // SAFETY: as the function does without a reduction.
            unsafe { out.write(asked.read_unaligned()) };
            return out as usize;
        };
        // Nothing may unwind into the client; what cannot be changed goes as it came.
        let changed = panic::catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: the client's own arguments, live for this call.
            unsafe {
                is_stream(state, connection)
                    .then(|| super::chosen(super::choice(), asked.read_unaligned()))
            }
        }));
        let changed = changed.ok().flatten();
        let asked = changed.as_ref().map_or(asked, |quality| quality);
        // SAFETY: stored by `prepare` before the hooks were installed; the client's arguments, or
        // a quality of its layout that outlives the call.
        unsafe {
            let original: QualityFn = std::mem::transmute(state.limit);
            original(out, connection, asked)
        }
    }

    unsafe extern "C-unwind" fn bitrate(
        out: *mut Quality,
        connection: *const u8,
        quality: *const Quality,
    ) -> usize {
        let Some(state) = STATE.get() else {
            return out as usize;
        };
        // SAFETY: as in `limit`.
        let done = unsafe {
            let original: QualityFn = std::mem::transmute(state.bitrate);
            original(out, connection, quality)
        };
        // Nothing may unwind into the client.
        let _ = panic::catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: the original just wrote the quality at the start of `out`.
            unsafe {
                if !is_stream(state, connection) {
                    return;
                }
                let made = out.read_unaligned();
                let quality = super::finished(super::choice(), made);
                if quality != made {
                    out.write_unaligned(quality);
                }
                say(quality);
            }
        }));
        done
    }

    fn say(quality: Quality) {
        let Ok(mut logged) = LOGGED.try_lock() else {
            return;
        };
        if logged.replace(quality) != Some(quality) {
            Logger::from_env().log(&format!(
                "{ID}: the stream asks for {}x{} at {} FPS, up to {} bits a second, degradation {}",
                quality.width, quality.height, quality.fps, quality.max_bits, quality.degradation
            ));
        }
    }

    /// The sound to pass on for a stream of `kind` on `connection`.
    ///
    /// # Safety
    /// `connection` is the client's live connection.
    unsafe fn sound(state: &State, connection: *const u8, kind: u8, asked: u64) -> u64 {
        // Nothing may unwind into the client.
        panic::catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: forwarded from the caller.
            if !unsafe { is_stream(state, connection) } {
                return asked;
            }
            // `change` had its turn: the word is its own already.
            if IN_CHANGE.get() {
                return asked;
            }
            // The quality that follows is this stream's: said again, also when it is the same.
            if let Ok(mut logged) = LOGGED.try_lock() {
                *logged = None;
            }
            let (choice, engine) = (super::choice(), ENGINE.load(Ordering::Relaxed));
            let sound = super::sound(choice, engine, kind, asked);
            Logger::from_env().log(&super::sound_line(choice, engine, kind, asked, sound));
            sound
        }))
        .unwrap_or(asked)
    }

    unsafe extern "C-unwind" fn start(
        out: usize,
        connection: *const u8,
        source: usize,
        kind: u8,
        asked: u64,
        quality: *const Quality,
    ) -> usize {
        let (Some(state), Some(own)) = (STATE.get(), SOUND.get()) else {
            return out;
        };
        // SAFETY: stored by `prepare` before the hooks were installed; the client's own arguments
        // but for the sound, a word of the client's own making.
        unsafe {
            let sound = sound(state, connection, kind, asked);
            let original: StreamFn = std::mem::transmute(own.start);
            original(out, connection, source, kind, sound, quality)
        }
    }

    /// [`IN_CHANGE`] while it lives, also when the client unwinds.
    struct InChange(bool);

    impl InChange {
        fn enter() -> InChange {
            InChange(IN_CHANGE.replace(true))
        }
    }

    impl Drop for InChange {
        fn drop(&mut self) {
            IN_CHANGE.set(self.0);
        }
    }

    unsafe extern "C-unwind" fn change(
        out: usize,
        connection: *const u8,
        source: usize,
        kind: u8,
        asked: u64,
        quality: *const Quality,
    ) -> usize {
        let (Some(state), Some(own)) = (STATE.get(), SOUND.get()) else {
            return out;
        };
        // SAFETY: as in `start`.
        unsafe {
            let sound = sound(state, connection, kind, asked);
            let original: StreamFn = std::mem::transmute(own.change);
            let _in_change = InChange::enter();
            original(out, connection, source, kind, sound, quality)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Stands in for the client's `limit` and `bitrate`: a plain copy.
        unsafe extern "C-unwind" fn copy(
            out: *mut Quality,
            _: *const u8,
            quality: *const Quality,
        ) -> usize {
            // SAFETY: the test's own quality and room for one.
            unsafe { *out = *quality };
            out as usize
        }

        /// The client's `start`: what it was given, folded into its answer.
        unsafe extern "C-unwind" fn stream(
            out: usize,
            _: *const u8,
            source: usize,
            kind: u8,
            sound: u64,
            quality: *const Quality,
        ) -> usize {
            // SAFETY: the test's own quality.
            assert_eq!(unsafe { (*quality).height }, 720);
            assert_eq!((out, source), (1, 2));
            usize::try_from(sound).unwrap() + usize::from(kind)
        }

        #[test]
        fn the_detours_change_a_stream_and_leave_a_call() {
            let _ = STATE.set(State {
                limit: copy as QualityFn as usize,
                bitrate: copy as QualityFn as usize,
                is_stream: 3,
            });
            let _ = SOUND.set(SoundState {
                start: stream as StreamFn as usize,
                change: stream as StreamFn as usize,
            });
            let config = "[plugins.web_screen_share]\nenabled = true\nresolution = \"1080\"\n\
                fps = \"60\"\ncontentHint = \"detail\"\nstreamAudio = \"off\"";
            crate::hooks::web_screen_share::apply(&toml::from_str(config).unwrap());
            let asked = Quality {
                degradation: 1,
                width: 1280,
                height: 720,
                fps: 30,
                min_bits: 500_000,
                first_bits: 600_000,
                max_bits: 3_500_000,
            };
            let through = |connection: &[u8; 4]| {
                let (mut limited, mut made) = (Quality::default(), Quality::default());
                // SAFETY: the detours with live arguments, as the client calls them.
                unsafe {
                    limit(&raw mut limited, connection.as_ptr(), &raw const asked);
                    bitrate(&raw mut made, connection.as_ptr(), &raw const limited);
                }
                made
            };
            let (call, streams) = ([0, 0, 0, 0], [0, 0, 0, 1]);
            assert_eq!(through(&call), asked);
            assert_eq!(
                through(&streams),
                Quality {
                    degradation: 0,
                    width: 1920,
                    height: 1080,
                    fps: 60,
                    max_bits: 9_953_280,
                    ..asked
                }
            );
            let word = super::super::SOUND_SOME | super::super::SOUND_LIVE | 1452;
            for detour in [start as StreamFn, change as StreamFn] {
                // SAFETY: as above.
                let sent = |connection: &[u8; 4], kind| unsafe {
                    detour(1, connection.as_ptr(), 2, kind, word, &raw const asked)
                };
                assert_eq!(sent(&streams, 1), 1);
                assert_eq!(sent(&call, 1), usize::try_from(word).unwrap() + 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(text: &str) -> Config {
        toml::from_str(&format!("[plugins.web_screen_share]\n{text}")).unwrap()
    }

    /// A window's sound and a screen's, as the client asks for them.
    const GAME: u64 = SOUND_SOME | SOUND_LIVE | 1452;
    const SCREEN: u64 = 0x101_0000_0001;

    fn of(sound: Sound) -> Choice {
        Choice {
            sound,
            ..Choice::default()
        }
    }

    /// 720p at 30 as the client makes it.
    const HD: Quality = Quality {
        degradation: KEEP_FRAME_RATE,
        width: 1280,
        height: 720,
        fps: 30,
        min_bits: 500_000,
        first_bits: 600_000,
        max_bits: 3_500_000,
    };

    #[test]
    fn off_and_the_defaults_change_nothing() {
        let off = choice_in(&config("resolution = \"2160\"\nstreamAudio = \"off\""));
        let on = choice_in(&config("enabled = true"));
        for choice in [off, on] {
            assert_eq!(choice, Choice::default());
            assert_eq!(chosen(choice, HD), HD);
            assert_eq!(finished(choice, HD), HD);
            for word in [0, GAME, SCREEN] {
                assert_eq!(sound(choice, ENGINE_KNOWS, 0, word), word);
            }
        }
    }

    #[test]
    fn the_settings_are_read_from_the_lists_only() {
        let all = choice_in(&config(
            "enabled = true\nresolution = \"1440\"\nfps = 120\ncontentHint = \"detail\"\nstreamAudio = \"system\"",
        ));
        assert_eq!(
            all,
            Choice {
                height: Some(1440),
                fps: Some(120),
                hint: Some(KEEP_RESOLUTION),
                sound: Sound::System,
            }
        );
        let source = choice_in(&config("enabled = true\nresolution = \"source\""));
        assert_eq!(source.height, Some(0));
        let bad = "enabled = true\nresolution = \"99999\"\nfps = -1\ncontentHint = 3\nstreamAudio = \"x\"";
        assert_eq!(choice_in(&config(bad)), Choice::default());
    }

    #[test]
    fn a_listed_value_always_means_something() {
        for list in [(RESOLUTION, &RESOLUTIONS[..]), (FPS, &RATES[..])] {
            for value in &list.1[1..] {
                let choice = choice_in(&config(&format!(
                    "enabled = true\n{} = \"{value}\"",
                    list.0
                )));
                assert_ne!(choice, Choice::default(), "{value}");
            }
        }
    }

    #[test]
    fn a_height_has_the_clients_width() {
        for (height, width) in [
            (480, 640),
            (720, 1280),
            (1080, 1920),
            (1440, 2560),
            (2160, 3840),
        ] {
            assert_eq!(width_of(height), width);
        }
    }

    #[test]
    fn a_chosen_size_and_rate_replace_discords() {
        let choice = Choice {
            height: Some(1440),
            fps: Some(120),
            ..Choice::default()
        };
        let quality = chosen(choice, HD);
        assert_eq!(
            (quality.width, quality.height, quality.fps),
            (2560, 1440, 120)
        );
        assert_eq!((quality.min_bits, quality.first_bits), (500_000, 600_000));
        // The client feeds its own answer back in: the same again.
        assert_eq!(chosen(choice, quality), quality);
        let source = Choice {
            height: Some(0),
            ..Choice::default()
        };
        let quality = chosen(source, HD);
        assert_eq!((quality.width, quality.height, quality.fps), (0, 0, 30));
        assert_eq!(quality.degradation, KEEP_BOTH);
    }

    #[test]
    fn a_large_or_unknown_picture_has_no_120_frames() {
        for height in [0, 2160] {
            let choice = Choice {
                height: Some(height),
                fps: Some(120),
                ..Choice::default()
            };
            assert_eq!(chosen(choice, HD).fps, 60, "{height}");
        }
    }

    #[test]
    fn the_bits_are_raised_only_above_discords_and_bounded() {
        assert_eq!(most_bits(1280, 720, 30), None);
        assert_eq!(most_bits(1280, 720, 60), None);
        assert_eq!(most_bits(0, 0, 60), None);
        assert_eq!(most_bits(1920, 1080, 60), Some(9_953_280));
        assert_eq!(most_bits(3840, 2160, 60), Some(MOST_BITS));
        let fps = Choice {
            fps: Some(60),
            ..Choice::default()
        };
        let made = Quality {
            width: 1920,
            height: 1080,
            fps: 60,
            max_bits: 9_000_000,
            ..HD
        };
        assert_eq!(finished(fps, made).max_bits, 9_953_280);
        // More than the rule from the server's tier stays.
        let more = Quality {
            max_bits: 12_000_000,
            ..made
        };
        assert_eq!(finished(fps, more), more);
        // Lowered by the client to 720p at 30: as Discord has it.
        assert_eq!(finished(fps, HD), HD);
    }

    #[test]
    fn the_hint_is_written_last_and_alone() {
        let choice = Choice {
            hint: Some(KEEP_RESOLUTION),
            ..Choice::default()
        };
        assert_eq!(chosen(choice, HD), HD);
        assert_eq!(
            finished(choice, HD),
            Quality {
                degradation: KEEP_RESOLUTION,
                ..HD
            }
        );
    }

    #[test]
    fn a_windows_sound_becomes_a_screens() {
        // Both as the client passes them: seen live, a window's has the flag as well.
        assert_eq!(process_of(GAME), Some(1452));
        assert_eq!(sound(of(Sound::System), ENGINE_KNOWS, 1, GAME), SCREEN);
        assert_eq!(sound(of(Sound::System), ENGINE_KNOWS, 0, SCREEN), SCREEN);
        assert_eq!(sound(of(Sound::Off), ENGINE_KNOWS, 1, GAME), 0);
    }

    #[test]
    fn an_engine_without_the_rule_loses_only_the_system_sound() {
        for engine in [ENGINE_UNREAD, ENGINE_UNKNOWN] {
            assert_eq!(sound(of(Sound::System), engine, 1, GAME), GAME);
            assert_eq!(sound(of(Sound::Off), engine, 1, GAME), 0);
        }
    }

    #[test]
    fn sound_that_is_off_stays_off_and_a_camera_keeps_its_own() {
        for choice in [of(Sound::System), of(Sound::Off)] {
            for silent in [0, SOUND_SOME | 1452, SOUND_SOME | SOUND_LIVE] {
                assert_eq!(sound(choice, ENGINE_KNOWS, 0, silent), silent);
                assert_eq!(process_of(silent), None);
            }
            assert_eq!(sound(choice, ENGINE_KNOWS, KIND_CAMERA, GAME), GAME);
        }
    }

    #[test]
    fn the_line_says_what_was_asked_and_passed_on() {
        let line = sound_line(of(Sound::System), ENGINE_KNOWS, 1, GAME, SCREEN);
        assert!(
            line.contains("asked process 1452 (0x101000005ac)"),
            "{line}"
        );
        assert!(line.contains("passed on all but Discord's (0x10100000001)"));
        let line = sound_line(of(Sound::Off), ENGINE_KNOWS, 1, GAME, 0);
        assert!(line.contains("passed on no sound (0x0); kind 1, streamAudio Off"));
        let line = sound_line(of(Sound::System), ENGINE_UNKNOWN, 1, GAME, GAME);
        assert!(line.ends_with("the engine's rule was not found"));
    }
}
