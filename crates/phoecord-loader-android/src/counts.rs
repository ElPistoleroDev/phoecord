//! How often we did something, for the log.

use std::cell::RefCell;
use std::collections::BTreeMap;

pub struct Counts(BTreeMap<String, u64>);

impl Counts {
    pub const fn new() -> Self {
        Counts(BTreeMap::new())
    }

    /// Counts `n` more of `what` and gives the log line when it is time for one: when the count
    /// reaches 1, 2, 4, 8 and so on, because analytics and events come for as long as the app is
    /// open.
    pub fn add(&mut self, what: &str, n: u64) -> Option<String> {
        let count = self.0.entry(what.to_owned()).or_default();
        let before = count.checked_ilog2();
        *count += n;
        (before != count.checked_ilog2()).then(|| format!("{what}: {count} so far"))
    }

    /// Counts one answer to `route`, without its query and with `:id` for the numbers in it: they
    /// say who wrote where, and each would be counted by itself.
    pub fn answered(&mut self, route: &str) -> Option<String> {
        let route = route.split(['?', '#']).next().unwrap_or_default();
        let is_id = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        let parts = route.split('/').map(|p| if is_id(p) { ":id" } else { p });
        let route = parts.collect::<Vec<_>>().join("/");
        self.add(&format!("answered {route}"), 1)
    }
}

thread_local! {
    /// The route a plugin has just answered on this thread. The bridge says only that there is an
    /// answer, and the log counts them by route.
    static ANSWERED: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn note_answered(route: &str) {
    ANSWERED.with(|r| *r.borrow_mut() = Some(route.to_owned()));
}

/// The route of the last answer on this thread, once.
pub fn answered_route() -> Option<String> {
    ANSWERED.with(|r| r.borrow_mut().take())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_are_counted_without_their_query() {
        let mut c = Counts::new();
        assert_eq!(
            c.answered("/science?token=x").as_deref(),
            Some("answered /science: 1 so far")
        );
        assert_eq!(
            c.answered("/science").as_deref(),
            Some("answered /science: 2 so far")
        );
        assert_eq!(c.answered("/science"), None);
        assert_eq!(
            c.answered("/science").as_deref(),
            Some("answered /science: 4 so far")
        );
        assert_eq!(
            c.answered("/metrics").as_deref(),
            Some("answered /metrics: 1 so far")
        );
    }

    #[test]
    fn routes_are_counted_without_their_numbers() {
        let mut c = Counts::new();
        assert_eq!(
            c.answered("/channels/123/typing").as_deref(),
            Some("answered /channels/:id/typing: 1 so far")
        );
        assert_eq!(
            c.answered("/channels/456/typing").as_deref(),
            Some("answered /channels/:id/typing: 2 so far")
        );
    }

    #[test]
    fn several_at_once_give_one_line() {
        let mut c = Counts::new();
        assert_eq!(c.add("events", 0), None);
        assert_eq!(c.add("events", 5).as_deref(), Some("events: 5 so far"));
        assert_eq!(c.add("events", 2), None);
        assert_eq!(c.add("events", 9).as_deref(), Some("events: 16 so far"));
    }
}
