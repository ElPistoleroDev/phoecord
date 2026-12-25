//! BetterFriendList: the Friends page in the order you pick, and how many people each of its tabs
//! holds (behaviour after BetterDiscord's plugin of the same name and Vencord's plugin request
//! #238; no code of either).
//!
//! Discord's own page has a search field already, and a count above the list of the open tab
//! ("Online", "All friends", "Received", "Sent", "Blocked"). It always lists people by name and
//! says nothing of the tabs that are not open. This plugin adds:
//! - [`SORT`]: by name backwards, by status, by how long you are friends, either way ([`order`]);
//! - [`COUNTS`]: the number in the text of the All, Online, Pending and Blocked tabs
//!   ([`Counts::of_tab`]).
//!
//! The page is native code: the loader puts the client's own rows in order as the client gathers
//! them (`phoecord_loader::hooks::friends_page`, Windows and Linux x86-64), so scrolling, search,
//! clicks and menus stay the client's. A row says who it is, their status and what they are to
//! you. Since when, and how many there are of each kind, comes from the gateway ([`People`]):
//! `READY`'s `relationships` and presences, then `RELATIONSHIP_*` and `PRESENCE_UPDATE`.
//!
//! `[plugins.better_friend_list]`, off by default; switching it on needs a client restart, its
//! settings are live.

use crate::friend_invites::iso_unix;
use crate::state::{dispatch_data, is_one_of};
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Val, Verdict};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant};

pub const PLUGIN_ID: &str = "better_friend_list";
/// The setting's key: the order.
pub const SORT: &str = "sort";
/// The setting's key: whether the tabs show how many people they hold.
pub const COUNTS: &str = "tabCounts";

/// Relationship types, on the wire and in the client's rows.
pub const FRIEND: u8 = 1;
pub const BLOCKED: u8 = 2;
pub const INCOMING: u8 = 3;
pub const OUTGOING: u8 = 4;

/// How long the places people have by status are kept: presences come and go by the second, and a
/// list that follows each of them moves away from under the pointer.
pub const SETTLE: Duration = Duration::from_secs(5);

const EVENTS: &[&str] = &[
    "READY",
    "READY_SUPPLEMENTAL",
    "PRESENCES_REPLACE",
    "PRESENCE_UPDATE",
    "RELATIONSHIP_ADD",
    "RELATIONSHIP_UPDATE",
    "RELATIONSHIP_REMOVE",
];

/// The order of the page's people.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// Discord's own: by name, from A to Z.
    #[default]
    Name,
    NameDown,
    Status,
    /// The longest friendship first.
    Oldest,
    Newest,
}

impl Sort {
    pub const ALL: [Sort; 5] = [
        Sort::Name,
        Sort::NameDown,
        Sort::Status,
        Sort::Oldest,
        Sort::Newest,
    ];

    /// The setting's value; anything unknown is Discord's order.
    #[must_use]
    pub fn parse(value: Option<&str>) -> Sort {
        let known = |sort: &Sort| Some(sort.as_str()) == value;
        Sort::ALL.into_iter().find(known).unwrap_or_default()
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Sort::Name => "name",
            Sort::NameDown => "nameDown",
            Sort::Status => "status",
            Sort::Oldest => "oldest",
            Sort::Newest => "newest",
        }
    }
}

/// What a row of the page says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub user: u64,
    /// The client's status: 0 online, 1 idle, 2 do not disturb, then invisible and offline.
    pub status: u8,
    pub relationship: u8,
}

/// The group of a status, in the order they are listed.
#[must_use]
pub fn group(status: u8) -> u8 {
    status.min(3)
}

