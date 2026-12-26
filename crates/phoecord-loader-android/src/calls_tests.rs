//! The calls against a Java VM of our own ([`crate::fake_vm`]). It checks every reference and
//! handle; what ART and Discord really do only a phone can show.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use phoecord_android_ui::{Control, Setting};

use super::*;
use crate::fake_vm::{FakeVm, Task};

#[path = "asks_tests.rs"]
mod asks;
#[path = "colors_tests.rs"]
mod colors;
#[path = "menu_tests.rs"]
mod menu;

const REQUEST: &[u8; HEADER] = b"request.........";
const METHOD: jmethodID = crate::fake_vm::INVOKE as jmethodID;

/// Plugins that do what a test tells them.
#[derive(Default)]
struct Script {
    answer: Mutex<Option<Vec<u8>>>,
    change: Mutex<Option<Vec<u8>>>,
    /// Queued by the next call that sees a frame, for the guest it is called for.
    queue: Mutex<Vec<Vec<u8>>>,
    events: Mutex<HashMap<i64, Vec<Vec<u8>>>>,
    timers: Mutex<Vec<(Instant, i64, Vec<u8>)>>,
    /// What goes on after it was held, by the next call that puts something away.
    ready: Mutex<Ready>,
    asks: Mutex<Vec<ToJava>>,
    panics: AtomicBool,
    closed: Mutex<Vec<i64>>,
    switched: Mutex<Vec<(String, bool)>>,
    set: Mutex<Vec<(String, String, Change)>>,
    paint: Mutex<Option<Paint>>,
    entries: Mutex<Vec<Offer>>,
    opened: Mutex<Vec<Opened>>,
    chosen: Mutex<Vec<Chosen>>,
    /// Queued when an entry is chosen.
    when_chosen: Mutex<Option<Vec<u8>>>,
    hidden: Mutex<Vec<Spot>>,
}

impl Script {
    fn seen(&self, guest: i64) {
        assert!(!self.panics.load(Ordering::Relaxed), "as the test wants");
        let queue = std::mem::take(&mut *lock(&self.queue));
        lock(&self.events).entry(guest).or_default().extend(queue);
    }
}

impl Plugins for Arc<Script> {
    fn wants(&self, header: &[u8]) -> bool {
        header == REQUEST
    }
    fn on_invoke(&self, guest: Option<i64>, _frame: &[u8]) -> Invoke {
        if let Some(guest) = guest {
            self.seen(guest);
        }
        match lock(&self.answer).take() {
            Some(event) => Invoke::Answer { event },
            None => Invoke::Pass,
        }
    }
    fn on_dispatch(&self, guest: i64, _batch: &[u8]) -> Option<Vec<u8>> {
        self.seen(guest);
        lock(&self.change).take()
    }
    fn take_events(&self, guest: i64) -> Vec<Vec<u8>> {
        lock(&self.events).remove(&guest).unwrap_or_default()
    }
    fn take_ready(&self, _guest: i64) -> Ready {
        std::mem::take(&mut *lock(&self.ready))
    }
    fn has_asks(&self, _guest: i64) -> bool {
        !lock(&self.asks).is_empty()
    }
    fn take_ask(&self, _guest: i64) -> Option<ToJava> {
        lock(&self.asks).pop()
    }
    fn ask_failed(&self, _guest: i64, id: u32, rusts: bool) {
        assert!(rusts);
        let event = format!("{id} failed").into_bytes();
        lock(&self.ready).events.push(event);
    }
    fn next_timer(&self) -> Option<Instant> {
        lock(&self.timers).iter().map(|t| t.0).min()
    }
    fn fire_timers(&self, now: Instant) -> Vec<i64> {
        let mut timers = lock(&self.timers);
        let due: Vec<_> = timers.extract_if(.., |t| t.0 <= now).collect();
        let mut events = lock(&self.events);
        for (_, guest, event) in &due {
            events.entry(*guest).or_default().push(event.clone());
        }
        due.into_iter().map(|t| t.1).collect()
    }
    fn closed(&self, guest: i64) {
        lock(&self.events).remove(&guest);
        lock(&self.closed).push(guest);
    }
    fn list(&self) -> Vec<Plugin> {
        let on = lock(&self.switched).last().is_none_or(|(_, on)| *on);
        let flag = Setting {
            key: "flag".into(),
            label: "Flag".into(),
            control: Control::Switch(!lock(&self.set).is_empty()),
        };
        vec![
            Plugin {
                id: "one".into(),
                name: "One".into(),
                description: "the first".into(),
                on,
                settings: Vec::new(),
            },
            Plugin {
                id: "two".into(),
                name: "Two".into(),
                description: "the second".into(),
                on: false,
                settings: vec![flag],
            },
        ]
    }
    fn hidden(&self) -> Vec<Spot> {
        lock(&self.hidden).clone()
    }
    fn change(&self, id: &str, key: &str, change: Change) -> Result<(), String> {
        lock(&self.set).push((id.into(), key.into(), change));
        Ok(())
    }
    fn has_entries(&self) -> bool {
        !lock(&self.entries).is_empty()
    }
    fn entries(&self, opened: Opened) -> Vec<Offer> {
        lock(&self.opened).push(opened);
        lock(&self.entries).clone()
    }
    fn chosen(&self, guest: i64, chosen: &Chosen) -> Result<(), String> {
        lock(&self.chosen).push(chosen.clone());
        lock(&self.queue).extend(lock(&self.when_chosen).take());
        self.seen(guest);
        Ok(())
    }
    fn switch(&self, id: &str, on: bool) -> Result<(), String> {
        lock(&self.switched).push((id.into(), on));
        Ok(())
    }
    fn paint(&self) -> Option<Paint> {
        *lock(&self.paint)
    }
}

