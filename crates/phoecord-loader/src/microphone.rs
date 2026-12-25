//! The microphone VoiceMessages records from (P.14): the input device its setting names, else
//! the default one, through winmm's `waveIn`, 16-bit mono at [`RATE`] (the wave mapper converts
//! from what the device gives); and the default output a take is listened to on ([`Speaker`]).
//!
//! [`WaveIn::start`] opens the device on a thread of its own and says whether that worked; the
//! thread keeps four buffers of 100 ms queued, wakes on the device's event and copies each full
//! buffer into the take. A take keeps at most [`MAX_MS`] of sound and drops what comes after
//! (the plugin stops it there). [`WaveIn::stop`] ends the thread, which hands back the take:
//! `waveInReset` returns the buffer that was filling, so the take ends where the click was.
//!
//! The thread also ends without a `stop`, which closes the device: at once when the plugin no
//! longer runs (switched off, crashed; the take is thrown away), when the take is full, and at
//! [`LIMIT`] by the clock, should the device give less sound than time passes.
//! Nothing is written to disk.
//!
//! The loader lends it in an in-process launch (`start::engine_from`); on a proxy launch the
//! plugin runs in `phoecord.exe`, which lends its own (feature `player`).

use phoecord_plugins::voice_messages::{BARS, MAX_MS, Microphone, RATE, device_at, loudness};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Media::Audio::{
    CALLBACK_EVENT, HWAVEIN, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR,
    WAVEINCAPSW, WHDR_DONE, waveInAddBuffer, waveInClose, waveInGetDevCapsW, waveInGetNumDevs,
    waveInOpen, waveInPrepareHeader, waveInReset, waveInStart, waveInUnprepareHeader, waveOutClose,
    waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader, waveOutWrite,
};
use windows_sys::Win32::Media::MMSYSERR_NOERROR;
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

/// Buffers queued on the device at once.
const BUFFERS: usize = 4;
/// Samples in one buffer: 100 ms.
const BUFFER_SAMPLES: usize = (RATE / 10) as usize;
/// The most samples a take keeps.
const MAX_SAMPLES: usize = (MAX_MS * RATE as u64 / 1000) as usize;

/// The longest the device stays open. Past [`MAX_MS`], so that the plugin stops a take first.
const LIMIT: Duration = Duration::from_millis(MAX_MS + 10_000);

/// What has been recorded so far, capped at [`MAX_SAMPLES`].
#[derive(Default)]
struct Take {
    samples: Vec<i16>,
}

impl Take {
    fn push(&mut self, part: &[i16]) {
        let room = MAX_SAMPLES.saturating_sub(self.samples.len());
        self.samples
            .extend_from_slice(&part[..part.len().min(room)]);
    }

    fn is_full(&self) -> bool {
        self.samples.len() >= MAX_SAMPLES
    }

    fn ms(&self) -> u64 {
        self.samples.len() as u64 * 1000 / u64::from(RATE)
    }

    /// The samples from -1 to 1.
    fn into_samples(self) -> Vec<f32> {
        self.samples
            .into_iter()
            .map(|s| f32::from(s) / 32768.0)
            .collect()
    }
}

struct Running {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<Take>,
}

/// How loud each of the last tenths of a second was, for the window.
type Levels = Arc<Mutex<VecDeque<f32>>>;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Adds what `samples` say, a level for each tenth of a second.
fn hear(levels: &Mutex<VecDeque<f32>>, samples: &[i16]) {
    let mut levels = lock(levels);
    for part in samples.chunks(BUFFER_SAMPLES) {
        let part: Vec<f32> = part.iter().map(|s| f32::from(*s) / 32768.0).collect();
        if levels.len() >= BARS {
            levels.pop_front();
        }
        levels.push_back(loudness(&part));
    }
}

/// The input devices' names, in the system's order (it cuts them at 31 characters).
fn inputs() -> Vec<String> {
    // SAFETY: no arguments, and it may be called from any thread.
    let count = unsafe { waveInGetNumDevs() } as usize;
    (0..count)
        .map(|n| {
            // SAFETY: plain numbers; all zero is a valid value.
            let mut caps: WAVEINCAPSW = unsafe { std::mem::zeroed() };
            // SAFETY: `caps` is valid for its size for the call.
            let got = unsafe { waveInGetDevCapsW(n, &mut caps, size_of::<WAVEINCAPSW>() as u32) };
            // Copied out: the structure is packed.
            let name = caps.szPname;
            let len = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            // One that does not answer keeps its place in the list.
            if got == MMSYSERR_NOERROR {
                String::from_utf16_lossy(&name[..len])
            } else {
                String::new()
            }
        })
        .collect()
}