/// The new order of `rows`, which are in the client's order, by name; `None` when they keep it.
///
/// People change places only with people who are the same to you (friends, requests to you,
/// requests by you, blocked): the client puts those under headings of their own. Equal ones keep
/// the client's order, so they stay sorted by name.
///
/// - [`Sort::NameDown`] turns friends and blocked people round. Requests stay: there the client
///   puts what may be spam last.
/// - [`Sort::Status`] is for friends, by `groups[n]`, the group of row `n`.
/// - [`Sort::Oldest`] and [`Sort::Newest`] go by `since[n]`, for a request the day it was made.
///   Whoever has no date goes last either way.
#[must_use]
pub fn order(rows: &[Row], sort: Sort, groups: &[u8], since: &[Option<i64>]) -> Option<Vec<usize>> {
    let sorted: &[u8] = match sort {
        Sort::Name => return None,
        Sort::NameDown => &[FRIEND, BLOCKED],
        Sort::Status => &[FRIEND],
        Sort::Oldest | Sort::Newest => &[FRIEND, BLOCKED, INCOMING, OUTGOING],
    };
    let mut order: Vec<usize> = (0..rows.len()).collect();
    for &kind in sorted {
        let places: Vec<usize> = (0..rows.len())
            .filter(|&n| rows[n].relationship == kind)
            .collect();
        let mut people = places.clone();
        let date = |n: usize| since.get(n).copied().flatten();
        match sort {
            Sort::Name => {}
            Sort::NameDown => people.reverse(),
            Sort::Status => people.sort_by_key(|&n| groups.get(n).copied().unwrap_or(u8::MAX)),
            Sort::Oldest => people.sort_by_key(|&n| (date(n).is_none(), date(n))),
            Sort::Newest => people.sort_by_key(|&n| (date(n).is_none(), Reverse(date(n)))),
        }
        for (place, person) in places.into_iter().zip(people) {
            order[place] = person;
        }
    }
    (!order.is_sorted()).then_some(order)
}

/// The groups people were last listed by, so that a presence moves nobody more than once in
/// [`SETTLE`].
#[derive(Debug, Default)]
pub struct Settled {
    groups: HashMap<u64, u8>,
    since: Option<Instant>,
}

impl Settled {
    /// More people than this were never on one page: start over.
    const MOST: usize = 10_000;

    /// The groups to list `rows` by at `now`, and in how long to list them again: `None` when
    /// they are listed by what they are now.
    pub fn groups(&mut self, rows: &[Row], now: Instant) -> (Vec<u8>, Option<Duration>) {
        let left = self
            .since
            .and_then(|since| SETTLE.checked_sub(now.saturating_duration_since(since)))
            .filter(|left| !left.is_zero());
        if self.groups.len() > Self::MOST {
            self.groups.clear();
        }
        let (mut behind, mut moved) = (false, false);
        let groups = rows
            .iter()
            .map(|row| {
                let is = group(row.status);
                // Someone not listed yet has no place to keep.
                let listed = self.groups.entry(row.user).or_insert(is);
                if *listed != is && left.is_some() {
                    behind = true;
                } else if *listed != is {
                    moved = true;
                    *listed = is;
                }
                *listed
            })
            .collect();
        // The wait starts with a move, so the first change after a quiet while shows at once.
        if moved || self.since.is_none() {
            self.since = Some(now);
        }
        (groups, left.filter(|_| behind))
    }
}

/// How many people are on each tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub online: usize,
    pub all: usize,
    pub incoming: usize,
    pub outgoing: usize,
    pub blocked: usize,
}

/// The tabs that get a count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Online,
    All,
    Pending,
    Blocked,
}

impl Counts {
    /// What follows the tab's name: ` (12)`; for the requests ` (↓2 ↑1)`, to you and by you. A
    /// tab with nobody pending or blocked keeps its name alone.
    #[must_use]
    pub fn of_tab(&self, tab: Tab) -> String {
        match tab {
            Tab::Online => format!(" ({})", self.online),
            Tab::All => format!(" ({})", self.all),
            Tab::Blocked if self.blocked > 0 => format!(" ({})", self.blocked),
            Tab::Blocked => String::new(),
            Tab::Pending => {
                let to_you = (self.incoming > 0).then(|| format!("↓{}", self.incoming));
                let by_you = (self.outgoing > 0).then(|| format!("↑{}", self.outgoing));
                let both: Vec<String> = to_you.into_iter().chain(by_you).collect();
                if both.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", both.join(" "))
                }
            }
        }
    }
}

