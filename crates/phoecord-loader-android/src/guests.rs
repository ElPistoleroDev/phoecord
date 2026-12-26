//! Which running Phoenix each of our events goes to, and in which order.
//!
//! Every `GuestHost` runs its own copy of the client's Rust on its own thread, with its own
//! request ids, and Android can have two at once (the main window and the share window). An
//! answer handed to the wrong one leaves the right one waiting, so what waits is kept per handle:
//! the number `nativeDispatch` is called with.

/// `H` stands for the `GuestHost` object and `A` for an answer ready to send, both JNI
/// references in the loader.
pub struct Guests<H, A> {
    list: Vec<Guest<H, A>>,
    next_ticket: u64,
}

struct Guest<H, A> {
    handle: i64,
    host: H,
    waiting: Vec<Entry<A>>,
    /// A turn was asked for the events that wait, and has not come yet.
    asked: bool,
}

enum Entry<A> {
    Answer(u64, A),
    Events(Vec<Vec<u8>>),
    /// What was held and goes on: it must not be lost.
    Kept(Vec<u8>),
}

/// What one `nativeDispatch` call takes to Rust.
#[derive(Debug, PartialEq)]
pub enum Waiting<A> {
    /// The answer to a request held back. Its Java array was made before that, so that it cannot
    /// fail any more.
    Answer(A),
    /// Plugin events that came with no answer between them.
    Events(Vec<Vec<u8>>),
    /// An event of a request or page that was held. Without room for its array it goes back
    /// ([`Guests::keep_first`]).
    Kept(Vec<u8>),
}

/// What a guest that is gone leaves behind, for the caller to free.
#[derive(Debug, PartialEq)]
pub struct Left<H, A> {
    pub host: H,
    pub answers: Vec<A>,
}

impl<H, A> Guests<H, A> {
    pub const fn new() -> Self {
        Guests {
            list: Vec::new(),
            next_ticket: 0,
        }
    }

    fn get(&mut self, handle: i64) -> Option<&mut Guest<H, A>> {
        self.list.iter_mut().find(|g| g.handle == handle)
    }

    /// The handle of the host `is` recognises.
    pub fn handle_of(&self, is: impl Fn(&H) -> bool) -> Option<i64> {
        self.list.iter().find(|g| is(&g.host)).map(|g| g.handle)
    }

    pub fn host_of(&self, handle: i64) -> Option<&H> {
        self.list
            .iter()
            .find(|g| g.handle == handle)
            .map(|g| &g.host)
    }

    /// `handle` now belongs to `host`. What an earlier owner of the same number left comes back.
    pub fn pair(&mut self, handle: i64, host: H) -> Option<Left<H, A>> {
        let left = self.forget(handle);
        self.list.push(Guest {
            handle,
            host,
            waiting: Vec::new(),
            asked: false,
        });
        left
    }

    /// The guest behind `handle` is gone; what waited for it has nobody to go to.
    pub fn forget(&mut self, handle: i64) -> Option<Left<H, A>> {
        let at = self.list.iter().position(|g| g.handle == handle)?;
        let gone = self.list.swap_remove(at);
        Some(Left {
            host: gone.host,
            answers: gone
                .waiting
                .into_iter()
                .filter_map(|entry| match entry {
                    Entry::Answer(_, answer) => Some(answer),
                    Entry::Events(_) | Entry::Kept(_) => None,
                })
                .collect(),
        })
    }

    /// Keeps `answer` for `handle`. Its caller always asks for a turn of its own: the request may
    /// be held back only when that has worked. The ticket takes it back with
    /// [`Guests::withdraw`]; an unknown handle gives the answer back.
    pub fn answer(&mut self, handle: i64, answer: A) -> Result<u64, A> {
        let ticket = self.next_ticket;
        let Some(guest) = self.get(handle) else {
            return Err(answer);
        };
        guest.waiting.push(Entry::Answer(ticket, answer));
        self.next_ticket += 1;
        Ok(ticket)
    }

    /// Takes a queued answer back; `None` when it has been sent already.
    pub fn withdraw(&mut self, ticket: u64) -> Option<A> {
        self.list.iter_mut().find_map(|g| {
            let mine = |e: &Entry<A>| matches!(e, Entry::Answer(t, _) if *t == ticket);
            let at = g.waiting.iter().position(mine)?;
            match g.waiting.remove(at) {
                Entry::Answer(_, answer) => Some(answer),
                Entry::Events(_) | Entry::Kept(_) => None,
            }
        })
    }

    /// Keeps `events` for `handle`, behind what waits already. `true`: the caller asks for a
    /// turn, else one is on its way or there is nothing to send. Events of an unknown handle are
    /// dropped.
    pub fn events(&mut self, handle: i64, mut events: Vec<Vec<u8>>) -> bool {
        let Some(guest) = self.get(handle).filter(|_| !events.is_empty()) else {
            return false;
        };
        match guest.waiting.last_mut() {
            Some(Entry::Events(last)) => last.append(&mut events),
            _ => guest.waiting.push(Entry::Events(events)),
        }
        !std::mem::replace(&mut guest.asked, true)
    }

    /// Keeps the events of something held for `handle`, behind what waits already. `true`: as for
    /// [`Guests::events`].
    pub fn keep(&mut self, handle: i64, events: Vec<Vec<u8>>) -> bool {
        let Some(guest) = self.get(handle).filter(|_| !events.is_empty()) else {
            return false;
        };
        guest.waiting.extend(events.into_iter().map(Entry::Kept));
        !std::mem::replace(&mut guest.asked, true)
    }