struct Setup {
    vm: &'static FakeVm,
    calls: &'static Calls,
    script: Arc<Script>,
}

fn setup() -> Setup {
    let script = Arc::new(Script::default());
    Setup {
        script: script.clone(),
        ..setup_with(Box::new(script))
    }
}

/// With other plugins than those of the script.
fn setup_with(plugins: Box<dyn Plugins>) -> Setup {
    Setup {
        vm: FakeVm::new(),
        calls: Box::leak(Box::new(Calls::new(plugins, FakeVm::originals()))),
        script: Arc::default(),
    }
}

/// A batch as Java makes it.
fn batch(events: &[&[u8]]) -> Vec<u8> {
    with_events(&[], &events.iter().map(|e| e.to_vec()).collect::<Vec<_>>()).unwrap()
}

impl Setup {
    /// Java calls `nativeDispatch`.
    fn dispatch(&self, handle: i64, bytes: &[u8]) {
        let array = self.vm.array(bytes);
        // SAFETY: the fake's env, and a live array of it.
        unsafe {
            self.calls
                .dispatch(self.vm.env(), ptr::null_mut(), handle, array)
        };
        assert_eq!(self.vm.read(array), bytes, "Discord's array is not written");
        self.vm.delete_local(array);
    }

    /// Rust calls `GuestHost.invoke`; whether Java got the call.
    fn invoke(&self, host: jobject, frame: &[u8]) -> bool {
        let array = self.vm.array(frame);
        // SAFETY: the fake's env, a live host and one live array.
        let result = unsafe {
            let args = jvalue { l: array };
            self.calls.invoke(self.vm.env(), host, METHOD, &args)
        };
        self.vm.delete_local(array);
        if result.is_null() {
            return false;
        }
        self.vm.delete_local(result);
        true
    }

    /// A host that has called us during a turn of its own, so that its handle is known.
    fn known_host(&self, handle: i64) -> jobject {
        let host = self.vm.host();
        let (vm, calls) = (self.vm, self.calls);
        let address = host as usize;
        *vm.in_dispatch.lock().unwrap() = Some(Box::new(move |env, _, _| {
            let array = vm.array(b"any other call..");
            // SAFETY: the fake's env, a live host and one live array.
            unsafe {
                let args = jvalue { l: array };
                let result = calls.invoke(env, address as jobject, METHOD, &args);
                vm.delete_local(result);
            }
            vm.delete_local(array);
        }));
        self.dispatch(handle, &batch(&[b"start"]));
        *vm.in_dispatch.lock().unwrap() = None;
        vm.dispatched();
        host
    }

    /// The host's own thread works through its queue.
    fn run(&self, host: jobject, handle: i64) {
        while let Some(task) = self.vm.task(host) {
            match task {
                Task::Batch(bytes) => self.dispatch(handle, &bytes),
                Task::Turn => self.dispatch(handle, &[]),
            }
        }
    }

