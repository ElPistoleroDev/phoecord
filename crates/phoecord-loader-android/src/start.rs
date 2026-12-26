//! From the constructor to a running engine: everything here happens on a thread of ours, before
//! anything of Discord's is changed. The first step that fails ends it, with one line in the log.
//! Afterwards the same thread fires the plugins' timers.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, anyhow, bail};
use jni_sys::{JNIEnv, jobject, jvalue};
use phoecord_android_bridge::{Names, view_names};

use crate::calls::Calls;
use crate::env::{self, checked, clear_exception, jni};
use crate::jvm::{self, Attached};
use crate::starts::{self, Exit};
use crate::{engine, hooks, log, notices, watch};

/// How long the app may take to make its `Application` object.
const APPLICATION_WAIT: Duration = Duration::from_secs(30);

/// Runs when the dynamic linker loads this library, before `libapp.so`'s own code: an ELF
/// `.init_array` entry, the same mechanism `ctor`-style crates use, written out by hand.
#[used]
#[unsafe(link_section = ".init_array")]
static INIT: extern "C" fn() = on_load;

extern "C" fn on_load() {
    // A constructor must never unwind into the dynamic linker.
    let _ = catch_unwind(|| {
        log::line(&format!("alive, pid {}", std::process::id()));
        // The linker's lock is held here, so nothing else is done on this thread: our own waits
        // in its first `dlopen` until the library has finished loading.
        let started = std::thread::Builder::new()
            .name("phoecord".into())
            .spawn(|| {
                if catch_unwind(AssertUnwindSafe(run)).is_err() {
                    log::line("start failed: panic; Discord runs without us");
                }
            });
        if started.is_err() {
            log::line("start failed: no thread; Discord runs without us");
        }
    });
}

fn run() {
    if let Err(e) = start() {
        log::line(&format!("start failed: {e:#}; Discord runs without us"));
    }
}

fn start() -> anyhow::Result<()> {
    let vm = jvm::vm().context("Java VM")?;
    // SAFETY: `vm` is the process's VM, and this thread was made by `on_load` a moment ago.
    let attached = unsafe { Attached::new(vm) }.context("Java VM")?;
    let env = attached.env;
    log::line("start: Java VM");

    // SAFETY: `env` is this thread's, and nothing before this line left an exception.
    let app = unsafe { app(env) }.context("application")?;
    log::line("start: application");

    let names = Names::from_apk(&app.base_apk).context("table of names")?;
    log::line("start: table of names");

    // SAFETY: `env` is this thread's, with no exception pending, and `app.object` live on it.
    let exits = unsafe { exits(env, app.object) }.unwrap_or_else(|e| {
        log::line(&format!("how the last start ended is unknown: {e:#}"));
        Vec::new()
    });
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let file = app.files.join("phoecord").join("starts.json");
    let all_off =
        starts::begin(&file, std::process::id() as i32, now, &exits).unwrap_or_else(|e| {
            log::line(&format!("this start is not counted: {e:#}"));
            false
        });
    if all_off {
        log::line(
            "two bad starts in a row: all plugins are off, /phoecord toggle brings them back",
        );
    }

    let bridge = engine::bridge(names, &app.files, all_off).context("engine")?;
    log::line("start: engine");

    // SAFETY: `env` is this thread's, with no exception pending; `loader` is a live reference
    // that `app` got on it.
    let calls = unsafe { hooks::install(env, app.loader, bridge) }.context("bridge")?;
    log::line("engine ready, on the bridge");
    // For the one who has set it: a property that cannot be read says nothing at all.
    let record = watch::asked();
    if record == Some(false) {
        log::line("screens: off");
    }
    // SAFETY: as above.
    let page = unsafe { page(env, &app, calls, all_off, record == Some(true)) };
    // The plugins work without it, and `/phoecord` switches them.
    log::line(&match page {
        Ok(()) => "settings page: ready".to_string(),
        Err(e) => format!("no settings page: {e:#}"),
    });
    if record == Some(true) && !calls.watch.started() {
        log::line("screens: off, the drawing cannot be watched (see the line before)");
    }
    if let Err(e) = start_asking(calls) {
        log::line(&format!("plugins cannot ask Discord: {e:#}"));
    }
    if let Err(e) = start_notices() {
        log::line(&format!("notices of plugins are not shown: {e:#}"));
    }
    // SAFETY: as above. The thread stays attached: `attached` lives as long as the loop does.
    unsafe { calls.run_timers(env) }
}