/// What plays now.
struct Playing {
    stop: Arc<AtomicBool>,
    since: Instant,
    thread: JoinHandle<()>,
}

/// The input device, and the output a take is listened to on.
pub struct WaveIn {
    /// Whether the plugin still runs.
    wanted: Arc<dyn Fn() -> bool + Send + Sync>,
    running: Mutex<Option<Running>>,
    recorded_ms: Arc<AtomicU64>,
    levels: Levels,
    playing: Mutex<Option<Playing>>,
}

impl WaveIn {
    /// Records only while `wanted` says so; asked about every 50 ms during a take.
    pub fn new(wanted: impl Fn() -> bool + Send + Sync + 'static) -> WaveIn {
        WaveIn {
            wanted: Arc::new(wanted),
            running: Mutex::default(),
            recorded_ms: Arc::default(),
            levels: Levels::default(),
            playing: Mutex::default(),
        }
    }
}

impl Microphone for WaveIn {
    fn start(&self, device: &str) -> Result<(), String> {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if running.is_some() {
            return Err("already recording".into());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let recorded = self.recorded_ms.clone();
        recorded.store(0, Ordering::SeqCst);
        lock(&self.levels).clear();
        let input = device_at(&inputs(), device).map_or(WAVE_MAPPER, |n| n as u32);
        let (opened, opened_rx) = mpsc::channel();
        let thread = {
            let stop = stop.clone();
            let wanted = self.wanted.clone();
            let levels = self.levels.clone();
            std::thread::Builder::new()
                .name("phoecord-microphone".into())
                .spawn(move || record(input, &stop, &*wanted, &recorded, &levels, &opened))
                .map_err(|e| e.to_string())?
        };
        match opened_rx.recv() {
            Ok(Ok(())) => {
                *running = Some(Running { stop, thread });
                Ok(())
            }
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err("the recording thread ended".into()),
        }
    }

    fn recorded_ms(&self) -> u64 {
        self.recorded_ms.load(Ordering::SeqCst)
    }

    fn stop(&self) -> Vec<f32> {
        let running = self
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some(Running { stop, thread }) = running else {
            return Vec::new();
        };
        stop.store(true, Ordering::SeqCst);
        thread.join().map(Take::into_samples).unwrap_or_default()
    }

    fn is_recording(&self) -> bool {
        lock(&self.running)
            .as_ref()
            .is_some_and(|r| !r.thread.is_finished())
    }

    fn devices(&self) -> Vec<String> {
        inputs()
    }

    fn levels(&self) -> Vec<f32> {
        lock(&self.levels).iter().copied().collect()
    }

    fn play(&self, samples: Arc<Vec<f32>>) -> Result<(), String> {
        self.stop_playing();
        let stop = Arc::new(AtomicBool::new(false));
        let (opened, opened_rx) = mpsc::channel();
        let thread = {
            let stop = stop.clone();
            let wanted = self.wanted.clone();
            std::thread::Builder::new()
                .name("phoecord-voice-listen".into())
                .spawn(move || play(&samples, &stop, &*wanted, &opened))
                .map_err(|e| e.to_string())?
        };
        opened_rx
            .recv()
            .unwrap_or_else(|_| Err("the playing thread ended".into()))?;
        *lock(&self.playing) = Some(Playing {
            stop,
            since: Instant::now(),
            thread,
        });
        Ok(())
    }

    fn played_ms(&self) -> Option<u64> {
        let playing = lock(&self.playing);
        let p = playing.as_ref().filter(|p| !p.thread.is_finished())?;
        Some(p.since.elapsed().as_millis() as u64)
    }

    fn stop_playing(&self) {
        let playing = lock(&self.playing).take();
        if let Some(Playing { stop, thread, .. }) = playing {
            stop.store(true, Ordering::SeqCst);
            let _ = thread.join();
        }
    }
}

/// The format of a take, recorded and played.
fn format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 2,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    }
}

