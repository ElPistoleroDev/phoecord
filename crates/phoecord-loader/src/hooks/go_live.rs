//! InstantScreenshare's Go Live (P.94): the client's own, started on the main screen and stopped,
//! by a hotkey or on joining a voice channel.
//!
//! The client does all of it ([`phoecord_sigs::locate::go_live`]): PhoeCord opens Discord's Go
//! Live window on the screens tab and, in the same turn, picks the main screen the way a click on
//! its tile does. The client then takes your own last quality and sound settings, closes that
//! window and starts; the stream, its tile and its LIVE mark are Discord's own. Stopping is the
//! voice panel button's own function, which does nothing when you do not stream.
//!
//! The main screen is named `screen-handle:{HMONITOR}`, the id Discord's own list of screens
//! gives it, so the client captures exactly that monitor.
//!
//! Every client function runs on the client's UI thread, after a frame, with its own window and
//! app: a task of the watch chain ([`frames::add_task`]). The hotkey's thread and the plugin only
//! leave a wish. What must never happen, and how:
//!
//! - **starting unasked**: only a press of the hotkey or a join the plugin noted, which it does
//!   only with `startOnJoin` on, and only while the plugin is on;
//! - **starting late**: a wish no frame took soon (Discord draws none while it is minimized) is
//!   dropped, not kept for when the window comes back;
//! - **starting twice**: not while the client says you stream in the channel, and not again
//!   within [`SETTLE`] of a start, while Discord is still setting the stream up;
//! - **starting nowhere**: only when the client says it is in a voice channel, and for a join
//!   only when it is the channel you joined.
//!
//! A build where a part is not found keeps all of it off, with a line in `loader.log`.
//!
//! **Not run on Phoenix.**

// The part that calls the client is Windows x64 only; the rest is tested everywhere.
#![cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]

use phoecord_plugins::instant_screenshare::{DEFAULT_HOTKEY, HOTKEY, PLUGIN_ID, START_ON_JOIN};
use phoecord_transport::config::Config;
use std::time::{Duration, Instant};

/// How long a press of the hotkey waits for a frame.
const PRESS_WAITS: Duration = Duration::from_secs(3);
/// How long after a join the stream starts: the voice connection comes first.
const JOIN_DELAY: Duration = Duration::from_secs(2);
/// When a join is too old to start anything.
const JOIN_EXPIRES: Duration = Duration::from_secs(10);
/// How long after a start no other start is made.
const SETTLE: Duration = Duration::from_secs(5);

/// `MOD_ALT`, `MOD_CONTROL`, `MOD_SHIFT` and `MOD_WIN` of `RegisterHotKey`.
const ALT: u32 = 1;
const CTRL: u32 = 2;
const SHIFT: u32 = 4;
const WIN: u32 = 8;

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

/// What the config says now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub on: bool,
    /// The hotkey as written, trimmed; empty for none.
    pub hotkey: String,
    pub start_on_join: bool,
}

impl Settings {
    pub fn of(cfg: &Config) -> Settings {
        let table = cfg.plugins.get(PLUGIN_ID);
        let get = |key: &str| table.and_then(|t| t.get(key));
        Settings {
            on: cfg.is_enabled(PLUGIN_ID),
            hotkey: get(HOTKEY)
                .map_or(Some(DEFAULT_HOTKEY), toml::Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string(),
            start_on_join: get(START_ON_JOIN)
                .and_then(toml::Value::as_bool)
                .unwrap_or(false),
        }
    }
}

/// The client's Go Live, as [`Driver`] uses it.
pub trait Client {
    /// The voice channel this client is connected to.
    fn channel(&self) -> Option<u64>;
    /// Whether you stream in `channel`.
    fn streams(&self, channel: u64) -> bool;
    /// Ends your stream; `false` when there was none.
    fn stop(&self) -> bool;
    /// Starts streaming the main screen, or says why not.
    fn start(&self) -> Result<(), String>;
}

/// What became of a wish.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Started,
    Stopped,
    /// You are in no voice channel.
    NoVoice,
    /// The client is no longer in the channel you joined.
    Elsewhere,
    /// You stream already, or a start is still being set up.
    Already,
    Refused(String),
}

