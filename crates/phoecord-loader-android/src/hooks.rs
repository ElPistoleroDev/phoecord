//! Our place on the bridge between Phoenix's Rust and its Java.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! - **Rust to Java.** Discord's host library calls `GuestHost.invoke([B)[B` through
//!   `CallObjectMethodA` of ART's JNI function table, which all threads share. That one entry is
//!   replaced; every other method that goes through it costs one comparison. Batches of drawing
//!   operations go through `CallVoidMethodA` (`applyOps`) and never come here.
//! - **Java to Rust.** `WasmRuntime.nativeDispatch(J[B)Z` and `nativeDestroy(J)V` are bound by the
//!   names of the host library's exports. `RegisterNatives` binds them to ours, which call those
//!   exports.
//!
//! **How an answer arrives.** Rust takes events only on the thread its app runs on, and not from
//! inside a call it is making, so an answer waits in [`GUESTS`] and `GuestHost.turnFailed()` is
//! called: it does nothing but put a task into the queue that also carries Discord's own events.
//! That task runs on the right thread and calls `nativeDispatch` with an empty array, which we
//! exchange for the answer. A request is held back only after all that can fail has succeeded (the
//! array for the answer is made, its receiver is known, the task is queued); otherwise the call
//! goes on to Java as if we were not here.

use std::cell::Cell;
use std::ffi::{CStr, c_void};
use std::mem::offset_of;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use anyhow::{Context as _, bail, ensure};
use jni_sys::{
    JNI_OK, JNIEnv, JNINativeInterface__1_6, JNINativeMethod, jbyteArray, jclass, jlong, jmethodID,
    jobject, jvalue,
};
use phoecord_android_bridge::{Bridge, Invoke, with_events};

use crate::counts::Counts;
use crate::guests::{Guests, Left};
use crate::image;
use crate::jvm::{self, jni};
use crate::{log, start};

const HOST_LIBRARY: &str = "liblibdiscord_wasm_host.so";
/// The frame header, enough to tell whether the bridge wants the rest.
const HEADER: usize = 16;

type CallObject =
    unsafe extern "system" fn(*mut JNIEnv, jobject, jmethodID, *const jvalue) -> jobject;
/// `jboolean` as the byte it is: the value is only passed on.
type Dispatch = unsafe extern "system" fn(*mut JNIEnv, jclass, jlong, jbyteArray) -> u8;
type Destroy = unsafe extern "system" fn(*mut JNIEnv, jclass, jlong);

/// Everything the replaced functions need, set before the first of them can run.
struct Hooked {
    bridge: Bridge,
    call_object: CallObject,
    dispatch: Dispatch,
    destroy: Destroy,
    turn_failed: usize,
}

static HOOKED: OnceLock<Hooked> = OnceLock::new();
/// `GuestHost.invoke`'s method id. Zero until everything is in place, which no method has.
static INVOKE: AtomicUsize = AtomicUsize::new(0);
/// Hosts as weak global references, answers as global references to a `byte[]` with a whole batch.
static GUESTS: Mutex<Guests<usize, usize>> = Mutex::new(Guests::new());
static COUNTS: Mutex<Counts> = Mutex::new(Counts::new());