/// The default output with one buffer, the whole take; closed on drop.
struct Speaker {
    handle: HWAVEOUT,
    /// Boxed: the device holds the header's address until it is unprepared.
    header: Box<WAVEHDR>,
    /// What the header points to.
    _samples: Vec<i16>,
}

impl Speaker {
    fn play(mut samples: Vec<i16>) -> Result<Speaker, String> {
        let header = WAVEHDR {
            lpData: samples.as_mut_ptr().cast(),
            // At most `MAX_SAMPLES`, 29 MB.
            dwBufferLength: (samples.len() * 2) as u32,
            dwBytesRecorded: 0,
            dwUser: 0,
            dwFlags: 0,
            dwLoops: 0,
            lpNext: std::ptr::null_mut(),
            reserved: 0,
        };
        let mut handle: HWAVEOUT = std::ptr::null_mut();
        // SAFETY: `handle` and the format outlive the call; no callback is asked for.
        let opened = unsafe { waveOutOpen(&mut handle, WAVE_MAPPER, &format(), 0, 0, 0) };
        if opened != MMSYSERR_NOERROR {
            return Err(match opened {
                // MMSYSERR_BADDEVICEID, MMSYSERR_NODRIVER.
                2 | 6 => "no sound output".into(),
                code => format!("waveOutOpen error {code}"),
            });
        }
        let mut speaker = Speaker {
            handle,
            header: Box::new(header),
            _samples: samples,
        };
        let size = size_of::<WAVEHDR>() as u32;
        // SAFETY: the open device; the header and its samples are heap allocations owned by
        // `speaker`, which gives them back before freeing them (`Drop`).
        let prepared = unsafe { waveOutPrepareHeader(handle, &mut *speaker.header, size) };
        if prepared != MMSYSERR_NOERROR {
            return Err(format!("waveOutPrepareHeader error {prepared}"));
        }
        // SAFETY: as above; the header is prepared.
        let written = unsafe { waveOutWrite(handle, &mut *speaker.header, size) };
        if written != MMSYSERR_NOERROR {
            return Err(format!("waveOutWrite error {written}"));
        }
        Ok(speaker)
    }

    fn done(&self) -> bool {
        // The device sets the flag on another thread; read it as it is now. `WAVEHDR` is packed,
        // so the field is read through a raw pointer, unaligned.
        let field = &raw const self.header.dwFlags;
        // SAFETY: a valid field of the header owned by `self`.
        unsafe { field.read_unaligned() & WHDR_DONE != 0 }
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        // SAFETY: the device opened in `play`; reset gives the buffer back, so the header can be
        // unprepared before its memory is freed with `self`; then the device is closed, once.
        unsafe {
            waveOutReset(self.handle);
            waveOutUnprepareHeader(self.handle, &mut *self.header, size_of::<WAVEHDR>() as u32);
            waveOutClose(self.handle);
        }
    }
}

