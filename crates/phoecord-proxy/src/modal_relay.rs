//! The windows of the proxy's plugins. The proxy cannot draw: it queues what `Host::open_modal`
//! and `Host::close_modal` ask, and the loader in the client takes it with `modal.poll` on the
//! loader pipe, draws it, and sends back what the user does (`ui.event` `modal_event`). Several
//! clients (Stable and Canary) may share the proxy: each has a queue of its own, and a window goes
//! to the one whose click asked for it.

use phoecord_core::Modal;
use phoecord_loader::ipc::{self, ModalOp, Msg};
use phoecord_transport::modal::ModalSink;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// How long one `modal.poll` waits for something to happen.
pub const WAIT: Duration = Duration::from_secs(10);
/// A loader that has not asked for this long is gone: windows are refused again.
const GONE: Duration = Duration::from_secs(30);
/// The most operations kept for a client that is between two polls.
const MAX_QUEUED: usize = 32;

/// One client process that asks for windows (`None`: one the system did not name).
struct Client {
    pid: Option<u32>,
    queue: VecDeque<ModalOp>,
    asked: Instant,
    /// The accounts seen signed in there.
    accounts: BTreeSet<u64>,
}

#[derive(Default)]
struct State {
    /// By their first poll, the newest last.
    clients: Vec<Client>,
    /// The client each open window is in, by plugin and window id.
    windows: HashMap<(String, String), Option<u32>>,
}

impl State {
    fn drop_gone(&mut self) {
        self.clients.retain(|c| c.asked.elapsed() <= GONE);
        let clients = &self.clients;
        self.windows
            .retain(|_, pid| clients.iter().any(|c| c.pid == *pid));
    }

    fn client(&mut self, pid: Option<u32>) -> Option<&mut Client> {
        self.clients.iter_mut().find(|c| c.pid == pid)
    }

    /// Where a window goes: to the client whose click is handled now; else where it is open
    /// already; else to the one `account` is signed in to, or the one connected last.
    fn place(&self, account: Option<u64>, window: &(String, String)) -> Option<Option<u32>> {
        let here = |pid: &Option<u32>| self.clients.iter().any(|c| c.pid == *pid);
        let clicked = ipc::served_client().map(Some).filter(here);
        let open = || self.windows.get(window).copied().filter(here);
        let signed_in = || {
            let account = account?;
            let mut newest_first = self.clients.iter().rev();
            let client = newest_first.find(|c| c.accounts.contains(&account))?;
            Some(client.pid)
        };
        clicked
            .or_else(open)
            .or_else(signed_in)
            .or_else(|| self.clients.last().map(|c| c.pid))
    }

    fn push(&mut self, pid: Option<u32>, op: ModalOp) {
        if let Some(client) = self.client(pid) {
            if client.queue.len() >= MAX_QUEUED {
                client.queue.pop_front();
            }
            client.queue.push_back(op);
        }
    }
}

#[derive(Default)]
pub struct ModalRelay {
    state: Mutex<State>,
    added: Condvar,
}

impl ModalRelay {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The next operation for the client `pid`, waiting up to `wait` for one.
    pub fn next(&self, pid: Option<u32>, wait: Duration) -> Option<ModalOp> {
        let mut state = self.state();
        match state.client(pid) {
            Some(client) => client.asked = Instant::now(),
            None => state.clients.push(Client {
                pid,
                queue: VecDeque::new(),
                asked: Instant::now(),
                accounts: BTreeSet::new(),
            }),
        }
        let nothing = |s: &mut State| s.client(pid).is_some_and(|c| c.queue.is_empty());
        let (mut state, _) = self
            .added
            .wait_timeout_while(state, wait, nothing)
            .unwrap_or_else(PoisonError::into_inner);
        let client = state.client(pid)?;
        client.asked = Instant::now();
        client.queue.pop_front()
    }

    /// The client `pid` did not take its answer: it has closed.
    pub fn gone(&self, pid: Option<u32>) {
        let mut state = self.state();
        state.clients.retain(|c| c.pid != pid);
        state.drop_gone();
    }

    /// `account` did something in the client `pid`: it is signed in there.
    pub fn signed_in(&self, pid: u32, account: u64) {
        if let Some(client) = self.state().client(Some(pid)) {
            client.accounts.insert(account);
        }
    }
}

impl ModalSink for ModalRelay {
    fn open(&self, plugin: &str, modal: Modal) -> Result<(), String> {
        self.open_as(None, plugin, modal)
    }

