//! What our functions on the bridge do with each call between Phoenix's Rust and its Java, and
//! the thread behind the plugins' timers. `hooks.rs` puts them in place.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! **How something of ours reaches Rust.** Rust takes events only on the thread its app runs on,
//! and not from inside a call it is making, so answers and plugin events wait in [`Guests`] and
//! `GuestHost.turnFailed()` is called: it does nothing but put a task into the queue that also
//! carries Discord's own events. That task runs on the right thread and calls `nativeDispatch`
//! with an empty array, which we exchange for what waits.
//!
//! **Requests.** One is held back only after all that can fail has succeeded (the array for the
//! answer is made, its receiver is known, the task is queued); otherwise the call goes on to Java
//! as if we were not here. Plugin events have no such guarantee: without a receiver, a turn or
//! memory they are dropped.
//!
//! **Order.** Plugins run one at a time, and what they queue is put away before the next one runs
//! ([`Calls::plugins`]), so what waits is in the order they said it. A batch of Discord's that
//! arrives while something waits was seen by the plugins after that, so Rust gets what waits
//! first: a message drawn again must not undo the deletion that came behind it.
//!
//! **The settings page** (5.4.1, `phoecord-android-ui`). Drawing operations come through `invoke`
//! behind four zero bytes, and through `applyOps`. Ours are sent at the end of a `nativeDispatch`,
//! when Discord's has returned: that is the thread Rust itself draws on, so ours cannot cross
//! with its own, and Rust is not in the middle of a call. Never on the main thread, where Rust
//! may be waited for.
//!
//! **Entries in the menu of a message** (5.4.3, `phoecord_android_ui::Menus`). They are put into
//! Rust's own batch, so nothing has to be sent. A press is told to its plugin when Discord's
//! `nativeDispatch`, which closes the menu, has returned.
//!
//! **Requests of plugins** (`Host::rest`, 5.4.2, `phoecord_android_bridge::Asks`). The plugins
//! that ask Discord something run their timers on a thread of their own ([`Calls::run_asking`]),
//! without [`Calls::order`]: they wait there for the answer, which arrives on Discord's thread.
//! A request goes to Java where drawing does, at the end of a `nativeDispatch`. Its answer is
//! taken out of its batch first of all, before a lock is needed that a plugin may be under.
//!
//! **Held requests and pages** (5.4.2, `phoecord_android_bridge::Bridge::run_held`). Where a
//! plugin has to ask Discord inside a request or an answer, that is held and the plugins run on it
//! on `phoecord-asks`. A held request goes to Java where plugins' own do, a held page or an answer
//! to Rust like events, but it is never dropped: without a turn or memory it waits for the next.
//!
//! **A guest that goes away.** We never call a native with a handle of our own: the only handles
//! Discord's functions get are the ones Java has just passed. A `GuestHost` is kept as a weak
//! reference, which is made strong while the list is locked, and freed only after it was taken
//! out of the list under the same lock. `turnFailed` on a host whose guest is destroyed is
//! Discord's own case: its queue is closed, or its task finds no guest.

use std::cell::Cell;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use anyhow::{Context as _, bail};
use jni_sys::{JNIEnv, jbyteArray, jclass, jlong, jmethodID, jobject, jvalue};
use phoecord_android_bridge::{Bridge, Due, Invoke, Ready, ToJava, waits_here, with_events};
use phoecord_android_ui::{
    Change, Chosen, Job, Menus, Offer, Opened, Paint, Plugin, Rest, Screens, Spot,
};

use crate::alarm::Alarm;
use crate::colors::{self, Painter};
use crate::counts::{self, Counts};
use crate::engine;
use crate::entries;
use crate::env::{self, clear_exception, jni};
use crate::guests::{Guests, Left, Waiting};
use crate::hide::{self, Hiding};
use crate::log;
use crate::options;
use crate::watch::Watch;

/// The frame header, enough to tell whether the bridge wants the rest.
const HEADER: usize = 16;
/// What stands in front of drawing operations in the frame of `invoke`.
const DRAWING: [u8; 4] = [0; 4];

pub type CallObject =
    unsafe extern "system" fn(*mut JNIEnv, jobject, jmethodID, *const jvalue) -> jobject;
pub type CallVoid = unsafe extern "system" fn(*mut JNIEnv, jobject, jmethodID, *const jvalue);
/// `jboolean` as the byte it is: the value is only passed on.
pub type Dispatch = unsafe extern "system" fn(*mut JNIEnv, jclass, jlong, jbyteArray) -> u8;
pub type Destroy = unsafe extern "system" fn(*mut JNIEnv, jclass, jlong);