/// The playing thread: open, say so, play until the end, `stop`, or the plugin no longer runs.
fn play(
    samples: &[f32],
    stop: &AtomicBool,
    wanted: &dyn Fn() -> bool,
    opened: &mpsc::Sender<Result<(), String>>,
) {
    let whole = samples
        .iter()
        .map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)
        .collect();
    let speaker = match Speaker::play(whole) {
        Ok(speaker) => speaker,
        Err(e) => {
            let _ = opened.send(Err(e));
            return;
        }
    };
    let _ = opened.send(Ok(()));
    // By the clock too, should the device be pulled out.
    let length = Duration::from_millis(samples.len() as u64 * 1000 / u64::from(RATE) + 2000);
    let since = Instant::now();
    while !stop.load(Ordering::SeqCst) && wanted() && !speaker.done() && since.elapsed() < length {
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// The device, its event and its buffers; closed on drop.
struct Device {
    handle: HWAVEIN,
    event: HANDLE,
    /// Boxed: the device holds each header's address until it is unprepared.
    #[allow(clippy::vec_box)]
    headers: Vec<Box<WAVEHDR>>,
    buffers: Vec<Vec<i16>>,
}

impl Device {
    /// Opens the device numbered `input` ([`WAVE_MAPPER`]: the default one).
    fn open(input: u32) -> Result<Device, String> {
        let format = format();
        // SAFETY: an auto-reset event with no name and default security; checked for null.
        let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        if event.is_null() {
            return Err("CreateEventW failed".into());
        }
        let mut handle: HWAVEIN = std::ptr::null_mut();
        // SAFETY: `handle` and `format` outlive the call; the callback is the event created above,
        // which stays open until the device is closed (`Drop`).
        let opened = unsafe {
            waveInOpen(
                &mut handle,
                input,
                &format,
                event as usize,
                0,
                CALLBACK_EVENT,
            )
        };
        if opened != MMSYSERR_NOERROR {
            // SAFETY: the event created above, not used by anything else.
            unsafe { CloseHandle(event) };
            return Err(match opened {
                // MMSYSERR_BADDEVICEID, MMSYSERR_NODRIVER, WAVERR_BADFORMAT.
                2 | 6 => "no microphone".into(),
                32 => "the microphone does not record 16-bit mono".into(),
                code => format!("waveInOpen error {code}"),
            });
        }
        let mut device = Device {
            handle,
            event,
            headers: Vec::with_capacity(BUFFERS),
            buffers: (0..BUFFERS).map(|_| vec![0i16; BUFFER_SAMPLES]).collect(),
        };
        for i in 0..BUFFERS {
            let mut header = Box::new(WAVEHDR {
                lpData: device.buffers[i].as_mut_ptr().cast(),
                dwBufferLength: (BUFFER_SAMPLES * 2) as u32,
                dwBytesRecorded: 0,
                dwUser: 0,
                dwFlags: 0,
                dwLoops: 0,
                lpNext: std::ptr::null_mut(),
                reserved: 0,
            });
            // SAFETY: the header and its buffer are heap allocations owned by `device`, which
            // unprepares them before freeing them (`Drop`).
            let prepared =
                unsafe { waveInPrepareHeader(handle, &mut *header, size_of::<WAVEHDR>() as u32) };
            if prepared != MMSYSERR_NOERROR {
                return Err(format!("waveInPrepareHeader error {prepared}"));
            }
            device.headers.push(header);
            device.queue(i)?;
        }
        // SAFETY: an open device with its buffers queued.
        let started = unsafe { waveInStart(handle) };
        if started != MMSYSERR_NOERROR {
            return Err(format!("waveInStart error {started}"));
        }
        Ok(device)
    }

    /// Give buffer `i` (prepared) back to the device.
    fn queue(&mut self, i: usize) -> Result<(), String> {
        // SAFETY: header `i` is prepared and owned by `self` (see `open`).
        let added = unsafe {
            waveInAddBuffer(
                self.handle,
                &mut *self.headers[i],
                size_of::<WAVEHDR>() as u32,
            )
        };
        if added == MMSYSERR_NOERROR {
            Ok(())
        } else {
            Err(format!("waveInAddBuffer error {added}"))
        }
    }

    /// Copy every buffer the device is done with into `take`; give it back when `requeue`.
    fn collect(&mut self, take: &mut Take, requeue: bool) -> Result<(), String> {
        for i in 0..BUFFERS {
            // The device sets the flag on another thread; read it as it is now. `WAVEHDR` is
            // packed, so the field is read through a raw pointer, unaligned.
            let field = &raw const self.headers[i].dwFlags;
            // SAFETY: a valid field of a header owned by `self`, read without alignment.
            let flags = unsafe { field.read_unaligned() };
            if flags & WHDR_DONE == 0 {
                continue;
            }
            let bytes = self.headers[i].dwBytesRecorded as usize;
            take.push(&self.buffers[i][..(bytes / 2).min(BUFFER_SAMPLES)]);
            self.headers[i].dwFlags &= !WHDR_DONE;
            if requeue {
                self.queue(i)?;
            }
        }
        Ok(())
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: the device opened in `open`; reset returns every queued buffer, so each header
        // can be unprepared before its memory is freed with `self`; then the device and its event
        // are closed, once.
        unsafe {
            waveInReset(self.handle);
            for header in &mut self.headers {
                waveInUnprepareHeader(self.handle, &mut **header, size_of::<WAVEHDR>() as u32);
            }
            waveInClose(self.handle);
            CloseHandle(self.event);
        }
    }
}

/// Fills a take with `next` (waits for sound; `false`: the device failed) until `stop`, `limit`, a
/// full take, or the plugin no longer runs: then nothing is kept.
fn fill(
    stop: &AtomicBool,
    wanted: &dyn Fn() -> bool,
    limit: Duration,
    recorded_ms: &AtomicU64,
    mut next: impl FnMut(&mut Take) -> bool,
) -> Take {
    let started = Instant::now();
    let mut take = Take::default();
    while !stop.load(Ordering::SeqCst) && !take.is_full() && started.elapsed() < limit {
        if !wanted() {
            return Take::default();
        }
        if !next(&mut take) {
            break;
        }
        recorded_ms.store(take.ms(), Ordering::SeqCst);
    }
    take
}

/// The recording thread: open, say so, record (see [`fill`]), close, give the take.
fn record(
    input: u32,
    stop: &AtomicBool,
    wanted: &dyn Fn() -> bool,
    recorded_ms: &AtomicU64,
    levels: &Mutex<VecDeque<f32>>,
    opened: &mpsc::Sender<Result<(), String>>,
) -> Take {
    let mut device = match Device::open(input) {
        Ok(device) => device,
        Err(e) => {
            let _ = opened.send(Err(e));
            return Take::default();
        }
    };
    let _ = opened.send(Ok(()));
    let mut take = fill(stop, wanted, LIMIT, recorded_ms, |take| {
        // SAFETY: the device's own event, open while `device` lives.
        unsafe { WaitForSingleObject(device.event, 50) };
        let before = take.samples.len();
        let ok = device.collect(take, true).is_ok();
        hear(levels, &take.samples[before..]);
        ok
    });
    if !wanted() {
        return Take::default();
    }
    // SAFETY: the open device; the buffer it was filling comes back marked done.
    unsafe { waveInReset(device.handle) };
    let _ = device.collect(&mut take, false);
    take
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_take_is_capped_and_turned_into_samples() {
        let mut take = Take::default();
        take.push(&[16384, -32768, 0]);
        assert_eq!(take.ms(), 0);
        take.push(&vec![0; BUFFER_SAMPLES]);
        assert_eq!(take.ms(), 100);
        take.push(&vec![1; MAX_SAMPLES]);
        assert_eq!(take.samples.len(), MAX_SAMPLES);
        assert_eq!(take.ms(), MAX_MS);
        assert_eq!(&take.into_samples()[..3], [0.5, -1.0, 0.0]);
    }

    #[test]
    fn the_levels_are_the_last_ones_a_tenth_of_a_second_each() {
        let levels = Mutex::default();
        hear(&levels, &[]);
        assert!(lock(&levels).is_empty());
        hear(&levels, &vec![0; BUFFER_SAMPLES * BARS]);
        hear(&levels, &[16384; BUFFER_SAMPLES * 2]);
        let heard: Vec<f32> = lock(&levels).iter().copied().collect();
        assert_eq!(heard.len(), BARS);
        assert_eq!(heard[BARS - 3..], [0.0, 0.5, 0.5]);
    }

    #[test]
    fn stop_without_a_start_gives_nothing() {
        let mic = WaveIn::new(|| true);
        assert!(mic.stop().is_empty());
        assert!(!mic.is_recording());
        assert_eq!(mic.recorded_ms(), 0);
        mic.stop_playing();
        assert_eq!(mic.played_ms(), None);
    }

    /// 100 ms of sound per call, without a device.
    fn sound(take: &mut Take) -> bool {
        take.push(&[1; BUFFER_SAMPLES]);
        true
    }

    #[test]
    fn a_plugin_switched_off_ends_the_recording_and_keeps_nothing() {
        let asked = AtomicU64::new(0);
        let wanted = || asked.fetch_add(1, Ordering::SeqCst) < 3;
        let (stop, ms) = (AtomicBool::new(false), AtomicU64::new(0));
        let take = fill(&stop, &wanted, LIMIT, &ms, sound);
        assert_eq!(ms.load(Ordering::SeqCst), 300, "it was recording");
        assert!(take.samples.is_empty());
    }

    #[test]
    fn a_recording_nobody_stops_ends_by_itself() {
        let (stop, ms) = (AtomicBool::new(false), AtomicU64::new(0));
        let take = fill(&stop, &|| true, LIMIT, &ms, sound);
        assert_eq!(take.ms(), MAX_MS, "a full take");
        // A device that gives no sound: by the clock.
        let limit = Duration::from_millis(30);
        let silent = |_: &mut Take| {
            std::thread::sleep(Duration::from_millis(5));
            true
        };
        assert_eq!(fill(&stop, &|| true, limit, &ms, silent).ms(), 0);
    }
}