    fn open_as(&self, account: Option<u64>, plugin: &str, modal: Modal) -> Result<(), String> {
        let op = ModalOp::Open {
            plugin: plugin.to_string(),
            modal: (&modal).into(),
        };
        // The longest answer this can travel in.
        ipc::encode_line(&Msg::ModalOp {
            id: u64::MAX,
            op: Some(op.clone()),
        })
        .map_err(|e| format!("the window is too large to show: {e}"))?;
        let mut state = self.state();
        state.drop_gone();
        let window = (plugin.to_string(), modal.id.clone());
        let Some(pid) = state.place(account, &window) else {
            return Err("no client window to show it in (PhoeCord's loader is not there)".into());
        };
        let before = state.windows.insert(window, pid);
        if let Some(other) = before.filter(|p| *p != pid) {
            // The plugin has one window of this id: the one in the other client is dead now.
            let close = ModalOp::Close {
                plugin: plugin.to_string(),
                modal: modal.id.clone(),
            };
            state.push(other, close);
        }
        state.push(pid, op);
        drop(state);
        self.added.notify_all();
        Ok(())
    }

    fn close(&self, plugin: &str, id: &str) {
        let mut state = self.state();
        state.drop_gone();
        let window = (plugin.to_string(), id.to_string());
        // Nobody to tell: the window is gone with its client.
        let Some(pid) = state.place(None, &window) else {
            return;
        };
        let pid = state.windows.remove(&window).unwrap_or(pid);
        let op = ModalOp::Close {
            plugin: plugin.to_string(),
            modal: id.to_string(),
        };
        state.push(pid, op);
        drop(state);
        self.added.notify_all();
    }
}

/// The one relay of the process.
pub fn shared() -> Arc<ModalRelay> {
    static SHARED: OnceLock<Arc<ModalRelay>> = OnceLock::new();
    SHARED.get_or_init(Arc::default).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    const STABLE: Option<u32> = Some(10);
    const CANARY: Option<u32> = Some(20);

    fn window() -> Modal {
        Modal::new("m", "t")
    }

    /// What the client `pid` is told now: `open`, `close` or nothing.
    fn told(relay: &ModalRelay, pid: Option<u32>) -> Option<&'static str> {
        relay.next(pid, Duration::ZERO).map(|op| match op {
            ModalOp::Open { .. } => "open",
            ModalOp::Close { .. } => "close",
        })
    }

    /// Two clients that asked, Canary last.
    fn two() -> ModalRelay {
        let relay = ModalRelay::default();
        assert_eq!((told(&relay, STABLE), told(&relay, CANARY)), (None, None));
        relay
    }

    #[test]
    fn windows_are_refused_until_a_loader_asks_then_handed_over_in_order() {
        // One client the system did not name.
        let relay = ModalRelay::default();
        assert!(relay.open("p", window()).is_err());
        assert_eq!(told(&relay, None), None);
        relay.open("p", window()).unwrap();
        relay.close("p", "m");
        assert_eq!(told(&relay, None), Some("open"));
        assert_eq!(told(&relay, None), Some("close"));
        assert_eq!(told(&relay, None), None);
    }

    #[test]
    fn a_window_and_its_close_go_to_the_client_whose_click_asked() {
        let relay = two();
        ipc::serving(STABLE, || relay.open("p", window())).unwrap();
        assert_eq!(told(&relay, CANARY), None);
        assert_eq!(told(&relay, STABLE), Some("open"));
        // Later, by a timer: where the window is.
        relay.open("p", window()).unwrap();
        relay.close("p", "m");
        assert_eq!(told(&relay, CANARY), None);
        assert_eq!(told(&relay, STABLE), Some("open"));
        assert_eq!(told(&relay, STABLE), Some("close"));
    }

    #[test]
    fn a_click_in_the_other_client_moves_the_window_there() {
        let relay = two();
        ipc::serving(STABLE, || relay.open("p", window())).unwrap();
        assert_eq!(told(&relay, STABLE), Some("open"));
        ipc::serving(CANARY, || relay.open("p", window())).unwrap();
        assert_eq!(told(&relay, STABLE), Some("close"));
        assert_eq!(told(&relay, CANARY), Some("open"));
    }

    #[test]
    fn a_window_nobody_clicked_for_goes_to_its_account_else_to_the_newest_client() {
        let relay = two();
        relay.signed_in(10, 1);
        relay.open_as(Some(1), "p", window()).unwrap();
        assert_eq!(told(&relay, STABLE), Some("open"));
        relay.open_as(Some(2), "q", window()).unwrap();
        assert_eq!(told(&relay, CANARY), Some("open"));
        assert_eq!(told(&relay, STABLE), None);
        // Canary closes: Stable is the one left.
        relay.gone(CANARY);
        relay.open_as(Some(2), "q", window()).unwrap();
        assert_eq!(told(&relay, STABLE), Some("open"));
    }

    #[test]
    fn both_clients_may_wait_at_once_and_only_the_right_one_wakes_with_it() {
        let relay = Arc::new(two());
        let wait = |pid| {
            let relay = relay.clone();
            std::thread::spawn(move || relay.next(pid, Duration::from_millis(500)).is_some())
        };
        let (stable, canary) = (wait(STABLE), wait(CANARY));
        std::thread::sleep(Duration::from_millis(50));
        ipc::serving(STABLE, || relay.open("p", window())).unwrap();
        assert!(stable.join().unwrap());
        assert!(!canary.join().unwrap());
    }
}