    /// Puts what [`Guests::take`] gave back in front of all that waits. It goes with the next turn
    /// there is.
    pub fn keep_first(&mut self, handle: i64, events: Vec<Vec<u8>>) {
        if let Some(guest) = self.get(handle) {
            let events = events.into_iter().map(Entry::Kept);
            guest.waiting.splice(0..0, events);
        }
    }

    /// `handle` needs a turn that carries nothing; `true`: the caller asks for it.
    pub fn turn(&mut self, handle: i64) -> bool {
        self.get(handle)
            .is_some_and(|guest| !std::mem::replace(&mut guest.asked, true))
    }

    /// The turn asked for `handle`'s events does not come: they are dropped, answers stay.
    pub fn refused(&mut self, handle: i64) {
        if let Some(guest) = self.get(handle) {
            guest.waiting.retain(|e| !matches!(e, Entry::Events(_)));
            guest.asked = false;
        }
    }

    /// Everything that waits for `handle`, in order.
    pub fn take(&mut self, handle: i64) -> Vec<Waiting<A>> {
        let Some(guest) = self.get(handle) else {
            return Vec::new();
        };
        guest.asked = false;
        std::mem::take(&mut guest.waiting)
            .into_iter()
            .map(|entry| match entry {
                Entry::Answer(_, answer) => Waiting::Answer(answer),
                Entry::Events(events) => Waiting::Events(events),
                Entry::Kept(event) => Waiting::Kept(event),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Waiting::{Answer, Events, Kept};
    use super::*;

    fn event(n: u8) -> Vec<Vec<u8>> {
        vec![vec![n]]
    }

    #[test]
    fn answers_go_to_their_own_guest_in_order() {
        let mut g = Guests::new();
        assert_eq!(g.pair(1, "main"), None);
        assert_eq!(g.pair(2, "share"), None);
        assert_eq!(g.handle_of(|h| *h == "share"), Some(2));
        assert_eq!(g.handle_of(|h| *h == "push"), None);
        assert_eq!((g.host_of(1), g.host_of(3)), (Some(&"main"), None));
        g.answer(1, 'a').unwrap();
        g.answer(2, 'x').unwrap();
        g.answer(1, 'b').unwrap();
        assert_eq!(g.take(1), [Answer('a'), Answer('b')]);
        assert_eq!(g.take(1), []);
        assert_eq!(g.take(2), [Answer('x')]);
    }

    #[test]
    fn events_share_a_batch_and_a_turn_but_do_not_pass_an_answer() {
        let mut g = Guests::new();
        g.pair(1, "main");
        assert!(!g.events(1, Vec::new()), "nothing to send");
        assert!(g.events(1, event(1)));
        assert!(!g.events(1, event(2)), "a turn is on its way");
        g.answer(1, 'a').unwrap();
        assert!(!g.events(1, event(3)));
        assert_eq!(
            g.take(1),
            [
                Events(vec![vec![1], vec![2]]),
                Answer('a'),
                Events(event(3))
            ]
        );
        assert!(g.events(1, event(4)), "the turn has come");
    }

    #[test]
    fn a_refused_turn_drops_events_and_keeps_answers() {
        let mut g = Guests::new();
        g.pair(1, "main");
        g.answer(1, 'a').unwrap();
        g.events(1, event(1));
        g.refused(1);
        assert!(g.events(1, event(2)), "the next one asks again");
        assert_eq!(g.take(1), [Answer('a'), Events(event(2))]);
    }

    #[test]
    fn what_was_held_survives_a_refused_turn_and_goes_back_in_front() {
        let mut g: Guests<&str, char> = Guests::new();
        g.pair(1, "main");
        assert!(g.events(1, event(1)));
        assert!(!g.keep(1, vec![vec![2], vec![3]]), "a turn is on its way");
        g.refused(1);
        assert_eq!(g.take(1), [Kept(vec![2]), Kept(vec![3])]);
        g.answer(1, 'a').unwrap();
        g.keep_first(1, vec![vec![2], vec![3]]);
        assert_eq!(g.take(1), [Kept(vec![2]), Kept(vec![3]), Answer('a')]);
        assert!(g.turn(1) && !g.turn(1) && !g.keep(1, event(4)));
        assert!(g.forget(1).unwrap().answers.is_empty());
        assert!(!g.keep(1, event(4)) && !g.turn(1));
    }

    #[test]
    fn an_unknown_guest_gets_nothing() {
        let mut g: Guests<&str, char> = Guests::new();
        assert_eq!(g.answer(7, 'a'), Err('a'));
        assert!(!g.events(7, event(1)));
        g.refused(7);
        assert_eq!(g.take(7), []);
    }

    #[test]
    fn a_withdrawn_answer_is_not_sent_and_a_sent_one_not_withdrawn() {
        let mut g = Guests::new();
        g.pair(1, "main");
        let a = g.answer(1, 'a').unwrap();
        let b = g.answer(1, 'b').unwrap();
        assert_eq!(g.withdraw(a), Some('a'));
        assert_eq!(g.take(1), [Answer('b')]);
        assert_eq!(g.withdraw(b), None);
    }

    #[test]
    fn a_reused_handle_does_not_inherit_what_waited() {
        let mut g = Guests::new();
        g.pair(1, "old");
        g.answer(1, 'a').unwrap();
        g.events(1, event(1));
        let left = g.pair(1, "new").unwrap();
        assert_eq!((left.host, left.answers), ("old", vec!['a']));
        assert_eq!(g.take(1), []);
        assert!(g.forget(1).is_some());
        assert!(g.forget(1).is_none());
        assert_eq!(g.answer(1, 'b'), Err('b'));
    }
}