thread_local! {
    /// The handle whose `nativeDispatch` is running on this thread, else 0.
    static TURN: Cell<jlong> = const { Cell::new(0) };
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Looks everything up, then changes the natives, then the table. A failure leaves both as they
/// were.
///
/// # Safety
/// `env` is the current thread's, with no exception pending, and `loader` a live `ClassLoader`.
pub unsafe fn install(env: *mut JNIEnv, loader: jobject, bridge: Bridge) -> anyhow::Result<()> {
    // SAFETY: by the contract above; every id is used with the class it was looked up on, and the
    // exports have the types their Java declarations give them.
    unsafe {
        let guest_host = app_class(
            env,
            loader,
            c"com.discord.nativeapp.leyline.bridge.GuestHost",
        )?;
        let runtime = app_class(
            env,
            loader,
            c"com.discord.nativeapp.leyline.bridge.WasmRuntime",
        )?;
        let invoke = jvm::method(env, guest_host, c"invoke", c"([B)[B")?;
        let turn_failed = jvm::method(env, guest_host, c"turnFailed", c"()V")?;
        let dispatch = jvm::library_symbol(
            HOST_LIBRARY,
            c"Java_com_discord_nativeapp_leyline_bridge_WasmRuntime_nativeDispatch",
        )?;
        let destroy = jvm::library_symbol(
            HOST_LIBRARY,
            c"Java_com_discord_nativeapp_leyline_bridge_WasmRuntime_nativeDestroy",
        )?;
        let slot = (*env)
            .cast::<u8>()
            .add(offset_of!(JNINativeInterface__1_6, CallObjectMethodA))
            .cast::<usize>()
            .cast_mut();

        let hooked = Hooked {
            bridge,
            call_object: (**env).v1_6.CallObjectMethodA,
            dispatch: std::mem::transmute::<*mut c_void, Dispatch>(dispatch),
            destroy: std::mem::transmute::<*mut c_void, Destroy>(destroy),
            turn_failed: turn_failed as usize,
        };
        let original = hooked.call_object as usize;
        ensure!(HOOKED.set(hooked).is_ok(), "installed twice");

        let natives = register(
            env,
            runtime,
            native_dispatch as *mut c_void,
            native_destroy as *mut c_void,
        )
        .and_then(|()| swap_slot(slot, original, call_object_method_a as *const () as usize));
        if let Err(e) = natives {
            return Err(match register(env, runtime, dispatch, destroy) {
                Ok(()) => e,
                Err(back) => e.context(format!("and the natives stay ours ({back:#})")),
            });
        }
        INVOKE.store(invoke as usize, Ordering::Release);
    }
    Ok(())
}

/// One of Discord's classes. `loadClass` does not run its static initialiser.
///
/// # Safety
/// As [`install`].
unsafe fn app_class(env: *mut JNIEnv, loader: jobject, name: &CStr) -> anyhow::Result<jclass> {
    // SAFETY: by the contract above; `loadClass` takes one string and returns a class.
    unsafe {
        let class = jvm::system_class(env, c"java/lang/ClassLoader")?;
        let load = jvm::method(
            env,
            class,
            c"loadClass",
            c"(Ljava/lang/String;)Ljava/lang/Class;",
        )?;
        let text = jni!(env, NewStringUTF, name.as_ptr());
        if jvm::clear_exception(env) || text.is_null() {
            bail!("no room for a class name");
        }
        jvm::call(
            env,
            loader,
            load,
            &[jvalue { l: text }],
            &name.to_string_lossy(),
        )
    }
}

/// Binds the two natives of `WasmRuntime`.
///
/// # Safety
/// As [`install`]; the two functions have the JNI types of the methods they are bound to.
unsafe fn register(
    env: *mut JNIEnv,
    runtime: jclass,
    dispatch: *mut c_void,
    destroy: *mut c_void,
) -> anyhow::Result<()> {
    let native = |name: &'static CStr, signature: &'static CStr, function| JNINativeMethod {
        name: name.as_ptr().cast_mut(),
        signature: signature.as_ptr().cast_mut(),
        fnPtr: function,
    };
    let natives = [
        native(c"nativeDispatch", c"(J[B)Z", dispatch),
        native(c"nativeDestroy", c"(J)V", destroy),
    ];
    // SAFETY: by the contract above; ART copies what it needs from the array.
    unsafe {
        let status = jni!(env, RegisterNatives, runtime, natives.as_ptr(), 2);
        if jvm::clear_exception(env) || status != JNI_OK {
            bail!("WasmRuntime refused its natives ({status})");
        }
    }
    Ok(())
}

/// Changes one word of ART's function table, which lies in memory that is read-only after start.
///
/// # Safety
/// `slot` is an aligned, mapped word that other threads only ever read, whole, and `new` is as good
/// for them as `old`.
unsafe fn swap_slot(slot: *mut usize, old: usize, new: usize) -> anyhow::Result<()> {
    let maps = std::fs::read_to_string("/proc/self/maps").context("reading our memory map")?;
    let before = image::protection(&maps, slot as usize).context("JNI table is not mapped")?;
    ensure!(!before.exec, "JNI table is in executable memory");

    // SAFETY: sysconf has no preconditions.
    let page = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) })?;
    let start = (slot as usize & !(page - 1)) as *mut c_void;
    let read_write = libc::PROT_READ | libc::PROT_WRITE;
    // SAFETY: the page is mapped (it holds `slot`), and making it writable takes nothing away from
    // anyone who reads it.
    if !before.write && unsafe { libc::mprotect(start, page, read_write) } != 0 {
        return Err(std::io::Error::last_os_error()).context("JNI table stays read-only");
    }
    // SAFETY: `slot` is aligned and writable now; readers see the old word or the new one.
    let swapped = unsafe { AtomicUsize::from_ptr(slot) }
        .compare_exchange(old, new, Ordering::AcqRel, Ordering::Acquire)
        .is_ok();
    // SAFETY: gives the page back the protection it had.
    if !before.write && unsafe { libc::mprotect(start, page, libc::PROT_READ) } != 0 {
        log::line("JNI table: its page stays writable");
    }
    ensure!(swapped, "JNI table was changed by someone else");
    Ok(())
}

