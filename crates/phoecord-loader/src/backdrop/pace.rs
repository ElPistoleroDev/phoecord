//! When the animated background draws a frame, and when it stands still.

use std::time::Duration;

/// What the computer is doing, as far as the background cares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Around {
    /// A window of the client is the one in use.
    pub focused: bool,
    /// Another program runs full screen (a game, a film, a presentation).
    pub full_screen: bool,
    /// Windows is set to show no animations.
    pub reduce_motion: bool,
}

/// Whether anything moves at all.
pub fn moves(around: Around, pause_unfocused: bool) -> bool {
    !(around.reduce_motion || around.full_screen || pause_unfocused && !around.focused)
}

/// The time between two frames at `fps`.
pub fn frame_time(fps: u32) -> Duration {
    Duration::from_secs(1) / fps.max(1)
}

/// How long a frame of an animated picture stays. As browsers do, a frame that asks for 10 ms or
/// less stays 100: such files were made for programs that never went that fast.
pub fn delay(asked: Duration) -> Duration {
    if asked <= Duration::from_millis(10) {
        Duration::from_millis(100)
    } else {
        asked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stands_still_away_from_the_window_in_games_and_with_reduced_motion() {
        let here = Around {
            focused: true,
            ..Around::default()
        };
        assert!(moves(here, true) && moves(here, false));
        let away = Around::default();
        assert!(!moves(away, true) && moves(away, false));
        for stop in [
            Around {
                full_screen: true,
                ..here
            },
            Around {
                reduce_motion: true,
                ..here
            },
        ] {
            assert!(!moves(stop, false), "{stop:?}");
        }
    }

    #[test]
    fn frame_times() {
        assert_eq!(frame_time(20), Duration::from_millis(50));
        assert_eq!(frame_time(0), Duration::from_secs(1));
        assert_eq!(delay(Duration::ZERO), Duration::from_millis(100));
        assert_eq!(delay(Duration::from_millis(20)), Duration::from_millis(20));
    }
}
