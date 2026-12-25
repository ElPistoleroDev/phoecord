//! Safe mode: after two starts in a row that crashed or froze, Discord Phoenix starts once with
//! every plugin off, so a plugin that breaks it cannot keep the user out.
//!
//! **Who does what.** `phoecord launch` decides before the client starts ([`State::why`]), then
//! watches the client's process for its first [`STEADY`] ([`Session`]) and writes down how the start
//! went. The loader in the client reads [`ENV`], runs no plugin and tells the user
//! (`ui::safe_mode`). Each client (Stable, Canary) has its own file, `<data>/safe-mode/<client>.json`
//! ([`State`]), so one never counts for the other.
//!
//! **Only what was seen counts.** A start is bad when the process ended with the exit code of a
//! crash ([`is_crash`]) or its window did not answer for [`FREEZE`]. Nothing is concluded from a
//! start that merely was not finished: a power cut, a sign-out, the Task Manager, Ctrl+R, an update
//! or a quick quit all leave the count as it was. The price is a missed bad start now and then; a
//! false alarm would take the plugins away from a user whose Discord works.
//!
//! - A crash after the window was closed is Discord ending badly on its way out, not a bad start.
//! - Failures count together only for the same Discord build and PhoeCord version, within
//!   [`KEEP`], and with every plugin that was on then still on: after an update, or once the user
//!   switched something off, the next start gets its own chances.
//! - A PC that slept is no freeze: time in which the watcher did not run is not counted.
//!
//! **After a safe start** one more bad start is enough for the next one ([`State::begin`]): the
//! plugins are the likely cause until a start with them went well. The user's choice
//! ([`Choice`]) clears the count.
//!
//! Gate-only starts (`choice::ENV_GATE_ONLY`) are neither decided nor counted here: they run no
//! plugin already.
//!
//! The rules follow the reference mod's safe mode, but count seen crashes in place of starts that
//! did not finish. Third-party code (EUPL-1.2): see LICENSES/.

use phoecord_transport::config::{Config, DEFAULT_ON, hold_plugins};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

pub mod os;

/// Set by `phoecord launch` on a safe start: the client's name ([`State`]'s file). Empty otherwise,
/// so a client restarted from a safe one does not inherit it.
pub const ENV: &str = "PHOECORD_SAFE_MODE";

/// Bad starts in a row before a safe one.
pub const LIMIT: usize = 2;

/// How long a client has to run and answer before its start was a good one. The loader finds its
/// targets in up to 30 s on a new build and the plugins begin after the sign-in, so a minute could
/// end before a bad plugin did anything; much more would count crashes that have nothing to do
/// with the start.
pub const STEADY: Duration = Duration::from_secs(75);

/// How long the window has to be frozen without a break. Windows calls a window hung after 5 s; a
/// slow disk or a full memory gives 10 to 20 s at a cold start.
pub const FREEZE: Duration = Duration::from_secs(30);

/// A longer gap between two looks means that the whole PC slept or stood still.
pub const STALL: Duration = Duration::from_secs(5);

/// How often the client is looked at.
pub const LOOK: Duration = Duration::from_millis(250);

/// Looks without a window, once there was one, after which the client is on its way out.
const GONE_LOOKS: u32 = 2;

/// How old a bad start may be and still count.
pub const KEEP: Duration = Duration::from_secs(3 * 24 * 60 * 60);

/// How a start went wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Crashed,
    Frozen,
}

/// Why a start is safe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    /// `phoecord launch --safe`.
    Asked,
    /// [`LIMIT`] bad starts.
    Failed,
}

/// What the user chose in a safe start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Choice {
    /// "Turn my plugins back on": Discord restarts as usual.
    BackOn,
    /// "Keep them off and let me choose": they are switched off in `config.toml`.
    KeepOff,
    /// "Do not do this again": `[phoenix] safe_mode` goes off, and Discord restarts as usual.
    Never,
}

