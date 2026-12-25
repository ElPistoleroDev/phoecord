//! `phoecord launch` and safe mode (`phoecord_loader::safe_mode`): whether this start of Discord
//! Phoenix is a safe one, and how it went.
//!
//! [`Plan::make`] decides once the client is known; the client then runs with [`Plan::env`]. A safe
//! start on the proxy transport gets a proxy of its own on a free port: the one on the usual port
//! may serve another Discord, whose plugins go on. [`Plan::watch`] follows the process for its
//! first `STEADY` (a safe start for as long as it runs), so a launch that had nothing left to do
//! stays that long.

use crate::portable_proxy;
use anyhow::Result;
use phoecord_catalog::store::Store;
use phoecord_installer::discover::Client;
use phoecord_installer::phoenix_release::release_of;
use phoecord_loader::safe_mode::{
    self, Choice, ENV, Event, Kind, LOOK, Session, Start, State, Why, os,
};
use phoecord_proxy::config::{Config, Paths, hold_plugins};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// This start, as safe mode sees it.
#[derive(Clone, Debug)]
pub struct Plan {
    /// The client's name: Stable and Canary are counted apart.
    client: String,
    file: PathBuf,
    start: Start,
    pub why: Option<Why>,
    /// Where a safe start's own proxy listens.
    pub listen: Option<String>,
}

impl Plan {
    /// The plan for a start of `client`; `asked` is `--safe`.
    pub fn make(paths: &Paths, cfg: &Config, client: &Client, asked: bool) -> Result<Plan> {
        let name = name_of(client);
        let file = safe_mode::path(&paths.data, &name);
        let start = Start {
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            build: build_of(client),
            phoecord: env!("CARGO_PKG_VERSION").to_string(),
            on: plugins_on(paths, cfg),
        };
        let why = State::load(&file).why(&start, asked, cfg.phoenix.safe_mode);
        let listen = match why {
            Some(_) => Some(format!("127.0.0.1:{}", portable_proxy::free_port()?)),
            None => None,
        };
        Ok(Plan {
            client: name,
            file,
            start,
            why,
            listen,
        })
    }

    pub fn is_safe(&self) -> bool {
        self.why.is_some()
    }

    /// The variable the client gets, also in a normal start: this process may have inherited it
    /// from a safe one.
    pub fn env(&self) -> (String, String) {
        let client = if self.is_safe() { &self.client } else { "" };
        (ENV.to_string(), client.to_string())
    }

    /// A safe start: this process, whose proxy serves only this client, runs no plugin either.
    pub fn enter(&self) {
        if self.is_safe() {
            safe_mode::enter(&self.client);
        }
    }

    /// The client is started next.
    pub fn begin(&self) {
        self.change(|s| s.begin(&self.start, self.why, std::process::id()));
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        if let Err(e) = State::change(&self.file, change) {
            tracing::warn!("safe mode: {} not written: {e}", self.file.display());
        }
    }

    /// Follows the client's process `pid`, just started, on a thread of its own.
    pub fn watch(&self, pid: u32) -> Watch {
        let (ended, end) = channel();
        let plan = self.clone();
        let thread = std::thread::spawn(move || match plan.why {
            Some(_) => plan.follow_safe(&end),
            None => plan.follow(&end, || os::look(pid)),
        });
        Watch { ended, thread }
    }

