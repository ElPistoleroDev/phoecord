//! Our place on the bridge between Phoenix's Rust and its Java. What is done with the calls that
//! come by is in `calls.rs`.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! - **Rust to Java.** Discord's host library calls `GuestHost.invoke([B)[B` through
//!   `CallObjectMethodA` of ART's JNI function table, which all threads share. That one entry is
//!   replaced; every other method that goes through it costs one comparison. Drawing operations
//!   come the same way, or through `CallVoidMethodA` (`GuestHost.applyOps([BI)V`), which
//!   [`watch_drawing`] replaces for the settings page (5.4.1).
//! - **Java to Rust.** `WasmRuntime.nativeDispatch(J[B)Z` and `nativeDestroy(J)V` are bound by the
//!   names of the host library's exports. `RegisterNatives` binds them to ours, which call those
//!   exports.

use std::ffi::{CStr, c_void};
use std::mem::offset_of;
use std::ptr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context as _, bail, ensure};
use jni_sys::{
    JNI_OK, JNIEnv, JNINativeInterface__1_6, JNINativeMethod, jbyteArray, jclass, jlong, jmethodID,
    jobject, jvalue,
};
use phoecord_android_bridge::Bridge;

use crate::calls::{Calls, Destroy, Dispatch, Originals};
use crate::env::{self, clear_exception, jni};
use crate::{image, jvm, log};

const HOST_LIBRARY: &str = "liblibdiscord_wasm_host.so";

/// Everything the replaced functions need, set before the first of them can run.
static CALLS: OnceLock<Calls> = OnceLock::new();
/// `GuestHost.invoke`'s method id. Zero until everything is in place, which no method has.
static INVOKE: AtomicUsize = AtomicUsize::new(0);
/// `GuestHost.applyOps`'s, the same way.
static APPLY_OPS: AtomicUsize = AtomicUsize::new(0);

const GUEST_HOST: &CStr = c"com.discord.nativeapp.leyline.bridge.GuestHost";

/// Looks everything up, then changes the natives, then the table. A failure leaves both as they
/// were.
///
/// # Safety
/// `env` is the current thread's, with no exception pending, and `loader` a live `ClassLoader`.
pub unsafe fn install(
    env: *mut JNIEnv,
    loader: jobject,
    bridge: Bridge,
) -> anyhow::Result<&'static Calls> {
    // SAFETY: by the contract above; every id is used with the class it was looked up on, and the
    // exports have the types their Java declarations give them.
    unsafe {
        let guest_host = app_class(env, loader, GUEST_HOST)?;
        let runtime = app_class(
            env,
            loader,
            c"com.discord.nativeapp.leyline.bridge.WasmRuntime",
        )?;
        let invoke = env::method(env, guest_host, c"invoke", c"([B)[B")?;
        let turn_failed = env::method(env, guest_host, c"turnFailed", c"()V")?;
        let dispatch = jvm::library_symbol(
            HOST_LIBRARY,
            c"Java_com_discord_nativeapp_leyline_bridge_WasmRuntime_nativeDispatch",
        )?;
        let destroy = jvm::library_symbol(
            HOST_LIBRARY,
            c"Java_com_discord_nativeapp_leyline_bridge_WasmRuntime_nativeDestroy",
        )?;
        let slot = slot(env, offset_of!(JNINativeInterface__1_6, CallObjectMethodA));

        let originals = Originals {
            call_object: (**env).v1_6.CallObjectMethodA,
            call_void: (**env).v1_6.CallVoidMethodA,
            dispatch: std::mem::transmute::<*mut c_void, Dispatch>(dispatch),
            destroy: std::mem::transmute::<*mut c_void, Destroy>(destroy),
            turn_failed: turn_failed as usize,
            invoke: invoke as usize,
            // The first thread of a process has the process's own number.
            on_main: || libc::gettid() == libc::getpid(),
        };
        let original = originals.call_object as usize;
        let calls = Calls::new(Box::new(bridge), originals);
        ensure!(CALLS.set(calls).is_ok(), "installed twice");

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
    CALLS.get().context("nothing installed")
}

