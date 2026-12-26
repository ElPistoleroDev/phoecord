//! What a plugin says through `Host::notify`, as a notification of Android's (5.4.2).
//!
//! A plugin speaks on Discord's thread and with `Calls::order` held, so [`put`] only leaves the
//! notice in a short queue. A thread of ours takes it from there and asks Android ([`show`]):
//! only public classes of the system, nothing of Discord's. Whatever goes wrong there costs that
//! notice and a line in the log, which never has the text of one: it may quote a message.

use std::collections::VecDeque;
use std::ffi::CStr;
use std::ptr;
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, bail};
use jni_sys::{JNI_OK, JNIEnv, jobject, jsize, jvalue};
use phoecord_transport::host::RateLimiter;

use crate::counts::Counts;
use crate::env::{call, checked, clear_exception, jni, method, system_class};
use crate::log;

/// How many notices all plugins together may show in [`WINDOW`]. Each alone has the desktop's
/// limit of 5 as well (`Shared`).
const MOST: usize = 10;
const WINDOW: Duration = Duration::from_secs(60);
/// So many of ours stand in the shade, then a new one takes the oldest one's place. Android keeps
/// 50 for the whole app, and Discord needs them for its own.
const KEPT: i32 = 10;
/// The longest title and text, in characters.
const TITLE: usize = 200;
const BODY: usize = 1000;

/// The channel in Android's settings, under Discord's notifications. Its name is not translated.
const CHANNEL: &str = "phoecord";
const CHANNEL_NAME: &str = "PhoeCord";
/// With the tag our numbers cannot meet Discord's.
const TAG: &str = "phoecord";

// Constants of the SDK.
/// `NotificationManager.IMPORTANCE_HIGH`: it shows on top of Discord too, which is open whenever a
/// plugin has something to say.
const IMPORTANCE_HIGH: i32 = 4;
/// `android.R.drawable.stat_notify_chat`. An icon of the system's is in every process; with one
/// that is not found Android would end the app.
const ICON: i32 = 0x0108_0077;
/// `PendingIntent.FLAG_UPDATE_CURRENT | FLAG_IMMUTABLE`.
const PENDING: i32 = 0x0800_0000 | 0x0400_0000;
/// Android tells pending intents apart by this and the intent. One of Discord's own must not be
/// changed by ours.
const REQUEST: i32 = 0x5068_6f65;

pub struct Notice {
    title: String,
    body: String,
}

struct State {
    waiting: VecDeque<Notice>,
    limit: RateLimiter,
    counts: Counts,
}

pub struct Notices {
    state: Mutex<State>,
    added: Condvar,
}

static NOTICES: LazyLock<Notices> = LazyLock::new(Notices::new);

/// The notifier of the engine. Never waits for Android.
pub fn put(title: &str, body: &str) {
    if let Some(line) = NOTICES.add(title, body, Instant::now()) {
        log::line(&line);
    }
}

/// Shows what [`put`] gets, for as long as the app runs.
///
/// # Safety
/// `env` is this thread's, with no exception pending, and `app` a live `Context` on it.
#[cfg(target_os = "android")]
pub unsafe fn run(env: *mut JNIEnv, app: jobject) -> ! {
    let mut shown = Shown::default();
    loop {
        let notice = NOTICES.wait();
        // SAFETY: by the contract above; `show` leaves no exception behind.
        let result = unsafe { show(env, app, shown.number(), &notice) };
        if let Some(line) = shown.line(result) {
            log::line(&line);
        }
    }
}

