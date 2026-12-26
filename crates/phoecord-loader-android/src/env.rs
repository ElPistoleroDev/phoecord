//! The few calls of the JNI function table that everything here needs.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.

use std::ffi::CStr;

use anyhow::{Context as _, anyhow, bail};
use jni_sys::{JNIEnv, jbyteArray, jclass, jmethodID, jobject, jsize, jvalue};

/// Calls one function of the JNI table: `jni!(env, NewByteArray, 3)`.
macro_rules! jni {
    ($env:expr, $name:ident $(, $arg:expr)* $(,)?) => {
        ((**$env).v1_6.$name)($env $(, $arg)*)
    };
}
pub(crate) use jni;

/// Clears an exception one of **our own** calls raised; `true` when there was one. Only for use
/// where none was pending before the call.
///
/// # Safety
/// `env` is the current thread's.
pub unsafe fn clear_exception(env: *mut JNIEnv) -> bool {
    // SAFETY: both functions may be called with an exception pending.
    unsafe {
        let pending = jni!(env, ExceptionCheck);
        if pending {
            jni!(env, ExceptionClear);
        }
        pending
    }
}

/// `value` unless our own call failed: null or an exception, which is cleared.
///
/// # Safety
/// `env` is the current thread's, and `value` is the result of the last call on it.
pub unsafe fn checked<T>(env: *mut JNIEnv, value: *mut T, what: &str) -> anyhow::Result<*mut T> {
    // SAFETY: by the contract above.
    if unsafe { clear_exception(env) } || value.is_null() {
        return Err(anyhow!("no {what}"));
    }
    Ok(value)
}

/// A new `byte[]` with `bytes`, as a local reference the caller deletes.
///
/// # Safety
/// `env` is the current thread's, with no exception pending.
pub unsafe fn new_bytes(env: *mut JNIEnv, bytes: &[u8]) -> anyhow::Result<jbyteArray> {
    let len = jsize::try_from(bytes.len()).context("too long for a Java array")?;
    // SAFETY: by the contract above; the region is exactly the new array's and `bytes`'s length.
    unsafe {
        let array = jni!(env, NewByteArray, len);
        let array = checked(env, array, "room for a byte array")?;
        jni!(
            env,
            SetByteArrayRegion,
            array,
            0,
            len,
            bytes.as_ptr().cast()
        );
        Ok(array)
    }
}

/// The bytes of `array` from its first to its `len`th.
///
/// # Safety
/// `env` is the current thread's, with no exception pending, and `array` a live `byte[]`.
pub unsafe fn read_bytes(
    env: *mut JNIEnv,
    array: jbyteArray,
    len: usize,
) -> anyhow::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len)?;
    bytes.resize(len, 0u8);
    let count = jsize::try_from(len).context("too long for a Java array")?;
    // SAFETY: by the contract above; `bytes` has room for `count`, and ART checks the range
    // against the array.
    unsafe {
        let to = bytes.as_mut_ptr().cast();
        jni!(env, GetByteArrayRegion, array, 0, count, to);
        if clear_exception(env) {
            bail!("the array is shorter than {len}");
        }
    }
    Ok(bytes)
}

/// A class of the system, which is all a thread of ours can find by name.
///
/// # Safety
/// `env` is the current thread's, with no exception pending.
pub unsafe fn system_class(env: *mut JNIEnv, name: &CStr) -> anyhow::Result<jclass> {
    // SAFETY: by the contract above; the name is NUL-terminated.
    unsafe {
        let class = jni!(env, FindClass, name.as_ptr());
        checked(env, class, &name.to_string_lossy())
    }
}

/// # Safety
/// `env` is the current thread's, with no exception pending, and `class` a live class.
pub unsafe fn method(
    env: *mut JNIEnv,
    class: jclass,
    name: &CStr,
    signature: &CStr,
) -> anyhow::Result<jmethodID> {
    // SAFETY: by the contract above; both strings are NUL-terminated.
    unsafe {
        let method = jni!(env, GetMethodID, class, name.as_ptr(), signature.as_ptr());
        checked(env, method, &format!("method {}", name.to_string_lossy()))
    }
}

/// Calls a method that returns an object; null counts as a miss.
///
/// # Safety
/// `env` is the current thread's, with no exception pending; `method` is one of `object`'s, takes
/// exactly `args` and returns an object.
pub unsafe fn call(
    env: *mut JNIEnv,
    object: jobject,
    method: jmethodID,
    args: &[jvalue],
    what: &str,
) -> anyhow::Result<jobject> {
    // SAFETY: by the contract above.
    unsafe {
        let result = jni!(env, CallObjectMethodA, object, method, args.as_ptr());
        checked(env, result, what)
    }
}