    fn destroy(&self, handle: i64) {
        // SAFETY: the fake's env.
        unsafe {
            self.calls.destroy(self.vm.env(), ptr::null_mut(), handle);
        }
    }

    fn timer(&self, guest: i64, event: &[u8]) {
        lock(&self.script.timers).push((Instant::now(), guest, event.to_vec()));
    }

    /// One round of the timer thread, on this one.
    fn fire(&self) {
        self.calls.plugins(|_| ());
        // SAFETY: the fake's env.
        unsafe { self.calls.next_timer(self.vm.env()) };
    }
}

#[test]
fn what_was_held_is_not_lost_without_memory_or_a_turn() {
    let s = setup();
    let host = s.known_host(1);
    let ready = |events: &[&[u8]]| {
        lock(&s.script.ready).events = events.iter().map(|e| e.to_vec()).collect();
    };
    let came = batch(&[b"message"]);
    ready(&[b"page", b"behind"]);
    s.dispatch(1, &came);
    assert_eq!(s.vm.dispatched(), [(1, came.clone())]);
    assert_eq!(s.vm.tasks(host), 1, "one turn for both");
    s.vm.no_memory.store(true, Ordering::Relaxed);
    s.run(host, 1);
    s.vm.no_memory.store(false, Ordering::Relaxed);
    assert_eq!(s.vm.dispatched(), [(1, Vec::new())]);
    // Discord's next batch takes them along, in their order and in front.
    s.dispatch(1, &came);
    let page = [batch(&[b"page"]), batch(&[b"behind"])];
    let [page, behind] = page.map(|b| (1, b));
    assert_eq!(s.vm.dispatched(), [page.clone(), behind, (1, came.clone())]);

    // No turn is to be had.
    s.vm.refuse_turns.store(true, Ordering::Relaxed);
    ready(&[b"page"]);
    s.dispatch(1, &came);
    s.vm.refuse_turns.store(false, Ordering::Relaxed);
    s.vm.dispatched();
    s.dispatch(1, &came);
    assert_eq!(s.vm.dispatched(), [page, (1, came)]);
    assert!(!s.vm.caught());
    assert_eq!(s.vm.references(), (1, 1));
}

#[test]
fn a_held_request_goes_to_java_or_rust_hears_that_it_failed() {
    let s = setup();
    let host = s.known_host(1);
    s.vm.received();
    let release = || {
        *lock(&s.script.ready) = Ready {
            events: Vec::new(),
            requests: true,
        };
        lock(&s.script.asks).push(ToJava {
            id: 7,
            frame: REQUEST.to_vec(),
            rusts: true,
        });
        s.timer(1, b"event");
        s.fire();
        assert_eq!(s.vm.tasks(host), 1);
    };
    release();
    s.run(host, 1);
    assert_eq!(s.vm.received(), [REQUEST.to_vec()]);
    assert_eq!(s.vm.dispatched(), [(1, batch(&[b"event"]))]);

    s.vm.refuse_calls.store(true, Ordering::Relaxed);
    release();
    s.run(host, 1);
    s.vm.refuse_calls.store(false, Ordering::Relaxed);
    let got = s.vm.dispatched();
    assert_eq!(got, [(1, batch(&[b"event"])), (1, batch(&[b"7 failed"]))]);
    assert!(!s.vm.caught());
    assert_eq!(s.vm.references(), (1, 1));
}

#[test]
fn a_batch_goes_on_as_it_came_or_as_a_new_array() {
    let s = setup();
    let host = s.known_host(1);
    let came = batch(&[b"message"]);
    s.dispatch(1, &came);
    assert_eq!(s.vm.dispatched(), [(1, came.clone())]);

    let changed = batch(&[b"changed", b"added"]);
    *lock(&s.script.change) = Some(changed.clone());
    s.dispatch(1, &came);
    assert_eq!(s.vm.dispatched(), [(1, changed.clone())]);

    // No memory for the new one, and a plugin that panics: as it came.
    *lock(&s.script.change) = Some(changed);
    s.vm.no_memory.store(true, Ordering::Relaxed);
    let array = s.vm.array(&came);
    // SAFETY: the fake's env, and a live array of it.
    unsafe {
        s.calls.dispatch(s.vm.env(), ptr::null_mut(), 1, array);
    }
    s.vm.delete_local(array);
    s.vm.no_memory.store(false, Ordering::Relaxed);
    s.script.panics.store(true, Ordering::Relaxed);
    s.dispatch(1, &came);
    assert_eq!(s.vm.dispatched(), [(1, came.clone()), (1, came)]);
    assert!(!s.vm.caught());
    assert_eq!(s.vm.tasks(host), 0);
    assert_eq!(s.vm.references(), (1, 1), "the test's host, and ours");
}