/// Someone you have a relationship with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Person {
    relationship: u8,
    /// Unix seconds: since when you are friends, or the day of the request.
    since: Option<i64>,
}

#[derive(Debug, Default)]
struct Account {
    people: HashMap<u64, Person>,
    /// Everyone whose presence came without a server and is not offline. Presences may come before
    /// the relationships, so who is a friend is asked when counting.
    online: HashSet<u64>,
}

/// Some of an account's people, as the proxy tells them to a loader whose observer went in after
/// the `READY`s ([`People::told`], [`People::learn`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Told {
    People {
        account: u64,
        /// The user, the relationship type and since when.
        people: Vec<(u64, u8, Option<i64>)>,
        online: Vec<u64>,
    },
}

/// The most people one [`Told`] carries, so a line to the loader stays small.
const TOLD_USERS: usize = 1_000;

#[derive(Debug, Default)]
struct Known {
    accounts: HashMap<u64, Account>,
    /// The accounts whose `READY` was seen here: what the proxy tells adds nothing to them.
    ready: HashSet<u64>,
}

/// Your friends, requests and blocked people, by account: the plugin fills it, the loader asks.
#[derive(Debug, Default)]
pub struct People {
    known: RwLock<Known>,
    /// Counts the changes of who is there and since when; presences are none.
    version: AtomicU64,
    /// Counts every change, presences too.
    moves: AtomicU64,
}

/// The one model of the process.
pub fn shared_people() -> Arc<People> {
    static SHARED: OnceLock<Arc<People>> = OnceLock::new();
    SHARED.get_or_init(Arc::default).clone()
}

/// The user a relationship or a presence is of.
fn user_of(v: &Val) -> Option<u64> {
    v.id_at(&["id"])
        .or_else(|| v.id_at(&["user_id"]))
        .or_else(|| v.id_at(&["user", "id"]))
}

fn person_of(r: &Val) -> Option<Person> {
    let relationship = u8::try_from(r.get("type").and_then(Val::as_i64)?).ok()?;
    Some(Person {
        relationship,
        since: since_of(r),
    })
}

fn since_of(r: &Val) -> Option<i64> {
    r.str_at(&["since"]).and_then(iso_unix)
}

impl Account {
    fn presence(&mut self, p: &Val) {
        let Some(user) = p.id_at(&["user", "id"]).or_else(|| p.id_at(&["user_id"])) else {
            return;
        };
        match p.str_at(&["status"]) {
            Some("offline" | "invisible") => {
                self.online.remove(&user);
            }
            Some(_) => {
                self.online.insert(user);
            }
            // A presence that names no status changes none.
            None => {}
        }
    }

    fn counts(&self) -> Counts {
        let mut counts = Counts::default();
        for (user, person) in &self.people {
            match person.relationship {
                FRIEND => {
                    counts.all += 1;
                    counts.online += usize::from(self.online.contains(user));
                }
                BLOCKED => counts.blocked += 1,
                INCOMING => counts.incoming += 1,
                OUTGOING => counts.outgoing += 1,
                _ => {}
            }
        }
        counts
    }
}

impl People {
    fn changed(&self) {
        self.version.fetch_add(1, Ordering::Release);
        self.moves.fetch_add(1, Ordering::Release);
    }

    /// Another number after each change that may change [`People::counts`].
    #[must_use]
    pub fn moves(&self) -> u64 {
        self.moves.load(Ordering::Acquire)
    }

