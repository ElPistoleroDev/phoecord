//! A small Java VM for the tests of `calls.rs`: the entries of the JNI table they use, with every
//! reference checked, one `GuestHost` class, its event queue, and Discord's two natives.
//!
//! A reference used after its deletion, a call with an exception pending where JNI forbids it or
//! a local reference used on another thread ends the test run: these functions cannot unwind.

use std::collections::{HashMap, VecDeque};
use std::mem::MaybeUninit;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::ThreadId;

use jni_sys::{
    JNIEnv, JNINativeInterface_, JNINativeInterface__1_6, jarray, jboolean, jbyte, jbyteArray,
    jclass, jlong, jmethodID, jobject, jsize, jvalue, jweak,
};

use crate::calls::Originals;

/// What the fake's `env` points at. The table pointer is first, as in a real one.
#[repr(C)]
pub struct FakeVm {
    env: JNIEnv,
    state: Mutex<State>,
    /// `NewByteArray` throws.
    pub no_memory: AtomicBool,
    /// `turnFailed` throws.
    pub refuse_turns: AtomicBool,
    /// `invoke` throws.
    pub refuse_calls: AtomicBool,
    /// Runs inside Discord's `nativeDispatch` with the handle and the batch.
    pub in_dispatch: Mutex<Option<InDispatch>>,
    /// What Java makes of a frame: a batch that goes into the queue of the host it came through.
    pub java: Mutex<Option<Java>>,
    /// Runs whenever Java or Discord's Rust does, with none of the fake's locks held.
    pub outside: Mutex<Option<fn()>>,
}

type Java = fn(&[u8]) -> Option<Vec<u8>>;
type InDispatch = Box<dyn FnMut(*mut JNIEnv, jlong, &[u8]) + Send>;

// SAFETY: the raw pointer is to a table that is never freed or changed; the rest is locked.
unsafe impl Sync for FakeVm {}
// SAFETY: as above.
unsafe impl Send for FakeVm {}

#[derive(Default)]
struct State {
    objects: Vec<Object>,
    refs: HashMap<usize, Reference>,
    next_ref: usize,
    pending: Vec<ThreadId>,
    /// What each host's thread has to do, by object.
    queues: HashMap<usize, VecDeque<Task>>,
    /// What Discord's `nativeDispatch` got, in order.
    dispatched: Vec<(jlong, Vec<u8>)>,
    destroyed: Vec<jlong>,
    /// What Java got through `invoke` and `applyOps`, in order.
    received: Vec<Vec<u8>>,
}

#[derive(Clone)]
enum Object {
    Bytes(Vec<u8>),
    Host,
    Collected,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Local(ThreadId),
    Global,
    Weak,
}

struct Reference {
    kind: Kind,
    object: usize,
}

/// One entry of a `GuestHost`'s queue.
pub enum Task {
    Batch(Vec<u8>),
    /// What `turnFailed` puts there.
    Turn,
}

impl State {
    fn refer(&mut self, kind: Kind, object: usize) -> jobject {
        self.next_ref += 8;
        self.refs.insert(self.next_ref, Reference { kind, object });
        self.next_ref as jobject
    }

    fn object(&self, reference: jobject) -> usize {
        let found = self.refs.get(&(reference as usize));
        let found = found.expect("a reference that was deleted or never was");
        if let Kind::Local(thread) = found.kind {
            assert_eq!(thread, std::thread::current().id(), "another thread's");
        }
        found.object
    }

    fn delete(&mut self, reference: jobject, kind: Kind) {
        self.object(reference);
        let gone = self.refs.remove(&(reference as usize));
        assert_eq!(gone.map(|r| r.kind), Some(kind));
    }

    fn bytes(&mut self, array: jobject) -> &mut Vec<u8> {
        let at = self.object(array);
        match &mut self.objects[at] {
            Object::Bytes(bytes) => bytes,
            _ => panic!("not a byte[]"),
        }
    }

    fn throw(&mut self) {
        self.pending.push(std::thread::current().id());
    }

    fn is_pending(&self) -> bool {
        self.pending.contains(&std::thread::current().id())
    }
}