#[test]
fn an_answer_and_the_events_around_it_keep_their_order() {
    let s = setup();
    let host = s.known_host(1);
    *lock(&s.script.queue) = vec![b"one".to_vec(), b"two".to_vec()];
    assert!(s.invoke(host, REQUEST));
    *lock(&s.script.answer) = Some(b"answer".to_vec());
    assert!(!s.invoke(host, REQUEST), "held back");
    *lock(&s.script.queue) = vec![b"three".to_vec()];
    assert!(s.invoke(host, REQUEST));
    assert!(s.vm.dispatched().is_empty(), "nothing from inside a call");

    assert_eq!(
        s.vm.tasks(host),
        2,
        "one turn for the events, one for the answer"
    );
    s.run(host, 1);
    let expected = [
        batch(&[b"one", b"two"]),
        batch(&[b"answer"]),
        batch(&[b"three"]),
        Vec::new(),
    ];
    assert_eq!(s.vm.dispatched(), expected.map(|b| (1, b)));
    assert_eq!(s.vm.references(), (1, 1));
}

#[test]
fn what_waits_goes_before_a_batch_the_plugins_saw_later() {
    let s = setup();
    let host = s.known_host(1);
    let came = batch(&[b"message"]);
    s.vm.enqueue(host, &came);
    s.timer(1, b"timer");
    s.fire();
    assert_eq!(s.vm.tasks(host), 2);
    *lock(&s.script.queue) = vec![b"later".to_vec()];
    s.run(host, 1);
    let expected = [
        batch(&[b"timer"]),
        came,
        // The turn asked for the timer's event finds the one the batch has caused.
        batch(&[b"later"]),
        Vec::new(),
    ];
    assert_eq!(s.vm.dispatched(), expected.map(|b| (1, b)));
    assert_eq!(s.vm.references(), (1, 1));
}

#[test]
fn a_refused_turn_lets_the_request_pass_and_drops_events() {
    let s = setup();
    let host = s.known_host(1);
    s.vm.refuse_turns.store(true, Ordering::Relaxed);
    *lock(&s.script.queue) = vec![b"lost".to_vec()];
    *lock(&s.script.answer) = Some(b"answer".to_vec());
    assert!(s.invoke(host, REQUEST), "goes to Java");
    s.vm.refuse_turns.store(false, Ordering::Relaxed);
    s.vm.no_memory.store(true, Ordering::Relaxed);
    *lock(&s.script.answer) = Some(b"answer".to_vec());
    assert!(s.invoke(host, REQUEST), "no array for the answer");
    s.vm.no_memory.store(false, Ordering::Relaxed);
    assert!(!s.vm.caught());
    s.dispatch(1, &[]);
    assert_eq!(s.vm.dispatched(), [(1, Vec::new())], "Discord's own turn");
    assert_eq!(s.vm.references(), (1, 1));
}

#[test]
fn a_destroyed_guest_leaves_nothing_and_its_number_starts_anew() {
    let s = setup();
    let host = s.known_host(1);
    *lock(&s.script.answer) = Some(b"answer".to_vec());
    *lock(&s.script.queue) = vec![b"event".to_vec()];
    assert!(!s.invoke(host, REQUEST));
    s.destroy(1);
    assert_eq!(*lock(&s.script.closed), [1]);
    assert_eq!(s.vm.destroyed(), [1]);
    assert_eq!(s.vm.references(), (1, 0), "only the test's host");

    // A timer of the guest that is gone: no turn, and no reference to its host.
    s.timer(1, b"late");
    let tasks = s.vm.tasks(host);
    s.fire();
    assert_eq!(s.vm.tasks(host), tasks);
    assert_eq!(s.vm.references(), (1, 0));
}