    /// Another number after each change of who is there and since when.
    #[must_use]
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    /// Takes a dispatch of `account`'s connection.
    pub fn observe(&self, name: &str, d: &Val, account: Option<u64>) {
        // A presence in a server says nothing of a friend's own.
        if name == "PRESENCE_UPDATE" && d.get("guild_id").is_some_and(|g| g.snowflake().is_some()) {
            return;
        }
        let own = (name == "READY")
            .then(|| d.id_at(&["user", "id"]))
            .flatten();
        let Some(account) = own.or(account) else {
            return;
        };
        let list = |v: Option<&Val>| v.map(Val::as_list).unwrap_or_default().to_vec();
        let mut known = self.known.write().unwrap_or_else(PoisonError::into_inner);
        if name == "READY" {
            known.accounts.insert(account, Account::default());
            known.ready.insert(account);
        }
        // Before the account's `READY` one person is not the list: it stays unknown.
        let Some(own) = known.accounts.get_mut(&account) else {
            return;
        };
        let mut presences = false;
        match name {
            "READY" | "READY_SUPPLEMENTAL" => {
                for r in list(d.get("relationships")) {
                    if let (Some(user), Some(person)) = (user_of(&r), person_of(&r)) {
                        own.people.insert(user, person);
                    }
                }
                for p in list(d.at(&["merged_presences", "friends"])) {
                    own.presence(&p);
                }
            }
            "PRESENCES_REPLACE" => {
                own.online.clear();
                d.as_list().iter().for_each(|p| own.presence(p));
                presences = true;
            }
            "PRESENCE_UPDATE" => {
                own.presence(d);
                presences = true;
            }
            "RELATIONSHIP_ADD" => {
                let (Some(user), Some(person)) = (user_of(d), person_of(d)) else {
                    return;
                };
                own.people.insert(user, person);
            }
            "RELATIONSHIP_UPDATE" => {
                let Some(person) = user_of(d).and_then(|user| own.people.get_mut(&user)) else {
                    return;
                };
                if let Some(new) = person_of(d) {
                    person.relationship = new.relationship;
                }
                person.since = since_of(d).or(person.since);
            }
            "RELATIONSHIP_REMOVE" => {
                if let Some(user) = user_of(d) {
                    own.people.remove(&user);
                }
            }
            _ => return,
        }
        drop(known);
        if presences {
            self.moves.fetch_add(1, Ordering::Release);
        } else {
            self.changed();
        }
    }

    /// The accounts whose people are known.
    #[must_use]
    pub fn accounts(&self) -> BTreeSet<u64> {
        let known = self.known.read().unwrap_or_else(PoisonError::into_inner);
        known.accounts.keys().copied().collect()
    }

    /// Since when `account` has each of `users`; `None` for whom nothing is known.
    #[must_use]
    pub fn since(
        &self,
        account: Option<u64>,
        users: impl Iterator<Item = u64>,
    ) -> Vec<Option<i64>> {
        let known = self.known.read().unwrap_or_else(PoisonError::into_inner);
        let own = account.and_then(|account| known.accounts.get(&account));
        users.map(|user| own?.people.get(&user)?.since).collect()
    }

    /// How many people each tab of `account` holds; `None` while they are not known.
    #[must_use]
    pub fn counts(&self, account: u64) -> Option<Counts> {
        let known = self.known.read().unwrap_or_else(PoisonError::into_inner);
        known.accounts.get(&account).map(Account::counts)
    }

    /// Everything known, in pieces of a bounded size.
    #[must_use]
    pub fn told(&self) -> Vec<Told> {
        let known = self.known.read().unwrap_or_else(PoisonError::into_inner);
        let mut out = Vec::new();
        for (&account, own) in &known.accounts {
            let people: Vec<_> = own
                .people
                .iter()
                .map(|(&user, p)| (user, p.relationship, p.since))
                .collect();
            // An account without anyone is known too.
            let pieces = people.len().div_ceil(TOLD_USERS).max(1);
            out.extend((0..pieces).map(|n| {
                let end = people.len().min((n + 1) * TOLD_USERS);
                let people = people[n * TOLD_USERS..end].to_vec();
                let online = |&(user, ..): &(u64, u8, Option<i64>)| {
                    own.online.contains(&user).then_some(user)
                };
                Told::People {
                    account,
                    online: people.iter().filter_map(online).collect(),
                    people,
                }
            }));
        }
        out
    }

