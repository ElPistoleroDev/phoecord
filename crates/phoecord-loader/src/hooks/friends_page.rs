//! BetterFriendList: the Friends page's rows in the order the user picked, and how many people
//! its tabs hold.
//!
//! The page gathers its rows in one function (`phoecord_sigs::locate::friends_page`) and builds
//! its headings, its virtual list and every click from what that returns. Three detours:
//! - `gather`: once the client has its rows, they are put in order in place
//!   (`phoecord_plugins::better_friend_list::order`), before the page sees them;
//! - `list`, the page's render: it keeps the rows it gathered last until something it knows of
//!   changes. What only PhoeCord knows of (a changed setting, a new date, statuses that waited for
//!   their turn) is told to it by turning over a `bool` of the key it compares ([`stale`]), and
//!   it gathers anew. While statuses wait, the page is asked to render once more when they are
//!   due;
//! - the tabs' texts: the number is added to the text the client made ([`add`]).
//!
//! Everything read is checked first; the first thing that is not as the locator said turns the
//! part off for this run, with a line in the log. x86-64, Windows and Linux.
//! `[plugins.better_friend_list]`, off by default: `enabled` is read when the client starts, the
//! settings again after each edit of the settings page.

#![cfg_attr(not(all(native_hooks, target_arch = "x86_64")), allow(dead_code))]

use crate::hooks::abi::Memory;
use crate::ui::context_menu::{HEAP_FORM, STATIC_FORM};
use phoecord_plugins::better_friend_list::{self, COUNTS, People, Row, SORT, Sort, Tab};
use phoecord_sigs::locate::friends_page::{FriendsPage, TabLabel};
use phoecord_transport::config::Config;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::time::Instant;

/// BetterFriendList's table in `config.toml`.
pub const ID: &str = better_friend_list::PLUGIN_ID;

/// More people than Discord lets anyone have on the page.
const MAX_ROWS: usize = 20_000;
/// Statuses and relationships a row may have; the client has 6 and 7.
const MAX_BYTE: u8 = 16;
/// The longest text of a tab.
const MAX_TEXT: usize = 200;

/// The place of the order in [`Sort::ALL`]; 0 is Discord's own, also with the plugin off.
static ORDER: AtomicU8 = AtomicU8::new(0);
static TABS: AtomicBool = AtomicBool::new(false);
/// NoPendingCount is on: no number of requests to you.
static NO_INCOMING: AtomicBool = AtomicBool::new(false);
/// Counts the settings' changes, so that a page gathered before one is gathered again.
static EDITS: AtomicU32 = AtomicU32::new(0);

fn settings(config: &Config) -> (Sort, bool) {
    if !config.is_enabled(ID) {
        return (Sort::Name, false);
    }
    let value = |key| config.plugins.get(ID).and_then(|table| table.get(key));
    (
        Sort::parse(value(SORT).and_then(|v| v.as_str())),
        value(COUNTS).and_then(|v| v.as_bool()).unwrap_or(true),
    )
}

/// Takes the settings of `config`: at start and after an edit on the settings page.
pub fn apply(config: &Config) {
    let (sort, tabs) = settings(config);
    let order = Sort::ALL.iter().position(|s| *s == sort).unwrap_or(0) as u8;
    TABS.store(tabs, Ordering::Relaxed);
    let hidden = config.is_enabled(crate::hooks::tweaks::PENDING_ID);
    NO_INCOMING.store(hidden, Ordering::Relaxed);
    if ORDER.swap(order, Ordering::Relaxed) != order {
        EDITS.fetch_add(1, Ordering::Release);
    }
}

fn chosen() -> Sort {
    let order = usize::from(ORDER.load(Ordering::Relaxed));
    Sort::ALL.get(order).copied().unwrap_or_default()
}

fn byte(mem: &dyn Memory, addr: usize) -> Option<u8> {
    let mut b = [0u8];
    mem.read(addr, &mut b).then_some(b[0])
}

