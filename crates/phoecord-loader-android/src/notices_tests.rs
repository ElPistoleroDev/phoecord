//! The queue, and what [`show`] asks of Android: against a small JNI table that knows the few
//! methods of the SDK by class, name and signature (from the SDK's own list, `current.txt`), and
//! can let any single call fail.

use std::cell::RefCell;
use std::ffi::c_char;
use std::mem::MaybeUninit;

use jni_sys::{
    JNINativeInterface_, JNINativeInterface__1_6, jboolean, jchar, jclass, jint, jmethodID, jstring,
};

use super::*;

/// Class, name, signature.
type Method = (&'static str, &'static str, &'static str);

const KNOWN: [Method; 20] = [
    (
        "android/content/Context",
        "getSystemService",
        "(Ljava/lang/String;)Ljava/lang/Object;",
    ),
    (
        "android/content/Context",
        "getPackageManager",
        "()Landroid/content/pm/PackageManager;",
    ),
    (
        "android/content/Context",
        "getPackageName",
        "()Ljava/lang/String;",
    ),
    (
        "android/content/pm/PackageManager",
        "getLaunchIntentForPackage",
        "(Ljava/lang/String;)Landroid/content/Intent;",
    ),
    (
        "android/app/PendingIntent",
        "getActivity",
        "(Landroid/content/Context;ILandroid/content/Intent;I)Landroid/app/PendingIntent;",
    ),
    (
        "android/app/NotificationManager",
        "areNotificationsEnabled",
        "()Z",
    ),
    (
        "android/app/NotificationManager",
        "createNotificationChannel",
        "(Landroid/app/NotificationChannel;)V",
    ),
    (
        "android/app/NotificationManager",
        "notify",
        "(Ljava/lang/String;ILandroid/app/Notification;)V",
    ),
    (
        "android/app/NotificationChannel",
        "<init>",
        "(Ljava/lang/String;Ljava/lang/CharSequence;I)V",
    ),
    (
        "android/app/Notification$Builder",
        "<init>",
        "(Landroid/content/Context;Ljava/lang/String;)V",
    ),
    (
        "android/app/Notification$Builder",
        "setSmallIcon",
        "(I)Landroid/app/Notification$Builder;",
    ),
    (
        "android/app/Notification$Builder",
        "setContentTitle",
        "(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;",
    ),
    (
        "android/app/Notification$Builder",
        "setContentText",
        "(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;",
    ),
    (
        "android/app/Notification$Builder",
        "setShowWhen",
        "(Z)Landroid/app/Notification$Builder;",
    ),
    (
        "android/app/Notification$Builder",
        "setAutoCancel",
        "(Z)Landroid/app/Notification$Builder;",
    ),
    (
        "android/app/Notification$Builder",
        "setStyle",
        "(Landroid/app/Notification$Style;)Landroid/app/Notification$Builder;",
    ),
    (
        "android/app/Notification$Builder",
        "setContentIntent",
        "(Landroid/app/PendingIntent;)Landroid/app/Notification$Builder;",
    ),
    (
        "android/app/Notification$Builder",
        "build",
        "()Landroid/app/Notification;",
    ),
    ("android/app/Notification$BigTextStyle", "<init>", "()V"),
    (
        "android/app/Notification$BigTextStyle",
        "bigText",
        "(Ljava/lang/CharSequence;)Landroid/app/Notification$BigTextStyle;",
    ),
];

/// Android, as far as one thread sees it.
#[derive(Default)]
struct Android {
    /// Each live reference, by its number less 1: a class by its name, a string by its text,
    /// another object by its class.
    refs: Vec<String>,
    /// How many references there were when each open frame began.
    frames: Vec<usize>,
    pending: bool,
    forbidden: bool,
    /// Calls that can fail so far, and the one that does.
    step: usize,
    fail_at: Option<usize>,
    /// What was called, with its arguments.
    called: Vec<String>,
}

thread_local! {
    static ANDROID: RefCell<Android> = RefCell::default();
}

impl Android {
    /// Whether this call fails. None but the two about exceptions may be made with one pending.
    fn fails(&mut self) -> bool {
        assert!(!self.pending, "called with an exception pending");
        self.step += 1;
        self.pending = self.fail_at == Some(self.step);
        self.pending
    }

    fn refer(&mut self, what: impl Into<String>) -> jobject {
        self.refs.push(what.into());
        self.refs.len() as jobject
    }

    fn get(&self, reference: jobject) -> &str {
        &self.refs[(reference as usize).checked_sub(1).expect("null")]
    }

    fn find(&mut self, class: jclass, name: *const c_char, signature: *const c_char) -> jmethodID {
        if self.fails() {
            return ptr::null_mut();
        }
        // SAFETY: the caller passes literals.
        let (name, signature) = unsafe { (CStr::from_ptr(name), CStr::from_ptr(signature)) };
        let wanted = (
            self.get(class),
            name.to_str().unwrap(),
            signature.to_str().unwrap(),
        );
        let at = KNOWN.iter().position(|known| *known == wanted);
        (at.unwrap_or_else(|| panic!("no {wanted:?} in Android")) + 1) as jmethodID
    }

    /// Notes a call and gives what it returns, as the signature has it; `None`: it threw.
    fn run(&mut self, object: jobject, id: jmethodID, args: *const jvalue) -> Option<&'static str> {
        if self.fails() {
            return None;
        }
        let (class, name, signature) = KNOWN[id as usize - 1];
        assert_eq!(self.get(object), class, "{name} of another class");
        let (takes, gives) = signature[1..].split_once(')').unwrap();
        let mut said = Vec::new();
        let mut rest = takes;
        while !rest.is_empty() {
            // SAFETY: there are as many arguments as the signature says, each of its kind.
            let value = unsafe { &*args.add(said.len()) };
            // SAFETY: as above.
            let text = unsafe {
                match &rest[..1] {
                    "I" => value.i.to_string(),
                    "Z" => value.z.to_string(),
                    _ => self.get(value.l).to_string(),
                }
            };
            said.push(text);
            rest = match rest.strip_prefix('L') {
                Some(object) => object.split_once(';').unwrap().1,
                None => &rest[1..],
            };
        }
        self.called.push(format!("{name}({})", said.join(", ")));
        Some(gives)
    }

    fn object(&mut self, gives: &str) -> jobject {
        let class = gives.trim_start_matches('L').trim_end_matches(';');
        self.refer(match class {
            "java/lang/Object" => "android/app/NotificationManager",
            "java/lang/String" => "com.discord",
            class => class,
        })
    }
}

