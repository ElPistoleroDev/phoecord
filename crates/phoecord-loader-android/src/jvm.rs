//! Reaching the app's Java VM from native code, and the few JNI calls the loader needs.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.

use std::ffi::{CStr, c_int, c_void};
use std::ptr;

use anyhow::{Context as _, anyhow, bail};
use jni_sys::{
    JNI_OK, JNIEnv, JavaVM, jbyteArray, jclass, jint, jmethodID, jobject, jsize, jstring, jvalue,
};

use crate::image;

/// `p_flags` of a segment that may be read (not in `libc` for Android).
const PF_R: u32 = 4;

/// Calls one function of the JNI table: `jni!(env, NewByteArray, 3)`.
macro_rules! jni {
    ($env:expr, $name:ident $(, $arg:expr)* $(,)?) => {
        ((**$env).v1_6.$name)($env $(, $arg)*)
    };
}
pub(crate) use jni;

/// The process's JavaVM.
pub fn vm() -> anyhow::Result<*mut JavaVM> {
    type GetCreatedVms = unsafe extern "system" fn(*mut *mut JavaVM, jsize, *mut jsize) -> jint;
    const NAME: &CStr = c"JNI_GetCreatedJavaVMs";

    // Public since Android 12; before it only ART's own export is there.
    // SAFETY: both names are NUL-terminated, and dlsym is only asked with a live handle.
    let mut found = unsafe {
        let handle = libc::dlopen(c"libnativehelper.so".as_ptr(), libc::RTLD_NOW);
        if handle.is_null() {
            ptr::null_mut()
        } else {
            libc::dlsym(handle, NAME.as_ptr())
        }
    };
    if found.is_null() {
        found = library_symbol("libart.so", NAME)?;
    }
    // SAFETY: the symbol is JNI's JNI_GetCreatedJavaVMs, whose type the JNI specification fixes.
    let get_created = unsafe { std::mem::transmute::<*mut c_void, GetCreatedVms>(found) };
    let (mut vm, mut count) = (ptr::null_mut(), 0);
    // SAFETY: room for one VM is given, and both pointers are to live locals.
    let status = unsafe { get_created(&mut vm, 1, &mut count) };
    if status != JNI_OK || count < 1 || vm.is_null() {
        bail!("no Java VM in this process");
    }
    Ok(vm)
}

/// The address of the export `name` in a loaded library, whatever linker namespace it is in.
pub fn library_symbol(library: &str, name: &CStr) -> anyhow::Result<*mut c_void> {
    struct Loaded<'a> {
        library: &'a str,
        bias: u64,
        dynamic: Option<u64>,
        /// Readable segments: first address and size, counted from `bias`.
        segments: Vec<(u64, u64)>,
    }

    unsafe extern "C" fn visit(
        info: *mut libc::dl_phdr_info,
        _size: usize,
        out: *mut c_void,
    ) -> c_int {
        // SAFETY: the linker passes a valid record, and `out` is the Loaded below, which nothing
        // else uses during the walk.
        let (info, out) = unsafe { (&*info, &mut *out.cast::<Loaded<'_>>()) };
        if info.dlpi_name.is_null() || info.dlpi_phdr.is_null() {
            return 0;
        }
        // SAFETY: dlpi_name is NUL-terminated.
        let path = unsafe { CStr::from_ptr(info.dlpi_name) }.to_bytes();
        // Mapped straight from the APK, a library's name is `...apk!/lib/arm64-v8a/<library>`.
        if path.rsplit(|&b| b == b'/').next() != Some(out.library.as_bytes()) {
            return 0;
        }
        // SAFETY: the linker reports dlpi_phnum headers at dlpi_phdr.
        let headers =
            unsafe { std::slice::from_raw_parts(info.dlpi_phdr, usize::from(info.dlpi_phnum)) };
        out.bias = info.dlpi_addr;
        for h in headers {
            match h.p_type {
                libc::PT_DYNAMIC => out.dynamic = Some(h.p_vaddr),
                libc::PT_LOAD if h.p_flags & PF_R != 0 => {
                    out.segments.push((h.p_vaddr, h.p_memsz));
                }
                _ => {}
            }
        }
        1
    }

    let mut loaded = Loaded {
        library,
        bias: 0,
        dynamic: None,
        segments: Vec::new(),
    };
    // SAFETY: `visit` has the callback's type and only uses `loaded` through the pointer.
    unsafe { libc::dl_iterate_phdr(Some(visit), (&raw mut loaded).cast()) };
    let dynamic = loaded
        .dynamic
        .with_context(|| format!("{library} is not loaded"))?;

    let read = |at: u64, out: &mut [u8]| {
        let len = out.len() as u64;
        let inside = loaded
            .segments
            .iter()
            .any(|&(start, size)| at >= start && at - start <= size && size - (at - start) >= len);
        if inside {
            // SAFETY: the range is inside a readable segment of a library that is never unloaded
            // (ART, and Discord's host, which JNI keeps for the life of the app).
            unsafe {
                ptr::copy_nonoverlapping(
                    (loaded.bias + at) as *const u8,
                    out.as_mut_ptr(),
                    out.len(),
                );
            }
        }
        inside
    };
    image::symbol(dynamic, name.to_bytes(), &read)
        .map(|at| (loaded.bias + at) as *mut c_void)
        .with_context(|| format!("{library} has no {}", name.to_string_lossy()))
}

/// This thread's attachment to the VM. ART aborts the app when a thread ends still attached.
pub struct Attached {
    vm: *mut JavaVM,
    pub env: *mut JNIEnv,
}

impl Attached {
    /// # Safety
    /// `vm` is the live VM, and this thread is a new one that is not attached yet.
    pub unsafe fn new(vm: *mut JavaVM) -> anyhow::Result<Attached> {
        let mut env = ptr::null_mut();
        // SAFETY: `vm` is live by the contract above; a null argument block means the defaults.
        // As a daemon the thread never holds up the VM's own shutdown.
        let status =
            unsafe { ((**vm).v1_4.AttachCurrentThreadAsDaemon)(vm, &mut env, ptr::null_mut()) };
        if status != JNI_OK || env.is_null() {
            bail!("the VM refused our thread ({status})");
        }
        Ok(Attached {
            vm,
            env: env.cast(),
        })
    }
}

impl Drop for Attached {
    fn drop(&mut self) {
        // SAFETY: `new` attached this thread, and it has no Java frames of its own.
        unsafe { ((**self.vm).v1_2.DetachCurrentThread)(self.vm) };
    }
}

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
unsafe fn checked<T>(env: *mut JNIEnv, value: *mut T, what: &str) -> anyhow::Result<*mut T> {
    // SAFETY: by the contract above.
    if unsafe { clear_exception(env) } || value.is_null() {
        return Err(anyhow!("no {what}"));
    }
    Ok(value)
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

/// # Safety
/// `env` is the current thread's, with no exception pending, and `string` a live `String`.
pub unsafe fn read_string(env: *mut JNIEnv, string: jstring) -> anyhow::Result<String> {
    // SAFETY: by the contract above; the characters are NUL-terminated and released after the
    // copy.
    unsafe {
        let chars = jni!(env, GetStringUTFChars, string, ptr::null_mut());
        let chars = checked(env, chars.cast_mut(), "string")?;
        let owned = CStr::from_ptr(chars).to_string_lossy().into_owned();
        jni!(env, ReleaseStringUTFChars, string, chars);
        Ok(owned)
    }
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