impl Choice {
    /// Whether Discord starts again for it.
    pub fn restarts(self) -> bool {
        self != Choice::KeepOff
    }
}

/// What a launch knows of its start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Start {
    /// Seconds since the Unix epoch; also names the start in the file.
    pub at: u64,
    pub build: String,
    pub phoecord: String,
    /// The plugins the user has on, with their versions.
    pub on: BTreeMap<String, String>,
}

/// One bad start.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub at: u64,
    pub kind: Kind,
    pub build: String,
    pub phoecord: String,
    /// The plugins that were on.
    #[serde(default)]
    pub on: Vec<String>,
}

/// The safe start that runs now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Safe {
    /// [`Start::at`].
    pub at: u64,
    pub why: Why,
    /// The one plugin that was switched on or updated since the last good start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suspect: Option<String>,
    /// The `phoecord launch` that watches it, which ends with the client.
    pub watcher: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<Choice>,
}

/// `<data>/safe-mode/<client>.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// The bad starts since the last good one, oldest first.
    pub failures: Vec<Failure>,
    /// The plugins of the last good start, with their versions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub good: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub safe: Option<Safe>,
}

/// The folder of the clients' files.
pub fn folder(data: &Path) -> PathBuf {
    data.join("safe-mode")
}

/// The file of `client`.
pub fn path(data: &Path, client: &str) -> PathBuf {
    folder(data).join(format!("{client}.json"))
}