/// Starts the thread on which plugins wait for Discord's answers (5.4.2).
fn start_asking(calls: &'static Calls) -> anyhow::Result<()> {
    let started = std::thread::Builder::new().name("phoecord-asks".into());
    started.spawn(|| {
        let run = || -> anyhow::Result<()> {
            // SAFETY: this is the process's VM, and the thread is new.
            let attached = unsafe { Attached::new(jvm::vm()?) }?;
            // SAFETY: `env` is this thread's, which stays attached: `attached` lives as long as
            // the loop does.
            unsafe { calls.run_asking(attached.env) }
        };
        match catch_unwind(AssertUnwindSafe(run)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => log::line(&format!("plugins cannot ask Discord: {e:#}")),
            Err(_) => log::line("plugins cannot ask Discord: panic"),
        }
    })?;
    Ok(())
}

/// Starts the thread that shows what plugins say as notifications (5.4.2).
fn start_notices() -> anyhow::Result<()> {
    let started = std::thread::Builder::new().name("phoecord-notes".into());
    started.spawn(|| {
        let run = || -> anyhow::Result<()> {
            // SAFETY: this is the process's VM, and the thread is new.
            let attached = unsafe { Attached::new(jvm::vm()?) }?;
            // SAFETY: `env` is this thread's, with no exception pending. It stays attached, and
            // the reference to the application live, for as long as the loop runs.
            unsafe {
                let app = application(attached.env)?;
                notices::run(attached.env, app)
            }
        };
        match catch_unwind(AssertUnwindSafe(run)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => log::line(&format!("notices of plugins are not shown: {e:#}")),
            Err(_) => log::line("notices of plugins are not shown: panic"),
        }
    })?;
    Ok(())
}

/// Lets PhoeCord into Discord's settings (5.4.1), and with `record` starts the recorder of
/// 5.4.3, which sees the same drawing.
///
/// # Safety
/// `env` is this thread's, with no exception pending, and `app` was got on it.
unsafe fn page(
    env: *mut JNIEnv,
    app: &App,
    calls: &Calls,
    all_off: bool,
    record: bool,
) -> anyhow::Result<()> {
    if all_off {
        bail!("two bad starts in a row, and it may be the reason");
    }
    // SAFETY: by the contract above; `calls` is there, so `install` has worked.
    unsafe { hooks::watch_drawing(env, app.loader) }.context("applyOps")?;
    let names = view_names(&app.base_apk)?;
    // First: it is of use just when the page does not find its names.
    if record {
        calls.watch.start(&names);
    }
    calls.show_page(&names).map_err(|e| anyhow!(e))
}

struct App {
    /// The `Application`; a local reference of this thread, as is `loader`.
    object: jobject,
    /// The class loader that knows Discord's classes; a local reference of this thread.
    loader: jobject,
    files: PathBuf,
    base_apk: PathBuf,
}

