//! The account's favourite emoji for FavoriteEmojiFirst's sort of the `:` autocomplete.
//!
//! They are in the account's settings, which only the proxy reads. [`start`] asks it
//! (`favorites.get`) on a thread of its own until it knows them; [`want`], called as the
//! autocomplete is made, asks again when the answer is older than [`FRESH`], so a new favourite
//! counts a moment later.

use crate::hooks::no_server_emojis::Favorites;
use crate::ipc::Msg;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long an answer is taken as it is.
const FRESH: Duration = Duration::from_secs(10);
/// Tries after the start, [`WAIT`] apart: the client reads its settings a while after it opened.
const START_TRIES: u32 = 60;
const WAIT: Duration = Duration::from_secs(5);

struct State {
    known: Option<Arc<Favorites>>,
    /// When the proxy was last asked by [`want`].
    asked: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State {
    known: None,
    asked: None,
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The favourites as last told; `None` before the proxy told any.
pub fn known() -> Option<Arc<Favorites>> {
    state().known.clone()
}

/// Whether an answer from `asked` is too old at `now`.
fn stale(asked: Option<Instant>, now: Instant) -> bool {
    asked.is_none_or(|at| now.saturating_duration_since(at) >= FRESH)
}

/// Asks the proxy until it knows the favourites, off the calling thread.
pub fn start() {
    spawn(START_TRIES);
}

/// Asks the proxy again, off the calling thread, unless it was asked a moment ago.
pub fn want() {
    let now = Instant::now();
    {
        let mut state = state();
        if !stale(state.asked, now) {
            return;
        }
        state.asked = Some(now);
    }
    spawn(1);
}

fn spawn(tries: u32) {
    let spawned = std::thread::Builder::new()
        .name("phoecord-favorites".into())
        .spawn(move || ask(tries));
    if let Err(e) = spawned {
        crate::log::Logger::from_env().log(&format!(
            "favourite emoji: no thread to ask the proxy ({e})"
        ));
    }
}

fn ask(tries: u32) {
    for left in (0..tries).rev() {
        let answer = crate::pipe::current_pipe_name()
            .and_then(|name| crate::pipe::request(&name, &Msg::FavoritesGet { id: 1 }));
        if let Ok(Msg::FavoritesValue {
            emojis: Some(emojis),
            ..
        }) = answer
        {
            let first = state()
                .known
                .replace(Arc::new(Favorites::new(&emojis)))
                .is_none();
            if first {
                crate::log::Logger::from_env().log(&format!(
                    "favourite emoji: {} told by the proxy",
                    emojis.len()
                ));
            }
            return;
        }
        if left > 0 {
            std::thread::sleep(WAIT);
        }
    }
    if tries > 1 {
        crate::log::Logger::from_env().log(
            "favourite emoji: the proxy does not know them yet; asked again with the next `:`",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_asked_for_again_once_it_is_old() {
        let now = Instant::now();
        assert!(stale(None, now));
        assert!(!stale(Some(now), now + FRESH / 2));
        assert!(stale(Some(now), now + FRESH));
    }
}
