//! What is remembered of each guest (one running Phoenix): its accounts, its gateway connections
//! and what waits for it.
//!
//! No method calls a plugin, so none can come back here while the lock is held.

use phoecord_core::Val;
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Gateway connections of one guest: one per account, and one that was lost without a word.
const MAX_SOCKETS: usize = 8;
const MAX_ACCOUNTS: usize = 32;

#[derive(Default)]
pub struct Guests(Mutex<State>);

#[derive(Default)]
struct State {
    guests: HashMap<i64, Guest>,
    /// Counts up each time a guest shows itself.
    clock: u64,
}

#[derive(Default)]
struct Guest {
    /// When it last showed itself, by [`State::clock`].
    seen: u64,
    accounts: Vec<u64>,
    /// The one that brought the newest dispatch last.
    sockets: Vec<Socket>,
    /// For the client, each with the account whose event queued it.
    queue: VecDeque<(Option<u64>, Val)>,
}

struct Socket {
    id: u32,
    /// Its `READY` names it. A resumed session has none.
    account: Option<u64>,
    /// The arguments of its newest dispatch, which our own events repeat.
    args: Vec<u8>,
}

impl State {
    fn show(&mut self, guest: i64) -> &mut Guest {
        self.clock += 1;
        let guest = self.guests.entry(guest).or_default();
        guest.seen = self.clock;
        guest
    }
}

impl Guest {
    fn know(&mut self, account: Option<u64>) {
        if let Some(account) = account
            && !self.accounts.contains(&account)
            && self.accounts.len() < MAX_ACCOUNTS
        {
            self.accounts.push(account);
        }
    }

    /// The connection `account` is on: the newest that is not known to be another account's.
    fn socket(&self, account: Option<u64>) -> Option<&Socket> {
        let fits = |s: &&Socket| account.is_none() || s.account.is_none() || s.account == account;
        self.sockets.iter().rev().find(fits)
    }
}

impl Guests {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A dispatch came on connection `id`, the `READY` of account `ready` if that is given.
    /// Returns the account of the connection.
    pub fn dispatch(&self, guest: i64, id: u32, args: &[u8], ready: Option<u64>) -> Option<u64> {
        let mut state = self.lock();
        let guest = state.show(guest);
        guest.know(ready);
        let known = guest.sockets.iter().position(|s| s.id == id);
        let mut socket = known.map_or_else(
            || Socket {
                id,
                account: None,
                args: Vec::new(),
            },
            |at| guest.sockets.remove(at),
        );
        if ready.is_some() {
            // A new session of an account: its last connection is dead, even if nothing said so.
            guest.sockets.retain(|s| s.account != ready);
            socket.account = ready;
        }
        socket.args.clear();
        socket.args.extend_from_slice(args);
        let account = socket.account;
        guest.sockets.push(socket);
        if guest.sockets.len() > MAX_SOCKETS {
            guest.sockets.remove(0);
        }
        account
    }

    /// The connection is over, or its number is given to a new one.
    pub fn socket_gone(&self, guest: i64, id: u32) {
        if let Some(guest) = self.lock().guests.get_mut(&guest) {
            guest.sockets.retain(|s| s.id != id);
        }
    }

    /// The arguments for an event of our own to `account`; `None` without a connection.
    pub fn socket(&self, guest: i64, account: Option<u64>) -> Option<Vec<u8>> {
        let state = self.lock();
        let socket = state.guests.get(&guest)?.socket(account)?;
        Some(socket.args.clone())
    }

    /// Everything that waits for `guest`, which then waits no more.
    pub fn take_queue(&self, guest: i64) -> VecDeque<(Option<u64>, Val)> {
        let mut state = self.lock();
        let guest = state.guests.get_mut(&guest);
        guest
            .map(|g| std::mem::take(&mut g.queue))
            .unwrap_or_default()
    }

    pub fn closed(&self, guest: i64) {
        self.lock().guests.remove(&guest);
    }
}