impl State {
    /// The state at `path`; empty when there is none or it cannot be read, which costs at most a
    /// safe start that does not come.
    pub fn load(path: &Path) -> State {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Makes `change` to the file at `path` as it is now, whole or not at all; an unchanged state
    /// is not written.
    pub fn change(path: &Path, change: impl FnOnce(&mut State)) -> io::Result<State> {
        let before = State::load(path);
        let mut state = before.clone();
        change(&mut state);
        if state != before {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let bytes = serde_json::to_vec_pretty(&state).map_err(io::Error::other)?;
            phoecord_core::atomic::write(path, &bytes)?;
        }
        Ok(state)
    }

    /// The bad starts that count against `start` (module docs).
    fn counting<'a>(&'a self, start: &'a Start) -> impl Iterator<Item = &'a Failure> {
        self.failures.iter().filter(|f| {
            f.build == start.build
                && f.phoecord == start.phoecord
                && start.at.saturating_sub(f.at) <= KEEP.as_secs()
                && f.on.iter().all(|id| start.on.contains_key(id))
        })
    }

    /// Whether `start` is to be a safe one. `enabled` is `[phoenix] safe_mode`; `asked` is
    /// `--safe`, which needs neither it nor a failure. With no plugin on there is nothing to turn
    /// off.
    pub fn why(&self, start: &Start, asked: bool, enabled: bool) -> Option<Why> {
        if asked {
            Some(Why::Asked)
        } else {
            (enabled && !start.on.is_empty() && self.counting(start).count() >= LIMIT)
                .then_some(Why::Failed)
        }
    }

    /// The one plugin of `start` that the last good start did not have on, or had in another
    /// version. `None` when there is none, several, or no good start is known.
    pub fn suspect(&self, start: &Start) -> Option<String> {
        let good = self.good.as_ref()?;
        let mut new = start.on.iter().filter(|(id, v)| good.get(*id) != Some(v));
        let first = new.next()?.0;
        new.next().is_none().then(|| first.clone())
    }

    /// The client is about to start. What no longer counts is dropped; a safe start leaves one
    /// failure, so the next bad start is followed by a safe one again.
    pub fn begin(&mut self, start: &Start, why: Option<Why>, watcher: u32) {
        let mut failures: Vec<Failure> = self.counting(start).cloned().collect();
        if why == Some(Why::Failed) {
            failures.drain(..failures.len().saturating_sub(LIMIT - 1));
        }
        self.failures = failures;
        self.safe = why.map(|why| Safe {
            at: start.at,
            why,
            suspect: (why == Why::Failed).then(|| self.suspect(start)).flatten(),
            watcher,
            choice: None,
        });
    }

    /// What a watched start turned out to be. A safe start says nothing about the plugins: do not
    /// call this for one.
    pub fn note(&mut self, start: &Start, event: Event) {
        self.failures.retain(|f| f.at != start.at);
        match event {
            Event::Good => {
                self.failures.clear();
                self.good = Some(start.on.clone());
            }
            Event::Failed(kind) => self.failures.push(Failure {
                at: start.at,
                kind,
                build: start.build.clone(),
                phoecord: start.phoecord.clone(),
                on: start.on.keys().cloned().collect(),
            }),
            Event::Recovered => {}
        }
    }

    /// The client of the safe start `at` is gone.
    pub fn end(&mut self, at: u64) {
        if self.safe.as_ref().is_some_and(|s| s.at == at) {
            self.safe = None;
        }
    }

    fn choose(&mut self, choice: Choice) {
        self.failures.clear();
        if let Some(safe) = &mut self.safe {
            safe.choice = Some(choice);
        }
    }
}

/// Writes down what the user chose for `client`. [`Choice::KeepOff`] switches every plugin off in
/// `config.toml`, which remembers them for "Turn them back on" (`Config::turn_all_off`), and
/// [`Choice::Never`] switches safe mode off there; the saved config is given back.
pub fn choose(
    data: &Path,
    config: &Path,
    client: &str,
    choice: Choice,
) -> Result<Option<Config>, String> {
    let mut c = match choice {
        Choice::BackOn => None,
        _ => Some(Config::load_or_init(config).map_err(|e| format!("{e:#}"))?),
    };
    if let Some(c) = &mut c {
        if choice == Choice::KeepOff {
            let ids: Vec<String> = c.plugins.keys().cloned().collect();
            let default = DEFAULT_ON.iter().copied();
            c.turn_all_off(ids.iter().map(String::as_str).chain(default))
                .map_err(|e| format!("{e:#}"))?;
        } else {
            c.phoenix.safe_mode = false;
        }
        c.save(config).map_err(|e| format!("{e:#}"))?;
    }
    State::change(&path(data, client), |s| s.choose(choice)).map_err(|e| e.to_string())?;
    Ok(c)
}

/// The safe starts that run now and wait for the user, by client.
pub fn waiting(data: &Path) -> Vec<(String, Safe)> {
    let files = std::fs::read_dir(folder(data)).into_iter().flatten();
    let mut out: Vec<(String, Safe)> = files
        .filter_map(|f| {
            let file = f.ok()?.path();
            if file.extension()? != "json" {
                return None;
            }
            let client = file.file_stem()?.to_str()?.to_string();
            let safe = State::load(&file).safe?;
            (is_name(&client) && safe.choice.is_none() && os::process_alive(safe.watcher))
                .then_some((client, safe))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// What a look at the client saw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// Its window does not answer.
    pub hung: bool,
    /// Whether it has a visible window; `None` where that cannot be told.
    pub window: Option<bool>,
}

/// Something about a start to write down ([`State::note`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Good,
    Failed(Kind),
    /// The window that was frozen answers again.
    Recovered,
}

/// The first [`STEADY`] of a client, as its watcher sees it. The clock is the caller's.
#[derive(Debug, Default)]
pub struct Session {
    last: Duration,
    /// How long the client was watched, without the time the PC slept.
    up: Duration,
    /// [`Session::up`] when the window stopped answering.
    hung: Option<Duration>,
    frozen: bool,
    had_window: bool,
    without_window: u32,
    done: bool,
}

impl Session {
    /// Whether nothing more can come of this start.
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// `now` is the time since the client started.
    pub fn look(&mut self, now: Duration, look: Look) -> Option<Event> {
        if self.done {
            return None;
        }
        let gap = now.saturating_sub(self.last);
        self.last = now;
        if gap > STALL {
            self.hung = None;
        } else {
            self.up += gap;
        }
        match look.window {
            Some(true) => {
                self.had_window = true;
                self.without_window = 0;
            }
            Some(false) => self.without_window += 1,
            None => {}
        }
        if look.hung {
            let since = *self.hung.get_or_insert(self.up);
            if !self.frozen && self.up - since >= FREEZE {
                self.frozen = true;
                return Some(Event::Failed(Kind::Frozen));
            }
            return None;
        }
        self.hung = None;
        if std::mem::take(&mut self.frozen) {
            return Some(Event::Recovered);
        }
        if self.up >= STEADY {
            self.done = true;
            return Some(Event::Good);
        }
        None
    }

    /// The client is gone. `crash`: its exit code is one of a crash; `shutdown`: the PC is being
    /// shut down or the user signed out.
    pub fn ended(&mut self, crash: bool, shutdown: bool) -> Option<Event> {
        let leaving = self.had_window && self.without_window >= GONE_LOOKS;
        // A freeze was written down when it was seen.
        let counts = !self.done && !self.frozen && crash && !shutdown && !leaving;
        self.done = true;
        counts.then_some(Event::Failed(Kind::Crashed))
    }
}

/// Whether a client that ended with `code` crashed. Only the codes a crash gives: the Task Manager
/// and `taskkill` end a process with 1, a sign-out with `0x40010004` or `0xC000013A`. On Unix a
/// signal's end is `128 + signal`.
pub fn is_crash(code: u32) -> bool {
    /// A Rust program whose main thread panicked.
    const PANIC: u32 = 101;
    if cfg!(windows) {
        matches!(
            code,
            PANIC
                | 0x4000_0015 // abort()
                | 0x8000_0003 // breakpoint: an assertion
                | 0xC000_0005 // access violation
                | 0xC000_0006 // a page could not be read
                | 0xC000_001D // illegal instruction
                | 0xC000_0025 | 0xC000_0026 // exceptions that cannot be continued
                | 0xC000_0094 // division by zero
                | 0xC000_0096 // privileged instruction
                | 0xC000_00FD // stack overflow
                | 0xC000_0374 // heap corruption
                | 0xC000_0409 // fail fast: a Rust abort, a broken stack
                | 0xC000_041D // an exception in a window's callback
                | 0xC000_0420 // assertion
                | 0xC000_0602 // fail fast
                | 0xE06D_7363 // a C++ exception nobody caught
        )
    } else {
        const BUS: u32 = if cfg!(target_os = "macos") { 10 } else { 7 };
        // SIGILL, SIGTRAP, SIGABRT, SIGFPE, SIGSEGV.
        const SIGNALS: [u32; 6] = [4, 5, 6, 8, 11, BUS];
        code == PANIC || SIGNALS.iter().any(|s| code == 128 + s)
    }
}

static CLIENT: OnceLock<String> = OnceLock::new();

/// This process belongs to a safe start of `client`: from now on it runs no plugin, and its pipe is
/// not the one other clients use (`pipe::current_pipe_name`).
pub fn enter(client: &str) {
    if CLIENT.set(client.to_string()).is_ok() {
        hold_plugins(true);
    }
}

/// The loader's [`enter`], from [`ENV`]. Before any config is read. Not for `phoecord` itself: it
/// may be started from a safe client and inherit the variable.
pub fn enter_from_env() {
    if let Ok(client) = std::env::var(ENV)
        && is_name(&client)
    {
        enter(&client);
    }
}

fn is_name(client: &str) -> bool {
    !client.is_empty() && client.chars().all(|c| c.is_ascii_lowercase())
}

/// The client of this process's safe start, if it is one.
pub fn client() -> Option<&'static str> {
    CLIENT.get().map(String::as_str)
}

/// `pipe`, or the one a safe start of this process has for itself: its proxy serves only it.
pub fn own_pipe(pipe: String) -> String {
    match client() {
        Some(client) => format!("{pipe}-safe-{client}"),
        None => pipe,
    }
}

#[cfg(test)]
mod tests;