impl FakeVm {
    pub fn new() -> &'static FakeVm {
        let table = Box::leak(Box::new(MaybeUninit::<JNINativeInterface_>::zeroed()));
        let entries: *mut JNINativeInterface__1_6 = table.as_mut_ptr().cast();
        macro_rules! fill {
            ($($name:ident = $function:expr;)*) => {
                // SAFETY: `entries` is to a leaked table of our own, laid out as the 1.6 one.
                // Entries that stay zero are never read: the code under test does not use them.
                unsafe { $((&raw mut (*entries).$name).write($function);)* }
            };
        }
        fill! {
            ExceptionCheck = exception_check;
            ExceptionClear = exception_clear;
            GetArrayLength = get_array_length;
            NewByteArray = new_byte_array;
            GetByteArrayRegion = get_byte_array_region;
            SetByteArrayRegion = set_byte_array_region;
            NewLocalRef = new_local_ref;
            DeleteLocalRef = delete_local_ref;
            NewGlobalRef = new_global_ref;
            DeleteGlobalRef = delete_global_ref;
            NewWeakGlobalRef = new_weak_global_ref;
            DeleteWeakGlobalRef = delete_weak_global_ref;
            IsSameObject = is_same_object;
            CallVoidMethodA = call_void_method_a;
        }
        Box::leak(Box::new(FakeVm {
            env: table.as_ptr(),
            state: Mutex::default(),
            no_memory: AtomicBool::new(false),
            refuse_turns: AtomicBool::new(false),
            refuse_calls: AtomicBool::new(false),
            in_dispatch: Mutex::new(None),
            java: Mutex::new(None),
            outside: Mutex::new(None),
        }))
    }

    pub fn env(&'static self) -> *mut JNIEnv {
        ptr::from_ref(self).cast_mut().cast()
    }

    pub fn originals() -> Originals {
        Originals {
            call_object,
            call_void: apply_ops,
            dispatch,
            destroy,
            turn_failed: TURN_FAILED,
            invoke: INVOKE,
            on_main: || ON_MAIN.with(std::cell::Cell::get),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ran_outside(&self) {
        if let Some(check) = *self.outside.lock().unwrap() {
            check();
        }
    }

    /// A new `GuestHost`, as a global reference of the test's own.
    pub fn host(&self) -> jobject {
        let mut state = self.state();
        state.objects.push(Object::Host);
        let object = state.objects.len() - 1;
        state.queues.insert(object, VecDeque::new());
        state.refer(Kind::Global, object)
    }

    /// The test's own reference to `host` goes, and the garbage collector comes.
    pub fn collect(&self, host: jobject) {
        let mut state = self.state();
        let object = state.object(host);
        state.delete(host, Kind::Global);
        let strong = |r: &Reference| r.object == object && r.kind != Kind::Weak;
        assert!(!state.refs.values().any(strong), "still held");
        state.objects[object] = Object::Collected;
    }

    pub fn array(&self, bytes: &[u8]) -> jbyteArray {
        let mut state = self.state();
        state.objects.push(Object::Bytes(bytes.to_vec()));
        let object = state.objects.len() - 1;
        state.refer(Kind::Local(std::thread::current().id()), object)
    }

    pub fn read(&self, array: jbyteArray) -> Vec<u8> {
        self.state().bytes(array).clone()
    }

    pub fn delete_local(&self, reference: jobject) {
        let kind = Kind::Local(std::thread::current().id());
        self.state().delete(reference, kind);
    }

    /// Puts a batch of Discord's into the queue of `host`.
    pub fn enqueue(&self, host: jobject, batch: &[u8]) {
        let mut state = self.state();
        let object = state.object(host);
        let queue = state.queues.get_mut(&object).unwrap();
        queue.push_back(Task::Batch(batch.to_vec()));
    }

    /// The next task of `host`'s thread.
    pub fn task(&self, host: jobject) -> Option<Task> {
        let mut state = self.state();
        let object = state.object(host);
        state.queues.get_mut(&object).unwrap().pop_front()
    }

    pub fn tasks(&self, host: jobject) -> usize {
        let state = self.state();
        state.queues[&state.object(host)].len()
    }

    pub fn throw(&self) {
        self.state().throw();
    }

    /// Whether this thread has an exception, which it has no more.
    pub fn caught(&self) -> bool {
        let mut state = self.state();
        let was = state.is_pending();
        let me = std::thread::current().id();
        state.pending.retain(|t| *t != me);
        was
    }

    /// What reached Discord's `nativeDispatch` since the last call.
    pub fn dispatched(&self) -> Vec<(jlong, Vec<u8>)> {
        std::mem::take(&mut self.state().dispatched)
    }

    /// What Java got since the last call.
    pub fn received(&self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.state().received)
    }

    pub fn destroyed(&self) -> Vec<jlong> {
        self.state().destroyed.clone()
    }

    /// The live references: strong ones (local and global) and weak ones.
    pub fn references(&self) -> (usize, usize) {
        let state = self.state();
        let weak = state.refs.values().filter(|r| r.kind == Kind::Weak).count();
        (state.refs.len() - weak, weak)
    }
}

