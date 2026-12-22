//! Which signed-in account this client window shows, for ActiveAccountNotifications: after each
//! render of the account panel, the one known account id in the panel's state
//! ([`account_profile`](crate::hooks::account_profile) opens the profile of the same one).
//!
//! The panel is drawn again when the account is switched, so the new one is known in that frame.
//! It is told to `phoecord_transport::on_screen`: here, or on the proxy transport over a
//! connection that stays open as long as the client runs (`account.shown`), from a thread of its
//! own. The place of the id is kept, so a render reads a few words; the whole state is searched
//! again when no known id is there any more, and every [`SEARCH_EVERY`].
//!
//! Registered only when the plugin is on at start. Without it (another platform, a build whose
//! panel is not located) the client's saved choice and its requests tell the account.

use crate::found::View;
use crate::hooks::abi::Memory;
use crate::hooks::account_profile::{BOXED_BYTES, STATE_BYTES, pointer, words};
use crate::hooks::view_wrap::{RenderCall, ViewHook};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const SEARCH_EVERY: Duration = Duration::from_secs(2);

/// Where in the panel's state the id is: at this offset, or in the box whose pointer is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    at: usize,
    inside: Option<usize>,
}

fn read(mem: &dyn Memory, state: usize, place: Place) -> Option<u64> {
    let word = mem.word(state.checked_add(place.at)?)?;
    Some(match place.inside {
        None => word as u64,
        Some(_) if !pointer(word) => return None,
        Some(at) => mem.word(word.checked_add(at)?)? as u64,
    })
}

/// The one account of `known` in the state at `state` or in what it points to, and where it is
/// first; `None` when none or several are there.
fn search(mem: &dyn Memory, state: usize, known: &[u64]) -> Option<(u64, Place)> {
    let own = words(mem, state, STATE_BYTES);
    let inline = own.iter().enumerate().map(|(i, &word)| {
        let at = i * 8;
        (word as u64, Place { at, inside: None })
    });
    let boxed = own
        .iter()
        .enumerate()
        .filter(|&(_, &word)| pointer(word))
        .flat_map(|(i, &word)| {
            let inner = words(mem, word, BOXED_BYTES).into_iter().enumerate();
            inner.map(move |(j, word)| {
                let inside = Some(j * 8);
                (word as u64, Place { at: i * 8, inside })
            })
        });
    let mut found: Option<(u64, Place)> = None;
    for (id, place) in inline.chain(boxed).filter(|(id, _)| known.contains(id)) {
        match found {
            Some((other, _)) if other != id => return None,
            Some(_) => {}
            None => found = Some((id, place)),
        }
    }
    found
}

#[derive(Default)]
struct Seen {
    place: Option<Place>,
    searched: Option<Instant>,
    told: Option<u64>,
}

/// The hook on the account panel.
pub struct ShownAccount<M> {
    memory: M,
    /// Whether the plugin is on now.
    enabled: Box<dyn Fn() -> bool + Send + Sync>,
    /// Every account signed in this run.
    known: Box<dyn Fn() -> Vec<u64> + Send + Sync>,
    /// Hears the account each time it is another one. Must not wait.
    tell: Box<dyn Fn(u64) + Send + Sync>,
    seen: Mutex<Seen>,
}

impl<M: Memory> ShownAccount<M> {
    pub fn new(
        memory: M,
        enabled: impl Fn() -> bool + Send + Sync + 'static,
        known: impl Fn() -> Vec<u64> + Send + Sync + 'static,
        tell: impl Fn(u64) + Send + Sync + 'static,
    ) -> ShownAccount<M> {
        ShownAccount {
            memory,
            enabled: Box::new(enabled),
            known: Box::new(known),
            tell: Box::new(tell),
            seen: Mutex::default(),
        }
    }

    fn look(&self, state: usize, now: Instant) {
        let known = (self.known)();
        // With one account there is nothing to tell apart.
        if known.len() < 2 {
            return;
        }
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let mut account = seen
            .place
            .and_then(|place| read(&self.memory, state, place))
            .filter(|id| known.contains(id));
        let due = seen
            .searched
            .is_none_or(|at| now.saturating_duration_since(at) >= SEARCH_EVERY);
        if account.is_none() || due {
            seen.searched = Some(now);
            if let Some((id, place)) = search(&self.memory, state, &known) {
                seen.place = Some(place);
                account = Some(id);
            }
        }
        if let Some(id) = account
            && seen.told.replace(id) != Some(id)
        {
            drop(seen);
            (self.tell)(id);
        }
    }
}

impl<M: Memory + Send + Sync + 'static> ViewHook for ShownAccount<M> {
    fn after(&self, call: &RenderCall) {
        if call.view == View::AccountPanel && (self.enabled)() {
            self.look(call.state, Instant::now());
        }
    }
}

/// How often the account is said again: the proxy may have started anew.
const AGAIN_EVERY: Duration = Duration::from_secs(10);