    /// Takes what the proxy told of the accounts whose `READY` was not seen here.
    pub fn learn(&self, told: &[Told]) {
        let mut known = self.known.write().unwrap_or_else(PoisonError::into_inner);
        for Told::People {
            account,
            people,
            online,
        } in told
        {
            if known.ready.contains(account) {
                continue;
            }
            let own = known.accounts.entry(*account).or_default();
            own.online.extend(online);
            own.people
                .extend(people.iter().map(|&(user, relationship, since)| {
                    (
                        user,
                        Person {
                            relationship,
                            since,
                        },
                    )
                }));
        }
        drop(known);
        if !told.is_empty() {
            self.changed();
        }
    }
}

pub struct BetterFriendList {
    manifest: Manifest,
    people: Arc<People>,
}

impl BetterFriendList {
    /// The built-in one, filling [`shared_people`].
    pub fn builtin() -> BetterFriendList {
        BetterFriendList::with_people(shared_people())
    }

    pub fn with_people(people: Arc<People>) -> BetterFriendList {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "BetterFriendList",
            env!("CARGO_PKG_VERSION"),
            "Sorts the Friends page and shows how many people its tabs hold",
        );
        m.layers = vec![phoecord_core::Layer::Ui];
        m.authors = vec!["Cheterin Group".into()];
        BetterFriendList {
            manifest: m,
            people,
        }
    }
}

