//! From the constructor to a running engine: everything here happens on a thread of ours, before
//! anything of Discord's is changed. The first step that fails ends it, with one line in the log.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, bail};
use jni_sys::{JNIEnv, jobject};
use phoecord_android_bridge::{Bridge, Names};
use phoecord_core::EventKind;
use phoecord_plugin_runtime::Chain;
use phoecord_transport::Engine;
use phoecord_transport::config::Config;
use phoecord_transport::host::{NoNetwork, Shared};

use crate::jvm::{self, Attached, jni};
use crate::{hooks, log};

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
            .name("phoecord-start".into())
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

    let names = names(&app.base_apk).context("table of names")?;
    log::line("start: table of names");

    let bridge = Bridge::new(names, engine(&app.files));
    log::line("start: engine");

    // SAFETY: `env` is this thread's, with no exception pending; `loader` is a live reference
    // that `app` got on it.
    unsafe { hooks::install(env, app.loader, bridge) }.context("bridge")?;
    log::line("engine ready, on the bridge");
    Ok(())
}

struct App {
    /// The class loader that knows Discord's classes; a local reference of this thread.
    loader: jobject,
    files: PathBuf,
    base_apk: PathBuf,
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
        let activity_thread = jvm::system_class(env, c"android/app/ActivityThread")?;
        let current = jni!(
            env,
            GetStaticMethodID,
            activity_thread,
            c"currentApplication".as_ptr(),
            c"()Landroid/app/Application;".as_ptr()
        );
        if jvm::clear_exception(env) || current.is_null() {
            bail!("no method currentApplication");
        }
        let asked = Instant::now();
        let application = loop {
            let found = jni!(
                env,
                CallStaticObjectMethodA,
                activity_thread,
                current,
                std::ptr::null()
            );
            if !jvm::clear_exception(env) && !found.is_null() {
                break found;
            }
            if asked.elapsed() > APPLICATION_WAIT {
                bail!("none after {} s", APPLICATION_WAIT.as_secs());
            }
            std::thread::sleep(Duration::from_millis(20));
        };

        let context = jvm::system_class(env, c"android/content/Context")?;
        let get = |name, signature, what| {
            let method = jvm::method(env, context, name, signature)?;
            jvm::call(env, application, method, &[], what)
        };
        let loader = get(
            c"getClassLoader",
            c"()Ljava/lang/ClassLoader;",
            "class loader",
        )?;
        let files = get(c"getFilesDir", c"()Ljava/io/File;", "files folder")?;
        let base_apk = get(c"getPackageCodePath", c"()Ljava/lang/String;", "APK path")?;
        let file = jvm::system_class(env, c"java/io/File")?;
        let path = jvm::method(env, file, c"getPath", c"()Ljava/lang/String;")?;
        let files = jvm::call(env, files, path, &[], "files folder path")?;
        Ok(App {
            loader,
            files: jvm::read_string(env, files)?.into(),
            base_apk: jvm::read_string(env, base_apk)?.into(),
        })
    }
}

/// NAMES GO HERE: `phoecord-android-bridge` is getting a constructor that reads this build's
/// numbers from `base_apk`; call it in place of the empty table.
fn names(_base_apk: &Path) -> anyhow::Result<Names> {
    Ok(Names {})
}

/// The engine with NoTrack alone. Its settings are the defaults, which have NoTrack on; reading
/// and saving them comes with the switches, 5.2.3.
fn engine(files: &Path) -> Engine {
    let shared = Shared::with_network_and_notifier(
        files.join("phoecord").join("plugins"),
        Arc::new(NoNetwork),
        Box::new(|title, _| log::line(&format!("notice: {title}"))),
    );
    // Left unset, the engine asks the way a desktop is asked.
    shared.set_os_language(Some("en".into()));
    let chain = Chain::new(vec![Box::new(phoecord_plugins::no_track::NoTrack::new())]);
    let engine = Engine::new(chain, shared, Config::default());
    engine.chain.set_observer(Some(Arc::new(|run| {
        if let EventKind::RestRequest { route, .. } = run.kind
            && run.verdict.starts_with("reply")
        {
            ANSWERED.with(|r| *r.borrow_mut() = Some((*route).to_owned()));
        }
    })));
    engine
}

thread_local! {
    /// The route a plugin has just answered on this thread. The bridge says only that there is an
    /// answer, and the log counts them by route.
    static ANSWERED: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The route of the last answer on this thread, once.
pub fn answered_route() -> Option<String> {
    ANSWERED.with(|r| r.borrow_mut().take())
}