/// The running `Application`, once there is one, as a local reference.
///
/// # Safety
/// `env` is the current thread's, with no exception pending.
unsafe fn application(env: *mut JNIEnv) -> anyhow::Result<jobject> {
    // SAFETY: the method is looked up on the class it is used with and takes nothing, and no
    // exception stays behind.
    unsafe {
        let activity_thread = env::system_class(env, c"android/app/ActivityThread")?;
        let current = jni!(
            env,
            GetStaticMethodID,
            activity_thread,
            c"currentApplication".as_ptr(),
            c"()Landroid/app/Application;".as_ptr()
        );
        if clear_exception(env) || current.is_null() {
            bail!("no method currentApplication");
        }
        let asked = Instant::now();
        loop {
            let found = jni!(
                env,
                CallStaticObjectMethodA,
                activity_thread,
                current,
                std::ptr::null()
            );
            if !clear_exception(env) && !found.is_null() {
                return Ok(found);
            }
            if asked.elapsed() > APPLICATION_WAIT {
                bail!("none after {} s", APPLICATION_WAIT.as_secs());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Asks the running `Application`, once there is one.
///
/// # Safety
/// `env` is the current thread's, with no exception pending.
unsafe fn app(env: *mut JNIEnv) -> anyhow::Result<App> {
    // SAFETY: every id is looked up on the class it is used with and has the signature it is
    // called by, and each helper leaves no exception behind. The local references are few and go
    // when the thread detaches.
    unsafe {
        let application = application(env)?;
        let context = env::system_class(env, c"android/content/Context")?;
        let get = |name, signature, what| {
            let method = env::method(env, context, name, signature)?;
            env::call(env, application, method, &[], what)
        };
        let loader = get(
            c"getClassLoader",
            c"()Ljava/lang/ClassLoader;",
            "class loader",
        )?;
        let files = get(c"getFilesDir", c"()Ljava/io/File;", "files folder")?;
        let base_apk = get(c"getPackageCodePath", c"()Ljava/lang/String;", "APK path")?;
        let file = env::system_class(env, c"java/io/File")?;
        let path = env::method(env, file, c"getPath", c"()Ljava/lang/String;")?;
        let files = env::call(env, files, path, &[], "files folder path")?;
        Ok(App {
            object: application,
            loader,
            files: jvm::read_string(env, files)?.into(),
            base_apk: jvm::read_string(env, base_apk)?.into(),
        })
    }
}

/// How the app's last processes ended, the newest first. An error on Android 9 and 10, which do
/// not keep it.
///
/// # Safety
/// `env` is the current thread's, with no exception pending, and `application` live on it.
unsafe fn exits(env: *mut JNIEnv, application: jobject) -> anyhow::Result<Vec<Exit>> {
    /// Discord has a few processes of its own; the last start is among the newest.
    const ASKED: i32 = 16;
    // SAFETY: every id is looked up on the class it is used with and has the signature it is
    // called by, and no exception stays behind. The local references are few and go when the
    // thread detaches.
    unsafe {
        let context = env::system_class(env, c"android/content/Context")?;
        let manager = env::system_class(env, c"android/app/ActivityManager")?;
        let ask = env::method(
            env,
            manager,
            c"getHistoricalProcessExitReasons",
            c"(Ljava/lang/String;II)Ljava/util/List;",
        )?;
        let info = env::system_class(env, c"android/app/ApplicationExitInfo")?;
        let pid = env::method(env, info, c"getPid", c"()I")?;
        let reason = env::method(env, info, c"getReason", c"()I")?;
        let at = env::method(env, info, c"getTimestamp", c"()J")?;
        let list = env::system_class(env, c"java/util/List")?;
        let size = env::method(env, list, c"size", c"()I")?;
        let get = env::method(env, list, c"get", c"(I)Ljava/lang/Object;")?;

        let service = env::method(
            env,
            context,
            c"getSystemService",
            c"(Ljava/lang/String;)Ljava/lang/Object;",
        )?;
        let name = jni!(env, NewStringUTF, c"activity".as_ptr());
        let name = checked(env, name, "string")?;
        let service = env::call(env, application, service, &[jvalue { l: name }], "manager")?;
        // A null package name means our own.
        let args = [
            jvalue {
                l: std::ptr::null_mut(),
            },
            jvalue { i: 0 },
            jvalue { i: ASKED },
        ];
        let found = env::call(env, service, ask, &args, "list of exits")?;
        let count = jni!(env, CallIntMethodA, found, size, std::ptr::null());
        if clear_exception(env) {
            bail!("the list of exits has no size");
        }
        let mut exits = Vec::new();
        for i in 0..count {
            let one = env::call(env, found, get, &[jvalue { i }], "exit")?;
            let exit = Exit {
                pid: jni!(env, CallIntMethodA, one, pid, std::ptr::null()),
                reason: jni!(env, CallIntMethodA, one, reason, std::ptr::null()),
                at: jni!(env, CallLongMethodA, one, at, std::ptr::null()) as u64,
            };
            if clear_exception(env) {
                bail!("an exit cannot be read");
            }
            exits.push(exit);
        }
        Ok(exits)
    }
}