/// The rows of the `Vec` at `out`: the first one's address and what each says. `Err` when it is
/// not what the locator described.
fn read(mem: &dyn Memory, out: usize, at: &FriendsPage) -> Result<(usize, Vec<Row>), String> {
    let word = |addr: usize| mem.word(addr).ok_or_else(|| "unreadable".to_owned());
    let (cap, first, len) = (word(out)?, word(out + 8)?, word(out + 16)?);
    if len == 0 {
        return Ok((first, Vec::new()));
    }
    if len > cap || len > MAX_ROWS || first == 0 || !first.is_multiple_of(8) {
        return Err(format!("the rows are no list ({len} of {cap})"));
    }
    // One read for all of them: a page of a thousand people costs no thousand checks.
    let mut bytes = vec![0u8; len * at.row_size];
    if !mem.read(first, &mut bytes) {
        return Err("unreadable rows".to_owned());
    }
    let rows = bytes.chunks_exact(at.row_size).map(|row| {
        let user = row[at.user..at.user + 8].try_into().unwrap_or_default();
        let row = Row {
            user: u64::from_le_bytes(user),
            status: row[at.status],
            relationship: row[at.relationship],
        };
        if row.status >= MAX_BYTE || row.relationship >= MAX_BYTE {
            return Err(format!(
                "a row of status {} and relationship {}",
                row.status, row.relationship
            ));
        }
        Ok(row)
    });
    Ok((first, rows.collect::<Result<_, _>>()?))
}

/// What a page's rows were put in order by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    edits: u32,
    /// [`People::version`] and the account, for an order by date.
    dates: Option<(u64, Option<u64>)>,
}

impl Stamp {
    fn now(sort: Sort, people: &People) -> Stamp {
        Stamp {
            edits: EDITS.load(Ordering::Acquire),
            dates: matches!(sort, Sort::Oldest | Sort::Newest)
                .then(|| (people.version(), shown_account(people))),
        }
    }
}

/// A page's last gathering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Gathered {
    page: usize,
    stamp: Stamp,
    /// When the statuses that wait are due.
    due: Option<Instant>,
}

/// The pages remembered: one a window, and a few of windows closed since.
const PAGES: usize = 8;

fn remember(pages: &mut Vec<Gathered>, new: Gathered) {
    pages.retain(|g| g.page != new.page);
    if pages.len() == PAGES {
        pages.remove(0);
    }
    pages.push(new);
}

/// Whether what `page` keeps is out of order by now. A page never seen to gather holds no rows,
/// or rows of another view's address: it is gathered anew unless the order is Discord's own.
fn stale(pages: &[Gathered], page: usize, stamp: Stamp, sort: Sort, now: Instant) -> bool {
    match pages.iter().find(|g| g.page == page) {
        Some(g) => g.stamp != stamp || g.due.is_some_and(|due| due <= now),
        None => sort != Sort::Name,
    }
}

/// The key byte to write so that the page finds its rows out of date; `None` while it keeps none,
/// or when the byte is no `bool`.
fn turned(mem: &dyn Memory, page: usize, at: &FriendsPage) -> Option<u8> {
    let kept = mem.word(page + at.kept)?;
    let key = byte(mem, page + at.key)?;
    (kept != usize::MAX && key < 2).then_some(1 - key.min(1))
}

/// The account on screen among the ones whose people are known; `None` when nobody can say.
fn shown_account(people: &People) -> Option<u64> {
    let known = people.accounts();
    if known.len() < 2 {
        return known.first().copied();
    }
    match phoecord_transport::on_screen::shown(&known, None)[..] {
        [account] => Some(account),
        _ => None,
    }
}

/// Which of the counted tabs number `tab` is.
fn counted(tab: u8, at: &TabLabel) -> Option<Tab> {
    [
        (at.online, Tab::Online),
        (at.all, Tab::All),
        (at.pending, Tab::Pending),
        (at.blocked, Tab::Blocked),
    ]
    .into_iter()
    .find_map(|(n, which)| (n == tab).then_some(which))
}

/// A `gpui::SharedString`: up to 23 bytes inline, or a pointer to the text of a `&'static str`,
/// or to the `Arc` that holds it.
#[derive(Debug, PartialEq, Eq)]
struct Text {
    text: String,
    /// The `Arc`, which the string owns a count of.
    arc: Option<usize>,
}

/// Before an `Arc`'s text: its strong and weak counts.
const ARC_HEAD: usize = 16;

fn read_text(mem: &dyn Memory, at: usize) -> Option<Text> {
    let mut head = [0u8; 24];
    if !mem.read(at, &mut head) {
        return None;
    }
    let word = |o: usize| head[o..o + 8].try_into().ok().map(usize::from_le_bytes);
    let (bytes, arc) = match head[0] {
        n if n < STATIC_FORM => (head[1..=usize::from(n)].to_vec(), None),
        form @ (STATIC_FORM | HEAP_FORM) => {
            let (pointer, len) = (word(8)?, word(16)?);
            if pointer == 0 || len > MAX_TEXT {
                return None;
            }
            let arc = (form == HEAP_FORM).then_some(pointer);
            let mut bytes = vec![0u8; len];
            let text = pointer.checked_add(if arc.is_some() { ARC_HEAD } else { 0 })?;
            if !mem.read(text, &mut bytes) {
                return None;
            }
            (bytes, arc)
        }
        _ => return None,
    };
    Some(Text {
        text: String::from_utf8(bytes).ok()?,
        arc,
    })
}