/// What is asked of [`Bridge`], so that the tests can put plugins of their own behind the calls.
pub trait Plugins: Send + Sync {
    fn wants(&self, header: &[u8]) -> bool;
    fn on_invoke(&self, guest: Option<i64>, frame: &[u8]) -> Invoke;
    /// The forms of message searches not told yet ([`Bridge::take_searches`]).
    fn take_searches(&self) -> Vec<String> {
        Vec::new()
    }
    fn on_dispatch(&self, guest: i64, batch: &[u8]) -> Option<Vec<u8>>;
    fn take_events(&self, guest: i64) -> Vec<Vec<u8>>;
    fn next_timer(&self) -> Option<Instant>;
    fn fire_timers(&self, now: Instant) -> Vec<i64>;
    fn closed(&self, guest: i64);
    /// See [`Bridge::take_answers`] and the methods after it there. By default nobody asks.
    fn take_answers(&self, _guest: i64, _batch: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn has_asks(&self, _guest: i64) -> bool {
        false
    }
    fn take_ask(&self, _guest: i64) -> Option<ToJava> {
        None
    }
    fn ask_failed(&self, _guest: i64, _id: u32, _rusts: bool) {}
    fn next_asking(&self) -> Option<Instant> {
        None
    }
    fn take_asking(&self, _now: Instant) -> Vec<Due> {
        Vec::new()
    }
    fn fire_asking(&self, _timer: Due) -> Vec<i64> {
        Vec::new()
    }
    /// See [`Bridge::may_hold`] and the methods of its module. By default nothing is held.
    fn may_hold(&self) {}
    fn run_held(&self) -> Option<i64> {
        None
    }
    fn take_ready(&self, _guest: i64) -> Ready {
        Ready::default()
    }
    fn holds(&self) -> u64 {
        0
    }
    fn unhold(&self, _guest: i64, _from: u64) {}
    fn take_late(&self) -> usize {
        0
    }
    /// The plugins a user can switch.
    fn list(&self) -> Vec<Plugin>;
    fn switch(&self, id: &str, on: bool) -> Result<(), String>;
    /// Changes a setting of the plugin `id`.
    fn change(&self, id: &str, key: &str, change: Change) -> Result<(), String>;
    /// The colours of ClientTheme, if it is on.
    fn paint(&self) -> Option<Paint> {
        None
    }
    /// Whether some plugin has entries for the menu of a message. By default none has.
    fn has_entries(&self) -> bool {
        false
    }
    /// Those for this message. Asked while Discord draws: it must not wait.
    fn entries(&self, _opened: Opened) -> Vec<Offer> {
        Vec::new()
    }
    fn chosen(&self, _guest: i64, _chosen: &Chosen) -> Result<(), String> {
        Ok(())
    }
    /// The views of Discord's to leave out (5.4.3). Asked at every drawing.
    fn hidden(&self) -> Vec<Spot> {
        Vec::new()
    }
}

impl Plugins for Bridge {
    fn wants(&self, header: &[u8]) -> bool {
        Bridge::wants(self, header)
    }
    fn on_invoke(&self, guest: Option<i64>, frame: &[u8]) -> Invoke {
        Bridge::on_invoke(self, guest, frame)
    }
    fn take_searches(&self) -> Vec<String> {
        Bridge::take_searches(self)
    }
    fn on_dispatch(&self, guest: i64, batch: &[u8]) -> Option<Vec<u8>> {
        Bridge::on_dispatch(self, guest, batch)
    }
    fn take_events(&self, guest: i64) -> Vec<Vec<u8>> {
        Bridge::take_events(self, guest)
    }
    fn next_timer(&self) -> Option<Instant> {
        Bridge::next_timer(self)
    }
    fn fire_timers(&self, now: Instant) -> Vec<i64> {
        Bridge::fire_timers(self, now)
    }
    fn closed(&self, guest: i64) {
        Bridge::closed(self, guest);
    }
    fn take_answers(&self, guest: i64, batch: &[u8]) -> Option<Vec<u8>> {
        Bridge::take_answers(self, guest, batch)
    }
    fn has_asks(&self, guest: i64) -> bool {
        Bridge::has_asks(self, guest)
    }
    fn take_ask(&self, guest: i64) -> Option<ToJava> {
        Bridge::take_ask(self, guest)
    }
    fn ask_failed(&self, guest: i64, id: u32, rusts: bool) {
        Bridge::ask_failed(self, guest, id, rusts);
    }
    fn may_hold(&self) {
        Bridge::may_hold(self);
    }
    fn run_held(&self) -> Option<i64> {
        Bridge::run_held(self)
    }
    fn take_ready(&self, guest: i64) -> Ready {
        Bridge::take_ready(self, guest)
    }
    fn holds(&self) -> u64 {
        Bridge::holds(self)
    }
    fn unhold(&self, guest: i64, from: u64) {
        Bridge::unhold(self, guest, from);
    }
    fn take_late(&self) -> usize {
        Bridge::take_late(self)
    }
    fn next_asking(&self) -> Option<Instant> {
        Bridge::next_asking(self)
    }
    fn take_asking(&self, now: Instant) -> Vec<Due> {
        Bridge::take_asking(self, now)
    }
    fn fire_asking(&self, timer: Due) -> Vec<i64> {
        Bridge::fire_asking(self, timer)
    }
    fn list(&self) -> Vec<Plugin> {
        let config = self.engine().cfg();
        let shown = engine::shown().iter();
        shown
            .map(|p| Plugin {
                id: p.id.clone(),
                name: p.name.clone(),
                description: p.description.clone(),
                on: config.is_enabled(&p.id),
                settings: options::of(self.engine(), &p.id),
            })
            .collect()
    }
    fn switch(&self, id: &str, on: bool) -> Result<(), String> {
        Bridge::switch(self, id, on)
    }
    fn change(&self, id: &str, key: &str, change: Change) -> Result<(), String> {
        let value = options::changed(&self.engine().cfg(), id, key, change);
        Bridge::set(self, id, key, &value.ok_or("no such setting")?)
    }
    fn paint(&self) -> Option<Paint> {
        colors::paint(&self.engine().cfg())
    }
    fn has_entries(&self) -> bool {
        entries::any(self.engine())
    }
    fn entries(&self, opened: Opened) -> Vec<Offer> {
        entries::of(self.engine(), opened)
    }
    fn chosen(&self, guest: i64, chosen: &Chosen) -> Result<(), String> {
        let Chosen { offer, message } = chosen;
        self.menu_action(guest, &offer.plugin, &offer.entry, offer.channel, *message)
    }
    fn hidden(&self) -> Vec<Spot> {
        hide::wanted(&self.engine().cfg())
    }
}

/// The functions of Discord and ART that ours stand in front of, and two methods of `GuestHost`.
pub struct Originals {
    pub call_object: CallObject,
    pub call_void: CallVoid,
    pub dispatch: Dispatch,
    pub destroy: Destroy,
    pub turn_failed: usize,
    pub invoke: usize,
    /// Whether this is the app's main thread.
    pub on_main: fn() -> bool,
}

pub struct Calls {
    pub originals: Originals,
    plugins: Box<dyn Plugins>,
    /// Held while plugins run and what they queued is put away, but for the timers of plugins that
    /// wait for Discord. No JNI function is called with it.
    order: Mutex<()>,
    /// Hosts as weak global references, answers as global references to a `byte[]` with a whole
    /// batch. JNI functions that run no Java are called with it, Java and Discord's Rust never.
    guests: Mutex<Guests<usize, usize>>,
    alarm: Alarm,
    /// For the timers of the plugins that ask Discord.
    asking: Alarm,
    counts: Mutex<Counts>,
    /// PhoeCord's page in Discord's settings. Neither Java nor plugins are called with it.
    screens: Mutex<Screens>,
    /// HideComposerButtons and HideNitroClutter (5.4.3), before the settings page.
    hiding: Hiding,
    /// ClientTheme (5.4.3), behind the settings page and the menu entries: it gets what they have
    /// made of a batch.
    painter: Painter,
    /// Entries of plugins in the menu of a message. Plugins only say which there are with it.
    menus: Mutex<Menus>,
    /// Entries that were pressed and may ask Discord or another site: they run on the thread of
    /// [`Calls::run_asking`], the oldest first, with the moment of the press.
    pressed: Mutex<VecDeque<(Instant, jlong, Chosen)>>,
    /// Whether that thread runs.
    asks_run: AtomicBool,
    /// The recorder of 5.4.3, off unless a system property asks for it.
    pub watch: Watch,
}

thread_local! {
    /// The handle whose `nativeDispatch` is running on this thread, else 0.
    static TURN: Cell<jlong> = const { Cell::new(0) };
    /// Calls to Java under way on this thread, of Rust's and ours.
    static CALLING: Cell<u32> = const { Cell::new(0) };
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `call`, which calls Java, with [`CALLING`] counting it.
fn calling<R>(call: impl FnOnce() -> R) -> R {
    let _ = CALLING.try_with(|c| c.set(c.get() + 1));
    let result = call();
    let _ = CALLING.try_with(|c| c.set(c.get() - 1));
    result
}

/// So many presses may wait, then the next does nothing.
const MAX_PRESSED: usize = 8;

fn say_chosen(chosen: &Chosen, done: Result<(), String>) {
    let Offer { plugin, entry, .. } = &chosen.offer;
    log::line(&match done {
        Ok(()) => format!("message menu: {entry} of {plugin}"),
        Err(e) => format!("message menu: {entry} of {plugin} did nothing: {e}"),
    });
}

enum Decision {
    Pass,
    /// A local reference to the frame to send instead.
    Replace(jbyteArray),
    /// `invoke` returns null for a request too: its answer is an event. Also for one that is held.
    Answered,
}

/// What one `nativeDispatch` call becomes.
struct Plan {
    /// Batches of ours that go first.
    first: Vec<Batch>,
    /// Discord's own array, unless our batches take the place of an empty one or all in it was
    /// about views of ours.
    original: bool,
    /// Goes in the place of Discord's own array.
    changed: Option<jbyteArray>,
}

/// A `byte[]` of ours.
enum Batch {
    /// A global reference.
    Answer(jbyteArray),
    /// A local reference.
    Events(jbyteArray),
}

impl Calls {
    pub fn new(plugins: Box<dyn Plugins>, originals: Originals) -> Calls {
        Calls {
            originals,
            plugins,
            order: Mutex::new(()),
            guests: Mutex::new(Guests::new()),
            alarm: Alarm::new(),
            asking: Alarm::new(),
            counts: Mutex::new(Counts::new()),
            screens: Mutex::default(),
            painter: Painter::default(),
            menus: Mutex::default(),
            pressed: Mutex::default(),
            asks_run: AtomicBool::new(false),
            hiding: Hiding::default(),
            watch: Watch::default(),
        }
    }

    /// From now on PhoeCord can be in Discord's settings; `names` as `view_names` gives them.
    pub fn show_page(&self, names: &[String]) -> Result<(), String> {
        // They need no name the page needs.
        self.painter.start(names, self.watch.started());
        self.painter.set(self.plugins.paint());
        let entries = {
            let mut menus = lock(&self.menus);
            if self.watch.started() {
                menus.tell();
            }
            menus.set_names(names)
        };
        // The page does without.
        if let Err(e) = entries {
            log::line(&format!("no entries in the menu of a message: {e}"));
        }
        self.hiding.start(names);
        lock(&self.screens).set_names(names)
    }

    /// As [`Calls::screens`], for the menu of a message.
    fn menus<R>(&self, ask: impl FnOnce(&mut Menus) -> R) -> R {
        let (result, lines) = {
            let mut menus = lock(&self.menus);
            let result = ask(&mut menus);
            (result, menus.take_log())
        };
        for line in lines {
            log::line(&line);
        }
        result
    }

    /// Asks the settings page something and logs what it has to say.
    fn screens<R>(&self, ask: impl FnOnce(&mut Screens) -> R) -> R {
        let (result, lines) = {
            let mut screens = lock(&self.screens);
            let result = ask(&mut screens);
            (result, screens.take_log())
        };
        for line in lines {
            log::line(&line);
        }
        result
    }

    /// Everything the plugins are asked goes through here, one call at a time, and the alarms are
    /// set to what they want next. Only [`Calls::next_asking`] runs plugins beside it.
    fn plugins<R>(&self, call: impl FnOnce(&dyn Plugins) -> R) -> R {
        let _order = lock(&self.order);
        let result = call(&*self.plugins);
        self.alarm.set(self.plugins.next_timer());
        let pressed = lock(&self.pressed).front().map(|p| p.0);
        self.asking
            .set(self.plugins.next_asking().into_iter().chain(pressed).min());
        result
    }

    /// Puts the events the plugins queued for `handle` away, and what was held for them and goes
    /// on now; `true` when a turn has to be asked for. Inside [`Calls::plugins`] only.
    fn collect(&self, plugins: &dyn Plugins, handle: jlong) -> bool {
        let events = plugins.take_events(handle);
        let ready = plugins.take_ready(handle);
        let mut guests = lock(&self.guests);
        // One turn carries them all.
        let events = guests.events(handle, events);
        let kept = guests.keep(handle, ready.events);
        let requests = ready.requests && guests.turn(handle);
        events || kept || requests
    }

    fn count(&self, what: &str, n: usize) {
        // A statement of its own: the log is a file.
        let line = lock(&self.counts).add(what, n as u64);
        if let Some(line) = line {
            log::line(&line);
        }
    }

    /// `GuestHost.invoke([B)[B`, called by Discord's Rust.
    ///
    /// # Safety
    /// The arguments are those of a `CallObjectMethodA` that calls this method: `env` is the
    /// current thread's, `host` a live `GuestHost`, and `args` holds one `byte[]`.
    pub unsafe fn invoke(
        &self,
        env: *mut JNIEnv,
        host: jobject,
        method: jmethodID,
        args: *const jvalue,
    ) -> jobject {
        // SAFETY: the caller's own arguments, or one `byte[]` in their place.
        let original =
            |args| calling(|| unsafe { (self.originals.call_object)(env, host, method, args) });
        // SAFETY: by the contract above.
        let decided = catch_unwind(AssertUnwindSafe(|| unsafe {
            self.on_invoke(env, host, (*args).l)
        }));
        match decided {
            Ok(Decision::Answered) => ptr::null_mut(),
            Ok(Decision::Replace(array)) => {
                let result = original(&jvalue { l: array });
                // SAFETY: `array` is our own local reference; DeleteLocalRef may be called with an
                // exception pending, which stays for the caller to find.
                unsafe { jni!(env, DeleteLocalRef, array) };
                result
            }
            Ok(Decision::Pass) | Err(_) => original(args),
        }
    }

    /// # Safety
    /// `env` is the current thread's, `host` a live `GuestHost` and `frame` null or a live
    /// `byte[]`.
    unsafe fn on_invoke(&self, env: *mut JNIEnv, host: jobject, frame: jbyteArray) -> Decision {
        // SAFETY: by the contract above. Nothing else is called while an exception is pending, and
        // the regions stay inside the array's length.
        unsafe {
            if jni!(env, ExceptionCheck) || frame.is_null() {
                return Decision::Pass;
            }
            let len = jni!(env, GetArrayLength, frame) as usize;
            let mut header = [0u8; HEADER];
            let known = len.min(HEADER);
            let head = header.as_mut_ptr().cast();
            jni!(env, GetByteArrayRegion, frame, 0, known as i32, head);
            // Learned from every call: the first request may come outside a turn.
            let guest = self.guest_of(env, host);
            if len > DRAWING.len() && header.starts_with(&DRAWING) {
                return match self.drawn(env, guest, frame, len, &DRAWING) {
                    Some(array) => Decision::Replace(array),
                    None => Decision::Pass,
                };
            }
            if len < HEADER || !self.plugins.wants(&header) {
                return Decision::Pass;
            }
            let Ok(bytes) = env::read_bytes(env, frame, len) else {
                return Decision::Pass;
            };

            counts::answered_route();
            let (action, ask, searches) = self.plugins(|plugins| {
                let action = plugins.on_invoke(guest, &bytes);
                let ask = guest.filter(|&handle| self.collect(plugins, handle));
                (action, ask, plugins.take_searches())
            });
            for search in searches {
                log::line(&format!("a message search: {search}"));
            }
            // Before the answer, as they would be on the wire.
            if let Some(handle) = ask {
                self.ask_turn(env, host, handle);
            }
            match action {
                Invoke::Pass => Decision::Pass,
                Invoke::Held => {
                    self.count("requests held for a plugin", 1);
                    Decision::Answered
                }
                Invoke::Replace(bytes) => match env::new_bytes(env, &bytes) {
                    Ok(array) => Decision::Replace(array),
                    Err(_) => Decision::Pass,
                },
                Invoke::Answer { event } => {
                    let sent = guest
                        .context("the guest is not known yet")
                        .and_then(|handle| self.answer(env, host, handle, &event));
                    match sent {
                        Ok(()) => {
                            let route = counts::answered_route();
                            let route = route.as_deref().unwrap_or("(no route)");
                            let line = lock(&self.counts).answered(route);
                            if let Some(line) = line {
                                log::line(&line);
                            }
                            Decision::Answered
                        }
                        Err(e) => {
                            static SAID: AtomicBool = AtomicBool::new(false);
                            if !SAID.swap(true, Ordering::Relaxed) {
                                log::line(&format!(
                                    "an answer was not sent, its request passed: {e:#}"
                                ));
                            }
                            Decision::Pass
                        }
                    }
                }
            }
        }
    }

    /// The batch of drawing operations behind `head` in the first `len` bytes of `frame` as a new
    /// array with `head`, if hiding, the settings page, the menu entries or ClientTheme change it.
    ///
    /// # Safety
    /// As [`Calls::on_invoke`], with no exception pending.
    unsafe fn drawn(
        &self,
        env: *mut JNIEnv,
        guest: Option<jlong>,
        frame: jbyteArray,
        len: usize,
        head: &[u8],
    ) -> Option<jbyteArray> {
        // SAFETY: by the contract above; ART checks `len` against the array.
        let bytes = unsafe { env::read_bytes(env, frame, len) }.ok()?;
        let batch = bytes.get(head.len()..)?;
        self.watch
            .see(|recorder| recorder.on_ops(guest, batch, Instant::now()));
        // First: what follows then sees the lists as Java gets them.
        let less = self.hiding.on_ops(guest, batch, &self.plugins.hidden());
        let batch = less.as_deref().unwrap_or(batch);
        let paged = self.screens(|screens| screens.on_ops(guest, batch));
        let paged_now = paged.is_some();
        let active = self.plugins.has_entries();
        let entries = |opened| self.plugins.entries(opened);
        let with_entries = self.menus(|menus| {
            let batch = paged.as_deref().unwrap_or(batch);
            menus.on_ops(guest, batch, Instant::now(), active, entries)
        });
        let entered = with_entries.is_some();
        let ours = with_entries.or(paged);
        // Last, so that what is copied for the menu is Discord's own and painted once.
        let batch = ours.as_deref().unwrap_or(batch);
        let painted = self.painter.drawn(guest, batch, ours.is_some());
        // The last that changed something had what the others made.
        let changed = (painted.as_deref())
            .or(ours.as_deref())
            .or(less.as_deref())?;
        // SAFETY: by the contract above.
        let array = unsafe { env::new_bytes(env, &[head, changed].concat()) };
        if array.is_err() {
            // Java gets Discord's own batch: each that changed it has to know.
            if less.is_some() {
                self.hiding.failed(guest);
            }
            if let Some(guest) = guest.filter(|_| paged_now) {
                self.screens(|screens| screens.failed(guest));
            }
            if let Some(guest) = guest.filter(|_| entered) {
                self.menus(|menus| menus.failed(guest));
            }
        }
        array.ok()
    }

    /// `GuestHost.applyOps([BI)V`, called by Discord's Rust: drawing operations in the first
    /// bytes of an array.
    ///
    /// # Safety
    /// The arguments are those of a `CallVoidMethodA` that calls this method: `env` is the
    /// current thread's, `host` a live `GuestHost`, and `args` holds a `byte[]` and an `int`.
    pub unsafe fn apply_ops(
        &self,
        env: *mut JNIEnv,
        host: jobject,
        method: jmethodID,
        args: *const jvalue,
    ) {
        // SAFETY: by the contract above; nothing is called while an exception is pending.
        let changed = catch_unwind(AssertUnwindSafe(|| unsafe {
            let (frame, len) = ((*args).l, usize::try_from((*args.add(1)).i).ok()?);
            if jni!(env, ExceptionCheck) || frame.is_null() {
                return None;
            }
            let guest = self.guest_of(env, host);
            let array = self.drawn(env, guest, frame, len, &[])?;
            Some((array, jni!(env, GetArrayLength, array)))
        }));
        // SAFETY: the caller's own arguments, or an array of ours with its length in their place,
        // which is our own local reference.
        calling(|| unsafe {
            match changed {
                Ok(Some((array, len))) => {
                    let args = [jvalue { l: array }, jvalue { i: len }];
                    (self.originals.call_void)(env, host, method, args.as_ptr());
                    jni!(env, DeleteLocalRef, array);
                }
                _ => (self.originals.call_void)(env, host, method, args),
            }
        });
    }

    /// Tells the plugins what was pressed in the menu of a message during the `nativeDispatch` that
    /// ends now.
    ///
    /// # Safety
    /// `env` is the current thread's.
    unsafe fn choose(&self, env: *mut JNIEnv, handle: jlong) {
        for chosen in self.menus(|menus| menus.take_chosen(handle)) {
            if chosen.offer.waits && self.asks_run.load(Ordering::Acquire) {
                let mut pressed = lock(&self.pressed);
                if pressed.len() < MAX_PRESSED {
                    pressed.push_back((Instant::now(), handle, chosen));
                }
                drop(pressed);
                // Sets the alarm of that thread.
                self.plugins(|_| ());
                continue;
            }
            let (done, ask) = self.plugins(|plugins| {
                let done = plugins.chosen(handle, &chosen);
                (done, self.collect(plugins, handle))
            });
            say_chosen(&chosen, done);
            // SAFETY: ExceptionCheck may be called at any time, and the turn is asked for only
            // without an exception. What is queued waits for the next one otherwise.
            unsafe {
                if ask && !jni!(env, ExceptionCheck) {
                    self.ask_turn_of(env, handle);
                }
            }
        }
    }

    /// Does what was pressed on the settings page during the `nativeDispatch` that ends now.
    /// `nested`: it ran inside another one.
    ///
    /// # Safety
    /// `env` is the current thread's.
    unsafe fn draw(&self, env: *mut JNIEnv, handle: jlong, nested: bool) {
        // SAFETY: ExceptionCheck may be called at any time.
        if !lock(&self.screens).has_job(handle) || unsafe { jni!(env, ExceptionCheck) } {
            return;
        }
        if nested || CALLING.try_with(Cell::get).unwrap_or(1) > 0 {
            // Rust is in the middle of a call. The turn asked for here comes after it.
            // SAFETY: by the contract above, and no exception is pending.
            unsafe { self.ask_turn_of(env, handle) };
            return;
        }
        if (self.originals.on_main)() {
            log::line("settings page: events come on the main thread, no page");
            self.screens(|screens| screens.failed(handle));
            return;
        }
        // SAFETY: as above; the strong reference is deleted once, here.
        unsafe {
            let Some(host) = self.host(env, handle) else {
                return;
            };
            while let Some(job) = self.screens(|screens| screens.next_job(handle)) {
                let done = match &job {
                    Job::Switch { id, on } => self
                        .plugins(|plugins| plugins.switch(id, *on))
                        .map_err(|e| format!("{id} is not switched: {e}")),
                    Job::Set { id, key, change } => self
                        .plugins(|plugins| plugins.change(id, key, *change))
                        .map_err(|e| format!("{key} of {id} is not changed: {e}")),
                    _ => Ok(()),
                };
                if let Err(e) = done {
                    log::line(&format!("settings page: {e}"));
                }
                let list = self.plugins(|plugins| plugins.list());
                let changes = matches!(job, Job::Switch { .. } | Job::Set { .. });
                if changes {
                    self.painter.set(self.plugins.paint());
                }
                let batch = self.screens(|screens| screens.run(handle, &job, &list));
                let batch = batch.map(|batch| self.painter.page(handle, batch, changes));
                if let Some(batch) = batch
                    && !self.send(env, host, &[&DRAWING, &batch[..]].concat())
                {
                    self.screens(|screens| screens.failed(handle));
                }
            }
            jni!(env, DeleteLocalRef, host);
        }
    }

    /// Gives Java the requests of plugins for `handle`, at the end of its `nativeDispatch`.
    /// `nested`: it ran inside another one.
    ///
    /// # Safety
    /// `env` is the current thread's.
    unsafe fn ask(&self, env: *mut JNIEnv, handle: jlong, nested: bool) {
        // SAFETY: ExceptionCheck may be called at any time.
        if !self.plugins.has_asks(handle) || unsafe { jni!(env, ExceptionCheck) } {
            return;
        }
        // Inside a call of Rust's the turn asked for here comes after it.
        let later = nested || CALLING.try_with(Cell::get).unwrap_or(1) > 0;
        // SAFETY: by the contract above, and no exception is pending.
        if later && unsafe { self.turn(env, handle) } {
            return;
        }
        // SAFETY: as above; the strong reference is deleted once, here.
        unsafe {
            let host = if later { None } else { self.host(env, handle) };
            // Of plugins, and of Rust's that were held.
            let (mut sent, mut lost) = ([0, 0], [0, 0]);
            while let Some(ToJava { id, frame, rusts }) = self.plugins.take_ask(handle) {
                if host.is_some_and(|host| self.send(env, host, &frame)) {
                    sent[usize::from(rusts)] += 1;
                } else {
                    lost[usize::from(rusts)] += 1;
                    self.plugins.ask_failed(handle, id, rusts);
                }
            }
            if let Some(host) = host {
                jni!(env, DeleteLocalRef, host);
            }
            self.count("plugin requests sent", sent[0]);
            self.count("plugin requests Java did not take", lost[0]);
            self.count("held requests sent", sent[1]);
            self.count("held requests Java did not take", lost[1]);
            // Rust has to hear that they failed.
            if lost[1] > 0 && self.plugins(|plugins| self.collect(plugins, handle)) {
                self.ask_turn_of(env, handle);
            }
        }
    }

    /// Asks the guest behind `handle` for a turn that carries nothing yet; `false`: none comes.
    ///
    /// # Safety
    /// `env` is the current thread's, with no exception pending.
    unsafe fn turn(&self, env: *mut JNIEnv, handle: jlong) -> bool {
        let turn_failed = self.originals.turn_failed as jmethodID;
        // SAFETY: by the contract above; `turnFailed` takes no arguments and returns nothing, and
        // the strong reference is deleted once, here.
        unsafe {
            let Some(host) = self.host(env, handle) else {
                return false;
            };
            jni!(env, CallVoidMethodA, host, turn_failed, ptr::null());
            let refused = clear_exception(env);
            jni!(env, DeleteLocalRef, host);
            !refused
        }
    }

    /// Gives Java a frame of ours, as Rust gives it its own.
    ///
    /// # Safety
    /// As [`Calls::on_invoke`], with no exception pending.
    unsafe fn send(&self, env: *mut JNIEnv, host: jobject, frame: &[u8]) -> bool {
        // SAFETY: by the contract above; `invoke` takes one `byte[]` and returns an object, and
        // both references are our own.
        unsafe {
            let Ok(array) = env::new_bytes(env, frame) else {
                return false;
            };
            let (method, args) = (self.originals.invoke as jmethodID, jvalue { l: array });
            let result = calling(|| (self.originals.call_object)(env, host, method, &args));
            let refused = clear_exception(env);
            jni!(env, DeleteLocalRef, array);
            if !refused && !result.is_null() {
                jni!(env, DeleteLocalRef, result);
            }
            !refused
        }
    }

    /// The handle `host` is dispatched with. It is learned from a call made during one of its own
    /// `nativeDispatch` turns; a request that comes before the first of those has none.
    ///
    /// # Safety
    /// As [`Calls::on_invoke`], with no exception pending.
    unsafe fn guest_of(&self, env: *mut JNIEnv, host: jobject) -> Option<jlong> {
        let turn = TURN.try_with(Cell::get).unwrap_or(0);
        let mut guests = lock(&self.guests);
        // SAFETY: a weak reference in the list is live until it is taken out, and IsSameObject
        // takes one; it neither throws nor runs Java.
        let same = |&weak: &usize| unsafe { jni!(env, IsSameObject, weak as jobject, host) };
        let known = guests.handle_of(same);
        if turn == 0 || known == Some(turn) {
            return known;
        }
        // SAFETY: `host` is live, and no exception is pending.
        let weak = unsafe { jni!(env, NewWeakGlobalRef, host) };
        // SAFETY: as above.
        if unsafe { clear_exception(env) } || weak.is_null() {
            return None;
        }
        let left = [
            known.and_then(|old| guests.forget(old)),
            guests.pair(turn, weak as usize),
        ];
        drop(guests);
        for left in left.into_iter().flatten() {
            // SAFETY: what comes out of the list is ours alone.
            unsafe { free(env, left) };
        }
        Some(turn)
    }

    /// A strong local reference to the `GuestHost` behind `handle`, for the caller to delete;
    /// `None` when the guest or the object is gone.
    ///
    /// # Safety
    /// `env` is the current thread's, with no exception pending.
    unsafe fn host(&self, env: *mut JNIEnv, handle: jlong) -> Option<jobject> {
        let guests = lock(&self.guests);
        let weak = *guests.host_of(handle)?;
        // SAFETY: while the list is locked nobody can take the weak reference out and delete it.
        // For an object already collected NewLocalRef gives null. It runs no Java.
        let host = unsafe { jni!(env, NewLocalRef, weak as jobject) };
        drop(guests);
        // SAFETY: by the contract above.
        (!unsafe { clear_exception(env) } && !host.is_null()).then_some(host)
    }

    /// Asks for a turn that takes the events waiting for `handle`; without one they are dropped.
    ///
    /// # Safety
    /// As [`Calls::on_invoke`], with no exception pending.
    unsafe fn ask_turn(&self, env: *mut JNIEnv, host: jobject, handle: jlong) {
        let turn_failed = self.originals.turn_failed as jmethodID;
        // SAFETY: by the contract above; `turnFailed` takes no arguments and returns nothing.
        let refused = unsafe {
            jni!(env, CallVoidMethodA, host, turn_failed, ptr::null());
            clear_exception(env)
        };
        if refused {
            lock(&self.guests).refused(handle);
            self.count("turns refused", 1);
        }
    }

    /// [`Calls::ask_turn`] where the `GuestHost` is not at hand.
    ///
    /// # Safety
    /// `env` is the current thread's, with no exception pending.
    unsafe fn ask_turn_of(&self, env: *mut JNIEnv, handle: jlong) {
        // SAFETY: by the contract above; the strong reference is deleted once, here.
        unsafe {
            match self.host(env, handle) {
                Some(host) => {
                    self.ask_turn(env, host, handle);
                    jni!(env, DeleteLocalRef, host);
                }
                None => lock(&self.guests).refused(handle),
            }
        }
    }

    /// Queues `event` for `handle` and asks its `GuestHost` for a turn. After an error nothing of
    /// it is left, and the request can still go to Java.
    ///
    /// # Safety
    /// As [`Calls::on_invoke`], with no exception pending.
    unsafe fn answer(
        &self,
        env: *mut JNIEnv,
        host: jobject,
        handle: jlong,
        event: &Vec<u8>,
    ) -> anyhow::Result<()> {
        let batch = with_events(&[], std::slice::from_ref(event)).context("it makes no batch")?;
        // SAFETY: by the contract above; each reference made here is deleted once, by whoever has
        // it last. `turnFailed` takes no arguments and returns nothing.
        unsafe {
            let local = env::new_bytes(env, &batch)?;
            let global = jni!(env, NewGlobalRef, local);
            jni!(env, DeleteLocalRef, local);
            if clear_exception(env) || global.is_null() {
                bail!("no room for it");
            }
            // A statement of its own: the lock must not be held while Java runs.
            let queued = lock(&self.guests).answer(handle, global as usize);
            let ticket = match queued {
                Ok(ticket) => ticket,
                Err(global) => {
                    jni!(env, DeleteGlobalRef, global as jobject);
                    bail!("the guest is gone");
                }
            };
            let turn_failed = self.originals.turn_failed as jmethodID;
            jni!(env, CallVoidMethodA, host, turn_failed, ptr::null());
            if clear_exception(env) {
                let back = lock(&self.guests).withdraw(ticket);
                // Not there any more: some other turn has already delivered it.
                if let Some(global) = back {
                    jni!(env, DeleteGlobalRef, global as jobject);
                    bail!("turnFailed threw");
                }
            }
        }
        Ok(())
    }

    /// `WasmRuntime.nativeDispatch(J[B)Z`, called by Java on the guest's own thread.
    ///
    /// # Safety
    /// ART's arguments for this native: `env` is the current thread's, with no exception pending,
    /// and `frame` null or a live `byte[]`.
    pub unsafe fn dispatch(
        &self,
        env: *mut JNIEnv,
        class: jclass,
        handle: jlong,
        frame: jbyteArray,
    ) -> u8 {
        let mut plan = Plan {
            first: Vec::new(),
            original: true,
            changed: None,
        };
        // SAFETY: by the contract above.
        let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
            self.plan(env, handle, frame, &mut plan);
        }));