fn android<T>(f: impl FnOnce(&mut Android) -> T) -> T {
    ANDROID.with(|a| f(&mut a.borrow_mut()))
}

unsafe extern "system" fn exception_check(_: *mut JNIEnv) -> jboolean {
    android(|a| a.pending)
}

unsafe extern "system" fn exception_clear(_: *mut JNIEnv) {
    android(|a| a.pending = false);
}

unsafe extern "system" fn push_local_frame(_: *mut JNIEnv, _: jint) -> jint {
    android(|a| {
        if a.fails() {
            return -1;
        }
        a.frames.push(a.refs.len());
        JNI_OK
    })
}

unsafe extern "system" fn pop_local_frame(_: *mut JNIEnv, _: jobject) -> jobject {
    android(|a| {
        assert!(!a.pending, "the frame goes with an exception pending");
        let start = a.frames.pop().expect("no frame");
        a.refs.truncate(start);
    });
    ptr::null_mut()
}

unsafe extern "system" fn find_class(_: *mut JNIEnv, name: *const c_char) -> jclass {
    android(|a| {
        if a.fails() {
            return ptr::null_mut();
        }
        // SAFETY: the caller passes a literal.
        let name = unsafe { CStr::from_ptr(name) }.to_str().unwrap();
        assert!(KNOWN.iter().any(|k| k.0 == name), "no class {name}");
        a.refer(name)
    })
}

unsafe extern "system" fn get_method(
    _: *mut JNIEnv,
    class: jclass,
    name: *const c_char,
    signature: *const c_char,
) -> jmethodID {
    android(|a| a.find(class, name, signature))
}