/// Starts the thread that tells the proxy; the returned function gives it the account. The
/// connection stays open, so the proxy forgets the account when this client goes.
pub fn proxy_teller() -> impl Fn(u64) + Send + Sync + 'static {
    let (accounts, taken) = std::sync::mpsc::channel::<u64>();
    let spawned = std::thread::Builder::new()
        .name("phoecord-shown-account".into())
        .spawn(move || tell_proxy(&taken));
    if let Err(e) = spawned {
        crate::log::Logger::from_env().log(&format!("shown account: no thread ({e})"));
    }
    move |account| {
        let _ = accounts.send(account);
    }
}

fn tell_proxy(accounts: &std::sync::mpsc::Receiver<u64>) {
    use crate::{ipc, pipe};
    use std::io::Write;
    use std::sync::mpsc::RecvTimeoutError;
    let mut connection = None;
    let Ok(mut account) = accounts.recv() else {
        return;
    };
    loop {
        // Only the newest matters.
        while let Ok(newer) = accounts.try_recv() {
            account = newer;
        }
        if connection.is_none() {
            let name = pipe::current_pipe_name();
            connection = name.and_then(|name| pipe::connect_waiting(&name)).ok();
        }
        if let Some(to) = &mut connection
            && let Ok(line) = ipc::encode_line(&ipc::Msg::AccountShown { user: account })
            && to
                .write_all(line.as_ref())
                .and_then(|()| to.flush())
                .is_err()
        {
            // Gone since the last time: once more on a new one, now.
            connection = pipe::current_pipe_name()
                .and_then(|name| pipe::connect_waiting(&name))
                .and_then(|mut to| to.write_all(line.as_ref()).map(|()| to))
                .ok();
        }
        match accounts.recv_timeout(AGAIN_EVERY) {
            Ok(newer) => account = newer,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Reads the test's own memory, inside the given ranges only.
    struct Ranges(Vec<(usize, usize)>);

    impl Memory for Ranges {
        fn read(&self, addr: usize, buf: &mut [u8]) -> bool {
            let inside = self
                .0
                .iter()
                .any(|&(start, len)| addr >= start && addr + buf.len() <= start + len);
            if inside {
                // SAFETY: inside a live buffer of the test's.
                unsafe {
                    std::ptr::copy_nonoverlapping(addr as *const u8, buf.as_mut_ptr(), buf.len());
                }
            }
            inside
        }
    }

    const MAIN: usize = 1_219_803_151_180_370_021;
    const ALT: usize = 1_562_125_092_815_900_833;

    fn hook(
        ranges: &[&[usize]],
        known: &[usize],
    ) -> (ShownAccount<Ranges>, Arc<Mutex<Vec<usize>>>) {
        let ranges = ranges
            .iter()
            .map(|r| (r.as_ptr() as usize, size_of_val(*r)))
            .collect();
        let told = Arc::new(Mutex::new(Vec::new()));
        let hears = told.clone();
        let known: Vec<u64> = known.iter().map(|&id| id as u64).collect();
        let hook = ShownAccount::new(
            Ranges(ranges),
            || true,
            move || known.clone(),
            move |id| hears.lock().unwrap().push(id as usize),
        );
        (hook, told)
    }

    #[test]
    fn a_switch_is_told_at_the_next_render_and_each_account_once() {
        let mut boxed = vec![0usize; 32];
        let mut state = vec![0usize; 64];
        boxed[4] = MAIN;
        state[9] = boxed.as_ptr() as usize;
        let at = state.as_ptr() as usize;
        let (hook, told) = hook(&[&state, &boxed], &[MAIN, ALT]);
        let t0 = Instant::now();
        hook.look(at, t0);
        hook.look(at, t0 + Duration::from_millis(16));
        assert_eq!(*told.lock().unwrap(), [MAIN]);
        // SAFETY: the test's own live buffer; written through a pointer as the client would.
        unsafe { boxed.as_mut_ptr().add(4).write_volatile(ALT) };
        hook.look(at, t0 + Duration::from_millis(32));
        assert_eq!(*told.lock().unwrap(), [MAIN, ALT]);
        // The id moved: found again at once, not only after a while.
        // SAFETY: as above.
        unsafe {
            boxed.as_mut_ptr().add(4).write_volatile(0);
            state.as_mut_ptr().add(20).write_volatile(MAIN);
        }
        hook.look(at, t0 + Duration::from_millis(48));
        assert_eq!(*told.lock().unwrap(), [MAIN, ALT, MAIN]);
    }

    #[test]
    fn both_ids_or_one_account_say_nothing() {
        let mut state = vec![0usize; 64];
        state[1] = MAIN;
        state[2] = ALT;
        let at = state.as_ptr() as usize;
        let (both, told) = hook(&[&state], &[MAIN, ALT]);
        both.look(at, Instant::now());
        assert!(told.lock().unwrap().is_empty());
        let (one, told) = hook(&[&state], &[MAIN]);
        one.look(at, Instant::now());
        assert!(told.lock().unwrap().is_empty());
    }
}