/// Decides what a wish does.
#[derive(Default)]
pub struct Driver {
    started: Option<Instant>,
}

impl Driver {
    /// The hotkey: stops your stream, else starts one.
    pub fn toggle(&mut self, client: &dyn Client, now: Instant) -> Outcome {
        let Some(channel) = client.channel() else {
            return Outcome::NoVoice;
        };
        if client.stop() {
            self.started = None;
            return Outcome::Stopped;
        }
        self.start(client, channel, now)
    }

    /// You joined `channel` a moment ago, with `startOnJoin` on.
    pub fn joined(&mut self, client: &dyn Client, channel: u64, now: Instant) -> Outcome {
        if client.channel() != Some(channel) {
            return Outcome::Elsewhere;
        }
        self.start(client, channel, now)
    }

    fn start(&mut self, client: &dyn Client, channel: u64, now: Instant) -> Outcome {
        let settling = self
            .started
            .is_some_and(|at| now.saturating_duration_since(at) < SETTLE);
        if settling || client.streams(channel) {
            return Outcome::Already;
        }
        match client.start() {
            Ok(()) => {
                self.started = Some(now);
                Outcome::Started
            }
            Err(e) => Outcome::Refused(e),
        }
    }
}

/// What to do now with a join seen at `at`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Due {
    Wait,
    Now,
    Expired,
}