/// Lets the settings page see the drawing operations that go through `applyOps`. Without them it
/// must not be shown: it would not know what is on the screen.
///
/// # Safety
/// As [`install`], which has to have worked.
pub unsafe fn watch_drawing(env: *mut JNIEnv, loader: jobject) -> anyhow::Result<()> {
    let calls = CALLS.get().context("nothing installed")?;
    let original = calls.originals.call_void as usize;
    // SAFETY: by the contract above; the slot's new function has the type of the old one, and
    // passes everything on until APPLY_OPS is set.
    unsafe {
        let guest_host = app_class(env, loader, GUEST_HOST)?;
        let apply_ops = env::method(env, guest_host, c"applyOps", c"([BI)V")?;
        let slot = slot(env, offset_of!(JNINativeInterface__1_6, CallVoidMethodA));
        swap_slot(slot, original, call_void_method_a as *const () as usize)?;
        APPLY_OPS.store(apply_ops as usize, Ordering::Release);
    }
    Ok(())
}

/// The word of ART's function table at `offset`.
///
/// # Safety
/// `env` is the current thread's, and `offset` that of a function in the table.
unsafe fn slot(env: *mut JNIEnv, offset: usize) -> *mut usize {
    // SAFETY: by the contract above it is inside the table `env` points to.
    unsafe { (*env).cast::<u8>().add(offset).cast::<usize>().cast_mut() }
}

/// One of Discord's classes. `loadClass` does not run its static initialiser.
///
/// # Safety
/// As [`install`].
unsafe fn app_class(env: *mut JNIEnv, loader: jobject, name: &CStr) -> anyhow::Result<jclass> {
    // SAFETY: by the contract above; `loadClass` takes one string and returns a class.
    unsafe {
        let class = env::system_class(env, c"java/lang/ClassLoader")?;
        let load = env::method(
            env,
            class,
            c"loadClass",
            c"(Ljava/lang/String;)Ljava/lang/Class;",
        )?;
        let text = jni!(env, NewStringUTF, name.as_ptr());
        if clear_exception(env) || text.is_null() {
            bail!("no room for a class name");
        }
        env::call(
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
        if clear_exception(env) || status != JNI_OK {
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
    let Some(calls) = CALLS.get() else {
        // The table is changed only after CALLS is set.
        return ptr::null_mut();
    };
    if method as usize != INVOKE.load(Ordering::Acquire) {
        // SAFETY: the caller's own arguments, for the function it meant to call.
        return unsafe { (calls.originals.call_object)(env, object, method, args) };
    }
    // SAFETY: `method` is `GuestHost.invoke([B)[B`, so `object` is a GuestHost and `args` holds one
    // `byte[]`; `env` is the caller's, this thread's.
    unsafe { calls.invoke(env, object, method, args) }
}

/// In the place of the JNI table's `CallVoidMethodA`.
unsafe extern "system" fn call_void_method_a(
    env: *mut JNIEnv,
    object: jobject,
    method: jmethodID,
    args: *const jvalue,
) {
    let Some(calls) = CALLS.get() else {
        // The table is changed only after CALLS is set.
        return;
    };
    if method as usize != APPLY_OPS.load(Ordering::Acquire) {
        // SAFETY: the caller's own arguments, for the function it meant to call.
        return unsafe { (calls.originals.call_void)(env, object, method, args) };
    }
    // SAFETY: `method` is `GuestHost.applyOps([BI)V`, so `object` is a GuestHost and `args` holds
    // a `byte[]` and an `int`; `env` is the caller's, this thread's.
    unsafe { calls.apply_ops(env, object, method, args) }
}

/// In the place of `WasmRuntime.nativeDispatch(J[B)Z`.
unsafe extern "system" fn native_dispatch(
    env: *mut JNIEnv,
    class: jclass,
    handle: jlong,
    frame: jbyteArray,
) -> u8 {
    match CALLS.get() {
        // SAFETY: ART calls this with the thread's own env and the method's arguments.
        Some(calls) => unsafe { calls.dispatch(env, class, handle, frame) },
        // The natives are bound only after CALLS is set.
        None => 0,
    }
}

/// In the place of `WasmRuntime.nativeDestroy(J)V`.
unsafe extern "system" fn native_destroy(env: *mut JNIEnv, class: jclass, handle: jlong) {
    if let Some(calls) = CALLS.get() {
        // SAFETY: as in `native_dispatch`.
        unsafe { calls.destroy(env, class, handle) };
    }
}