const TURN_FAILED: usize = 0x70;
pub const INVOKE: usize = 0x10;

thread_local! {
    /// Whether this thread passes for the app's main one.
    pub static ON_MAIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// # Safety
/// `env` came from [`FakeVm::env`].
unsafe fn vm(env: *mut JNIEnv) -> &'static FakeVm {
    // SAFETY: by the contract above it points at a leaked FakeVm.
    unsafe { &*env.cast::<FakeVm>() }
}

/// The state, for a function that must not be called with an exception pending.
///
/// # Safety
/// As [`vm`].
unsafe fn clean(env: *mut JNIEnv) -> MutexGuard<'static, State> {
    // SAFETY: by the contract above.
    let state = unsafe { vm(env) }.state();
    assert!(!state.is_pending(), "called with an exception pending");
    state
}

/// The state, for one of the few functions that may be.
///
/// # Safety
/// As [`vm`].
unsafe fn any(env: *mut JNIEnv) -> MutexGuard<'static, State> {
    // SAFETY: by the contract above.
    unsafe { vm(env) }.state()
}

fn local() -> Kind {
    Kind::Local(std::thread::current().id())
}

// SAFETY, for every `unsafe` block below: the table these functions are in is reached only
// through an `env` of `FakeVm::env`, and the pointers are the ones JNI says the caller passes.

unsafe extern "system" fn exception_check(env: *mut JNIEnv) -> jboolean {
    // SAFETY: see above.
    unsafe { any(env) }.is_pending()
}

unsafe extern "system" fn exception_clear(env: *mut JNIEnv) {
    // SAFETY: see above.
    unsafe { vm(env) }.caught();
}

unsafe extern "system" fn get_array_length(env: *mut JNIEnv, array: jarray) -> jsize {
    // SAFETY: see above.
    unsafe { clean(env) }.bytes(array).len() as jsize
}

unsafe extern "system" fn new_byte_array(env: *mut JNIEnv, len: jsize) -> jbyteArray {
    // SAFETY: see above.
    let (mut state, vm) = unsafe { (clean(env), vm(env)) };
    if vm.no_memory.load(Ordering::Relaxed) {
        state.throw();
        return ptr::null_mut();
    }
    state.objects.push(Object::Bytes(vec![0; len as usize]));
    let object = state.objects.len() - 1;
    state.refer(local(), object)
}

unsafe extern "system" fn get_byte_array_region(
    env: *mut JNIEnv,
    array: jbyteArray,
    start: jsize,
    len: jsize,
    out: *mut jbyte,
) {
    // SAFETY: see above; `out` has room for `len` bytes.
    unsafe {
        let mut state = clean(env);
        let bytes = &state.bytes(array)[start as usize..][..len as usize];
        ptr::copy_nonoverlapping(bytes.as_ptr(), out.cast(), bytes.len());
    }
}

unsafe extern "system" fn set_byte_array_region(
    env: *mut JNIEnv,
    array: jbyteArray,
    start: jsize,
    len: jsize,
    from: *const jbyte,
) {
    // SAFETY: see above; `from` has `len` bytes.
    unsafe {
        let mut state = clean(env);
        let bytes = &mut state.bytes(array)[start as usize..][..len as usize];
        ptr::copy_nonoverlapping(from.cast(), bytes.as_mut_ptr(), bytes.len());
    }
}

unsafe extern "system" fn new_local_ref(env: *mut JNIEnv, reference: jobject) -> jobject {
    // SAFETY: see above.
    let mut state = unsafe { clean(env) };
    let object = state.object(reference);
    match state.objects[object] {
        Object::Collected => ptr::null_mut(),
        _ => state.refer(local(), object),
    }
}

unsafe extern "system" fn delete_local_ref(env: *mut JNIEnv, reference: jobject) {
    // SAFETY: see above.
    unsafe { any(env) }.delete(reference, local());
}