        // SAFETY: the host library's own function, with the class and handle Java has just passed
        // and Discord's array or one of ours, which stays referenced until it returns.
        let original = |frame| unsafe { (self.originals.dispatch)(env, class, handle, frame) };
        let outer = TURN.try_with(|t| t.replace(handle)).unwrap_or(0);
        // An event of a view of ours is handled, too.
        let (mut handled, mut stop) = (u8::from(!plan.original), false);
        for batch in plan.first {
            let (Batch::Answer(array) | Batch::Events(array)) = batch;
            if !stop {
                handled = original(array);
                // Java, too, dispatches nothing more to a guest that failed or is destroyed.
                // SAFETY: ExceptionCheck may be called at any time.
                stop = unsafe { jni!(env, ExceptionCheck) }
                    || lock(&self.guests).host_of(handle).is_none();
            }
            // SAFETY: the plan's references are ours alone, and both functions may be called with
            // an exception pending.
            unsafe {
                match batch {
                    Batch::Answer(array) => jni!(env, DeleteGlobalRef, array),
                    Batch::Events(array) => jni!(env, DeleteLocalRef, array),
                }
            }
        }
        if plan.original && !stop {
            handled = original(plan.changed.unwrap_or(frame));
        }
        let _ = TURN.try_with(|t| t.set(outer));
        if let Some(array) = plan.changed {
            // SAFETY: as above.
            unsafe { jni!(env, DeleteLocalRef, array) };
        }
        // SAFETY: by the contract above; it calls nothing while an exception is pending.
        let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
            self.choose(env, handle);
            self.draw(env, handle, outer != 0);
            self.ask(env, handle, outer != 0);
            // `/phoecord` may have changed it.
            if self.painter.started() {
                self.painter.set(self.plugins.paint());
            }
        }));
        handled
    }

    /// Decides what [`Calls::dispatch`] sends. What is in `plan` holds even if this panics
    /// halfway.
    ///
    /// # Safety
    /// As [`Calls::dispatch`].
    unsafe fn plan(&self, env: *mut JNIEnv, handle: jlong, frame: jbyteArray, plan: &mut Plan) {
        // SAFETY: by the contract above; every call of ours leaves no exception behind.
        unsafe {
            if frame.is_null() {
                return;
            }
            let len = jni!(env, GetArrayLength, frame) as usize;
            if len == 0 {
                let waiting = lock(&self.guests).take(handle);
                self.prepare(env, handle, waiting, plan);
                plan.original = plan.first.is_empty();
                return;
            }
            let Ok(mut bytes) = env::read_bytes(env, frame, len) else {
                return;
            };
            self.watch
                .see(|recorder| recorder.on_dispatch(handle, &bytes, Instant::now()));
            let mut ours_out = false;
            let active = self.plugins.has_entries();
            // First: the settings page takes every view of ours for its own.
            match self.menus(|menus| menus.on_dispatch(handle, &bytes, Instant::now(), active)) {
                Rest::Same => {}
                Rest::Changed(rest) => (bytes, ours_out) = (rest, true),
                Rest::Nothing => {
                    plan.original = false;
                    return;
                }
            }
            match self.screens(|screens| screens.on_dispatch(handle, &bytes)) {
                Rest::Same => {}
                Rest::Changed(rest) => (bytes, ours_out) = (rest, true),
                Rest::Nothing => {
                    // What waits has a turn of its own on its way.
                    plan.original = false;
                    return;
                }
            }
            let left = self.plugins.take_answers(handle, &bytes);
            if left.is_some() {
                self.count("batches with answers for plugins", 1);
            }
            match left {
                None => {}
                Some(rest) if rest.is_empty() => {
                    plan.original = false;
                    return;
                }
                Some(rest) => (bytes, ours_out) = (rest, true),
            }
            // Taken in the same step in which the plugins see the batch: whatever they queue on
            // another thread is either ahead of it here, or behind it in a later turn.
            let mut waiting = Vec::new();
            let mut holds = (0, 0);
            let asked = catch_unwind(AssertUnwindSafe(|| {
                self.plugins(|plugins| {
                    waiting = lock(&self.guests).take(handle);
                    holds.0 = plugins.holds();
                    let changed = plugins.on_dispatch(handle, &bytes);
                    holds.1 = plugins.holds();
                    (changed, self.collect(plugins, handle))
                })
            }));
            self.prepare(env, handle, waiting, plan);
            let ours_out = ours_out.then_some(bytes);
            let Ok((changed, ask)) = asked else {
                self.count("batches passed after a panic", 1);
                self.plugins.unhold(handle, holds.0);
                plan.changed = ours_out.and_then(|rest| env::new_bytes(env, &rest).ok());
                return;
            };
            if changed.is_none()
                && let Some(rest) = ours_out
            {
                plan.changed = env::new_bytes(env, &rest).ok();
            }
            if let Some(changed) = changed {
                if changed.is_empty() {
                    // All of it is held.
                    plan.original = false;
                } else if let Ok(array) = env::new_bytes(env, &changed) {
                    plan.changed = Some(array);
                    self.count("batches changed", 1);
                } else if holds.0 != holds.1 {
                    // It goes on whole, and must not come a second time.
                    self.plugins.unhold(handle, holds.0);
                    holds.1 = holds.0;
                }
            }
            self.count("pages held for a plugin", (holds.1 - holds.0) as usize);
            if ask {
                self.ask_turn_of(env, handle);
            }
        }
    }

    /// Makes the batches of what waited for `handle`. An answer has its own already; events that
    /// get none are dropped, but what was held waits for the next turn.
    ///
    /// # Safety
    /// `env` is the current thread's, with no exception pending, and `waiting` came out of
    /// [`Calls::guests`].
    unsafe fn prepare(
        &self,
        env: *mut JNIEnv,
        handle: jlong,
        waiting: Vec<Waiting<usize>>,
        plan: &mut Plan,
    ) {
        let (mut sent, mut dropped) = (0, 0);
        let mut back = Vec::new();
        for waiting in waiting {
            match waiting {
                Waiting::Answer(global) => plan.first.push(Batch::Answer(global as jbyteArray)),
                Waiting::Kept(event) => {
                    // Behind one that has no batch, none gets one: their order stays.
                    let batch = with_events(&[], std::slice::from_ref(&event))
                        .filter(|_| back.is_empty())
                        // SAFETY: by the contract above.
                        .and_then(|batch| unsafe { env::new_bytes(env, &batch) }.ok());
                    match batch {
                        Some(array) => plan.first.push(Batch::Events(array)),
                        None => back.push(event),
                    }
                }
                Waiting::Events(events) => {
                    let batch = with_events(&[], &events)
                        // SAFETY: by the contract above.
                        .and_then(|batch| unsafe { env::new_bytes(env, &batch) }.ok());
                    match batch {
                        Some(array) => {
                            sent += events.len();
                            plan.first.push(Batch::Events(array));
                        }
                        None => dropped += events.len(),
                    }
                }
            }
        }
        if !back.is_empty() {
            self.count("held answers that wait once more", back.len());
            lock(&self.guests).keep_first(handle, back);
        }
        self.count("plugin events sent", sent);
        self.count("plugin events dropped", dropped);
    }

    /// `WasmRuntime.nativeDestroy(J)V`: the number may be given to the next guest.
    ///
    /// # Safety
    /// ART's arguments for this native.
    pub unsafe fn destroy(&self, env: *mut JNIEnv, class: jclass, handle: jlong) {
        let mut left = None;
        // One step for the timer thread, which then finds the guest in neither place.
        let _ = catch_unwind(AssertUnwindSafe(|| {
            self.plugins(|plugins| {
                left = lock(&self.guests).forget(handle);
                plugins.closed(handle);
            });
            lock(&self.screens).closed(handle);
            self.painter.closed(handle);
            lock(&self.menus).closed(handle);
            lock(&self.pressed).retain(|p| p.1 != handle);
            self.hiding.closed(handle);
            self.watch.see(|recorder| recorder.closed(handle));
        }));
        // SAFETY: `env` is this thread's by the contract above, `left` is ours alone, and the host
        // library's own function gets its own arguments.
        unsafe {
            if let Some(left) = left {
                free(env, left);
            }
            (self.originals.destroy)(env, class, handle);
        }
    }

    /// Sleeps until a timer of a plugin is due and fires it, for as long as the app lives.
    ///
    /// # Safety
    /// `env` is the current thread's, with no exception pending; the thread is ours and attached.
    pub unsafe fn run_timers(&self, env: *mut JNIEnv) -> ! {
        loop {
            // SAFETY: by the contract above.
            unsafe { self.next_timer(env) };
        }
    }

    /// Waits for one round of timers and fires it.
    ///
    /// # Safety
    /// As [`Calls::run_timers`].
    unsafe fn next_timer(&self, env: *mut JNIEnv) {
        let now = self.alarm.wait();
        let fired = catch_unwind(AssertUnwindSafe(|| {
            let ask = self.plugins(|plugins| {
                let mut guests = plugins.fire_timers(now);
                guests.retain(|&handle| self.collect(plugins, handle));
                guests
            });
            self.count("held too long, gone on unchanged", self.plugins.take_late());
            for handle in ask {
                // SAFETY: by the contract above; the call leaves no exception behind.
                unsafe { self.ask_turn_of(env, handle) };
            }
        }));
        if fired.is_err() {
            self.count("timer rounds that panicked", 1);
        }
    }

    /// As [`Calls::run_timers`], for the plugins that ask Discord: `Host::rest` waits on this
    /// thread and on no other.
    ///
    /// # Safety
    /// As [`Calls::run_timers`]; this is another thread than that one.
    pub unsafe fn run_asking(&'static self, env: *mut JNIEnv) -> ! {
        // SAFETY: by the contract above.
        unsafe { self.may_ask(env) };
        loop {
            // SAFETY: by the contract above.
            unsafe { self.next_asking(env) };
        }
    }

    /// Lets `Host::rest` wait on this thread.
    ///
    /// # Safety
    /// As [`Calls::run_timers`], for as long as the thread lives.
    unsafe fn may_ask(&'static self, env: *mut JNIEnv) {
        // SAFETY: the bridge calls this on the thread it was given on, inside a timer of a plugin,
        // where no exception is pending; `env` is that thread's by the contract above.
        waits_here(Box::new(move |guest| unsafe { self.turn(env, guest) }));
        self.plugins.may_hold();
        self.asks_run.store(true, Ordering::Release);
    }

    /// Runs the entries of a message's menu that were pressed and may ask.
    ///
    /// # Safety
    /// As [`Calls::run_timers`].
    unsafe fn run_pressed(&self, env: *mut JNIEnv) {
        loop {
            // A statement of its own: the lock is not held while the plugin runs.
            let next = lock(&self.pressed).pop_front();
            let Some((_, handle, chosen)) = next else {
                return;
            };
            let ran = catch_unwind(AssertUnwindSafe(|| {
                // Without `order`, as the timers.
                say_chosen(&chosen, self.plugins.chosen(handle, &chosen));
                if self.plugins(|plugins| self.collect(plugins, handle)) {
                    // SAFETY: by the contract above; the call leaves no exception behind.
                    unsafe { self.ask_turn_of(env, handle) };
                }
            }));
            if ran.is_err() {
                self.count("menu entries that panicked", 1);
            }
        }
    }

    /// Runs the plugins on all that is held, one after the other.
    ///
    /// # Safety
    /// As [`Calls::run_timers`].
    unsafe fn run_held(&self, env: *mut JNIEnv) {
        // Without `order`, as the timers.
        while let Some(handle) = self.plugins.run_held() {
            if self.plugins(|plugins| self.collect(plugins, handle)) {
                // SAFETY: by the contract above; the call leaves no exception behind.
                unsafe { self.ask_turn_of(env, handle) };
            }
        }
    }

    /// Waits for one round of the asking plugins' timers and fires it. What is held goes first:
    /// the user waits for it.
    ///
    /// # Safety
    /// As [`Calls::run_timers`].
    unsafe fn next_asking(&self, env: *mut JNIEnv) {
        let now = self.asking.wait();
        // SAFETY: by the contract above.
        let held = || unsafe {
            self.run_held(env);
            self.run_pressed(env);
        };
        for timer in self.plugins.take_asking(now) {
            held();
            let fired = catch_unwind(AssertUnwindSafe(|| {
                // Without `order`: Discord's thread has to go on while this one waits.
                let mut guests = self.plugins.fire_asking(timer);
                let ask = self.plugins(|plugins| {
                    guests.retain(|&handle| self.collect(plugins, handle));
                    guests
                });
                for handle in ask {
                    // SAFETY: by the contract above; the call leaves no exception behind.
                    unsafe { self.ask_turn_of(env, handle) };
                }
            }));
            if fired.is_err() {
                self.count("timer rounds that panicked", 1);
            }
        }
        held();
        // What was set while this round ran.
        self.plugins(|_| ());
    }
}

/// # Safety
/// `env` is the current thread's, and `left` came out of [`Calls::guests`].
unsafe fn free(env: *mut JNIEnv, left: Left<usize, usize>) {
    // SAFETY: the references are live and nobody else has them any more; both functions may be
    // called with an exception pending.
    unsafe {
        jni!(env, DeleteWeakGlobalRef, left.host as jobject);
        for answer in left.answers {
            jni!(env, DeleteGlobalRef, answer as jobject);
        }
    }
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
