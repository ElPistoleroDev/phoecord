//! VoiceMessages' recording on a proxy launch. The plugin runs here, so the microphone is this
//! process's: the CLI lends one ([`lend`]), which opens the device only for a take. Which channel is
//! on screen only the loader in the client knows: it says each change on a connection that stays
//! open (`channel.shown`, a [`Client`]), and every chat bar click carries it too ([`clicked`]).
//! Several clients can share the proxy, so each one's channel is kept apart.
//!
//! A take ends with the client its window is in: when that client's connection closes, the plugin
//! hears that its window did ([`Client`]'s drop), and the microphone looks for itself whether the
//! plugin is on and the window's client is there ([`wanted`]).

use crate::{Proxy, modal_relay::ModalRelay};
use phoecord_core::{CloseReason, UiEvent};
use phoecord_loader::ipc;
use phoecord_plugins::voice_messages::{self, Microphone, PLUGIN_ID, WINDOW};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

/// A client process (`None`: one the system did not name).
type Pid = Option<u32>;

/// The channel each client shows, and the connection that said so (0: a click).
#[derive(Default)]
struct Channels(HashMap<Pid, (u64, u64)>);

impl Channels {
    /// A click in `client`: its connection goes on telling.
    fn clicked(&mut self, client: Pid, channel: u64) {
        self.0.entry(client).or_insert((0, channel)).1 = channel;
    }

    /// Forgets what `connection` said; `false` when a newer one of that client speaks already.
    fn gone(&mut self, client: Pid, connection: u64) -> bool {
        let last = self.0.get(&client).is_none_or(|(by, _)| *by == connection);
        if last {
            self.0.remove(&client);
        }
        last
    }

    fn of(&self, client: Pid) -> Option<u64> {
        self.0.get(&client).map(|(_, channel)| *channel)
    }
}

fn channels() -> MutexGuard<'static, Channels> {
    static CHANNELS: LazyLock<Mutex<Channels>> = LazyLock::new(Mutex::default);
    CHANNELS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One client's `channel.shown` connection.
pub struct Client {
    pid: Pid,
    connection: u64,
}

impl Client {
    pub fn new(pid: Pid) -> Client {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Client {
            pid,
            connection: NEXT.fetch_add(1, Ordering::Relaxed),
        }
    }

    pub fn shows(&self, channel: u64) {
        channels().0.insert(self.pid, (self.connection, channel));
    }
}

impl Drop for Client {
    /// The client has closed: nobody is left to stop a take whose window was there.
    fn drop(&mut self) {
        if !channels().gone(self.pid, self.connection)
            || !was_in(&crate::modal_relay::shared(), self.pid)
        {
            return;
        }
        let closed = UiEvent::ModalClosed {
            modal: WINDOW,
            reason: CloseReason::Outside,
        };
        if let Some(ui) = crate::ipc::ui()
            && let Err(e) = ui.modal_event(PLUGIN_ID, closed)
        {
            tracing::debug!("voice_messages: a client has closed: {e}");
        }
    }
}

/// Whether the recording window was in `client`: in no other one that is still there.
fn was_in(windows: &ModalRelay, client: Pid) -> bool {
    windows
        .client_of(PLUGIN_ID, WINDOW)
        .is_none_or(|now| now == client)
}

/// A click in the chat bar of `client`, which then showed `channel`.
pub(crate) fn clicked(client: Pid, channel: u64) {
    channels().clicked(client, channel);
}

/// The channel on screen in the client whose click is handled now, else in the one the recording
/// window is in (its timer). `None` when that client did not say.
fn shown_channel() -> Option<u64> {
    let client = match ipc::served_client() {
        Some(pid) => Some(pid),
        None => crate::modal_relay::shared().client_of(PLUGIN_ID, WINDOW)?,
    };
    channels().of(client)
}

/// Whether a take may go on: the plugin runs, and the client its window is in is there.
fn wanted(proxy: &std::sync::Weak<Proxy>) -> bool {
    proxy.upgrade().is_some_and(|p| p.runs(PLUGIN_ID))
        && crate::modal_relay::shared()
            .client_of(PLUGIN_ID, WINDOW)
            .is_some()
}

/// Lends the plugin of this process the microphone `make` gives (it is told how to ask whether a
/// take may go on) and the channel on screen. Once, before the loaders come.
pub fn lend<M: Microphone + 'static>(
    proxy: &Arc<Proxy>,
    make: impl FnOnce(Box<dyn Fn() -> bool + Send + Sync>) -> M,
) {
    let proxy = Arc::downgrade(proxy);
    voice_messages::set_shown_channel(shown_channel);
    voice_messages::set_microphone(Arc::new(make(Box::new(move || wanted(&proxy)))));
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoecord_core::Modal;
    use phoecord_transport::modal::ModalSink;
    use std::time::Duration;

    #[test]
    fn each_client_has_its_own_channel_until_its_last_connection_ends() {
        let mut c = Channels::default();
        assert_eq!(c.of(Some(1)), None, "never a guess");
        c.0.insert(Some(1), (7, 100));
        c.clicked(Some(1), 101);
        c.clicked(Some(2), 200);
        assert_eq!((c.of(Some(1)), c.of(Some(2))), (Some(101), Some(200)));
        // The loader connected anew before the old connection was seen to end.
        c.0.insert(Some(1), (8, 102));
        assert!(!c.gone(Some(1), 7));
        assert_eq!(c.of(Some(1)), Some(102));
        assert!(c.gone(Some(1), 8));
        assert_eq!((c.of(Some(1)), c.of(Some(2))), (None, Some(200)));
    }

    #[test]
    fn a_client_that_closes_ends_only_a_take_of_its_own() {
        let windows = ModalRelay::default();
        assert!(was_in(&windows, Some(1)), "nowhere: nothing to keep");
        for pid in [1, 2] {
            assert!(windows.next(Some(pid), Duration::ZERO).is_none());
        }
        ipc::serving(Some(1), || {
            windows.open(PLUGIN_ID, Modal::new(WINDOW, "t")).unwrap();
        });
        assert!(was_in(&windows, Some(1)));
        assert!(!was_in(&windows, Some(2)));
    }

    #[test]
    fn the_channel_is_the_clicking_clients() {
        let (one, two) = (Some(4_000_000_001), Some(4_000_000_002));
        let first = Client::new(one);
        first.shows(11);
        clicked(two, 22);
        assert_eq!(ipc::serving(one, shown_channel), Some(11));
        assert_eq!(ipc::serving(two, shown_channel), Some(22));
        assert_eq!(shown_channel(), None, "no click and no window");
        drop(first);
        assert_eq!(ipc::serving(one, shown_channel), None);
    }
}
