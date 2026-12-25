//! When the capture runs and how long its buffer stays: the rules alone, without a sound device.

use std::time::{Duration, Instant};

/// How long the buffer can still be saved after you left.
pub const KEPT: Duration = Duration::from_secs(60);
/// How long after a capture that failed or ended by itself it is tried again.
pub const RETRY: Duration = Duration::from_secs(5);

/// What to do now. In a step with both, `drop` comes before `start`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// End the capture.
    pub stop: bool,
    /// Throw the buffer away.
    pub drop: bool,
    /// Begin to capture; [`Keeper::started`] says whether it worked.
    pub start: bool,
}

#[derive(Default)]
pub struct Keeper {
    capturing: bool,
    /// The call the buffer is of.
    channel: Option<u64>,
    /// When you left it.
    left: Option<Instant>,
    /// Not started again before this.
    again: Option<Instant>,
}

impl Keeper {
    /// `on`: the plugin runs and its notice was shown. `channel`: the voice channel you are in.
    /// `alive`: the capture that was started still runs.
    pub fn step(&mut self, on: bool, channel: Option<u64>, alive: bool, now: Instant) -> Step {
        let mut step = Step::default();
        if self.capturing && !alive {
            step.stop = true;
            self.capturing = false;
            self.again = Some(now + RETRY);
        }
        let Some(channel) = channel.filter(|_| on) else {
            step.stop |= std::mem::take(&mut self.capturing);
            self.again = None;
            if self.channel.is_some() {
                let left = *self.left.get_or_insert(now);
                if !on || now.saturating_duration_since(left) >= KEPT {
                    step.drop = true;
                    self.channel = None;
                    self.left = None;
                }
            }
            return step;
        };
        // Moved without leaving, or back in the same call: the buffer goes on. Another call after
        // one that ended has its own.
        if self.left.take().is_some() && self.channel != Some(channel) {
            step.drop = true;
        }
        self.channel = Some(channel);
        step.start = !self.capturing && self.again.is_none_or(|at| now >= at);
        step
    }

    /// Whether the capture [`Step::start`] asked for runs.
    pub fn started(&mut self, ok: bool, now: Instant) {
        self.capturing = ok;
        self.again = (!ok).then(|| now + RETRY);
    }

    pub fn capturing(&self) -> bool {
        self.capturing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTHING: Step = Step {
        stop: false,
        drop: false,
        start: false,
    };
    const START: Step = Step {
        start: true,
        ..NOTHING
    };
    const STOP: Step = Step {
        stop: true,
        ..NOTHING
    };

    /// In a call since `t`.
    fn running(t: Instant) -> Keeper {
        let mut k = Keeper::default();
        assert_eq!(k.step(true, Some(1), false, t), START);
        k.started(true, t);
        k
    }

    #[test]
    fn it_runs_only_while_the_plugin_is_on_and_you_are_in_voice() {
        let t = Instant::now();
        let mut k = Keeper::default();
        assert_eq!(k.step(false, None, false, t), NOTHING);
        assert_eq!(k.step(true, None, false, t), NOTHING);
        assert_eq!(k.step(false, Some(1), false, t), NOTHING);
        let mut k = running(t);
        assert!(k.capturing());
        assert_eq!(k.step(true, Some(1), true, t), NOTHING);
        assert_eq!(k.step(true, Some(2), true, t), NOTHING, "moved");
    }

    #[test]
    fn after_leaving_the_buffer_stays_a_minute() {
        let t = Instant::now();
        let mut k = running(t);
        assert_eq!(k.step(true, None, true, t), STOP);
        assert!(!k.capturing());
        let late = t + KEPT - Duration::from_secs(1);
        assert_eq!(k.step(true, None, false, late), NOTHING);
        let drop = Step {
            drop: true,
            ..NOTHING
        };
        assert_eq!(k.step(true, None, false, t + KEPT), drop);
        assert_eq!(k.step(true, None, false, t + KEPT * 2), NOTHING);
    }

    #[test]
    fn switched_off_nothing_stays() {
        let t = Instant::now();
        let gone = Step {
            stop: true,
            drop: true,
            start: false,
        };
        assert_eq!(running(t).step(false, Some(1), true, t), gone);
        let mut k = running(t);
        k.step(true, None, true, t);
        let drop = Step {
            stop: false,
            ..gone
        };
        assert_eq!(k.step(false, None, false, t), drop, "also a kept one");
    }

    #[test]
    fn back_in_the_same_call_the_buffer_goes_on_and_another_call_has_its_own() {
        let t = Instant::now();
        let mut k = running(t);
        k.step(true, None, true, t);
        assert_eq!(k.step(true, Some(1), false, t), START);
        k.started(true, t);
        k.step(true, None, true, t);
        let anew = Step {
            drop: true,
            ..START
        };
        assert_eq!(k.step(true, Some(2), false, t), anew);
    }

    #[test]
    fn a_capture_that_fails_or_ends_is_tried_again_later() {
        let t = Instant::now();
        let mut k = Keeper::default();
        assert_eq!(k.step(true, Some(1), false, t), START);
        k.started(false, t);
        assert_eq!(k.step(true, Some(1), false, t), NOTHING);
        assert_eq!(k.step(true, Some(1), false, t + RETRY), START);
        k.started(true, t);
        assert_eq!(k.step(true, Some(1), false, t), STOP, "the device went");
        assert_eq!(k.step(true, Some(1), false, t + RETRY), START);
    }
}