fn due(at: Instant, now: Instant) -> Due {
    let age = now.saturating_duration_since(at);
    if age < JOIN_DELAY {
        Due::Wait
    } else if age < JOIN_EXPIRES {
        Due::Now
    } else {
        Due::Expired
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub use win::{Parts, install, unsupported};

#[cfg(all(windows, target_arch = "x86_64"))]
mod win {
    use super::{Client, Driver, Due, Outcome, PRESS_WAITS, Settings, due, parse_hotkey};
    use crate::hooks::frames;
    use phoecord_i18n::Localizer;
    use phoecord_plugins::instant_screenshare::{Joins, shared_joins};
    use phoecord_sigs::locate::go_live::{CHANNEL, CONNECTED, CONNECTION_TEXT, GoLive};
    use phoecord_transport::config::Config;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::{Instant, SystemTime};
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetMessageW, MSG, SetTimer, WM_HOTKEY, WM_TIMER,
    };

    /// How often the config is looked at, in milliseconds.
    const LOOK_EVERY: u32 = 2_000;
    /// The hotkey's id on its thread.
    const HOTKEY_ID: i32 = 1;
    /// Room for what the connection getter writes (0x3c bytes on 2.0.101989).
    const CONNECTION_WORDS: usize = 32;

    /// A line for `loader.log`.
    type Log = fn(&str);

    type Open = unsafe extern "C-unwind" fn(usize, usize);
    type StartAs = unsafe extern "C-unwind" fn(*mut [usize; 3], u32, u32, usize, usize);
    type Get = unsafe extern "C-unwind" fn(usize) -> usize;
    type StopOwn = unsafe extern "C-unwind" fn(*const usize, usize) -> bool;
    type Connection = unsafe extern "C-unwind" fn(*mut usize, *const usize) -> usize;
    type OwnStream = unsafe extern "C-unwind" fn(*mut [usize; 3], *const usize, u64) -> usize;
    type Alloc = unsafe extern "C" fn(usize, usize) -> *mut u8;
    type Dealloc = unsafe extern "C" fn(*mut u8, usize, usize);

    /// The client's functions, by their addresses in this process.
    #[derive(Clone, Copy)]
    pub struct Parts {
        pub go_live: GoLive,
        /// `__rust_alloc` and `__rust_dealloc`.
        pub alloc: usize,
        pub dealloc: usize,
    }

    /// The client during one callback on its UI thread.
    struct Live {
        parts: Parts,
        window: usize,
        app: usize,
    }

    impl Live {
        /// Runs `f` with an `Arc<VoiceState>` of our own, as the client's button does: the state
        /// stays while `f` runs, whatever it changes.
        fn with_voice<T>(&self, f: impl FnOnce(*const usize) -> T) -> T {
            // SAFETY: the client's own getters, with its app, on its UI thread. The voice global
            // is there once the client runs: its own panels read it the same way, and nothing
            // here runs before a voice state came, the user pressed the hotkey or switched the
            // plugin on. The state is an `Arc`, a pointer to its strong count.
            unsafe {
                let global =
                    std::mem::transmute::<usize, Get>(self.parts.go_live.voice_global)(self.app);
                let state =
                    std::mem::transmute::<usize, Get>(self.parts.go_live.voice_state)(global)
                        as *const usize;
                let arc = state.read();
                let strong = &*(arc as *const AtomicUsize);
                strong.fetch_add(1, Ordering::Relaxed);
                let result = f(&arc);
                // The client's global holds it too, so this is never the last one; if it ever
                // were, the state is leaked, not freed.
                strong.fetch_sub(1, Ordering::Release);
                result
            }
        }

        /// Frees an `Option<String>` the client wrote.
        fn free(&self, string: [usize; 3]) {
            let [cap, ptr, _] = string;
            if cap != 0 && cap != usize::MAX && ptr != 0 {
                // SAFETY: a `String` of the client's allocator, given to us by value.
                unsafe {
                    std::mem::transmute::<usize, Dealloc>(self.parts.dealloc)(
                        ptr as *mut u8,
                        cap,
                        1,
                    );
                }
            }
        }

        /// `text` as a `String` of the client's allocator.
        fn string(&self, text: &str) -> Option<[usize; 3]> {
            // SAFETY: the client's `__rust_alloc`; `text` is not empty and fits the buffer.
            unsafe {
                let buf = std::mem::transmute::<usize, Alloc>(self.parts.alloc)(text.len(), 1);
                if buf.is_null() {
                    return None;
                }
                std::ptr::copy_nonoverlapping(text.as_ptr(), buf, text.len());
                Some([text.len(), buf as usize, text.len()])
            }
        }
    }

    /// The main screen as Discord's own list of screens names it.
    pub(super) fn main_screen() -> Option<String> {
        // SAFETY: a plain query; the main monitor is the one that holds the origin.
        let monitor =
            unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) } as isize;
        (monitor > 0).then(|| format!("screen-handle:{monitor}"))
    }

    impl Client for Live {
        fn channel(&self) -> Option<u64> {
            let mut out = [0usize; CONNECTION_WORDS];
            self.with_voice(|state| {
                // SAFETY: the client's own getter; `out` is larger than what it writes.
                unsafe {
                    std::mem::transmute::<usize, Connection>(self.parts.go_live.connection)(
                        out.as_mut_ptr(),
                        state,
                    );
                }
            });
            let text = CONNECTION_TEXT / 8;
            self.free([out[text], out[text + 1], out[text + 2]]);
            (out[CONNECTED / 8] as u32 == 1).then_some(out[CHANNEL / 8] as u64)
        }

        fn streams(&self, channel: u64) -> bool {
            let mut key = [usize::MAX, 0, 0];
            self.with_voice(|state| {
                // SAFETY: the client's own getter; `key` is an `Option<String>`.
                unsafe {
                    std::mem::transmute::<usize, OwnStream>(self.parts.go_live.own_stream)(
                        &mut key, state, channel,
                    );
                }
            });
            self.free(key);
            key[0] != usize::MAX
        }

        fn stop(&self) -> bool {
            self.with_voice(|state| {
                // SAFETY: the client's own stop, called as its voice panel's button calls it.
                unsafe {
                    std::mem::transmute::<usize, StopOwn>(self.parts.go_live.stop_own)(
                        state, self.app,
                    )
                }
            })
        }

        fn start(&self) -> Result<(), String> {
            let screen = main_screen().ok_or("Windows names no main screen")?;
            let mut source = self
                .string(&screen)
                .ok_or("no memory for the screen's id")?;
            // SAFETY: the client's own two actions, with its window and app, outside a draw, as
            // its listeners call them: the button's, then the screen tile's. The second takes
            // the string over and does nothing but free it when the first opened no window.
            unsafe {
                std::mem::transmute::<usize, Open>(self.parts.go_live.open)(self.window, self.app);
                std::mem::transmute::<usize, StartAs>(self.parts.go_live.start_as)(
                    &mut source,
                    0,
                    0,
                    self.window,
                    self.app,
                );
            }
            Ok(())
        }
    }

    /// What the threads leave for the UI thread.
    #[derive(Default)]
    struct Wishes {
        /// When the hotkey was pressed.
        pressed: Mutex<Option<Instant>>,
        /// The plugin went on after Discord's start: ask the client where you are.
        look: AtomicBool,
        on: AtomicBool,
        start_on_join: AtomicBool,
    }

    /// Shows `key` of the interface's language as a toast.
    fn toast(config: &Path, key: &str, hotkey: &str) {
        let cfg = Config::load(config).unwrap_or_default();
        let tr = Localizer::new(&crate::ui::settings::language(&cfg));
        let mut args = phoecord_i18n::Args::new();
        args.set("key", hotkey.to_string());
        crate::hooks::overlay::shared()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .toast(&tr.t("instant-screenshare-title"), &tr.t_args(key, &args));
    }

    /// Tells who has the plugin on that this build cannot do it.
    pub fn unsupported(config: &Path) {
        if Config::load(config).is_ok_and(|cfg| Settings::of(&cfg).on) {
            toast(config, "instant-screenshare-unsupported", "");
        }
    }

    /// The task run after every frame.
    struct Task {
        parts: Parts,
        wishes: Arc<Wishes>,
        joins: Arc<Joins>,
        /// The driver, and the join that waits for its time.
        state: Mutex<(Driver, Option<(u64, Instant)>)>,
        config: PathBuf,
        log: Log,
    }

    impl Task {
        fn run(&self, app: usize, window: usize) {
            let w = &self.wishes;
            let client = Live {
                parts: self.parts,
                window,
                app,
            };
            if w.look.swap(false, Ordering::AcqRel) {
                self.joins.seed(client.channel());
            }
            let pressed = w.pressed.try_lock().ok().and_then(|mut p| p.take());
            let join = self.joins.take_join();
            // Never held over a frame inside a frame: the client may draw while it opens.
            let Ok(mut state) = self.state.try_lock() else {
                return;
            };
            let (driver, waiting) = &mut *state;
            if join.is_some() {
                *waiting = join;
            }
            let now = Instant::now();
            if !w.on.load(Ordering::Acquire) {
                *waiting = None;
                return;
            }
            if let Some(at) = pressed {
                if now.saturating_duration_since(at) > PRESS_WAITS {
                    (self.log)(
                        "instant_screenshare: a press was dropped, Discord drew no frame (minimized?)",
                    );
                } else {
                    *waiting = None;
                    self.say(driver.toggle(&client, now), false);
                }
                return;
            }
            let Some((channel, at)) = *waiting else {
                return;
            };
            match due(at, now) {
                Due::Wait => {}
                Due::Expired => {
                    *waiting = None;
                    (self.log)(
                        "instant_screenshare: a join was dropped, Discord drew no frame (minimized?)",
                    );
                }
                Due::Now => {
                    *waiting = None;
                    if w.start_on_join.load(Ordering::Acquire) {
                        self.say(driver.joined(&client, channel, now), true);
                    }
                }
            }
        }

        fn say(&self, outcome: Outcome, by_join: bool) {
            let by = if by_join { "joining" } else { "hotkey" };
            (self.log)(&format!("instant_screenshare: {by}: {outcome:?}"));
            match outcome {
                Outcome::NoVoice => toast(&self.config, "instant-screenshare-no-voice", ""),
                // Nobody pressed anything: say that the screen is seen now.
                Outcome::Started if by_join => {
                    toast(&self.config, "instant-screenshare-started", "");
                }
                _ => {}
            }
        }
    }

    /// Puts the feature in: the task on the watch chain and the hotkey's thread. The plugin and
    /// its settings are followed while Discord runs.
    ///
    /// # Safety
    /// `parts` are this process's own functions, found by their locators in its image.
    pub unsafe fn install(parts: Parts, config: PathBuf, log: Log) -> bool {
        let wishes = Arc::new(Wishes::default());
        let task = Task {
            parts,
            wishes: wishes.clone(),
            joins: shared_joins(),
            state: Mutex::default(),
            config: config.clone(),
            log,
        };
        frames::add_task(move |app, window| task.run(app, window));
        std::thread::Builder::new()
            .name("phoecord-go-live-key".into())
            .spawn(move || keys(&wishes, &config, log))
            .is_ok()
    }

    /// What tells one version of the config file from another.
    fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
        let meta = std::fs::metadata(path).ok()?;
        Some((meta.modified().ok()?, meta.len()))
    }

    /// The hotkey's thread: owns the registration, follows the config.
    fn keys(wishes: &Wishes, config: &Path, log: Log) {
        let mut now = Settings::default();
        let mut seen = None;
        let mut first = true;
        // The key the thread holds, and whether a refusal was said.
        let (mut held, mut refused) = (false, false);
        // SAFETY: a timer of this thread, without a window or a callback.
        unsafe { SetTimer(std::ptr::null_mut(), 0, LOOK_EVERY, None) };
        loop {
            let file = stamp(config);
            if first || file != seen {
                // A file that cannot be read keeps the settings in force.
                if let Ok(cfg) = Config::load(config) {
                    seen = file;
                    let next = Settings::of(&cfg);
                    if next != now {
                        if held {
                            // SAFETY: this thread registered it.
                            unsafe { UnregisterHotKey(std::ptr::null_mut(), HOTKEY_ID) };
                            held = false;
                        }
                        refused = false;
                        if next.on && !now.on && !first {
                            // Nothing was followed while it was off.
                            shared_joins().forget();
                            wishes.look.store(true, Ordering::Release);
                        }
                        now = next;
                        wishes
                            .start_on_join
                            .store(now.start_on_join, Ordering::Release);
                        wishes.on.store(now.on, Ordering::Release);
                    }
                }
                first = false;
            }
            if now.on && !held && !now.hotkey.is_empty() {
                // Tried again at each look: the program that has it may let it go.
                held = parse_hotkey(&now.hotkey).is_some_and(|key| {
                    // SAFETY: a hotkey of this thread, without a window.
                    unsafe {
                        RegisterHotKey(
                            std::ptr::null_mut(),
                            HOTKEY_ID,
                            key.mods | MOD_NOREPEAT,
                            key.vk,
                        ) != 0
                    }
                });
                if held {
                    log(&format!("instant_screenshare: hotkey {} on", now.hotkey));
                } else if !refused {
                    refused = true;
                    log(&format!(
                        "instant_screenshare: hotkey {} is taken or not valid",
                        now.hotkey
                    ));
                    toast(config, "instant-screenshare-hotkey", &now.hotkey);
                }
            }
            let mut msg = MSG::default();
            loop {
                // SAFETY: this thread's own queue. 0 is WM_QUIT, -1 an error: both end it, and
                // Windows gives the hotkey back with the thread.
                if unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } <= 0 {
                    return;
                }
                match msg.message {
                    WM_HOTKEY => {
                        *wishes
                            .pressed
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
                    }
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
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct Fake {
        channel: Cell<Option<u64>>,
        live: Cell<bool>,
        /// A start does not show at once, as in the client.
        slow: bool,
        fails: bool,
        calls: RefCell<Vec<&'static str>>,
    }

    impl Client for Fake {
        fn channel(&self) -> Option<u64> {
            self.channel.get()
        }
        fn streams(&self, _: u64) -> bool {
            self.live.get()
        }
        fn stop(&self) -> bool {
            let was = self.live.replace(false);
            if was {
                self.calls.borrow_mut().push("stop");
            }
            was
        }
        fn start(&self) -> Result<(), String> {
            if self.fails {
                return Err("no".into());
            }
            self.calls.borrow_mut().push("start");
            self.live.set(!self.slow);
            Ok(())
        }
    }

    fn in_voice() -> Fake {
        let fake = Fake::default();
        fake.channel.set(Some(5));
        fake
    }

    #[test]
    fn the_hotkey_starts_then_stops() {
        let (mut d, c, now) = (Driver::default(), in_voice(), Instant::now());
        assert_eq!(d.toggle(&c, now), Outcome::Started);
        assert_eq!(d.toggle(&c, now), Outcome::Stopped);
        assert_eq!(d.toggle(&c, now), Outcome::Started, "a stop ends the wait");
        assert_eq!(*c.calls.borrow(), ["start", "stop", "start"]);
    }

    #[test]
    fn nothing_starts_outside_a_voice_channel() {
        let (mut d, c, now) = (Driver::default(), Fake::default(), Instant::now());
        assert_eq!(d.toggle(&c, now), Outcome::NoVoice);
        assert_eq!(d.joined(&c, 5, now), Outcome::Elsewhere);
        c.channel.set(Some(6));
        assert_eq!(d.joined(&c, 5, now), Outcome::Elsewhere);
        assert!(c.calls.borrow().is_empty());
    }

    #[test]
    fn a_stream_being_set_up_is_not_started_twice() {
        let mut c = in_voice();
        c.slow = true;
        let (mut d, now) = (Driver::default(), Instant::now());
        assert_eq!(d.toggle(&c, now), Outcome::Started);
        assert_eq!(d.toggle(&c, now + SETTLE / 2), Outcome::Already);
        assert_eq!(d.joined(&c, 5, now + SETTLE / 2), Outcome::Already);
        assert_eq!(*c.calls.borrow(), ["start"]);
        // The first one never came up: a new press may try again.
        assert_eq!(d.toggle(&c, now + SETTLE), Outcome::Started);
    }

    #[test]
    fn a_join_leaves_a_running_stream_alone() {
        let (mut d, c, now) = (Driver::default(), in_voice(), Instant::now());
        c.live.set(true);
        assert_eq!(d.joined(&c, 5, now), Outcome::Already);
        assert!(c.calls.borrow().is_empty());
        c.live.set(false);
        assert_eq!(d.joined(&c, 5, now), Outcome::Started);
    }

    #[test]
    fn a_refused_start_is_told_and_may_be_tried_again() {
        let mut c = in_voice();
        c.fails = true;
        let (mut d, now) = (Driver::default(), Instant::now());
        assert_eq!(d.toggle(&c, now), Outcome::Refused("no".into()));
        c.fails = false;
        assert_eq!(d.toggle(&c, now), Outcome::Started);
    }

    #[test]
    fn a_join_waits_a_moment_and_does_not_wait_for_ever() {
        let at = Instant::now();
        assert_eq!(due(at, at), Due::Wait);
        assert_eq!(due(at, at + JOIN_DELAY), Due::Now);
        assert_eq!(due(at, at + JOIN_EXPIRES), Due::Expired);
    }

    #[test]
    fn hotkeys_are_read_and_typing_keys_refused() {
        let key = |mods, vk| Some(Hotkey { mods, vk });
        assert_eq!(parse_hotkey(DEFAULT_HOTKEY), key(CTRL | ALT | SHIFT, 0x47));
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
    fn the_settings_are_off_until_asked_for() {
        let of = |text: &str| Settings::of(&toml::from_str(text).unwrap());
        let bare = of("");
        assert!(!bare.on && !bare.start_on_join);
        assert_eq!(bare.hotkey, DEFAULT_HOTKEY);
        let set =
            of("[plugins.instant_screenshare]\nenabled = true\nhotkey = \" \"\nstartOnJoin = true");
        assert!(set.on && set.start_on_join && set.hotkey.is_empty());
    }

    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn the_main_screen_is_a_monitor_handle() {
        // A session without a screen (a service) names none.
        if let Some(id) = win::main_screen() {
            let handle = id.strip_prefix("screen-handle:").unwrap();
            assert!(handle.parse::<i64>().is_ok_and(|h| h > 0), "{id}");
        }
    }
}
