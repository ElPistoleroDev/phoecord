//! VolumeBooster's entries in the user's context menu: "Volume: 137%" for someone in voice and
//! "Stream volume: 80%" for someone who streams there, from the volumes the plugin keeps
//! ([`phoecord_plugins::volume_booster::exact::Levels::shown`]).
//!
//! In an in-process launch the plugin is in this process; on the proxy transport it is asked over
//! the pipe (`volume.get`), and what the client's own sliders were dragged to since is put over it
//! ([`super::volume_live`]). It is asked as [`super::user_time`] asks for the clock. The menu is
//! built on every frame, so a volume that changed while it was closed is right a moment after it
//! opens.

use super::ask::{self, Asked};
use crate::ipc::Msg;
use phoecord_plugins::volume_booster::exact::{self, Shown};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// How long the first frame of a menu waits for the proxy, as the menu gate does.
const WAIT: Duration = Duration::from_millis(40);
/// A volume may change between two openings of a menu.
const STALE: Duration = Duration::from_millis(500);
const RETRY: Duration = Duration::from_secs(1);

/// The proxy's answers by user; `None` inside: no entries for them.
type Store = Arc<Asked<u64, Option<Shown>>>;

/// What `entry`, called `label`, says; `None` leaves it out. `answer`: `None` before the first
/// one, `Some(None)` when there are no entries for this user. `voice_row`: the menu is that of a
/// row in a voice channel.
fn decide(
    entry: &str,
    label: &str,
    answer: Option<Option<Shown>>,
    voice_row: bool,
) -> Option<String> {
    let stream = entry == exact::MENU_STREAM;
    let Some(answer) = answer else {
        return (voice_row && !stream).then(|| label.to_string());
    };
    let shown = answer?;
    let (there, percent) = if stream {
        (shown.streaming, shown.stream)
    } else {
        (shown.in_voice || voice_row, shown.user)
    };
    there.then(|| format!("{label}: {percent}%"))
}

/// The volumes of `user` where the plugin runs; `None`: no answer yet.
fn shown(user: u64) -> Option<Option<Shown>> {
    if crate::worker::in_process().is_some() {
        return Some(exact::shared_levels().shown(user));
    }
    static ASKED: OnceLock<Option<Store>> = OnceLock::new();
    ASKED
        .get_or_init(|| {
            let fetch = |user| {
                let name = crate::pipe::current_pipe_name().ok()?;
                match crate::pipe::request(&name, &Msg::VolumeGet { id: 1, user }).ok()? {
                    Msg::VolumeValue {
                        on,
                        voice,
                        streaming,
                        user,
                        stream,
                        typed,
                        ..
                    } => Some(Some(on.then_some(Shown {
                        in_voice: voice,
                        streaming,
                        user,
                        stream,
                        typed,
                    }))),
                    _ => None,
                }
            };
            ask::spawn("phoecord-user-volume", STALE, RETRY, fetch).ok()
        })
        .as_ref()?
        .get_waiting(user, Instant::now(), WAIT)
}

/// The label of `entry` for `user`, from its own `label`; `None` leaves the entry out.
pub fn label(entry: &str, label: &'static str, user: u64, voice_row: bool) -> Option<&'static str> {
    let answer = shown(user).map(|answer| {
        answer.map(|s| {
            let live =
                |stream, percent| super::volume_live::percent(stream, user, (percent, s.typed));
            Shown {
                user: live(false, s.user),
                stream: live(true, s.stream),
                ..s
            }
        })
    });
    let text = decide(entry, label, answer, voice_row)?;
    Some(super::user_time::kept(text).unwrap_or(label))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entries_show_the_volume_of_who_is_in_voice() {
        let shown = |in_voice, streaming| {
            Some(Some(Shown {
                in_voice,
                streaming,
                user: 137,
                stream: 80,
                typed: 0,
            }))
        };
        let user = |answer, row| decide(exact::MENU_USER, "Volume", answer, row);
        let stream = |answer, row| decide(exact::MENU_STREAM, "Stream volume", answer, row);
        assert_eq!(user(shown(true, false), false).unwrap(), "Volume: 137%");
        assert_eq!(
            stream(shown(true, true), true).unwrap(),
            "Stream volume: 80%"
        );
        assert_eq!(stream(shown(true, false), true), None);
        // Not in voice; or in a call the plugin was not told of.
        assert_eq!(user(shown(false, false), false), None);
        assert_eq!(user(shown(false, false), true).unwrap(), "Volume: 137%");
        // Yourself, or switched off; and no answer yet.
        assert_eq!(user(Some(None), true), None);
        assert_eq!(user(None, true).unwrap(), "Volume");
        assert_eq!(user(None, false), None);
        assert_eq!(stream(None, true), None);
    }
}