impl Notices {
    fn new() -> Notices {
        Notices {
            state: Mutex::new(State {
                waiting: VecDeque::new(),
                limit: RateLimiter::new(MOST, WINDOW),
                counts: Counts::new(),
            }),
            added: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queues a notice, or gives the line for the log when it is one too many.
    fn add(&self, title: &str, body: &str, now: Instant) -> Option<String> {
        let mut state = self.lock();
        // Full when Android does not answer, or the thread could not be started.
        if state.waiting.len() >= MOST || !state.limit.allow("", now) {
            return state.counts.add("notices left out, too many", 1);
        }
        state.waiting.push_back(Notice {
            title: title.chars().take(TITLE).collect(),
            body: body.chars().take(BODY).collect(),
        });
        drop(state);
        self.added.notify_one();
        None
    }

    #[cfg(any(target_os = "android", test))]
    fn wait(&self) -> Notice {
        let mut state = self.lock();
        loop {
            if let Some(notice) = state.waiting.pop_front() {
                return notice;
            }
            state = self
                .added
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// What the thread remembers between two notices.
struct Shown {
    next: i32,
    counts: Counts,
    /// The last failure, so that the same one is not told again and again.
    failed: Option<String>,
}

impl Default for Shown {
    fn default() -> Self {
        Shown {
            next: 0,
            counts: Counts::new(),
            failed: None,
        }
    }
}

impl Shown {
    fn number(&mut self) -> i32 {
        let number = self.next;
        self.next = (number + 1) % KEPT;
        number
    }

    /// The line for the log, if this result is worth one.
    fn line(&mut self, result: anyhow::Result<()>) -> Option<String> {
        match result {
            Ok(()) => {
                self.failed = None;
                self.counts.add("notices given to Android", 1)
            }
            Err(e) => {
                let why = format!("{e:#}");
                let new = self.failed.as_ref() != Some(&why);
                let line = new.then(|| format!("a notice was not shown: {why}"));
                self.failed = Some(why);
                line
            }
        }
    }
}

/// Shows one notice under `number`, in the place of the one that had it. Leaves neither an
/// exception nor a local reference behind.
///
/// # Safety
/// `env` is the current thread's, with no exception pending, and `app` a live `Context` on it.
unsafe fn show(env: *mut JNIEnv, app: jobject, number: i32, notice: &Notice) -> anyhow::Result<()> {
    /// More than the references made below; ART gives more if needed.
    const REFERENCES: i32 = 64;
    // SAFETY: by the contract above. Every step clears its own exception, so none is pending when
    // the frame, with all references made in it, goes.
    unsafe {
        if jni!(env, PushLocalFrame, REFERENCES) != JNI_OK {
            clear_exception(env);
            bail!("no memory");
        }
        let result = build(env, app, number, notice);
        jni!(env, PopLocalFrame, ptr::null_mut());
        result
    }
}

/// # Safety
/// As [`show`], and in a local frame of its own.
unsafe fn build(
    env: *mut JNIEnv,
    app: jobject,
    number: i32,
    notice: &Notice,
) -> anyhow::Result<()> {
    // SAFETY: every id is looked up on the class it is used with and has the signature it is
    // called by, and each helper leaves no exception behind.
    unsafe {
        let context = system_class(env, c"android/content/Context")?;
        let service = method(
            env,
            context,
            c"getSystemService",
            c"(Ljava/lang/String;)Ljava/lang/Object;",
        )?;
        let name = string(env, "notification")?;
        let manager = call(env, app, service, &[name], "notification manager")?;
        let managers = system_class(env, c"android/app/NotificationManager")?;

        // The user's switch for the app, and from Android 13 on the permission behind it.
        let allowed = method(env, managers, c"areNotificationsEnabled", c"()Z")?;
        let allowed = jni!(env, CallBooleanMethodA, manager, allowed, ptr::null());
        if clear_exception(env) {
            bail!("Android does not say whether Discord may");
        }
        if !allowed {
            bail!("notifications are switched off for Discord");
        }

        // Android leaves a channel that is there already as the user has set it.
        let channels = system_class(env, c"android/app/NotificationChannel")?;
        let args = [
            string(env, CHANNEL)?,
            string(env, CHANNEL_NAME)?,
            jvalue { i: IMPORTANCE_HIGH },
        ];
        let signature = c"(Ljava/lang/String;Ljava/lang/CharSequence;I)V";
        let channel = new(env, channels, signature, &args)?;
        let create = method(
            env,
            managers,
            c"createNotificationChannel",
            c"(Landroid/app/NotificationChannel;)V",
        )?;
        let args = [jvalue { l: channel }];
        jni!(env, CallVoidMethodA, manager, create, args.as_ptr());
        if clear_exception(env) {
            bail!("no channel");
        }

        let builders = system_class(env, c"android/app/Notification$Builder")?;
        let signature = c"(Landroid/content/Context;Ljava/lang/String;)V";
        let args = [jvalue { l: app }, string(env, CHANNEL)?];
        let builder = new(env, builders, signature, &args)?;
        let set = |name: &CStr, signature: &CStr, value: jvalue| -> anyhow::Result<()> {
            let id = method(env, builders, name, signature)?;
            call(env, builder, id, &[value], &name.to_string_lossy()).map(drop)
        };
        let (title, body) = (string(env, &notice.title)?, string(env, &notice.body)?);
        const TEXT: &CStr = c"(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;";
        const YES: &CStr = c"(Z)Landroid/app/Notification$Builder;";
        let icon = c"(I)Landroid/app/Notification$Builder;";
        set(c"setSmallIcon", icon, jvalue { i: ICON })?;
        set(c"setContentTitle", TEXT, title)?;
        set(c"setContentText", TEXT, body)?;
        set(c"setShowWhen", YES, jvalue { z: true })?;
        set(c"setAutoCancel", YES, jvalue { z: true })?;

        // A long text can be unfolded.
        let styles = system_class(env, c"android/app/Notification$BigTextStyle")?;
        let style = new(env, styles, c"()V", &[])?;
        let big = method(
            env,
            styles,
            c"bigText",
            c"(Ljava/lang/CharSequence;)Landroid/app/Notification$BigTextStyle;",
        )?;
        call(env, style, big, &[body], "bigText")?;
        let signature = c"(Landroid/app/Notification$Style;)Landroid/app/Notification$Builder;";
        set(c"setStyle", signature, jvalue { l: style })?;

        // Without it the notice is there all the same, only a tap does nothing.
        if let Ok(opens) = opens_discord(env, context, app) {
            let signature = c"(Landroid/app/PendingIntent;)Landroid/app/Notification$Builder;";
            set(c"setContentIntent", signature, jvalue { l: opens })?;
        }

        let build = method(env, builders, c"build", c"()Landroid/app/Notification;")?;
        let built = call(env, builder, build, &[], "notification")?;
        let notify = method(
            env,
            managers,
            c"notify",
            c"(Ljava/lang/String;ILandroid/app/Notification;)V",
        )?;
        let args = [string(env, TAG)?, jvalue { i: number }, jvalue { l: built }];
        jni!(env, CallVoidMethodA, manager, notify, args.as_ptr());
        if clear_exception(env) {
            bail!("Android refused it");
        }
        Ok(())
    }
}

/// A `PendingIntent` that does what a tap on Discord's icon does.
///
/// # Safety
/// As [`build`]; `context` is the class `Context`.
unsafe fn opens_discord(
    env: *mut JNIEnv,
    context: jobject,
    app: jobject,
) -> anyhow::Result<jobject> {
    // SAFETY: as in `build`.
    unsafe {
        let get = |name: &CStr, signature: &CStr| {
            let id = method(env, context, name, signature)?;
            call(env, app, id, &[], &name.to_string_lossy())
        };
        let packages = get(
            c"getPackageManager",
            c"()Landroid/content/pm/PackageManager;",
        )?;
        let package = get(c"getPackageName", c"()Ljava/lang/String;")?;
        let managers = system_class(env, c"android/content/pm/PackageManager")?;
        let launch = method(
            env,
            managers,
            c"getLaunchIntentForPackage",
            c"(Ljava/lang/String;)Landroid/content/Intent;",
        )?;
        let args = [jvalue { l: package }];
        let intent = call(env, packages, launch, &args, "launch intent")?;

        let pending = system_class(env, c"android/app/PendingIntent")?;
        let activity = jni!(
            env,
            GetStaticMethodID,
            pending,
            c"getActivity".as_ptr(),
            c"(Landroid/content/Context;ILandroid/content/Intent;I)Landroid/app/PendingIntent;"
                .as_ptr()
        );
        let activity = checked(env, activity, "method getActivity")?;
        let args = [
            jvalue { l: app },
            jvalue { i: REQUEST },
            jvalue { l: intent },
            jvalue { i: PENDING },
        ];
        let made = jni!(
            env,
            CallStaticObjectMethodA,
            pending,
            activity,
            args.as_ptr()
        );
        checked(env, made, "pending intent")
    }
}

/// A Java string. Not `NewStringUTF`: its own kind of UTF-8 has no emoji.
///
/// # Safety
/// `env` is the current thread's, with no exception pending.
unsafe fn string(env: *mut JNIEnv, text: &str) -> anyhow::Result<jvalue> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let len = jsize::try_from(units.len()).context("too long for a Java string")?;
    // SAFETY: by the contract above; `units` has `len` of them.
    unsafe {
        let made = jni!(env, NewString, units.as_ptr(), len);
        Ok(jvalue {
            l: checked(env, made, "string")?,
        })
    }
}

/// A new object of `class`, by the constructor with `signature`.
///
/// # Safety
/// `env` is the current thread's, with no exception pending, `class` a live class, and `args` are
/// what `signature` says.
unsafe fn new(
    env: *mut JNIEnv,
    class: jobject,
    signature: &CStr,
    args: &[jvalue],
) -> anyhow::Result<jobject> {
    // SAFETY: by the contract above.
    unsafe {
        let init = method(env, class, c"<init>", signature)?;
        let made = jni!(env, NewObjectA, class, init, args.as_ptr());
        checked(env, made, "object")
    }
}

#[cfg(test)]
#[path = "notices_tests.rs"]
mod tests;