/// In the place of the JNI table's `CallObjectMethodA`.
unsafe extern "system" fn call_object_method_a(
    env: *mut JNIEnv,
    object: jobject,
    method: jmethodID,
    args: *const jvalue,
) -> jobject {
    let Some(hooked) = HOOKED.get() else {
        // The table is changed only after HOOKED is set.
        return ptr::null_mut();
    };
    // SAFETY: the caller's own arguments, for the function it meant to call.
    let original = |args| unsafe { (hooked.call_object)(env, object, method, args) };
    if method as usize != INVOKE.load(Ordering::Acquire) {
        return original(args);
    }
    // SAFETY: `method` is `GuestHost.invoke([B)[B`, so `object` is a GuestHost and `args` holds one
    // `byte[]`; `env` is the caller's, this thread's.
    let decided = catch_unwind(AssertUnwindSafe(|| unsafe {
        on_invoke(hooked, env, object, (*args).l)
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

enum Decision {
    Pass,
    /// A local reference to the frame to send instead.
    Replace(jbyteArray),
    /// `invoke` returns null for a request too: its answer is an event.
    Answered,
}

/// # Safety
/// `env` is the current thread's, `host` a live `GuestHost` and `frame` null or a live `byte[]`.
unsafe fn on_invoke(
    hooked: &Hooked,
    env: *mut JNIEnv,
    host: jobject,
    frame: jbyteArray,
) -> Decision {
    // SAFETY: by the contract above. Nothing else is called while an exception is pending, and the
    // regions stay inside the array's length.
    unsafe {
        if jni!(env, ExceptionCheck) || frame.is_null() {
            return Decision::Pass;
        }
        let len = jni!(env, GetArrayLength, frame);
        let mut header = [0u8; HEADER];
        if (len as usize) < HEADER {
            return Decision::Pass;
        }
        let head = header.as_mut_ptr().cast();
        jni!(env, GetByteArrayRegion, frame, 0, HEADER as i32, head);
        // Learned from every call: the first request may come outside a turn.
        let guest = guest_of(env, host);
        if !hooked.bridge.wants(&header) {
            return Decision::Pass;
        }

        let mut bytes = vec![0u8; len as usize];
        jni!(
            env,
            GetByteArrayRegion,
            frame,
            0,
            len,
            bytes.as_mut_ptr().cast()
        );
        start::answered_route();
        match hooked.bridge.on_invoke(guest, &bytes) {
            Invoke::Pass => Decision::Pass,
            Invoke::Replace(bytes) => match jvm::new_bytes(env, &bytes) {
                Ok(array) => Decision::Replace(array),
                Err(_) => Decision::Pass,
            },
            Invoke::Answer { event } => {
                let sent = guest
                    .context("the guest is not known yet")
                    .and_then(|handle| answer(hooked, env, host, handle, &event));
                match sent {
                    Ok(()) => {
                        count(start::answered_route());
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

fn count(route: Option<String>) {
    let line = lock(&COUNTS).add(route.as_deref().unwrap_or("(no route)"));
    if let Some(line) = line {
        log::line(&line);
    }
}

/// The handle `host` is dispatched with. It is learned from a call made during one of its own
/// `nativeDispatch` turns; a request that comes before the first of those has none.
///
/// # Safety
/// As [`on_invoke`], with no exception pending.
unsafe fn guest_of(env: *mut JNIEnv, host: jobject) -> Option<jlong> {
    let turn = TURN.try_with(Cell::get).unwrap_or(0);
    let mut guests = lock(&GUESTS);
    // SAFETY: a weak reference in the list is live until it is taken out, and IsSameObject takes
    // one; it neither throws nor runs Java.
    let known = guests.handle_of(|&weak| unsafe { jni!(env, IsSameObject, weak as jobject, host) });
    if turn == 0 || known == Some(turn) {
        return known;
    }
    // SAFETY: `host` is live, and no exception is pending.
    let weak = unsafe { jni!(env, NewWeakGlobalRef, host) };
    // SAFETY: as above.
    if unsafe { jvm::clear_exception(env) } || weak.is_null() {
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

/// Queues `event` for `handle` and asks its `GuestHost` for a turn. After an error nothing of it
/// is left, and the request can still go to Java.
///
/// # Safety
/// As [`on_invoke`], with no exception pending.
unsafe fn answer(
    hooked: &Hooked,
    env: *mut JNIEnv,
    host: jobject,
    handle: jlong,
    event: &Vec<u8>,
) -> anyhow::Result<()> {
    let batch = with_events(&[], std::slice::from_ref(event)).context("it makes no batch")?;
    // SAFETY: by the contract above; each reference made here is deleted once, by whoever has it
    // last. `turnFailed` takes no arguments and returns nothing.
    unsafe {
        let local = jvm::new_bytes(env, &batch)?;
        let global = jni!(env, NewGlobalRef, local);
        jni!(env, DeleteLocalRef, local);
        if jvm::clear_exception(env) || global.is_null() {
            bail!("no room for it");
        }
        // A statement of its own: the lock must not be held while Java runs.
        let queued = lock(&GUESTS).queue(handle, global as usize);
        let ticket = match queued {
            Ok(ticket) => ticket,
            Err(global) => {
                jni!(env, DeleteGlobalRef, global as jobject);
                bail!("the guest is gone");
            }
        };
        let turn_failed = hooked.turn_failed as jmethodID;
        jni!(env, CallVoidMethodA, host, turn_failed, ptr::null());
        if jvm::clear_exception(env) {
            let back = lock(&GUESTS).withdraw(ticket);
            // Not there any more: some other turn has already delivered it.
            if let Some(global) = back {
                jni!(env, DeleteGlobalRef, global as jobject);
                bail!("turnFailed threw");
            }
        }
    }
    Ok(())
}

/// # Safety
/// `env` is the current thread's, and `left` came out of [`GUESTS`].
unsafe fn free(env: *mut JNIEnv, left: Left<usize, usize>) {
    // SAFETY: the references are live and nobody else has them any more; both functions may be
    // called with an exception pending.
    unsafe {
        jni!(env, DeleteWeakGlobalRef, left.host as jobject);
        for event in left.events {
            jni!(env, DeleteGlobalRef, event as jobject);
        }
    }
}

/// In the place of `WasmRuntime.nativeDispatch(J[B)Z`.
unsafe extern "system" fn native_dispatch(
    env: *mut JNIEnv,
    class: jclass,
    handle: jlong,
    frame: jbyteArray,
) -> u8 {
    let Some(hooked) = HOOKED.get() else {
        // The natives are bound only after HOOKED is set.
        return 0;
    };
    // SAFETY: ART calls this with the thread's own env and the method's arguments. Only an empty
    // array, a turn without events, is ever exchanged.
    let answer = catch_unwind(|| unsafe {
        let empty = !frame.is_null() && jni!(env, GetArrayLength, frame) == 0;
        if empty {
            lock(&GUESTS).take(handle)
        } else {
            None
        }
    })
    .unwrap_or(None);
    let outer = TURN.try_with(|t| t.replace(handle)).unwrap_or(0);
    let frame = answer.map_or(frame, |global| global as jbyteArray);
    // SAFETY: the host library's own function, with its own arguments or a `byte[]` of ours, which
    // stays referenced until it returns.
    let handled = unsafe { (hooked.dispatch)(env, class, handle, frame) };
    let _ = TURN.try_with(|t| t.set(outer));
    if let Some(global) = answer {
        // SAFETY: taken from the list, so ours alone; allowed with an exception pending.
        unsafe { jni!(env, DeleteGlobalRef, global as jobject) };
    }
    handled
}

/// In the place of `WasmRuntime.nativeDestroy(J)V`: the number may be given to the next guest.
unsafe extern "system" fn native_destroy(env: *mut JNIEnv, class: jclass, handle: jlong) {
    let left = catch_unwind(|| lock(&GUESTS).forget(handle)).unwrap_or(None);
    if let Some(left) = left {
        // SAFETY: ART calls this with the thread's own env, and `left` is ours alone.
        unsafe { free(env, left) };
    }
    if let Some(hooked) = HOOKED.get() {
        // SAFETY: the host library's own function with its own arguments.
        unsafe { (hooked.destroy)(env, class, handle) };
    }
}