unsafe extern "system" fn new_string(_: *mut JNIEnv, units: *const jchar, len: jsize) -> jstring {
    android(|a| {
        if a.fails() {
            return ptr::null_mut();
        }
        // SAFETY: the caller passes `len` units.
        let units = unsafe { std::slice::from_raw_parts(units, len as usize) };
        a.refer(String::from_utf16(units).expect("half a character"))
    })
}

unsafe extern "system" fn new_object(
    _: *mut JNIEnv,
    class: jclass,
    id: jmethodID,
    args: *const jvalue,
) -> jobject {
    android(|a| match a.run(class, id, args) {
        Some(_) => a.refer(KNOWN[id as usize - 1].0),
        None => ptr::null_mut(),
    })
}

unsafe extern "system" fn call_object(
    _: *mut JNIEnv,
    object: jobject,
    id: jmethodID,
    args: *const jvalue,
) -> jobject {
    android(|a| match a.run(object, id, args) {
        Some(gives) => a.object(gives),
        None => ptr::null_mut(),
    })
}

unsafe extern "system" fn call_boolean(
    _: *mut JNIEnv,
    object: jobject,
    id: jmethodID,
    args: *const jvalue,
) -> jboolean {
    android(|a| a.run(object, id, args).is_some() && !a.forbidden)
}

unsafe extern "system" fn call_void(
    _: *mut JNIEnv,
    object: jobject,
    id: jmethodID,
    args: *const jvalue,
) {
    android(|a| a.run(object, id, args));
}

/// Shows one notice on an Android of this thread's own.
fn shown(
    number: i32,
    notice: &Notice,
    forbidden: bool,
    fail_at: Option<usize>,
) -> (anyhow::Result<()>, Android) {
    let mut table = Box::new(MaybeUninit::<JNINativeInterface_>::zeroed());
    let entries: *mut JNINativeInterface__1_6 = table.as_mut_ptr().cast();
    // SAFETY: `entries` is to a table of our own, laid out as the 1.6 one. Entries that stay zero
    // are never read: the code under test does not use them.
    unsafe {
        (&raw mut (*entries).ExceptionCheck).write(exception_check);
        (&raw mut (*entries).ExceptionClear).write(exception_clear);
        (&raw mut (*entries).PushLocalFrame).write(push_local_frame);
        (&raw mut (*entries).PopLocalFrame).write(pop_local_frame);
        (&raw mut (*entries).FindClass).write(find_class);
        (&raw mut (*entries).GetMethodID).write(get_method);
        (&raw mut (*entries).GetStaticMethodID).write(get_method);
        (&raw mut (*entries).NewString).write(new_string);
        (&raw mut (*entries).NewObjectA).write(new_object);
        (&raw mut (*entries).CallObjectMethodA).write(call_object);
        (&raw mut (*entries).CallStaticObjectMethodA).write(call_object);
        (&raw mut (*entries).CallBooleanMethodA).write(call_boolean);
        (&raw mut (*entries).CallVoidMethodA).write(call_void);
    }
    let app = android(|a| {
        *a = Android {
            forbidden,
            fail_at,
            ..Android::default()
        };
        a.refer("android/content/Context")
    });
    let mut env: JNIEnv = table.as_ptr();
    // SAFETY: `env` has every entry `show` uses, and `app` is a context on this thread.
    let result = unsafe { show(&mut env, app, number, notice) };
    let after = android(std::mem::take);
    assert!(!after.pending, "an exception stays");
    assert!(
        after.frames.is_empty() && after.refs.len() == 1,
        "references stay"
    );
    (result, after)
}

fn notice(title: &str, body: &str) -> Notice {
    Notice {
        title: title.into(),
        body: body.into(),
    }
}

#[test]
fn a_notice_becomes_a_notification_that_opens_discord() {
    let (result, android) = shown(3, &notice("\"cat\" in Home", "ann: a 🐈"), false, None);
    result.unwrap();
    let expected = [
        "getSystemService(notification)",
        "areNotificationsEnabled()",
        "<init>(phoecord, PhoeCord, 4)",
        "createNotificationChannel(android/app/NotificationChannel)",
        "<init>(android/content/Context, phoecord)",
        "setSmallIcon(17301623)",
        "setContentTitle(\"cat\" in Home)",
        "setContentText(ann: a 🐈)",
        "setShowWhen(true)",
        "setAutoCancel(true)",
        "<init>()",
        "bigText(ann: a 🐈)",
        "setStyle(android/app/Notification$BigTextStyle)",
        "getPackageManager()",
        "getPackageName()",
        "getLaunchIntentForPackage(com.discord)",
        "getActivity(android/content/Context, 1349021541, android/content/Intent, 201326592)",
        "setContentIntent(android/app/PendingIntent)",
        "build()",
        "notify(phoecord, 3, android/app/Notification)",
    ];
    assert_eq!(android.called, expected);
}

