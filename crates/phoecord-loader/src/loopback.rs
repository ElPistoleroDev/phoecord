//! What another process plays (VoiceTimeMachine): Windows' process loopback, the sound of a
//! process and its children alone, whatever device it goes to. Windows 10 2004 or later.
//!
//! Here for its `unsafe` (the rule in `docs/AGENTS.md`), as the pipe is. It runs in PhoeCord's own
//! process, the proxy, which uses this crate without the `dll` feature; never in the client.
//!
//! [`Loopback::start`] opens the capture on a thread of its own and says whether that worked. The
//! thread hands on mono samples at [`RATE`], and none after [`IDLE_MS`] without any. (Windows 11
//! gives the silence of a process that plays nothing too, seen 2026-12-25; the volume is the one
//! after the process's own slider in the volume mixer.) It ends with [`Loopback`]'s drop, or by
//! itself on an error ([`Loopback::ended`]), as when the sound service restarts.
//!
//! The COM objects are called by their vtables, as in [`crate::webview`]. The way to open the
//! device is VoiceTimeMachine's (`native/src/voice_capture.cpp`, GPL-3.0-or-later, Copyright (c)
//! 2026 N3K4A).

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{
    CloseHandle, E_NOINTERFACE, E_POINTER, HANDLE, S_OK, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVE_FORMAT_PCM, WAVEFORMATEX,
};
use windows_sys::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows_sys::Win32::System::Com::{BLOB, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::System::Threading::{
    CreateEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows_sys::Win32::System::Variant::VT_BLOB;
use windows_sys::core::{GUID, HRESULT};

/// Samples a second handed on.
pub const RATE: u32 = 48_000;
/// How long nothing may come before that is said.
pub const IDLE_MS: u32 = 200;

/// Windows mixes both down to one here.
const CHANNELS: usize = 2;
/// The device's buffer, in 100 ns: the thread has this long to read it.
const BUFFER: i64 = 2_000_000;
/// How long Windows gets to open the capture.
const OPEN_MS: u32 = 5_000;

const IID_IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const IID_IAGILE_OBJECT: GUID = GUID::from_u128(0x94ea2b94_e9cc_49e0_c0ff_ee64ca8f5b90);
const IID_COMPLETION_HANDLER: GUID = GUID::from_u128(0x41d949ab_9862_444a_80f6_c261334da5eb);
const IID_IAUDIO_CLIENT: GUID = GUID::from_u128(0x1cb9ad4c_dbfa_4c32_b178_c2f568a703b2);
const IID_IAUDIO_CAPTURE_CLIENT: GUID = GUID::from_u128(0xc8adbd64_e71e_48a0_a4de_185c395cd317);

/// An event handle of ours.
struct Event(HANDLE);

// SAFETY: a kernel event may be set and waited for from any thread.
unsafe impl Send for Event {}
// SAFETY: as above.
unsafe impl Sync for Event {}

impl Event {
    fn new(manual: bool) -> Result<Event, String> {
        // SAFETY: an unnamed event with default security.
        let event = unsafe { CreateEventW(std::ptr::null(), manual.into(), 0, std::ptr::null()) };
        if event.is_null() {
            return Err(format!("no event: {}", std::io::Error::last_os_error()));
        }
        Ok(Event(event))
    }

    fn set(&self) {
        // SAFETY: our own live handle.
        unsafe { SetEvent(self.0) };
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: our own handle, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// A running capture.
pub struct Loopback {
    stop: Arc<Event>,
    ended: Arc<Mutex<Option<String>>>,
    thread: Option<JoinHandle<()>>,
}

impl Loopback {
    /// Hands `hear` what the process `pid` and its children play from now on; an error from it
    /// ends the capture. `Err` says why it could not start.
    pub fn start(
        pid: u32,
        mut hear: impl FnMut(&[f32]) -> Result<(), String> + Send + 'static,
    ) -> Result<Loopback, String> {
        let stop = Arc::new(Event::new(true)?);
        let ended = Arc::<Mutex<Option<String>>>::default();
        let (opened, open) = mpsc::channel();
        let thread = {
            let (stop, ended) = (stop.clone(), ended.clone());
            std::thread::Builder::new()
                .name("phoecord-loopback".into())
                .spawn(move || {
                    // SAFETY: balanced by the `CoUninitialize` below, on this thread.
                    let com =
                        unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) };
                    let end = capture(pid, &stop, &mut hear, &mut || {
                        let _ = opened.send(Ok(()));
                    });
                    if com >= 0 {
                        // SAFETY: this thread initialized COM above and holds no object any more.
                        unsafe { CoUninitialize() };
                    }
                    let why = end.err().unwrap_or_else(|| "stopped".into());
                    *ended.lock().unwrap_or_else(PoisonError::into_inner) = Some(why.clone());
                    // Read only when it never opened.
                    let _ = opened.send(Err(why));
                })
                .map_err(|e| e.to_string())?
        };
        let loopback = Loopback {
            stop,
            ended,
            thread: Some(thread),
        };
        match open.recv() {
            Ok(Ok(())) => Ok(loopback),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("the capture's thread ended".into()),
        }
    }

    /// Why the capture is over; `None` while it runs.
    pub fn ended(&self) -> Option<String> {
        let ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
        let gone = self.thread.as_ref().is_none_or(JoinHandle::is_finished);
        // A panic in `hear` leaves no word.
        ended
            .clone()
            .or_else(|| gone.then(|| "the capture's thread ended".into()))
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        self.stop.set();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn check(step: &str, hr: HRESULT) -> Result<(), String> {
    if hr >= 0 {
        return Ok(());
    }
    Err(format!("{step}: 0x{hr:08x}"))
}

/// A COM object we hold one reference to.
struct Com(*mut c_void);

impl Com {
    /// The function in `slot` of its vtable.
    ///
    /// # Safety
    /// `F` is that function's type.
    unsafe fn slot<F: Copy>(&self, slot: usize) -> F {
        const { assert!(size_of::<F>() == size_of::<usize>()) };
        // SAFETY: a live COM object starts with its vtable; the caller names the slot and type.
        unsafe { std::mem::transmute_copy(&*(*self.0.cast::<*const usize>()).add(slot)) }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: slot 2 of every COM vtable is `Release`; the reference is ours.
        unsafe { self.slot::<unsafe extern "system" fn(*mut c_void) -> u32>(2)(self.0) };
    }
}

type Plain = unsafe extern "system" fn(*mut c_void) -> HRESULT;

/// Captures until `stop` is set.
fn capture(
    pid: u32,
    stop: &Event,
    hear: &mut dyn FnMut(&[f32]) -> Result<(), String>,
    opened: &mut dyn FnMut(),
) -> Result<(), String> {
    type Initialize = unsafe extern "system" fn(
        *mut c_void,
        i32,
        u32,
        i64,
        i64,
        *const WAVEFORMATEX,
        *const GUID,
    ) -> HRESULT;
    type SetHandle = unsafe extern "system" fn(*mut c_void, HANDLE) -> HRESULT;
    type GetService =
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
    /// `IAudioClient`'s slots.
    const INITIALIZE: usize = 3;
    const START: usize = 10;
    const STOP: usize = 11;
    const SET_EVENT_HANDLE: usize = 13;
    const GET_SERVICE: usize = 14;

    let client = activate(pid)?;
    let block = (CHANNELS * size_of::<i16>()) as u16;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: CHANNELS as u16,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * u32::from(block),
        nBlockAlign: block,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
        | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM;
    let ready = Event::new(false)?;
    let mut reader = std::ptr::null_mut();
    // SAFETY: `client` is a live `IAudioClient`, its slots called with their own types; `format`,
    // `ready` and `reader` outlive the calls (`ready` is dropped after `client`'s `Stop`).
    unsafe {
        let initialize = client.slot::<Initialize>(INITIALIZE);
        let hr = initialize(
            client.0,
            AUDCLNT_SHAREMODE_SHARED,
            flags,
            BUFFER,
            0,
            &format,
            std::ptr::null(),
        );
        check("the sound's format", hr)?;
        let hr = client.slot::<SetHandle>(SET_EVENT_HANDLE)(client.0, ready.0);
        check("the sound's event", hr)?;
        let service = client.slot::<GetService>(GET_SERVICE);
        check(
            "the sound's reader",
            service(client.0, &IID_IAUDIO_CAPTURE_CLIENT, &mut reader),
        )?;
    }
    let reader = Com(reader);
    // SAFETY: as above.
    check("the capture's start", unsafe {
        client.slot::<Plain>(START)(client.0)
    })?;
    opened();
    let wake = [stop.0, ready.0];
    let mut mono = Vec::new();
    let end = loop {
        // SAFETY: two live events of ours.
        let woke = unsafe { WaitForMultipleObjects(2, wake.as_ptr(), 0, IDLE_MS) };
        if woke == WAIT_OBJECT_0 {
            break Ok(());
        }
        if woke != WAIT_OBJECT_0 + 1 && woke != WAIT_TIMEOUT {
            break Err(format!("waiting: {}", std::io::Error::last_os_error()));
        }
        mono.clear();
        if let Err(e) = read(&reader, &mut mono).and_then(|()| hear(&mono)) {
            break Err(e);
        }
    };
    // SAFETY: as above.
    unsafe { client.slot::<Plain>(STOP)(client.0) };
    end
}

/// Adds what waits in the device's buffer to `mono`.
fn read(reader: &Com, mono: &mut Vec<f32>) -> Result<(), String> {
    type GetBuffer = unsafe extern "system" fn(
        *mut c_void,
        *mut *mut u8,
        *mut u32,
        *mut u32,
        *mut u64,
        *mut u64,
    ) -> HRESULT;
    type ReleaseBuffer = unsafe extern "system" fn(*mut c_void, u32) -> HRESULT;
    type NextSize = unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT;
    /// `IAudioCaptureClient`'s slots.
    const GET_BUFFER: usize = 3;
    const RELEASE_BUFFER: usize = 4;
    const NEXT_SIZE: usize = 5;
    const STEP: &str = "reading the sound";
    loop {
        let mut frames = 0;
        // SAFETY: `reader` is a live `IAudioCaptureClient`.
        check(STEP, unsafe {
            reader.slot::<NextSize>(NEXT_SIZE)(reader.0, &mut frames)
        })?;
        if frames == 0 {
            return Ok(());
        }
        let (mut data, mut flags) = (std::ptr::null_mut(), 0);
        // SAFETY: as above; the positions are not asked for.
        check(STEP, unsafe {
            reader.slot::<GetBuffer>(GET_BUFFER)(
                reader.0,
                &mut data,
                &mut frames,
                &mut flags,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        })?;
        let count = frames as usize;
        if flags & AUDCLNT_BUFFERFLAGS_SILENT as u32 != 0 || data.is_null() {
            mono.resize(mono.len() + count, 0.0);
        } else {
            // SAFETY: the buffer holds `frames` frames of the format asked for until it is
            // released, aligned for its samples.
            let samples = unsafe {
                std::slice::from_raw_parts(data.cast::<i16>().cast_const(), count * CHANNELS)
            };
            mix_down(samples, mono);
        }
        // SAFETY: the buffer taken above.
        check(STEP, unsafe {
            reader.slot::<ReleaseBuffer>(RELEASE_BUFFER)(reader.0, frames)
        })?;
    }
}

/// Both channels' mean, from -1 to 1.
fn mix_down(samples: &[i16], mono: &mut Vec<f32>) {
    let (frames, _) = samples.as_chunks::<CHANNELS>();
    mono.extend(
        frames
            .iter()
            .map(|[l, r]| (f32::from(*l) + f32::from(*r)) / 65_536.0),
    );
}

/// The `IAudioClient` of what `pid` and its children play.
fn activate(pid: u32) -> Result<Com, String> {
    type Result2 =
        unsafe extern "system" fn(*mut c_void, *mut HRESULT, *mut *mut c_void) -> HRESULT;
    const STEP: &str = "opening the sound (Windows 10 version 2004 or later is needed)";
    let handler = Handler::new(pid)?;
    let mut operation = std::ptr::null_mut();
    // SAFETY: the handler holds the parameters and lives until Windows has released it too; the
    // name and the interface's id are constants.
    check(STEP, unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IID_IAUDIO_CLIENT,
            &handler.object().variant,
            handler.0.0,
            &mut operation,
        )
    })?;
    let operation = Com(operation);
    // SAFETY: the handler's live event.
    if unsafe { WaitForSingleObject(handler.object().done.0, OPEN_MS) } != WAIT_OBJECT_0 {
        return Err(format!("{STEP}: no answer"));
    }
    let (mut result, mut client) = (S_OK, std::ptr::null_mut());
    // SAFETY: a live `IActivateAudioInterfaceAsyncOperation`; slot 3 is `GetActivateResult`,
    // called after its completion.
    check(STEP, unsafe {
        operation.slot::<Result2>(3)(operation.0, &mut result, &mut client)
    })?;
    if client.is_null() {
        return Err(format!("{STEP}: 0x{result:08x}"));
    }
    let client = Com(client);
    check(STEP, result)?;
    Ok(client)
}

/// `IActivateAudioInterfaceCompletionHandler`: sets [`Object::done`].
struct Handler(Com);

#[repr(C)]
struct Object {
    vtbl: *const Vtbl,
    refs: AtomicU32,
    done: Event,
    /// What is asked for, kept as long as Windows may read it: `variant` points to `params`.
    params: AUDIOCLIENT_ACTIVATION_PARAMS,
    variant: PROPVARIANT,
}

#[repr(C)]
struct Vtbl {
    query: unsafe extern "system" fn(*mut Object, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut Object) -> u32,
    release: unsafe extern "system" fn(*mut Object) -> u32,
    completed: unsafe extern "system" fn(*mut Object, *mut c_void) -> HRESULT,
}

static VTBL: Vtbl = Vtbl {
    query,
    add_ref,
    release,
    completed,
};

impl Handler {
    fn new(pid: u32) -> Result<Handler, String> {
        let object = Box::into_raw(Box::new(Object {
            vtbl: &VTBL,
            refs: AtomicU32::new(1),
            done: Event::new(true)?,
            params: AUDIOCLIENT_ACTIVATION_PARAMS {
                ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
                Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                    ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                        TargetProcessId: pid,
                        ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                    },
                },
            },
            variant: PROPVARIANT::default(),
        }));
        // SAFETY: just made, and nobody else has it yet.
        unsafe {
            let blob = BLOB {
                cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                pBlobData: (&raw mut (*object).params).cast(),
            };
            (*object).variant = PROPVARIANT {
                Anonymous: PROPVARIANT_0 {
                    Anonymous: PROPVARIANT_0_0 {
                        vt: VT_BLOB,
                        wReserved1: 0,
                        wReserved2: 0,
                        wReserved3: 0,
                        Anonymous: PROPVARIANT_0_0_0 { blob },
                    },
                },
            };
        }
        Ok(Handler(Com(object.cast())))
    }

    fn object(&self) -> &Object {
        // SAFETY: our own object, alive while we hold this reference, written to by nobody now
        // but through its atomic.
        unsafe { &*self.0.0.cast::<Object>() }
    }
}

unsafe extern "system" fn query(
    this: *mut Object,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if out.is_null() || iid.is_null() {
        return E_POINTER;
    }
    let same = |a: &GUID, b: &GUID| {
        (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
    };
    // SAFETY: COM passes a valid `iid` and `out`; `this` is a live handler of ours. It may be
    // called on any thread, which `IAgileObject` says.
    unsafe {
        let known = [IID_IUNKNOWN, IID_IAGILE_OBJECT, IID_COMPLETION_HANDLER];
        if known.iter().any(|k| same(k, &*iid)) {
            add_ref(this);
            *out = this.cast();
            return S_OK;
        }
        *out = std::ptr::null_mut();
    }
    E_NOINTERFACE
}

unsafe extern "system" fn add_ref(this: *mut Object) -> u32 {
    // SAFETY: `this` is a live handler of ours.
    unsafe { (*this).refs.fetch_add(1, Ordering::Relaxed) + 1 }
}

unsafe extern "system" fn release(this: *mut Object) -> u32 {
    // SAFETY: `this` is a live handler of ours; the last reference frees it, once.
    unsafe {
        let left = (*this).refs.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            drop(Box::from_raw(this));
        }
        left
    }
}

unsafe extern "system" fn completed(this: *mut Object, _operation: *mut c_void) -> HRESULT {
    // SAFETY: `this` is a live handler of ours.
    unsafe { (*this).done.set() };
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn both_channels_make_one() {
        let mut mono = vec![0.25];
        mix_down(&[16384, 16384, -32768, -32768, 100, -100], &mut mono);
        assert_eq!(mono, [0.25, 0.5, -1.0, 0.0]);
    }

    #[test]
    fn a_handler_is_freed_with_its_last_reference() {
        let handler = Handler::new(7).unwrap();
        let object = handler.0.0.cast::<Object>();
        let mut out = std::ptr::null_mut();
        // SAFETY: a live handler of ours; the reference `query` gives is released.
        unsafe {
            assert_eq!(query(object, &IID_IAUDIO_CLIENT, &mut out), E_NOINTERFACE);
            assert!(out.is_null());
            assert_eq!(query(object, &IID_IAGILE_OBJECT, &mut out), S_OK);
            assert_eq!(out, object.cast());
            completed(object, std::ptr::null_mut());
            assert_eq!(
                WaitForSingleObject(handler.object().done.0, 0),
                WAIT_OBJECT_0
            );
            assert_eq!(release(object), 1);
        }
    }

    /// Needs a sound device: captures this process while a child of it plays the wave file named
    /// by `PHOECORD_LOOPBACK_WAV`, and writes how loud each 100 ms were.
    #[test]
    #[ignore = "needs a sound device"]
    fn a_childs_tone_is_heard() {
        let wav = std::env::var("PHOECORD_LOOPBACK_WAV").expect("a wave file");
        let heard = Arc::new(Mutex::new(Vec::new()));
        let calls = Arc::new(AtomicU32::new(0));
        let loopback = {
            let (heard, calls) = (heard.clone(), calls.clone());
            Loopback::start(std::process::id(), move |s| {
                calls.fetch_add(1, Ordering::Relaxed);
                heard.lock().unwrap().extend_from_slice(s);
                Ok(())
            })
            .unwrap()
        };
        let started = Instant::now();
        std::thread::sleep(Duration::from_secs(1));
        let play = format!("(New-Object Media.SoundPlayer '{wav}').PlaySync()");
        let status = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &play])
            .status()
            .unwrap();
        assert!(status.success());
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(loopback.ended(), None);
        let took = started.elapsed();
        drop(loopback);
        let heard = heard.lock().unwrap();
        let loud: Vec<String> = heard
            .chunks(RATE as usize / 10)
            .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
            .map(|l| format!("{l:.3}"))
            .collect();
        println!(
            "{} samples in {took:?}, {} calls\n{}",
            heard.len(),
            calls.load(Ordering::Relaxed),
            loud.join(" ")
        );
        assert!(heard.iter().any(|s| s.abs() > 0.002), "nothing was heard");
    }

    #[test]
    #[ignore = "needs a sound device"]
    fn a_process_that_is_silent_gives_silence_and_stops_at_once() {
        let calls = Arc::new(AtomicU32::new(0));
        let count = calls.clone();
        let loopback = Loopback::start(std::process::id(), move |s| {
            // Windows' dither.
            assert!(s.iter().all(|s| s.abs() < 0.001));
            count.fetch_add(1, Ordering::Relaxed);
            Ok(())
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        let began = Instant::now();
        drop(loopback);
        assert!(began.elapsed() < Duration::from_millis(500));
        assert!(calls.load(Ordering::Relaxed) >= 3);
    }
}
