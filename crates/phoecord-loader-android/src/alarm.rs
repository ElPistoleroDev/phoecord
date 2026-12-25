//! When the thread that fires the plugins' timers wakes up.
//!
//! Without a timer it waits on a condition variable with no time limit, so it costs no battery.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How long a timer that is still due after a round has to wait for the next. A round takes every
/// due timer, so this only keeps a mistake there from using a whole core.
const AGAIN: Duration = Duration::from_secs(1);

pub struct Alarm {
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    due: Option<Instant>,
    /// The moment the last round was for.
    fired: Option<Instant>,
}

impl Alarm {
    pub const fn new() -> Self {
        Alarm {
            state: Mutex::new(State {
                due: None,
                fired: None,
            }),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The next timer is due at `due`; `None`: there is none.
    pub fn set(&self, due: Option<Instant>) {
        let mut state = self.lock();
        let due = due.map(|at| match state.fired {
            Some(fired) if at <= fired => fired + AGAIN,
            _ => at,
        });
        // The thread is woken only when it would sleep too long: after an early wake it sleeps on.
        let sooner = due.is_some_and(|at| state.due.is_none_or(|old| at < old));
        state.due = due;
        drop(state);
        if sooner {
            self.changed.notify_one();
        }
    }

    /// Sleeps until a timer is due and gives the moment to fire timers for. The alarm is off
    /// afterwards, until the next [`Alarm::set`]. For one thread only.
    pub fn wait(&self) -> Instant {
        let mut state = self.lock();
        loop {
            let now = Instant::now();
            state = match state.due {
                Some(at) if at <= now => {
                    state.due = None;
                    state.fired = Some(now);
                    return now;
                }
                Some(at) => {
                    self.changed
                        .wait_timeout(state, at - now)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                None => self
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, channel};

    const SOON: Duration = Duration::from_millis(60);
    const LATER: Duration = Duration::from_secs(600);
    const PATIENCE: Duration = Duration::from_secs(20);

    /// A thread that waits on the alarm and sends every moment it is woken for.
    fn waiting(alarm: &Arc<Alarm>) -> Receiver<Instant> {
        let (tx, rx) = channel();
        let alarm = alarm.clone();
        std::thread::spawn(move || while tx.send(alarm.wait()).is_ok() {});
        rx
    }

    #[test]
    fn it_sleeps_without_a_timer_and_wakes_for_a_new_one() {
        let alarm = Arc::new(Alarm::new());
        let rx = waiting(&alarm);
        assert!(rx.recv_timeout(SOON).is_err());
        let due = Instant::now() + SOON;
        alarm.set(Some(due));
        assert!(rx.recv_timeout(PATIENCE).unwrap() >= due);
        assert!(rx.recv_timeout(2 * SOON).is_err(), "once per timer");
    }

    #[test]
    fn a_sooner_timer_wakes_it_and_a_cancelled_one_does_not() {
        let alarm = Arc::new(Alarm::new());
        let rx = waiting(&alarm);
        alarm.set(Some(Instant::now() + LATER));
        assert!(rx.recv_timeout(SOON).is_err());
        alarm.set(Some(Instant::now() + SOON));
        rx.recv_timeout(PATIENCE).unwrap();

        alarm.set(Some(Instant::now() + SOON));
        alarm.set(None);
        assert!(rx.recv_timeout(4 * SOON).is_err());
    }

    #[test]
    fn a_timer_left_from_the_last_round_waits_a_while() {
        let alarm = Alarm::new();
        let due = Instant::now();
        alarm.set(Some(due));
        let fired = alarm.wait();
        alarm.set(Some(due));
        assert_eq!(alarm.lock().due, Some(fired + AGAIN));
        // One that came due while the round ran is not held up.
        let next = fired + Duration::from_millis(1);
        alarm.set(Some(next));
        assert!(alarm.wait() >= next);
    }
}