    /// A normal start, until it is known how it went.
    fn follow(&self, end: &Receiver<u32>, look: impl Fn() -> safe_mode::Look) {
        let started = Instant::now();
        let mut session = Session::default();
        while !session.is_done() {
            let event = match end.recv_timeout(LOOK) {
                Ok(code) => session.ended(safe_mode::is_crash(code), os::shutting_down()),
                Err(RecvTimeoutError::Timeout) => session.look(started.elapsed(), look()),
                // This process is on its way out: nobody sees how the start goes.
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let Some(event) = event else { continue };
            match event {
                Event::Good => tracing::info!("safe mode: this start of Discord went well"),
                Event::Recovered => tracing::info!("safe mode: Discord's window answers again"),
                Event::Failed(Kind::Crashed) => {
                    tracing::warn!("safe mode: Discord crashed soon after its start")
                }
                Event::Failed(Kind::Frozen) => tracing::warn!(
                    "safe mode: Discord's window has not answered for {} s",
                    safe_mode::FREEZE.as_secs()
                ),
            }
            self.change(|s| s.note(&self.start, event));
        }
    }

    /// A safe start, until the client is gone.
    fn follow_safe(&self, end: &Receiver<u32>) {
        loop {
            match end.recv_timeout(4 * LOOK) {
                Ok(code) => {
                    if safe_mode::is_crash(code) {
                        tracing::warn!(
                            "safe mode: Discord crashed ({code:#x}) without any plugin: they are not the cause"
                        );
                    }
                    break;
                }
                Err(RecvTimeoutError::Timeout) => {
                    // The plugins are off in the config now: those switched on again run at once.
                    let safe = State::load(&self.file).safe;
                    if safe
                        .is_some_and(|s| s.at == self.start.at && s.choice == Some(Choice::KeepOff))
                    {
                        hold_plugins(false);
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.change(|s| s.end(self.start.at));
    }
}

/// A client being followed.
pub struct Watch {
    ended: Sender<u32>,
    thread: JoinHandle<()>,
}

impl Watch {
    /// Where the client's exit code goes, once.
    pub fn sender(&self) -> Sender<u32> {
        self.ended.clone()
    }

    /// The client ended with `code`; returns when that is written down.
    pub fn ended(self, code: u32) {
        let _ = self.ended.send(code);
        self.wait();
    }

    /// Returns once there is nothing more to see. Someone else has to hold a [`Watch::sender`].
    pub fn wait(self) {
        drop(self.ended);
        let _ = self.thread.join();
    }
}

/// `stable`, `canary` and so on.
fn name_of(client: &Client) -> String {
    let version = client.version.as_deref().unwrap_or_default();
    let name = release_of(&client.exe, version).api_name();
    // Linux names the executable the same in both; the folder tells them apart.
    if name == "stable"
        && client
            .root
            .to_string_lossy()
            .to_lowercase()
            .contains("canary")
    {
        return "canary".to_string();
    }
    name.to_string()
}

fn build_of(client: &Client) -> String {
    let len = std::fs::metadata(&client.exe).map_or(0, |m| m.len());
    format!("{} ({len})", client.version.as_deref().unwrap_or("?"))
}

/// The plugins the user has on, with their versions.
fn plugins_on(paths: &Paths, cfg: &Config) -> BTreeMap<String, String> {
    let packages = Store::new(&paths.data, &paths.config).list();
    let packages = packages.into_iter().filter_map(|p| p.manifest);
    let mut all = crate::chain().manifests();
    all.extend(packages.map(|m| m.manifest));
    all.into_iter()
        .filter(|m| cfg.switched_on(&m.id))
        .map(|m| (m.id, m.version))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoecord_installer::Channel;
    use phoecord_installer::discover::Source;
    use phoecord_loader::safe_mode::Look;

    fn client(root: &str, exe: &str) -> Client {
        Client {
            channel: Channel::Phoenix,
            source: Source::Native,
            root: root.into(),
            exe: PathBuf::from(root).join(exe),
            version: Some("2.0.102170".into()),
        }
    }

    fn crash() -> u32 {
        if cfg!(windows) { 0xC000_0005 } else { 128 + 11 }
    }

    /// A start of `client` that ends with `code` at once.
    fn run(paths: &Paths, cfg: &Config, client: &Client, code: u32) -> Plan {
        let plan = Plan::make(paths, cfg, client, false).unwrap();
        plan.begin();
        let (tx, rx) = channel();
        tx.send(code).unwrap();
        if plan.is_safe() {
            plan.follow_safe(&rx);
        } else {
            plan.follow(&rx, Look::default);
        }
        plan
    }

    #[test]
    fn stable_and_canary_have_their_own_names() {
        assert_eq!(name_of(&client("/a/discord", "Discord.exe")), "stable");
        assert_eq!(
            name_of(&client("/a/DiscordCanary", "DiscordCanary.exe")),
            "canary"
        );
        assert_eq!(name_of(&client("/a/discordcanary", "Discord")), "canary");
    }

    #[test]
    fn the_third_start_after_two_crashes_is_safe_for_that_client_only() {
        let t = tempfile::tempdir().unwrap();
        let paths = Paths {
            config: t.path().join("config.toml"),
            data: t.path().to_path_buf(),
        };
        // NoTrack is on by default.
        let mut cfg = Config::default();
        let stable = client("/a/discord", "Discord.exe");
        let canary = client("/a/discordcanary", "DiscordCanary.exe");
        // Two starts within a second are told apart by their time: move the first back.
        let first = run(&paths, &cfg, &stable, crash());
        assert_eq!(first.env(), (ENV.to_string(), String::new()));
        State::change(&first.file, |s| s.failures[0].at -= 10).unwrap();
        run(&paths, &cfg, &canary, crash());
        // Quit at once: no bad start.
        run(&paths, &cfg, &stable, 0);
        assert!(!run(&paths, &cfg, &stable, crash()).is_safe());

        let safe = Plan::make(&paths, &cfg, &stable, false).unwrap();
        assert_eq!(safe.why, Some(Why::Failed));
        assert_eq!(safe.env().1, "stable");
        assert!(safe.listen.is_some(), "a proxy of its own");
        assert!(!Plan::make(&paths, &cfg, &canary, false).unwrap().is_safe());
        assert!(Plan::make(&paths, &cfg, &canary, true).unwrap().is_safe());
        cfg.phoenix.safe_mode = false;
        assert!(!Plan::make(&paths, &cfg, &stable, false).unwrap().is_safe());
        cfg.phoenix.safe_mode = true;

        // The safe start crashes too: not counted, and it leaves nothing running.
        assert!(run(&paths, &cfg, &stable, crash()).is_safe());
        let state = State::load(&safe.file);
        assert_eq!(state.failures.len(), 1);
        assert_eq!(state.safe, None);
    }

    #[test]
    fn a_launch_that_goes_away_says_nothing() {
        let t = tempfile::tempdir().unwrap();
        let paths = Paths {
            config: t.path().join("config.toml"),
            data: t.path().to_path_buf(),
        };
        let client = client("/a/discord", "Discord.exe");
        let plan = Plan::make(&paths, &Config::default(), &client, false).unwrap();
        plan.begin();
        plan.watch(u32::MAX - 1).wait();
        assert_eq!(State::load(&plan.file), State::default());
    }
}