#[test]
fn a_host_that_was_collected_is_not_used() {
    let s = setup();
    let host = s.known_host(1);
    s.vm.collect(host);
    s.timer(1, b"event");
    s.fire();
    s.destroy(1);
    assert!(s.vm.dispatched().is_empty());
    assert_eq!(s.vm.references(), (0, 0));
}

#[test]
fn a_failed_or_destroyed_guest_gets_no_further_batch() {
    let s = setup();
    let (vm, calls) = (s.vm, s.calls);
    s.known_host(1);
    s.timer(1, b"event");
    s.fire();
    *vm.in_dispatch.lock().unwrap() = Some(Box::new(move |_, _, _| vm.throw()));
    let array = vm.array(&batch(&[b"message"]));
    // SAFETY: the fake's env, and a live array of it.
    unsafe { calls.dispatch(vm.env(), ptr::null_mut(), 1, array) };
    assert!(vm.caught(), "the exception is Java's to handle");
    assert_eq!(vm.dispatched(), [(1, batch(&[b"event"]))]);

    s.timer(1, b"event");
    s.fire();
    *vm.in_dispatch.lock().unwrap() = Some(Box::new(move |env, handle, _| {
        // SAFETY: the fake's env.
        unsafe { calls.destroy(env, ptr::null_mut(), handle) };
    }));
    s.dispatch(1, &batch(&[b"message"]));
    assert_eq!(vm.dispatched(), [(1, batch(&[b"event"]))]);
    vm.delete_local(array);
    assert_eq!(vm.references(), (1, 0));
}

#[test]
fn no_lock_of_ours_is_held_while_java_or_rust_runs() {
    static CALLS: Mutex<Option<&'static Calls>> = Mutex::new(None);
    let s = setup();
    *lock(&CALLS) = Some(s.calls);
    *s.vm.outside.lock().unwrap() = Some(|| {
        let calls = lock(&CALLS).unwrap();
        assert!(calls.order.try_lock().is_ok());
        assert!(calls.guests.try_lock().is_ok());
        assert!(calls.counts.try_lock().is_ok());
        assert!(calls.screens.try_lock().is_ok());
        assert!(calls.menus.try_lock().is_ok());
    });
    let host = s.known_host(1);
    let entry = s.settings(host);
    s.dispatch(1, &batch(&[&drawing::press(entry)]));
    *lock(&s.script.queue) = vec![b"event".to_vec()];
    *lock(&s.script.answer) = Some(b"answer".to_vec());
    assert!(!s.invoke(host, REQUEST));
    *lock(&s.script.queue) = vec![b"event".to_vec()];
    s.dispatch(1, &batch(&[b"message"]));
    s.timer(1, b"event");
    s.fire();
    s.run(host, 1);
    s.destroy(1);
}

