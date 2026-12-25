//! Whether you are in voice, by client: read from each gateway connection itself, also while the
//! plugin is off, so switching it on in a call starts at once. Only your own voice state is
//! looked at, and only the channel's id is kept, in memory.

use phoecord_core::Val;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// How long you count as in the call after its gateway connection is gone: a lost connection is
/// resumed in this time, a signed-out account never comes back.
const LOST: Duration = Duration::from_secs(60);

/// A client's process (`None`: not known) and an account in it.
type Key = (Option<u32>, u64);

#[derive(Default)]
struct Place {
    /// This client's gateway session of the account.
    session: Option<String>,
    channel: Option<u64>,
    /// Open connections, and since when there is none.
    open: usize,
    lost: Option<Instant>,
}

/// The accounts' places.
#[derive(Default)]
pub struct Places(Mutex<HashMap<Key, Place>>);

impl Places {
    fn lock(&self) -> MutexGuard<'_, HashMap<Key, Place>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Follows one gateway connection of the client process `client`.
    pub fn follow(self: &Arc<Places>, client: Option<u32>) -> Follow {
        Follow {
            places: self.clone(),
            client,
            key: None,
        }
    }

    /// The voice channel the client process `client` is in. A connection whose process is not
    /// known counts for every client.
    pub fn channel(&self, client: Option<u32>, now: Instant) -> Option<u64> {
        self.lock()
            .iter()
            .filter(|((of, _), _)| client.is_none() || of.is_none() || *of == client)
            .filter(|(_, p)| {
                p.lost
                    .is_none_or(|at| now.saturating_duration_since(at) < LOST)
            })
            .find_map(|(_, p)| p.channel)
    }
}

/// The places the proxy's gateway writes.
pub fn shared_places() -> Arc<Places> {
    static SHARED: OnceLock<Arc<Places>> = OnceLock::new();
    SHARED.get_or_init(Arc::default).clone()
}

/// One gateway connection; dropped with it.
pub struct Follow {
    places: Arc<Places>,
    client: Option<u32>,
    key: Option<Key>,
}

impl Follow {
    /// A server's frame `name` on this connection, which is signed in as `account`.
    pub fn frame(&mut self, account: Option<u64>, name: &str, frame: &Val) {
        let Some(account) = account else { return };
        let key = (self.client, account);
        if self.key != Some(key) {
            self.close();
            let mut places = self.places.lock();
            // Clients that are long gone.
            places.retain(|_, p| p.lost.is_none_or(|at| at.elapsed() < LOST * 10));
            let place = places.entry(key).or_default();
            place.open += 1;
            place.lost = None;
            self.key = Some(key);
        }
        let Some(d) = frame.get("d") else { return };
        let session = || d.str_at(&["session_id"]).map(str::to_string);
        let mut places = self.places.lock();
        let Some(place) = places.get_mut(&key) else {
            return;
        };
        match name {
            // A new session is in no channel until the client joins again.
            "READY" => {
                place.session = session();
                place.channel = None;
            }
            "VOICE_STATE_UPDATE" if d.id_at(&["user_id"]) == Some(account) => {
                // Another device's: the call, if any, is there and not here.
                let other = place.session.is_some() && place.session != session();
                place.channel = d.id_at(&["channel_id"]).filter(|_| !other);
            }
            _ => {}
        }
    }

    fn close(&mut self) {
        let Some(key) = self.key.take() else { return };
        if let Some(place) = self.places.lock().get_mut(&key) {
            place.open = place.open.saturating_sub(1);
            if place.open == 0 {
                place.lost = Some(Instant::now());
            }
        }
    }
}

impl Drop for Follow {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::j;

    const ME: u64 = 77;

    fn ready(f: &mut Follow, me: u64, session: &str) {
        let d = format!(r#"{{"d":{{"session_id":"{session}","user":{{"id":"{me}"}}}}}}"#);
        f.frame(Some(me), "READY", &j(&d));
    }

    fn voice(f: &mut Follow, me: u64, user: u64, session: &str, channel: Option<u64>) {
        let channel = channel.map_or("null".into(), |c| format!("\"{c}\""));
        let d = format!(
            r#"{{"d":{{"user_id":"{user}","session_id":"{session}","channel_id":{channel}}}}}"#
        );
        f.frame(Some(me), "VOICE_STATE_UPDATE", &j(&d));
    }

    #[test]
    fn only_your_own_call_on_this_client_counts() {
        let places = Arc::<Places>::default();
        let now = Instant::now();
        let mut f = places.follow(Some(10));
        ready(&mut f, ME, "s");
        voice(&mut f, ME, 5, "x", Some(1));
        assert_eq!(places.channel(Some(10), now), None);
        voice(&mut f, ME, ME, "phone", Some(1));
        assert_eq!(places.channel(Some(10), now), None);
        voice(&mut f, ME, ME, "s", Some(1));
        assert_eq!(places.channel(Some(10), now), Some(1));
        assert_eq!(places.channel(Some(11), now), None, "another client");
        voice(&mut f, ME, ME, "s", Some(2));
        assert_eq!(places.channel(Some(10), now), Some(2));
        // The call goes on on the phone.
        voice(&mut f, ME, ME, "phone", Some(2));
        assert_eq!(places.channel(Some(10), now), None);
        voice(&mut f, ME, ME, "s", Some(2));
        voice(&mut f, ME, ME, "s", None);
        assert_eq!(places.channel(Some(10), now), None);
    }

    #[test]
    fn a_new_session_is_in_no_call_and_a_resumed_one_still_is() {
        let places = Arc::<Places>::default();
        let mut f = places.follow(Some(10));
        ready(&mut f, ME, "s");
        voice(&mut f, ME, ME, "s", Some(1));
        let mut resumed = places.follow(Some(10));
        resumed.frame(Some(ME), "RESUMED", &j(r#"{"d":{}}"#));
        drop(f);
        let later = Instant::now() + LOST * 2;
        assert_eq!(places.channel(Some(10), later), Some(1));
        ready(&mut resumed, ME, "t");
        assert_eq!(places.channel(Some(10), later), None);
    }

    #[test]
    fn a_lost_connection_ends_the_call_after_a_while() {
        let places = Arc::<Places>::default();
        let mut f = places.follow(None);
        ready(&mut f, ME, "s");
        voice(&mut f, ME, ME, "s", Some(1));
        drop(f);
        let now = Instant::now();
        assert_eq!(places.channel(Some(10), now), Some(1));
        assert_eq!(places.channel(Some(10), now + LOST * 2), None);
    }

    #[test]
    fn a_second_account_out_of_voice_changes_nothing() {
        let places = Arc::<Places>::default();
        let (mut a, mut b) = (places.follow(Some(10)), places.follow(Some(10)));
        ready(&mut a, ME, "s");
        ready(&mut b, 88, "o");
        voice(&mut a, ME, ME, "s", Some(1));
        voice(&mut b, 88, 88, "o", None);
        assert_eq!(places.channel(Some(10), Instant::now()), Some(1));
    }
}