/// The size of the `Arc<str>` of a text of `len` bytes.
fn arc_size(len: usize) -> usize {
    (ARC_HEAD + len).next_multiple_of(8)
}

/// Adds `suffix` to the `SharedString` at `at`. `false`, and nothing changed, when it is not one
/// or there is no memory.
///
/// # Safety
/// `at` is a `SharedString` this thread owns, 24 writable bytes; `alloc(size, align)` and
/// `dealloc(ptr, size, align)` are those its `Arc` was made with.
unsafe fn add(
    mem: &dyn Memory,
    at: usize,
    suffix: &str,
    alloc: &dyn Fn(usize, usize) -> *mut u8,
    dealloc: &dyn Fn(*mut u8, usize, usize),
) -> bool {
    let Some(old) = read_text(mem, at) else {
        return false;
    };
    let text = format!("{}{suffix}", old.text);
    let mut new = [0u8; 24];
    if text.len() < usize::from(STATIC_FORM) {
        new[0] = text.len() as u8;
        new[1..=text.len()].copy_from_slice(text.as_bytes());
    } else {
        let arc = alloc(arc_size(text.len()), 8);
        if arc.is_null() {
            return false;
        }
        // SAFETY: a fresh block of that size and alignment: the counts, then the text.
        unsafe {
            arc.cast::<[usize; 2]>().write([1, 1]);
            std::ptr::copy_nonoverlapping(text.as_ptr(), arc.add(ARC_HEAD), text.len());
        }
        new[0] = HEAP_FORM;
        new[8..16].copy_from_slice(&(arc as usize).to_le_bytes());
        new[16..].copy_from_slice(&text.len().to_le_bytes());
    }
    // SAFETY: the caller's string; its bytes are plain, and what it owned is given back below.
    unsafe { (at as *mut [u8; 24]).write_unaligned(new) };
    if let Some(arc) = old.arc {
        // SAFETY: the string just replaced held one strong count of this `Arc`. What follows is
        // `Arc`'s own drop: the last strong count gives up the weak one, the last of those frees.
        unsafe {
            let count =
                |n: usize| std::sync::atomic::AtomicUsize::from_ptr((arc as *mut usize).add(n));
            if count(0).fetch_sub(1, Ordering::Release) == 1 {
                std::sync::atomic::fence(Ordering::Acquire);
                if count(1).fetch_sub(1, Ordering::Release) == 1 {
                    std::sync::atomic::fence(Ordering::Acquire);
                    dealloc(arc as *mut u8, arc_size(old.text.len()), 8);
                }
            }
        }
    }
    true
}

#[cfg(all(native_hooks, target_arch = "x86_64"))]
pub use install::prepare_configured;