unsafe extern "system" fn new_global_ref(env: *mut JNIEnv, reference: jobject) -> jobject {
    // SAFETY: see above.
    let mut state = unsafe { clean(env) };
    let object = state.object(reference);
    state.refer(Kind::Global, object)
}

unsafe extern "system" fn delete_global_ref(env: *mut JNIEnv, reference: jobject) {
    // SAFETY: see above.
    unsafe { any(env) }.delete(reference, Kind::Global);
}

unsafe extern "system" fn new_weak_global_ref(env: *mut JNIEnv, reference: jobject) -> jweak {
    // SAFETY: see above.
    let mut state = unsafe { clean(env) };
    let object = state.object(reference);
    state.refer(Kind::Weak, object)
}

unsafe extern "system" fn delete_weak_global_ref(env: *mut JNIEnv, reference: jweak) {
    // SAFETY: see above.
    unsafe { any(env) }.delete(reference, Kind::Weak);
}

unsafe extern "system" fn is_same_object(env: *mut JNIEnv, a: jobject, b: jobject) -> jboolean {
    // SAFETY: see above.
    let state = unsafe { clean(env) };
    state.object(a) == state.object(b)
}

/// Only `GuestHost.turnFailed()` is called this way.
unsafe extern "system" fn call_void_method_a(
    env: *mut JNIEnv,
    host: jobject,
    method: jmethodID,
    _args: *const jvalue,
) {
    // SAFETY: see above.
    let (mut state, vm) = unsafe { (clean(env), vm(env)) };
    assert_eq!(method as usize, TURN_FAILED);
    let object = state.object(host);
    assert!(matches!(state.objects[object], Object::Host));
    if vm.refuse_turns.load(Ordering::Relaxed) {
        state.throw();
    } else {
        state.queues.get_mut(&object).unwrap().push_back(Task::Turn);
    }
    drop(state);
    vm.ran_outside();
}

/// `GuestHost.invoke`: Java's own answer is the frame it got, as a new array.
unsafe extern "system" fn call_object(
    env: *mut JNIEnv,
    host: jobject,
    method: jmethodID,
    args: *const jvalue,
) -> jobject {
    assert_eq!(method as usize, INVOKE);
    // SAFETY: see above; `args` holds one `byte[]`.
    let (mut state, vm, frame) = unsafe { (clean(env), vm(env), (*args).l) };
    let object = state.object(host);
    let bytes = state.bytes(frame).clone();
    state.received.push(bytes.clone());
    drop(state);
    vm.ran_outside();
    if vm.refuse_calls.load(Ordering::Relaxed) {
        vm.throw();
        return ptr::null_mut();
    }
    let java = *vm.java.lock().unwrap();
    if let Some(answer) = java.and_then(|java| java(&bytes)) {
        let mut state = vm.state();
        let queue = state.queues.get_mut(&object).unwrap();
        queue.push_back(Task::Batch(answer));
    }
    vm.array(&bytes)
}

/// `GuestHost.applyOps`.
unsafe extern "system" fn apply_ops(
    env: *mut JNIEnv,
    host: jobject,
    _method: jmethodID,
    args: *const jvalue,
) {
    // SAFETY: see above; `args` holds a `byte[]` and an `int`.
    let (mut state, vm, frame, len) = unsafe { (clean(env), vm(env), (*args).l, (*args.add(1)).i) };
    state.object(host);
    let bytes = state.bytes(frame)[..len as usize].to_vec();
    state.received.push(bytes);
    drop(state);
    vm.ran_outside();
}

unsafe extern "system" fn dispatch(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    frame: jbyteArray,
) -> u8 {
    // SAFETY: see above.
    let (mut state, vm) = unsafe { (clean(env), vm(env)) };
    assert!(!state.destroyed.contains(&handle), "a freed handle");
    let bytes = state.bytes(frame).clone();
    state.dispatched.push((handle, bytes.clone()));
    drop(state);
    vm.ran_outside();
    let run = vm.in_dispatch.lock().unwrap().take();
    if let Some(mut run) = run {
        run(env, handle, &bytes);
        *vm.in_dispatch.lock().unwrap() = Some(run);
    }
    1
}

unsafe extern "system" fn destroy(env: *mut JNIEnv, _class: jclass, handle: jlong) {
    // SAFETY: see above.
    let (mut state, vm) = unsafe { (clean(env), vm(env)) };
    assert!(!state.destroyed.contains(&handle), "destroyed twice");
    state.destroyed.push(handle);
    drop(state);
    vm.ran_outside();
}