#[test]
fn an_empty_text_is_a_string_too() {
    shown(0, &notice("", ""), false, None).0.unwrap();
}

#[test]
fn without_permission_nothing_is_made() {
    let (result, android) = shown(0, &notice("secret", "words"), true, None);
    let why = format!("{:#}", result.unwrap_err());
    assert_eq!(why, "notifications are switched off for Discord");
    assert_eq!(android.called.len(), 2);
}

/// `shown` checks that no exception and no reference stays, whichever call threw.
#[test]
fn any_call_may_fail_and_the_text_stays_out_of_the_log() {
    let (_, whole) = shown(0, &notice("secret", "words"), false, None);
    let mut without_tap = 0;
    for step in 1..=whole.step {
        let (result, android) = shown(0, &notice("secret", "words"), false, Some(step));
        let told = android.called.iter().any(|c| c.starts_with("notify("));
        match result {
            // Only the tap is missing.
            Ok(()) => {
                let tap = |c: &String| c.starts_with("setContentIntent");
                assert!(told && !android.called.iter().any(tap), "step {step}");
                without_tap += 1;
            }
            Err(e) => {
                let why = format!("{e:#}");
                assert!(!told, "step {step}: {why}");
                assert!(!why.contains("secret") && !why.contains("words"), "{why}");
            }
        }
    }
    assert!(without_tap > 5 && without_tap < whole.step / 2);
}

#[test]
fn too_many_are_left_out_and_long_ones_cut() {
    let notices = Notices::new();
    let start = Instant::now();
    for n in 0..MOST {
        assert_eq!(notices.add(&n.to_string(), "b", start), None);
    }
    let line = notices.add("secret", "words", start).unwrap();
    assert_eq!(line, "notices left out, too many: 1 so far");
    assert_eq!(notices.wait().title, "0", "the oldest first");
    // There is room, but not yet time.
    assert!(notices.add("t", "b", start).is_some());
    for n in 1..MOST {
        assert_eq!(notices.wait().title, n.to_string());
    }
    let later = start + WINDOW;
    assert_eq!(
        notices.add(&"я".repeat(5000), &"🐈".repeat(5000), later),
        None
    );
    let cut = notices.wait();
    assert_eq!(cut.title.chars().count(), TITLE);
    assert_eq!(cut.body.chars().count(), BODY);

    // A thread that never takes one: the queue does not grow with time.
    for minute in 2..10 {
        for _ in 0..MOST {
            notices.add("t", "b", start + WINDOW * minute);
        }
    }
    assert_eq!(notices.lock().waiting.len(), MOST);
}

#[test]
fn the_thread_wakes_for_a_notice() {
    let notices = &Notices::new();
    std::thread::scope(|s| {
        let waiting = s.spawn(|| notices.wait().title);
        std::thread::sleep(Duration::from_millis(50));
        notices.add("t", "b", Instant::now());
        assert_eq!(waiting.join().unwrap(), "t");
    });
}

#[test]
fn the_log_has_one_line_for_one_kind_of_failure() {
    let mut shown = Shown::default();
    let numbers: Vec<i32> = (0..12).map(|_| shown.number()).collect();
    assert_eq!(numbers, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1]);
    let fail = |why: &str| Err(anyhow::anyhow!(why.to_string()));
    assert_eq!(
        shown.line(fail("no channel")).as_deref(),
        Some("a notice was not shown: no channel")
    );
    assert_eq!(shown.line(fail("no channel")), None);
    assert!(shown.line(fail("no memory")).is_some());
    assert!(shown.line(Ok(())).is_some());
    assert!(shown.line(fail("no memory")).is_some());
}