/// Guests come and go on two threads, each with a number that is used again for the next, while
/// the timer thread sends them events. The fake ends the run at the first bad reference or handle.
#[test]
fn timers_and_guests_that_go_away_do_not_meet() {
    let s = setup();
    let env = s.vm.env() as usize;
    let calls = s.calls;
    // SAFETY: the fake's env serves every thread.
    std::thread::spawn(move || unsafe { calls.run_timers(env as *mut JNIEnv) });
    std::thread::scope(|scope| {
        for thread in 0..2 {
            let s = &s;
            scope.spawn(move || {
                for round in 0..200 {
                    let handle = 1 + thread + 2 * round;
                    let host = s.vm.host();
                    // Known as a real one is, by a call during its turn.
                    lock(&s.calls.guests).pair(handle, {
                        // SAFETY: the fake's env and a live host.
                        unsafe { jni!(s.vm.env(), NewWeakGlobalRef, host) as usize }
                    });
                    for _ in 0..3 {
                        s.timer(handle, b"event");
                        s.dispatch(handle, &batch(&[b"message"]));
                        s.run(host, handle);
                    }
                    s.destroy(handle);
                }
            });
        }
    });
    // Rounds still under way end; then every reference but the tests' own hosts is gone.
    let end = Instant::now() + Duration::from_secs(20);
    while s.vm.references() != (400, 0) || !lock(&s.script.timers).is_empty() {
        assert!(Instant::now() < end, "left: {:?}", s.vm.references());
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Drawing operations as Rust writes them, with just what the settings page has to see.
mod drawing {
    use super::*;

    pub const LOGOUT: &str = "settings.row.logout";

    pub fn key(name: &str) -> u16 {
        Screens::wanted_names().position(|n| n == name).unwrap() as u16
    }

    pub fn create(id: i32, kind: &str, text: Option<(&str, &str)>) -> Vec<u8> {
        let mut out = [
            &[1][..],
            &id.to_le_bytes(),
            &(kind.len() as u16).to_le_bytes(),
        ]
        .concat();
        out.extend(kind.as_bytes());
        out.extend(u16::from(text.is_some()).to_le_bytes());
        if let Some((name, text)) = text {
            out.extend(key(name).to_le_bytes());
            out.push(6);
            out.extend((text.len() as u32).to_le_bytes());
            out.extend(text.as_bytes());
        }
        out
    }

    pub fn children(id: i32, ids: &[i32]) -> Vec<u8> {
        let mut out = [
            &[3][..],
            &id.to_le_bytes(),
            &(ids.len() as u32).to_le_bytes(),
        ]
        .concat();
        out.extend(ids.iter().flat_map(|id| id.to_le_bytes()));
        out
    }

    /// Settings, alone on a navigator.
    pub fn settings() -> Vec<u8> {
        let mut out = vec![1];
        out.extend(create(9, "navigator", None));
        for id in [5, 6, 7] {
            out.extend(create(id, "view", None));
        }
        out.extend(create(8, "view", Some(("accessibilityId", LOGOUT))));
        for (parent, child) in [(7, 8), (6, 7), (5, 6), (9, 5)] {
            out.extend(children(parent, &[child]));
        }
        out
    }

    /// The number of the view with the accessibility id `name` in `batch`.
    pub fn named(batch: &[u8], name: &str) -> i32 {
        // Its operation starts with a 1, the number and the length and name of its kind.
        let at = batch.windows(name.len()).position(|w| w == name.as_bytes());
        let before = &batch[..at.unwrap()];
        let kind = [&[4, 0][..], b"view"].concat();
        let start = before.windows(6).rposition(|w| w == kind).unwrap();
        i32::from_le_bytes(before[start - 4..start].try_into().unwrap())
    }

    pub fn press(view: i32) -> Vec<u8> {
        let head = [0, 0, 0, 0, 1, 1];
        [&head[..], &view.to_le_bytes(), &key("press").to_le_bytes()].concat()
    }
}

impl Setup {
    /// Discord's Settings are drawn, with our row in them; the row's number.
    fn settings(&self, host: jobject) -> i32 {
        let names: Vec<String> = Screens::wanted_names().map(String::from).collect();
        self.calls.show_page(&names).unwrap();
        self.vm.received();
        assert!(self.invoke(host, &[&DRAWING, &drawing::settings()[..]].concat()));
        let got = self.vm.received().remove(0);
        assert!(got.starts_with(&DRAWING));
        drawing::named(&got, "phoecord.entry")
    }
}

#[test]
fn the_settings_page_is_drawn_after_the_dispatch_that_asked_for_it() {
    let s = setup();
    let host = s.known_host(1);
    let entry = s.settings(host);

    // Discord's own event goes on without ours.
    s.dispatch(1, &batch(&[b"theirs", &drawing::press(entry)]));
    assert_eq!(s.vm.dispatched(), [(1, batch(&[b"theirs"]))]);
    let page = s.vm.received();
    assert_eq!(page.len(), 1);
    let row = drawing::named(&page[0], "phoecord.one");

    s.dispatch(1, &batch(&[&drawing::press(row)]));
    assert_eq!(*lock(&s.script.switched), [("one".to_string(), false)]);
    assert!(s.vm.dispatched().is_empty(), "nothing in it for Rust");
    assert_eq!(s.vm.received().len(), 1, "the switch moves");

    // The page of a plugin, and a setting on it.
    let open = drawing::named(&page[0], "phoecord.options.two");
    s.dispatch(1, &batch(&[&drawing::press(open)]));
    let page = s.vm.received();
    let flag = drawing::named(&page[0], "phoecord.two.flag");
    s.dispatch(1, &batch(&[&drawing::press(flag)]));
    let set = ("two".to_string(), "flag".to_string(), Change::Switch(true));
    assert_eq!(*lock(&s.script.set), [set]);
    assert_eq!(s.vm.received().len(), 1, "its switch moves");
    assert!(s.vm.dispatched().is_empty());
    assert_eq!(s.vm.references(), (1, 1));
}

#[test]
fn a_row_is_hidden_beside_ours_until_java_has_no_memory() {
    let s = setup();
    let host = s.known_host(1);
    let spot = Spot {
        id: "Shop",
        in_settings: true,
    };
    lock(&s.script.hidden).push(spot);
    let names: Vec<String> = Screens::wanted_names().map(String::from).collect();
    s.calls.show_page(&names).unwrap();
    s.vm.received();
    let draw = |s: &Setup| {
        // One more row, in the group of the last one.
        let shop = drawing::create(20, "view", Some(("accessibilityId", "Shop")));
        let both = drawing::children(7, &[20, 8]);
        s.invoke(
            host,
            &[&DRAWING, &drawing::settings()[..], &shop, &both].concat(),
        );
        s.vm.received().remove(0)
    };
    let has = |batch: &[u8], part: &[u8]| batch.windows(part.len()).any(|w| w == part);
    let (all, less) = (drawing::children(7, &[20, 8]), drawing::children(7, &[8]));
    let drawn = draw(&s);
    drawing::named(&drawn, "phoecord.entry");
    assert!(drawn.ends_with(&less) && !has(&drawn, &all));
    // Java gets Discord's own batch now, and ours would not fit it any more.
    s.vm.no_memory.store(true, Ordering::Relaxed);
    assert!(draw(&s).ends_with(&all));
    s.vm.no_memory.store(false, Ordering::Relaxed);
    assert!(draw(&s).ends_with(&all));
    assert_eq!(s.vm.references(), (1, 1));
}

/// Only who changed a batch that Java did not get gives up.
#[test]
fn a_lost_batch_is_told_to_those_who_changed_it() {
    let s = setup();
    let host = s.known_host(1);
    lock(&s.script.hidden).push(Spot {
        id: "gift",
        in_settings: false,
    });
    let names: Vec<String> = Screens::wanted_names().map(String::from).collect();
    s.calls.show_page(&names).unwrap();
    let gift = drawing::create(20, "view", Some(("accessibilityId", "gift")));
    let batch = [&[1][..], &gift, &drawing::children(7, &[20])].concat();
    s.vm.no_memory.store(true, Ordering::Relaxed);
    assert!(s.invoke(host, &[&DRAWING, &batch[..]].concat()));
    s.vm.no_memory.store(false, Ordering::Relaxed);
    s.vm.received();
    // Hiding has given up, the settings page has not.
    assert!(s.invoke(host, &[&DRAWING, &batch[..]].concat()));
    assert!(s.vm.received()[0].ends_with(&batch));
    let entry = s.settings(host);
    let press = with_events(&[], &[drawing::press(entry)]).unwrap();
    s.dispatch(1, &press);
    assert_eq!(s.vm.received().len(), 1, "the page opens");
}

/// ClientTheme gets what is left of a batch, and Java gets both changes.
#[test]
fn what_hiding_left_is_painted() {
    let sent = |paint: Option<Paint>| {
        let s = setup();
        let host = s.known_host(1);
        lock(&s.script.hidden).push(Spot {
            id: "gift",
            in_settings: false,
        });
        *lock(&s.script.paint) = paint;
        let names: Vec<String> = Screens::wanted_names().map(String::from).collect();
        s.calls.show_page(&names).unwrap();
        s.vm.received();
        // An update with a background in Discord's dark grey.
        let grey = [
            &[2, 21, 0, 0, 0, 1, 0][..],
            &drawing::key("background").to_le_bytes(),
            &[3],
            &0xff24_2429_u32.to_le_bytes(),
        ];
        let made = [20, 21].map(|id| {
            let name = if id == 20 { "gift" } else { "other" };
            drawing::create(id, "view", Some(("accessibilityId", name)))
        });
        let list = drawing::children(7, &[20, 21]);
        let batch = [&made.concat()[..], &grey.concat(), &list].concat();
        s.invoke(host, &[&DRAWING, &[1][..], &batch].concat());
        (s.vm.received().remove(0), grey.concat())
    };
    let less = drawing::children(7, &[21]);
    let (plain, grey) = sent(None);
    assert!(plain.ends_with(&[&grey[..], &less].concat()));
    let (painted, _) = sent(Paint::parse("midnight"));
    assert!(painted.ends_with(&less) && painted.len() == plain.len());
    assert!(!painted.windows(grey.len()).any(|w| w == grey));
}

#[test]
fn drawing_through_apply_ops_is_seen_too() {
    let s = setup();
    let host = s.known_host(1);
    let names: Vec<String> = Screens::wanted_names().map(String::from).collect();
    s.calls.show_page(&names).unwrap();
    let apply = |batch: &[u8]| {
        // Only the first bytes of the array are the batch.
        let array = s.vm.array(&[batch, b"rest"].concat());
        let args = [
            jvalue { l: array },
            jvalue {
                i: batch.len() as i32,
            },
        ];
        // SAFETY: the fake's env, a live host, one live array and its length.
        unsafe {
            let method = 0x20 as jmethodID;
            s.calls.apply_ops(s.vm.env(), host, method, args.as_ptr());
        }
        s.vm.delete_local(array);
        s.vm.received().remove(0)
    };
    s.vm.received();
    let any = [&[1][..], &drawing::create(1, "view", None)].concat();
    assert_eq!(apply(&any), any);
    let changed = apply(&drawing::settings());
    drawing::named(&changed, "phoecord.entry");
    assert_eq!(s.vm.references(), (1, 1));
}

#[test]
fn nothing_is_drawn_inside_a_call_or_on_the_main_thread() {
    let s = setup();
    let host = s.known_host(1);
    let entry = s.settings(host);
    let press = batch(&[&drawing::press(entry)]);

    // Java dispatches while Rust is calling it.
    calling(|| s.dispatch(1, &press));
    assert!(s.vm.received().is_empty());
    assert_eq!(s.vm.tasks(host), 1, "a turn is asked for");
    s.run(host, 1);
    assert_eq!(s.vm.received().len(), 1);

    let s = setup();
    let host = s.known_host(1);
    let entry = s.settings(host);
    crate::fake_vm::ON_MAIN.set(true);
    s.dispatch(1, &batch(&[&drawing::press(entry)]));
    crate::fake_vm::ON_MAIN.set(false);
    assert!(s.vm.received().is_empty());
    s.dispatch(1, &batch(&[&drawing::press(entry)]));
    assert!(s.vm.received().is_empty(), "given up");
}

#[test]
fn a_drawing_java_refuses_is_the_last() {
    let s = setup();
    let host = s.known_host(1);
    let entry = s.settings(host);
    let press = batch(&[&drawing::press(entry)]);
    s.vm.refuse_calls.store(true, Ordering::Relaxed);
    s.dispatch(1, &press);
    s.vm.refuse_calls.store(false, Ordering::Relaxed);
    assert!(!s.vm.caught());
    assert_eq!(s.vm.received().len(), 1);
    s.dispatch(1, &press);
    assert!(s.vm.received().is_empty());
    assert!(s.vm.dispatched().is_empty(), "still not Rust's to see");
    assert_eq!(s.vm.references(), (1, 1));
}

/// The recorder of 5.4.3 sees drawing and events both ways, and nothing is different for it.
#[test]
fn the_recorder_changes_nothing_that_passes() {
    let passes = |record: bool| {
        let s = setup();
        let host = s.known_host(1);
        if record {
            let names: Vec<String> = Screens::wanted_names().map(String::from).collect();
            s.calls.watch.start(&names);
        }
        let entry = s.settings(host);
        s.dispatch(1, &batch(&[b"theirs", &drawing::press(entry)]));
        s.dispatch(1, &batch(&[&drawing::press(8)]));
        let more = [&[1][..], &drawing::create(30, "view", None)].concat();
        assert!(s.invoke(host, &[&DRAWING, &more[..]].concat()));
        assert!(s.invoke(host, &[&DRAWING, &[1, 99][..]].concat()));
        s.destroy(1);
        (s.vm.received(), s.vm.dispatched())
    };
    assert_eq!(passes(true), passes(false));
}

#[test]
fn a_recorder_that_panics_leaves_the_drawing_alone() {
    let s = setup();
    let host = s.known_host(1);
    s.calls.watch.start(&["press".into()]);
    s.calls.watch.see(|_| panic!("as the test wants"));
    let entry = s.settings(host);
    s.dispatch(1, &batch(&[&drawing::press(entry)]));
    assert_eq!(s.vm.received().len(), 1, "the page still opens");
}
