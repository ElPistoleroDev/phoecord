//! How many requests we answered, by route, for the log.

use std::collections::BTreeMap;

pub struct Counts(BTreeMap<String, u64>);

impl Counts {
    pub const fn new() -> Self {
        Counts(BTreeMap::new())
    }

    /// Counts one answer to `route` and gives the log line when it is time for one: at 1, 2, 4,
    /// 8 and so on, because analytics go out for as long as the app is open.
    pub fn add(&mut self, route: &str) -> Option<String> {
        let route = route.split(['?', '#']).next().unwrap_or_default();
        let n = self.0.entry(route.to_owned()).or_default();
        *n += 1;
        n.is_power_of_two()
            .then(|| format!("answered {route}: {n} so far"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_are_counted_without_their_query() {
        let mut c = Counts::new();
        assert_eq!(
            c.add("/science?token=x").as_deref(),
            Some("answered /science: 1 so far")
        );
        assert_eq!(
            c.add("/science").as_deref(),
            Some("answered /science: 2 so far")
        );
        assert_eq!(c.add("/science"), None);
        assert_eq!(
            c.add("/science").as_deref(),
            Some("answered /science: 4 so far")
        );
        assert_eq!(
            c.add("/metrics").as_deref(),
            Some("answered /metrics: 1 so far")
        );
    }
}
