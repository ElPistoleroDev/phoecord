//! Which running Phoenix each answer goes back to.
//!
//! Every `GuestHost` runs its own copy of the client's Rust on its own thread, with its own
//! request ids, and Android can have two at once (the main window and the share window). An
//! answer handed to the wrong one leaves the right one waiting, so answers are kept per handle:
//! the number `nativeDispatch` is called with.

/// `H` stands for the `GuestHost` object and `E` for an answer ready to send, both JNI
/// references in the loader.
pub struct Guests<H, E> {
    list: Vec<Guest<H, E>>,
    next_ticket: u64,
}

struct Guest<H, E> {
    handle: i64,
    host: H,
    waiting: Vec<(u64, E)>,
}

/// What a guest that is gone leaves behind, for the caller to free.
#[derive(Debug, PartialEq)]
pub struct Left<H, E> {
    pub host: H,
    pub events: Vec<E>,
}

impl<H, E> Guests<H, E> {
    pub const fn new() -> Self {
        Guests {
            list: Vec::new(),
            next_ticket: 0,
        }
    }

    /// The handle of the host `is` recognises.
    pub fn handle_of(&self, is: impl Fn(&H) -> bool) -> Option<i64> {
        self.list.iter().find(|g| is(&g.host)).map(|g| g.handle)
    }

    /// `handle` now belongs to `host`. What an earlier owner of the same number left comes back.
    pub fn pair(&mut self, handle: i64, host: H) -> Option<Left<H, E>> {
        let left = self.forget(handle);
        self.list.push(Guest {
            handle,
            host,
            waiting: Vec::new(),
        });
        left
    }

    /// The guest behind `handle` is gone; its answers have nobody to go to.
    pub fn forget(&mut self, handle: i64) -> Option<Left<H, E>> {
        let at = self.list.iter().position(|g| g.handle == handle)?;
        let gone = self.list.swap_remove(at);
        Some(Left {
            host: gone.host,
            events: gone.waiting.into_iter().map(|(_, e)| e).collect(),
        })
    }

    /// Keeps `event` for `handle`. The ticket takes it back with [`Guests::withdraw`]; an
    /// unknown handle gives the event back.
    pub fn queue(&mut self, handle: i64, event: E) -> Result<u64, E> {
        let Some(guest) = self.list.iter_mut().find(|g| g.handle == handle) else {
            return Err(event);
        };
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        guest.waiting.push((ticket, event));
        Ok(ticket)
    }

    /// The oldest answer waiting for `handle`. One at a time: each has asked for a dispatch of
    /// its own.
    pub fn take(&mut self, handle: i64) -> Option<E> {
        let guest = self.list.iter_mut().find(|g| g.handle == handle)?;
        (!guest.waiting.is_empty()).then(|| guest.waiting.remove(0).1)
    }

    /// Takes a queued answer back; `None` when it has been sent already.
    pub fn withdraw(&mut self, ticket: u64) -> Option<E> {
        self.list.iter_mut().find_map(|g| {
            let at = g.waiting.iter().position(|(t, _)| *t == ticket)?;
            Some(g.waiting.remove(at).1)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_go_to_their_own_guest_in_order() {
        let mut g = Guests::new();
        assert_eq!(g.pair(1, "main"), None);
        assert_eq!(g.pair(2, "share"), None);
        assert_eq!(g.handle_of(|h| *h == "share"), Some(2));
        assert_eq!(g.handle_of(|h| *h == "push"), None);
        g.queue(1, 'a').unwrap();
        g.queue(2, 'x').unwrap();
        g.queue(1, 'b').unwrap();
        assert_eq!(g.take(1), Some('a'));
        assert_eq!(g.take(1), Some('b'));
        assert_eq!(g.take(1), None);
        assert_eq!(g.take(2), Some('x'));
    }

    #[test]
    fn an_unknown_guest_gets_no_answer() {
        let mut g: Guests<&str, char> = Guests::new();
        assert_eq!(g.queue(7, 'a'), Err('a'));
        assert_eq!(g.take(7), None);
    }

    #[test]
    fn a_withdrawn_answer_is_not_sent_and_a_sent_one_not_withdrawn() {
        let mut g = Guests::new();
        g.pair(1, "main");
        let a = g.queue(1, 'a').unwrap();
        let b = g.queue(1, 'b').unwrap();
        assert_eq!(g.withdraw(a), Some('a'));
        assert_eq!(g.take(1), Some('b'));
        assert_eq!(g.withdraw(b), None);
    }

    #[test]
    fn a_reused_handle_does_not_inherit_answers() {
        let mut g = Guests::new();
        g.pair(1, "old");
        g.queue(1, 'a').unwrap();
        let left = g.pair(1, "new").unwrap();
        assert_eq!((left.host, left.events), ("old", vec!['a']));
        assert_eq!(g.take(1), None);
        assert!(g.forget(1).is_some());
        assert!(g.forget(1).is_none());
        assert_eq!(g.queue(1, 'b'), Err('b'));
    }
}