#[cfg(all(native_hooks, target_arch = "x86_64"))]
mod install {
    use super::{EDITS, Gathered, ID, NO_INCOMING, Stamp, TABS, chosen};
    use crate::hook::HookSet;
    use crate::hooks::ProcessMemory;
    use crate::hooks::frames::Frames;
    use crate::hooks::pending_redraw::PendingRedraws;
    use crate::hooks::quick_switcher::reorder;
    use crate::log::Logger;
    use phoecord_plugins::better_friend_list::{
        Counts, People, Settled, Sort, order, shared_people,
    };
    use phoecord_sigs::locate::friends_page::{FriendsPage, TabLabel};
    use phoecord_sigs::targets::Allocator;
    use phoecord_transport::config::Config;
    use std::cell::Cell;
    use std::panic::{self, AssertUnwindSafe};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, OnceLock, PoisonError};
    use std::time::{Duration, Instant};

    type ListFn = unsafe extern "C-unwind" fn(usize, usize, usize, usize) -> usize;
    type GatherFn = unsafe extern "C-unwind" fn(usize, usize) -> usize;
    type LabelFn = unsafe extern "C-unwind" fn(usize, u8) -> usize;
    type AllocFn = unsafe extern "C-unwind" fn(usize, usize) -> *mut u8;
    type DeallocFn = unsafe extern "C-unwind" fn(*mut u8, usize, usize);

    /// A little past the moment the statuses are due, so the render that comes finds them due.
    const PAST: Duration = Duration::from_millis(20);

    struct Label {
        original: usize,
        at: TabLabel,
        alloc: usize,
        dealloc: usize,
        broken: AtomicBool,
        said: AtomicBool,
        /// The counts last made, for which account and which state of its people.
        last: Mutex<Option<((u64, u64), Counts)>>,
    }

    struct State {
        list: usize,
        gather: usize,
        at: FriendsPage,
        frames: Option<Frames>,
        people: Arc<People>,
        asked: PendingRedraws,
        pages: Mutex<Vec<Gathered>>,
        settled: Mutex<Settled>,
        /// Something was not as the locator said: the order is Discord's again.
        broken: AtomicBool,
        /// One line each: the first order, and an order by date without dates.
        sorted: AtomicBool,
        undated: AtomicBool,
        label: Option<Label>,
    }

    static STATE: OnceLock<State> = OnceLock::new();

    thread_local! {
        /// The page whose render is running on this thread; 0 outside one.
        static PAGE: Cell<usize> = const { Cell::new(0) };
    }

    /// Prepares the detours in `set` when `config` switches the plugin on, from the structural
    /// `friends_page` target of the client at `base`, and takes the settings. Logs why not;
    /// returns what to log once the set is installed.
    ///
    /// # Safety
    /// `base` must be the load address of the image the structural locators ran on.
    pub unsafe fn prepare_configured(
        log: &Logger,
        set: &mut HookSet,
        base: usize,
        config: &Config,
    ) -> Option<String> {
        if !config.is_enabled(ID) || crate::hooks::skip::skipped("friends_page") {
            return None;
        }
        let Some(found) = crate::structural::current() else {
            log.log(&format!("{ID}: off (no structural locators on this build)"));
            return None;
        };
        let at = match &found.targets.friends_page {
            Ok(at) => at.clone(),
            Err(e) => {
                log.log(&format!("{ID}: off ({e})"));
                return None;
            }
        };
        super::apply(config);
        let before = set.len();
        // SAFETY (both): the unique match of its locator in this image, which read there what the
        // function takes and writes.
        let both = unsafe {
            set.add((base + at.list) as *const (), list as ListFn as *const ())
                .map(|hook| hook.original() as usize)
                .and_then(|list| {
                    let hook = set.add(
                        (base + at.gather) as *const (),
                        gather as GatherFn as *const (),
                    )?;
                    Ok((list, hook.original() as usize))
                })
        };
        let (list, gather) = match both {
            Ok(both) => both,
            Err(e) => {
                let _ = set.roll_back(before);
                log.log(&format!("{ID}: not installed ({e})"));
                return None;
            }
        };
        let label = match (&at.label, &found.targets.allocator) {
            (Ok(tabs), Ok(allocator)) => prepare_label(set, base, *tabs, *allocator),
            (Err(e), _) | (_, Err(e)) => Err(e.clone()),
        };
        let tabs = match &label {
            Ok(label) => format!("on at rva {:#x}", label.at.text),
            Err(e) => format!("off ({e})"),
        };
        let frames = match &found.targets.frames {
            // SAFETY: the unique matches of their locators in this image, and the offset read from
            // `schedule`'s own code.
            Ok(f) => Some(unsafe { Frames::at(base + f.schedule, base + f.notify, f.callbacks) }),
            Err(e) => {
                log.log(&format!(
                    "{ID}: no redraw ({e}): a changed status moves people when the page is drawn"
                ));
                None
            }
        };
        let on = format!(
            "{ID}: on (list rva {:#x}, rows rva {:#x} of {:#x} bytes; order: {}; counts on the tabs: {tabs})",
            at.list,
            at.gather,
            at.row_size,
            chosen().as_str(),
        );
        let _ = STATE.set(State {
            list,
            gather,
            at,
            frames,
            people: shared_people(),
            asked: PendingRedraws::new(),
            pages: Mutex::default(),
            settled: Mutex::default(),
            broken: AtomicBool::new(false),
            sorted: AtomicBool::new(false),
            undated: AtomicBool::new(false),
            label: label.ok(),
        });
        Some(on)
    }

    fn prepare_label(
        set: &mut HookSet,
        base: usize,
        at: TabLabel,
        allocator: Allocator,
    ) -> Result<Label, String> {
        // SAFETY: the unique match of its locator in this image.
        let hook = unsafe { set.add((base + at.text) as *const (), label as LabelFn as *const ()) };
        Ok(Label {
            original: hook.map_err(|e| e.to_string())?.original() as usize,
            at,
            alloc: base + allocator.alloc,
            dealloc: base + allocator.dealloc,
            broken: AtomicBool::new(false),
            said: AtomicBool::new(false),
            last: Mutex::default(),
        })
    }

    fn say(line: &str) {
        Logger::from_env().log(&format!("{ID}: {line}"));
    }

    fn state() -> &'static State {
        let Some(state) = STATE.get() else {
            // Not reachable: set before the hooks are installed. There is no result to give back.
            std::process::abort();
        };
        state
    }

    fn lock<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        of.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The order that holds now: Discord's once something went wrong.
    fn sort_of(state: &State) -> Sort {
        if state.broken.load(Ordering::Relaxed) {
            Sort::Name
        } else {
            chosen()
        }
    }

    fn give_up(state: &State, why: &str) {
        state.broken.store(true, Ordering::Relaxed);
        // The pages in our order go back to Discord's.
        EDITS.fetch_add(1, Ordering::Release);
        say(&format!("the order is off for this run ({why})"));
    }

    /// Before `page` is rendered: makes it gather its rows again if they are out of order.
    fn before_list(state: &State, page: usize) {
        let sort = sort_of(state);
        let stamp = Stamp::now(sort, &state.people);
        let mut pages = lock(&state.pages);
        if !super::stale(&pages, page, stamp, sort, Instant::now()) {
            return;
        }
        if let Some(key) = super::turned(&ProcessMemory, page, &state.at) {
            // SAFETY: a `bool` of the page being rendered, which its render was given `&mut`; it
            // was read as one, and 0 or 1 is written. It is only compared with the current one.
            unsafe { ((page + state.at.key) as *mut u8).write(key) };
        }
        // The gathering that follows says it anew; without one this is not asked again.
        super::remember(
            &mut pages,
            Gathered {
                page,
                stamp,
                due: None,
            },
        );
    }

    /// After it: while statuses wait, asks for a render when they are due.
    fn after_list(state: &State, page: usize, window: usize, cx: usize) {
        let due = lock(&state.pages)
            .iter()
            .find(|g| g.page == page)
            .and_then(|g| g.due);
        let (Some(due), Some(frames)) = (due, &state.frames) else {
            return;
        };
        let delay = due.saturating_duration_since(Instant::now()) + PAST;
        // SAFETY: the window and the context of the render that is running, on its thread. Where
        // it is refused, the next render does what this one would have.
        let _ = unsafe {
            state
                .asked
                .request_in(frames, &ProcessMemory, window, cx, delay)
        };
    }

    fn after_gather(state: &State, out: usize, page: usize) -> Result<(), String> {
        let sort = sort_of(state);
        let now = Instant::now();
        let stamp = Stamp::now(sort, &state.people);
        let mut due = None;
        if sort != Sort::Name {
            let (first, rows) = super::read(&ProcessMemory, out, &state.at)?;
            let (mut groups, mut since) = (Vec::new(), Vec::new());
            match sort {
                Sort::Status => {
                    let (settled, left) = lock(&state.settled).groups(&rows, now);
                    groups = settled;
                    due = left.map(|left| now + left);
                }
                Sort::Oldest | Sort::Newest => {
                    let account = stamp.dates.and_then(|(_, account)| account);
                    since = state.people.since(account, rows.iter().map(|r| r.user));
                    if !rows.is_empty()
                        && since.iter().all(Option::is_none)
                        && !state.undated.swap(true, Ordering::Relaxed)
                    {
                        say("no dates of these people are known, they stay in Discord's order");
                    }
                }
                Sort::Name | Sort::NameDown => {}
            }
            if let Some(order) = order(&rows, sort, &groups, &since) {
                // SAFETY: `read` checked the `Vec`, which its maker has just handed back and
                // nobody else has seen; `order` names each row once.
                unsafe { reorder(first as *mut u8, state.at.row_size, &order) };
                if !state.sorted.swap(true, Ordering::Relaxed) {
                    say(&format!(
                        "first order: {} rows by {} in {} us",
                        rows.len(),
                        sort.as_str(),
                        now.elapsed().as_micros()
                    ));
                }
            }
        }
        super::remember(&mut lock(&state.pages), Gathered { page, stamp, due });
        Ok(())
    }

    fn after_label(state: &State, label: &Label, out: usize, tab: u8) {
        if !TABS.load(Ordering::Relaxed) || label.broken.load(Ordering::Relaxed) {
            return;
        }
        let Some(which) = super::counted(tab, &label.at) else {
            return;
        };
        let Some(account) = super::shown_account(&state.people) else {
            return;
        };
        let key = (account, state.people.moves());
        let mut last = lock(&label.last);
        let mut counts = match &*last {
            Some((of, counts)) if *of == key => *counts,
            _ => {
                let Some(counts) = state.people.counts(account) else {
                    return;
                };
                *last = Some((key, counts));
                counts
            }
        };
        drop(last);
        if NO_INCOMING.load(Ordering::Relaxed) {
            counts.incoming = 0;
        }
        let suffix = counts.of_tab(which);
        if suffix.is_empty() {
            return;
        }
        // SAFETY (both): the client's own allocator, found together in this image.
        let (alloc, dealloc) = unsafe {
            (
                std::mem::transmute::<usize, AllocFn>(label.alloc),
                std::mem::transmute::<usize, DeallocFn>(label.dealloc),
            )
        };
        // SAFETY: the text its maker has just written for its caller, made with that allocator.
        let added = unsafe {
            super::add(
                &ProcessMemory,
                out,
                &suffix,
                &|size, align| alloc(size, align),
                &|ptr, size, align| dealloc(ptr, size, align),
            )
        };
        if !added {
            label.broken.store(true, Ordering::Relaxed);
            say("the counts are off for this run (a tab's text is not as expected)");
        } else if !label.said.swap(true, Ordering::Relaxed) {
            say(&format!("first counts: {counts:?}"));
        }
    }

    unsafe extern "C-unwind" fn list(out: usize, page: usize, window: usize, cx: usize) -> usize {
        let state = state();
        // Nothing may unwind into the client; its page is whole at every step.
        let guard = |run: &dyn Fn()| {
            if panic::catch_unwind(AssertUnwindSafe(run)).is_err() {
                state.broken.store(true, Ordering::Relaxed);
            }
        };
        guard(&|| before_list(state, page));
        let outer = PAGE.replace(page);
        // SAFETY: stored by `prepare_configured` before the hook was installed; the client's own
        // arguments.
        let returned = unsafe {
            let original: ListFn = std::mem::transmute(state.list);
            original(out, page, window, cx)
        };
        PAGE.set(outer);
        guard(&|| after_list(state, page, window, cx));
        returned
    }

    unsafe extern "C-unwind" fn gather(out: usize, rows: usize) -> usize {
        let state = state();
        // SAFETY: as in `list`.
        let returned = unsafe {
            let original: GatherFn = std::mem::transmute(state.gather);
            original(out, rows)
        };
        let page = PAGE.get();
        if page == 0 {
            // Not for a page being rendered: not known to happen, and nothing to order.
            return returned;
        }
        let run = || after_gather(state, out, page);
        // Rows move by whole copies, so the list is whole whatever fails.
        match panic::catch_unwind(AssertUnwindSafe(run)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) if !state.broken.load(Ordering::Relaxed) => give_up(state, &e),
            Ok(Err(_)) => {}
            Err(_) => state.broken.store(true, Ordering::Relaxed),
        }
        returned
    }

    unsafe extern "C-unwind" fn label(out: usize, tab: u8) -> usize {
        let state = state();
        let Some(label) = &state.label else {
            // Not reachable: this hook is in the set only with its `Label`.
            std::process::abort();
        };
        // SAFETY: as in `list`.
        let returned = unsafe {
            let original: LabelFn = std::mem::transmute(label.original);
            original(out, tab)
        };
        if panic::catch_unwind(AssertUnwindSafe(|| after_label(state, label, out, tab))).is_err() {
            label.broken.store(true, Ordering::Relaxed);
        }
        returned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    const SIZE: usize = 0x20;

    fn at() -> FriendsPage {
        FriendsPage {
            list: 0,
            gather: 0,
            key: 0x10,
            kept: 0x8,
            row_size: SIZE,
            user: 0x10,
            status: 0x19,
            relationship: 0x1a,
            label: Err("not in this test".into()),
        }
    }

    /// Reads this test's own buffers.
    struct Here;

    impl Memory for Here {
        fn read(&self, addr: usize, buf: &mut [u8]) -> bool {
            // SAFETY: the tests only name addresses in buffers they hold.
            unsafe {
                std::ptr::copy_nonoverlapping(addr as *const u8, buf.as_mut_ptr(), buf.len());
            }
            true
        }
    }

    fn row(user: u64, status: u8, relationship: u8) -> [u64; SIZE / 8] {
        let tail = u64::from(status) << 8 | u64::from(relationship) << 16;
        [0, 0, user, tail]
    }

    fn read_rows(rows: &[[u64; SIZE / 8]]) -> Result<Vec<Row>, String> {
        let out = [rows.len(), rows.as_ptr() as usize, rows.len()];
        read(&Here, out.as_ptr() as usize, &at()).map(|(_, rows)| rows)
    }

    #[test]
    fn rows_say_who_they_are() {
        let rows = [row(5, 4, 1), row(6, 0, 2)];
        let said = read_rows(&rows).unwrap();
        assert_eq!(
            said,
            [
                Row {
                    user: 5,
                    status: 4,
                    relationship: 1
                },
                Row {
                    user: 6,
                    status: 0,
                    relationship: 2
                }
            ]
        );
        assert_eq!(read_rows(&[]), Ok(vec![]));
    }

    #[test]
    fn what_is_no_row_is_refused() {
        assert!(read_rows(&[row(5, 200, 1)]).is_err());
        assert!(read_rows(&[row(5, 0, 99)]).is_err());
        for (cap, first, len) in [
            (1, 8, 2),
            (2, 0, 1),
            (2, 9, 1),
            (usize::MAX, 8, MAX_ROWS + 1),
        ] {
            let out = [cap, first, len];
            assert!(read(&Here, out.as_ptr() as usize, &at()).is_err());
        }
    }

    #[test]
    fn a_page_is_gathered_again_only_when_its_order_is_old() {
        let now = Instant::now();
        let stamp = |edits| Stamp { edits, dates: None };
        let mut pages = Vec::new();
        assert!(!stale(&pages, 1, stamp(0), Sort::Name, now));
        assert!(stale(&pages, 1, stamp(0), Sort::Status, now));
        let due = now + Duration::from_secs(3);
        let gathered = |page, due| Gathered {
            page,
            stamp: stamp(0),
            due,
        };
        remember(&mut pages, gathered(1, Some(due)));
        assert!(!stale(&pages, 1, stamp(0), Sort::Status, now));
        assert!(stale(&pages, 1, stamp(0), Sort::Status, due));
        assert!(stale(&pages, 1, stamp(1), Sort::Name, now), "a setting");
        remember(&mut pages, gathered(1, None));
        assert!(!stale(&pages, 1, stamp(0), Sort::Status, due));
        let dated = Stamp {
            edits: 0,
            dates: Some((4, Some(7))),
        };
        assert!(stale(&pages, 1, dated, Sort::Oldest, now));
        for page in 2..100 {
            remember(&mut pages, gathered(page, None));
        }
        assert_eq!(pages.len(), PAGES);
        assert!(!stale(&pages, 99, stamp(0), Sort::Status, now));
    }

    #[test]
    fn the_key_is_turned_only_when_there_are_rows() {
        let turned = |kept: usize, key: usize| {
            let page = [0, kept, key];
            turned(&Here, page.as_ptr() as usize, &at())
        };
        assert_eq!(turned(0, 0), Some(1));
        assert_eq!(turned(40, 1), Some(0));
        assert_eq!(turned(usize::MAX, 0), None, "no rows are kept");
        assert_eq!(turned(0, 7), None, "no bool");
    }

    #[test]
    fn tabs_are_told_apart() {
        let tabs = TabLabel {
            text: 0,
            online: 0,
            all: 1,
            pending: 2,
            blocked: 4,
        };
        let said: Vec<_> = (0..6).map(|n| counted(n, &tabs)).collect();
        assert_eq!(
            said,
            [
                Some(Tab::Online),
                Some(Tab::All),
                Some(Tab::Pending),
                None,
                Some(Tab::Blocked),
                None
            ]
        );
    }

    fn inline(text: &str) -> [u8; 24] {
        let mut s = [0u8; 24];
        s[0] = text.len() as u8;
        s[1..=text.len()].copy_from_slice(text.as_bytes());
        s
    }

    fn pointing(form: u8, to: usize, len: usize) -> [u8; 24] {
        let mut s = [0u8; 24];
        s[0] = form;
        s[8..16].copy_from_slice(&to.to_le_bytes());
        s[16..].copy_from_slice(&len.to_le_bytes());
        s
    }

    /// Adds to a string; its text after, and what was freed.
    fn added(string: &mut [u8; 24], suffix: &str) -> (Option<String>, Vec<(usize, usize)>) {
        let (blocks, freed) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
        let alloc = |size: usize, align: usize| {
            assert_eq!((size % 8, align), (0, 8));
            let mut block = vec![0u64; size / 8].into_boxed_slice();
            let at = block.as_mut_ptr().cast::<u8>();
            blocks.borrow_mut().push(block);
            at
        };
        let at = string.as_mut_ptr() as usize;
        // SAFETY: a string of this test, 24 bytes long; the blocks outlive the reading below.
        let done = unsafe {
            add(&Here, at, suffix, &alloc, &|p, size, _| {
                freed.borrow_mut().push((p as usize, size));
            })
        };
        let text = done.then(|| read_text(&Here, at).unwrap().text);
        (text, freed.into_inner())
    }

    #[test]
    fn a_count_is_added_to_every_form_of_text() {
        assert_eq!(
            added(&mut inline("All"), " (12)"),
            (Some("All (12)".into()), vec![])
        );
        // Too long to stay inline.
        let whole = "Заблокированные";
        let mut fixed = pointing(STATIC_FORM, whole.as_ptr() as usize, whole.len());
        assert_eq!(
            added(&mut fixed, " (3)"),
            (Some(format!("{whole} (3)")), vec![])
        );
        assert_eq!(fixed[0], HEAP_FORM);
    }

    #[test]
    fn a_shared_text_loses_one_count_and_the_last_one_is_freed() {
        for (strong, weak, frees) in [(2usize, 1usize, false), (1, 2, false), (1, 1, true)] {
            let words = [strong, weak, usize::from_le_bytes(*b"Blocked\0")].map(Cell::new);
            let arc = words.as_ptr() as usize;
            let mut string = pointing(HEAP_FORM, arc, 7);
            let (text, freed) = added(&mut string, " (3)");
            assert_eq!(text.as_deref(), Some("Blocked (3)"));
            assert_eq!(words[0].get(), strong - 1);
            assert_eq!(words[1].get(), if strong == 1 { weak - 1 } else { weak });
            let expected = if frees { vec![(arc, 24)] } else { vec![] };
            assert_eq!(freed, expected);
        }
    }

    #[test]
    fn what_is_no_text_is_left_alone() {
        let mut odd = [0xffu8; 24];
        assert_eq!(added(&mut odd, " (1)"), (None, vec![]));
        assert_eq!(odd, [0xff; 24]);
        let mut long = pointing(STATIC_FORM, 8, MAX_TEXT + 1);
        assert_eq!(added(&mut long, " (1)").0, None);
        let mut null = pointing(HEAP_FORM, 0, 3);
        assert_eq!(added(&mut null, " (1)").0, None);
    }

    /// Reading, ordering and moving a page of a thousand friends, all that a gathering costs more:
    /// `cargo test -p phoecord-loader -- --ignored --nocapture a_thousand_rows`
    #[test]
    #[ignore = "a measurement, not a check"]
    fn a_thousand_rows() {
        const WIDE: usize = 0xa8;
        const RUNS: u32 = 200;
        let at = FriendsPage {
            row_size: WIDE,
            ..at()
        };
        let mut rows = vec![0u64; 1_000 * WIDE / 8];
        for (n, row) in rows
            .as_chunks_mut::<{ WIDE / 8 }>()
            .0
            .iter_mut()
            .enumerate()
        {
            row[2] = 1_000 + n as u64;
            row[3] = (n as u64 * 7 % 5) << 8 | 1 << 16;
        }
        let out = [1_000, rows.as_mut_ptr() as usize, 1_000];
        let start = Instant::now();
        for _ in 0..RUNS {
            let (first, said) = read(&Here, out.as_ptr() as usize, &at).unwrap();
            let groups: Vec<u8> = said
                .iter()
                .map(|r| better_friend_list::group(r.status))
                .collect();
            // Its own order the first time, so every run moves all rows.
            let mut order = better_friend_list::order(&said, Sort::Status, &groups, &[])
                .unwrap_or_else(|| (0..said.len()).collect());
            order.reverse();
            // SAFETY: `rows`, a thousand rows of that size, each named once.
            unsafe { crate::hooks::quick_switcher::reorder(first as *mut u8, WIDE, &order) };
        }
        println!("a thousand rows: {:?}", start.elapsed() / RUNS);
    }

    #[test]
    fn the_settings_are_read() {
        let of = |text: &str| settings(&toml::from_str(text).unwrap());
        let on = "[plugins.better_friend_list]\nenabled = true\n";
        assert_eq!(
            of("[plugins.better_friend_list]\nsort = \"status\""),
            (Sort::Name, false),
            "off"
        );
        assert_eq!(of(on), (Sort::Name, true));
        assert_eq!(
            of(&format!("{on}sort = \"oldest\"\ntabCounts = false")),
            (Sort::Oldest, false)
        );
    }
}
