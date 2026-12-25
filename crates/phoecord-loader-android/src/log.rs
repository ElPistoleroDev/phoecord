//! Our own log. It never gets headers, bodies, tokens or full addresses: callers pass step names,
//! errors of our own and routes without their query.

use std::ffi::{CString, c_char, c_int, c_void};
use std::io::Write as _;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// The app's private folder, written out because the first line comes before there is a `Context`
/// to ask for it. Reading it back takes root or a debuggable APK, so every line also goes to
/// logcat: `adb logcat -s PhoeCord`.
const LOG_PATH: &str = "/data/data/com.discord/files/phoecord_loader.log";
const TAG: &std::ffi::CStr = c"PhoeCord";
const INFO: c_int = 4;

/// Errors (missing folder, no permission) are swallowed on purpose: a loader that cannot log must
/// still let Discord run.
pub fn line(text: &str) {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(LOG_PATH)
    {
        let _ = writeln!(file, "{since_epoch} phoecord loader: {text}");
    }
    if let (Some(write), Ok(text)) = (system_log(), CString::new(text)) {
        // SAFETY: `write` is the system's `__android_log_write`, and both strings are
        // NUL-terminated and outlive the call.
        unsafe { write(INFO, TAG.as_ptr(), text.as_ptr()) };
    }
}

type LogWrite = unsafe extern "C" fn(c_int, *const c_char, *const c_char) -> c_int;

/// `libapp.so`'s only import from the `liblog.so` it thinks it still has.
///
/// # Safety
/// Called by Discord's own code with whatever `tag`/`text` pointers Android logging always takes
/// (non-null, NUL-terminated, valid for the call's duration); forwarded unchanged.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __android_log_write(
    prio: c_int,
    tag: *const c_char,
    text: *const c_char,
) -> c_int {
    match system_log() {
        // SAFETY: system_log only returns the system liblog.so's own __android_log_write, and
        // tag/text carry the caller's contract above.
        Some(write) => unsafe { write(prio, tag, text) },
        None => 0,
    }
}

/// The system `liblog.so`'s real `__android_log_write`, found once by name (this library having
/// taken the `liblog.so` *name* in `libapp.so`'s needed list, not the library itself).
fn system_log() -> Option<LogWrite> {
    static REAL: OnceLock<Option<LogWrite>> = OnceLock::new();
    *REAL.get_or_init(|| {
        // SAFETY: both names are NUL-terminated literals, and each result is checked for null
        // before use; the symbol has the type `LogWrite` declares.
        unsafe {
            let handle = libc::dlopen(c"liblog.so".as_ptr(), libc::RTLD_NOW);
            if handle.is_null() {
                return None;
            }
            let sym = libc::dlsym(handle, c"__android_log_write".as_ptr());
            (!sym.is_null()).then(|| std::mem::transmute::<*mut c_void, LogWrite>(sym))
        }
    })
}