impl Plugin for BetterFriendList {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        matches!(event, EventKind::Dispatch { name } if is_one_of(name, EVENTS))
    }

    fn wants_gateway(&self) -> bool {
        true
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        if let Event::Dispatch { name, payload, .. } = event {
            self.people
                .observe(name, dispatch_data(payload), host.self_id());
        }
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Rec, j};

    const READY: &str = r#"{"user":{"id":"7"},"relationships":[
        {"id":"1","type":1,"since":"2024-05-01T10:00:00.000000+00:00"},
        {"user_id":"2","type":1,"since":"2020-01-01T00:00:00+00:00"},
        {"id":"3","type":1},
        {"id":"4","type":2,"since":"2023-01-01T00:00:00+00:00"},
        {"id":"5","type":3,"since":"2026-02-01T00:00:00+00:00"},
        {"id":"6","type":4,"since":"2026-01-01T00:00:00+00:00"},
        {"id":"8","type":4}]}"#;

    fn known() -> People {
        let people = People::default();
        people.observe("READY", &j(READY), None);
        people.observe(
            "READY_SUPPLEMENTAL",
            &j(
                r#"{"merged_presences":{"friends":[{"user_id":"1","status":"idle"},
                {"user_id":"3","status":"offline"},{"user_id":"4","status":"online"}]}}"#,
            ),
            Some(7),
        );
        people
    }

    fn row(user: u64, status: u8, relationship: u8) -> Row {
        Row {
            user,
            status,
            relationship,
        }
    }

    fn friends(statuses: &[u8]) -> Vec<Row> {
        let rows = statuses.iter().zip(1..);
        rows.map(|(&s, user)| row(user, s, FRIEND)).collect()
    }

    fn by_status(rows: &[Row]) -> Option<Vec<usize>> {
        let groups: Vec<u8> = rows.iter().map(|r| group(r.status)).collect();
        order(rows, Sort::Status, &groups, &[])
    }

    #[test]
    fn the_setting_reads_its_values() {
        for sort in Sort::ALL {
            assert_eq!(Sort::parse(Some(sort.as_str())), sort);
        }
        assert_eq!(Sort::parse(None), Sort::Name);
        assert_eq!(Sort::parse(Some("age")), Sort::Name);
    }

    #[test]
    fn discords_own_order_is_left_alone() {
        assert_eq!(order(&friends(&[4, 0, 1]), Sort::Name, &[], &[]), None);
    }

    #[test]
    fn names_go_backwards() {
        assert_eq!(
            order(&friends(&[0, 0, 0]), Sort::NameDown, &[], &[]),
            Some(vec![2, 1, 0])
        );
        assert_eq!(order(&friends(&[0]), Sort::NameDown, &[], &[]), None);
        assert_eq!(order(&[], Sort::NameDown, &[], &[]), None);
        // What may be spam is last among the requests, and stays there.
        let requests = [row(1, 4, INCOMING), row(2, 4, INCOMING)];
        assert_eq!(order(&requests, Sort::NameDown, &[], &[]), None);
    }

    #[test]
    fn statuses_go_online_idle_busy_offline_and_equal_ones_by_name() {
        assert_eq!(
            by_status(&friends(&[4, 2, 0, 1, 3, 0])),
            // Invisible and offline are one group: the client draws them alike.
            Some(vec![2, 5, 3, 1, 0, 4])
        );
        assert_eq!(by_status(&friends(&[0, 0, 1, 2, 4, 3])), None);
        // A status a later build may add goes with the last ones.
        assert_eq!(by_status(&friends(&[9, 0])), Some(vec![1, 0]));
        // Requests and blocked people have no status to go by.
        assert_eq!(by_status(&[row(1, 4, OUTGOING), row(2, 0, OUTGOING)]), None);
    }

    #[test]
    fn dates_go_either_way_with_the_unknown_last() {
        let rows = friends(&[0; 5]);
        let since = [None, Some(30), Some(10), Some(30), None];
        assert_eq!(
            order(&rows, Sort::Oldest, &[], &since),
            Some(vec![2, 1, 3, 0, 4])
        );
        assert_eq!(
            order(&rows, Sort::Newest, &[], &since),
            Some(vec![1, 3, 2, 0, 4])
        );
        // Nothing known at all: Discord's order.
        assert_eq!(order(&rows, Sort::Oldest, &[], &[]), None);
        assert_eq!(order(&rows, Sort::Newest, &[], &[None; 5]), None);
    }

    #[test]
    fn requests_to_you_and_by_you_are_sorted_apart() {
        let rows = [
            row(1, 4, INCOMING),
            row(2, 4, OUTGOING),
            row(3, 4, INCOMING),
            row(4, 4, OUTGOING),
            // What the client may list that has no order here.
            row(5, 4, 0),
        ];
        let since = [Some(1), Some(1), Some(2), Some(2), Some(9)];
        assert_eq!(
            order(&rows, Sort::Newest, &[], &since),
            Some(vec![2, 3, 0, 1, 4])
        );
    }

    #[test]
    fn a_presence_moves_nobody_twice_within_the_wait() {
        let mut settled = Settled::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(settled.groups(&friends(&[0, 3]), at(0)), (vec![0, 3], None));
        // Someone comes online a second later: listed where they were, and again in 4 s.
        assert_eq!(
            settled.groups(&friends(&[0, 0]), at(1_000)),
            (vec![0, 3], Some(Duration::from_secs(4)))
        );
        // Gone again before that: nothing to do.
        assert_eq!(
            settled.groups(&friends(&[0, 3]), at(2_000)),
            (vec![0, 3], None)
        );
        // Someone new has a place at once.
        assert_eq!(
            settled.groups(&friends(&[0, 3, 1]), at(3_000)),
            (vec![0, 3, 1], None)
        );
        assert_eq!(
            settled.groups(&friends(&[2, 3, 1]), at(5_000)),
            (vec![2, 3, 1], None)
        );
        // That move started the wait anew.
        assert_eq!(
            settled.groups(&friends(&[0, 3, 1]), at(9_999)),
            (vec![2, 3, 1], Some(Duration::from_millis(1)))
        );
        // After a quiet while a change shows at once.
        assert_eq!(
            settled.groups(&friends(&[0, 3, 1]), at(60_000)),
            (vec![0, 3, 1], None)
        );
    }

    #[test]
    fn dates_and_counts_come_from_ready() {
        let people = People::default();
        assert_eq!(people.counts(7), None);
        assert!(people.accounts().is_empty());
        let people = known();
        assert_eq!(people.accounts().into_iter().collect::<Vec<_>>(), [7]);
        assert_eq!(
            people.since(Some(7), [2, 1, 3, 99].into_iter()),
            [Some(1_577_836_800), Some(1_714_557_600), None, None]
        );
        assert_eq!(people.since(None, [2].into_iter()), [None]);
        assert_eq!(
            people.counts(7),
            Some(Counts {
                // The blocked one is online too, and no friend.
                online: 1,
                all: 3,
                incoming: 1,
                outgoing: 2,
                blocked: 1
            })
        );
    }

    #[test]
    fn relationships_and_presences_follow_the_traffic() {
        let people = known();
        let before = people.version();
        let tell = |name: &str, d: &str| people.observe(name, &j(d), Some(7));
        tell(
            "PRESENCE_UPDATE",
            r#"{"user":{"id":"2"},"guild_id":null,"status":"dnd"}"#,
        );
        tell(
            "PRESENCE_UPDATE",
            r#"{"user":{"id":"1"},"guild_id":"10","status":"offline"}"#,
        );
        assert_eq!(people.counts(7).unwrap().online, 2);
        assert_eq!(people.version(), before, "a presence is no change of dates");
        // A request to you is taken: a friend, from now on.
        tell(
            "RELATIONSHIP_ADD",
            r#"{"id":"5","type":1,"since":"2026-02-02T00:00:00+00:00"}"#,
        );
        assert_ne!(people.version(), before);
        // A nickname changes neither the kind nor the date.
        tell("RELATIONSHIP_UPDATE", r#"{"id":"2","nickname":"x"}"#);
        tell("RELATIONSHIP_REMOVE", r#"{"id":"1","type":1}"#);
        let counts = people.counts(7).unwrap();
        assert_eq!((counts.all, counts.online, counts.incoming), (3, 1, 0));
        assert_eq!(
            people.since(Some(7), [5, 2, 1].into_iter()),
            [Some(1_769_990_400), Some(1_577_836_800), None]
        );
        tell("PRESENCES_REPLACE", r"[]");
        assert_eq!(people.counts(7).unwrap().online, 0);
        // A new login starts over.
        tell("READY", r#"{"user":{"id":"7"},"relationships":[]}"#);
        assert_eq!(people.counts(7), Some(Counts::default()));
    }

    #[test]
    fn every_account_has_its_own_people() {
        let people = known();
        let other = r#"{"user":{"id":"8"},"relationships":[
            {"id":"1","type":1,"since":"2021-01-01T00:00:00+00:00"}]}"#;
        people.observe("READY", &j(other), None);
        assert_eq!(people.counts(8).unwrap().all, 1);
        assert_eq!(
            people.since(Some(8), [1].into_iter()),
            [Some(1_609_459_200)]
        );
        assert_eq!(
            people.since(Some(7), [1].into_iter()),
            [Some(1_714_557_600)]
        );
        // Before its `READY` an account is not known, whatever comes.
        people.observe("RELATIONSHIP_ADD", &j(r#"{"id":"1","type":1}"#), Some(9));
        assert_eq!(people.counts(9), None);
    }

    #[test]
    fn what_the_proxy_tells_fills_only_what_was_missed() {
        let many = (0..2_500).map(|n| format!(r#"{{"id":"{}","type":1}}"#, 100 + n));
        let ready = format!(
            r#"{{"user":{{"id":"9"}},"relationships":[{}]}}"#,
            many.collect::<Vec<_>>().join(",")
        );
        let proxy = known();
        proxy.observe("READY", &j(&ready), None);
        proxy.observe("READY", &j(r#"{"user":{"id":"10"}}"#), None);
        let told = proxy.told();
        assert_eq!(told.len(), 5, "1 + 3 + 1 pieces");
        let wire = serde_json::to_string(&told).unwrap();

        let late = People::default();
        late.observe("READY", &j(r#"{"user":{"id":"7"}}"#), None);
        late.learn(&serde_json::from_str::<Vec<Told>>(&wire).unwrap());
        assert_eq!(late.counts(7), Some(Counts::default()), "seen here");
        assert_eq!(late.counts(9).unwrap().all, 2_500);
        assert_eq!(late.counts(10), Some(Counts::default()));

        let late = People::default();
        late.learn(&told);
        assert_eq!(late.counts(7), proxy.counts(7));
        assert_eq!(late.since(Some(7), [2].into_iter()), [Some(1_577_836_800)]);
    }

    #[test]
    fn the_tabs_say_how_many() {
        let counts = Counts {
            online: 0,
            all: 12,
            incoming: 2,
            outgoing: 1,
            blocked: 3,
        };
        assert_eq!(counts.of_tab(Tab::Online), " (0)");
        assert_eq!(counts.of_tab(Tab::All), " (12)");
        assert_eq!(counts.of_tab(Tab::Blocked), " (3)");
        assert_eq!(counts.of_tab(Tab::Pending), " (↓2 ↑1)");
        let none = Counts::default();
        assert_eq!(none.of_tab(Tab::Pending), "");
        assert_eq!(none.of_tab(Tab::Blocked), "");
    }

    #[test]
    fn it_changes_no_traffic() {
        let people = Arc::new(People::default());
        let p = BetterFriendList::with_people(people.clone());
        assert!(p.wants(&EventKind::Dispatch {
            name: "PRESENCE_UPDATE"
        }));
        assert!(!p.wants(&EventKind::Dispatch {
            name: "MESSAGE_CREATE"
        }));
        let mut payload = j(&format!(r#"{{"op":0,"t":"READY","d":{READY}}}"#));
        let verdict = p.on_event(
            &mut Rec::default(),
            Event::Dispatch {
                name: "READY",
                payload: &mut payload,
                extra: &mut Vec::new(),
            },
        );
        assert_eq!(verdict, Verdict::Pass);
        assert_eq!(people.counts(7).unwrap().all, 3);
    }

    /// `cargo test -p phoecord-plugins --release -- --ignored --nocapture a_thousand_friends`
    #[test]
    #[ignore = "a measurement, not a check"]
    fn a_thousand_friends() {
        let list = (0..1_000).map(|n| {
            let (month, day) = (1 + n % 12, 1 + n % 28);
            format!(
                r#"{{"id":"{}","type":1,"since":"20{:02}-{month:02}-{day:02}T00:00:00+00:00"}}"#,
                1_000 + n,
                16 + n % 10
            )
        });
        let ready = format!(
            r#"{{"user":{{"id":"7"}},"relationships":[{}]}}"#,
            list.collect::<Vec<_>>().join(",")
        );
        let people = People::default();
        people.observe("READY", &j(&ready), None);
        let rows: Vec<Row> = (0..1_000)
            .map(|n| row(1_000 + n, (n * 7 % 5) as u8, FRIEND))
            .collect();
        let mut settled = Settled::default();
        const RUNS: u32 = 1_000;
        let timed = |what: &str, run: &mut dyn FnMut() -> usize| {
            let start = Instant::now();
            let sum: usize = (0..RUNS).map(|_| run()).sum();
            println!("{what}: {:?} ({sum})", start.elapsed() / RUNS);
        };
        timed("by date", &mut || {
            let since = people.since(Some(7), rows.iter().map(|r| r.user));
            order(&rows, Sort::Oldest, &[], &since).map_or(0, |o| o[0])
        });
        timed("by status", &mut || {
            let (groups, _) = settled.groups(&rows, Instant::now());
            order(&rows, Sort::Status, &groups, &[]).map_or(0, |o| o[0])
        });
        timed("counts", &mut || people.counts(7).map_or(0, |c| c.all));
    }
}
