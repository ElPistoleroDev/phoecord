//! The last seconds of a call, in memory: a ring of one-second segments of mono Opus packets, and
//! the Ogg Opus file made from them.

use opus_pure::{Application, MAX_PACKET_BYTES, OggOpusWriter, OpusEncoder, OpusHead};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Samples a second, of what comes in and of the file.
pub const RATE: u32 = 48_000;
/// The encoder's bitrate, in bits per second: two minutes are about half a megabyte.
pub const BITRATE: i32 = 32_000;
/// Samples in one packet (20 ms).
const FRAME: usize = (RATE / 50) as usize;
/// Packets in one segment (a second).
const PER_SEGMENT: usize = 50;
/// How much is decoded and thrown away before a file that starts in the middle of the stream: an
/// Opus decoder needs 80 ms to settle there (RFC 7845, 4.6).
const PRE_ROLL: usize = 4;
/// How far the sound may lag behind the clock before silence is put in its place: Windows may
/// give nothing while nothing plays.
const LAG: Duration = Duration::from_millis(500);
/// What stays of the lag then, so sound that is only late still fits.
const KEPT_LAG: Duration = Duration::from_millis(100);

/// About a second of packets, one after another.
#[derive(Default)]
struct Segment {
    bytes: Vec<u8>,
    /// Where each packet ends in `bytes`: a second of the largest packets is under 64 KB.
    ends: Vec<u16>,
}

impl Segment {
    fn packets(&self) -> impl Iterator<Item = &[u8]> {
        let ends = self.ends.iter().map(|&end| usize::from(end));
        std::iter::once(0)
            .chain(ends.clone())
            .zip(ends)
            .map(|(from, to)| &self.bytes[from..to])
    }
}

/// A finished file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    pub ogg: Vec<u8>,
    pub length: Duration,
}

/// The ring.
pub struct Ring {
    seconds: usize,
    segments: VecDeque<Segment>,
}

impl Ring {
    /// Keeps the last `seconds`.
    pub fn new(seconds: u32) -> Ring {
        Ring {
            seconds: seconds.max(1) as usize,
            segments: VecDeque::new(),
        }
    }

    /// Keeps `seconds` from now on; a shorter time drops the oldest at once.
    pub fn set_seconds(&mut self, seconds: u32) {
        self.seconds = seconds.max(1) as usize;
        self.trim();
    }

    pub fn clear(&mut self) {
        self.segments = VecDeque::new();
    }

    /// Adds the next 20 ms.
    pub fn push(&mut self, packet: &[u8]) {
        if self
            .segments
            .back()
            .is_none_or(|s| s.ends.len() >= PER_SEGMENT)
        {
            // A full second takes only what it needs from now on.
            if let Some(full) = self.segments.back_mut() {
                full.bytes.shrink_to_fit();
            }
            self.segments.push_back(Segment {
                bytes: Vec::new(),
                ends: Vec::with_capacity(PER_SEGMENT),
            });
            self.trim();
        }
        if let Some(last) = self.segments.back_mut()
            && let Ok(end) = u16::try_from(last.bytes.len() + packet.len())
        {
            last.bytes.extend_from_slice(packet);
            last.ends.push(end);
        }
    }

    /// One segment more than asked for: the newest is filling, and the pre-roll is in the oldest.
    fn trim(&mut self) {
        while self.segments.len() > self.seconds + 2 {
            self.segments.pop_front();
        }
    }

    fn packets(&self) -> usize {
        self.segments.iter().map(|s| s.ends.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// The last seconds as an Ogg Opus file; `None` with nothing in the ring.
    pub fn clip(&self) -> Result<Option<Clip>, String> {
        let fail = |e: opus_pure::Error| e.to_string();
        let have = self.packets();
        let from = have.saturating_sub(self.seconds * PER_SEGMENT + PRE_ROLL);
        let mut head = OpusHead::new(1, RATE).map_err(fail)?;
        if from > 0 {
            head.pre_skip = (PRE_ROLL * FRAME) as u16;
        }
        let samples = ((have - from) * FRAME).saturating_sub(usize::from(head.pre_skip));
        if samples == 0 {
            return Ok(None);
        }
        let mut writer = OggOpusWriter::new(Vec::new(), head).map_err(fail)?;
        for packet in self.segments.iter().flat_map(Segment::packets).skip(from) {
            writer
                .write_packet_with_duration(packet, FRAME as u32)
                .map_err(fail)?;
        }
        Ok(Some(Clip {
            ogg: writer.finish().map_err(fail)?,
            length: Duration::from_millis(samples as u64 * 1000 / u64::from(RATE)),
        }))
    }
}

/// Encodes what is heard into a ring.
pub struct Recorder {
    ring: Arc<Mutex<Ring>>,
    encoder: OpusEncoder,
    /// Samples that do not fill a packet yet.
    waiting: Vec<f32>,
    packet: Vec<u8>,
    started: Option<Instant>,
    /// How much of the clock's time since `started` is in the ring.
    heard: Duration,
}

impl Recorder {
    pub fn new(ring: Arc<Mutex<Ring>>) -> Result<Recorder, String> {
        let mut encoder =
            OpusEncoder::new(RATE as i32, 1, Application::Audio).map_err(|e| e.to_string())?;
        encoder.bitrate_bps = BITRATE;
        Ok(Recorder {
            ring,
            encoder,
            waiting: Vec::with_capacity(FRAME),
            packet: vec![0; MAX_PACKET_BYTES],
            started: None,
            heard: Duration::ZERO,
        })
    }

    /// Takes the next mono samples at [`RATE`]; none when nothing came until `now`.
    pub fn hear(&mut self, samples: &[f32], now: Instant) -> Result<(), String> {
        let started = *self.started.get_or_insert(now);
        self.encode(samples)?;
        self.heard += time_of(samples.len());
        let lag = now
            .saturating_duration_since(started)
            .saturating_sub(self.heard);
        if lag > LAG {
            let missing = lag - KEPT_LAG;
            self.heard += missing;
            // After the PC slept, no more silence than the ring holds.
            let most = self.ring().seconds + 2;
            let missing = missing.min(Duration::from_secs(most as u64));
            let silence = vec![0.0; (missing.as_secs_f64() * f64::from(RATE)) as usize];
            self.encode(&silence)?;
        }
        Ok(())
    }

    fn ring(&self) -> std::sync::MutexGuard<'_, Ring> {
        self.ring.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn encode(&mut self, mut samples: &[f32]) -> Result<(), String> {
        while !samples.is_empty() {
            let (now, later) = samples.split_at(samples.len().min(FRAME - self.waiting.len()));
            self.waiting.extend_from_slice(now);
            samples = later;
            if self.waiting.len() == FRAME {
                let n = self
                    .encoder
                    .encode(&self.waiting, FRAME, &mut self.packet)
                    .map_err(|e| e.to_string())?;
                self.waiting.clear();
                self.ring().push(&self.packet[..n]);
            }
        }
        Ok(())
    }
}

fn time_of(samples: usize) -> Duration {
    Duration::from_nanos(samples as u64 * 1_000_000_000 / u64::from(RATE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice_messages::parse_ogg_opus;

    /// Packet number `i`, told apart by its bytes (the ring does not look into them).
    fn packet(i: usize) -> Vec<u8> {
        // The first byte says 20 ms, one frame.
        let mut p = vec![0xF8];
        p.extend((i as u32).to_le_bytes());
        p
    }

    fn numbers(ring: &Ring) -> Vec<u32> {
        ring.segments
            .iter()
            .flat_map(Segment::packets)
            .map(|p| u32::from_le_bytes(p[1..5].try_into().unwrap()))
            .collect()
    }

    fn filled(seconds: u32, packets: usize) -> Ring {
        let mut ring = Ring::new(seconds);
        (0..packets).for_each(|i| ring.push(&packet(i)));
        ring
    }

    #[test]
    fn a_full_second_takes_no_more_memory_than_its_sound() {
        let ring = filled(120, 50 * 200);
        let full = ring.segments.iter().take(ring.segments.len() - 1);
        for s in full {
            assert_eq!((s.ends.len(), s.ends.capacity()), (50, 50));
            assert!(s.bytes.capacity() <= s.bytes.len() + 16);
        }
    }

    #[test]
    fn a_partly_filled_ring_gives_what_it_has() {
        let ring = filled(30, 125);
        assert_eq!(numbers(&ring), (0..125).collect::<Vec<u32>>());
        let clip = ring.clip().unwrap().unwrap();
        // 2.5 s less the encoder's delay.
        assert_eq!(clip.length, Duration::from_millis(2493));
        let audio = parse_ogg_opus(&clip.ogg).unwrap();
        assert!((audio.duration_secs - 2.4935).abs() < 1e-9);
        assert_eq!(audio.packets.len(), 125);
    }

    #[test]
    fn a_full_ring_drops_the_oldest_and_keeps_the_order() {
        let ring = filled(30, 50 * 100 + 7);
        let kept = numbers(&ring);
        assert_eq!(kept.last(), Some(&5006));
        assert!(kept.windows(2).all(|w| w[1] == w[0] + 1));
        assert!(kept.len() >= 30 * 50 + PRE_ROLL && kept.len() <= 32 * 50);
        let clip = ring.clip().unwrap().unwrap();
        assert_eq!(clip.length, Duration::from_secs(30));
        let audio = parse_ogg_opus(&clip.ogg).unwrap();
        assert_eq!(audio.duration_secs, 30.0);
    }

    #[test]
    fn a_full_ring_gives_the_whole_time_at_every_moment() {
        let mut ring = filled(3, 1000);
        for i in 0..120 {
            assert_eq!(ring.clip().unwrap().unwrap().length.as_secs(), 3);
            ring.push(&packet(1000 + i));
        }
    }

    #[test]
    fn an_empty_or_cleared_ring_gives_no_file() {
        let mut ring = filled(30, 60);
        ring.clear();
        assert!(ring.is_empty());
        assert_eq!(ring.clip(), Ok(None));
        assert_eq!(Ring::new(30).clip(), Ok(None));
    }

    #[test]
    fn a_shorter_time_applies_at_once() {
        let mut ring = filled(60, 60 * 50);
        ring.set_seconds(30);
        assert_eq!(ring.clip().unwrap().unwrap().length.as_secs(), 30);
        assert!(ring.segments.len() <= 32);
    }

    fn tone(samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.3)
            .collect()
    }

    #[test]
    fn a_recorded_tone_comes_back_from_the_file() {
        use opus_pure::{OggOpusReader, OpusDecoder};
        let ring = Arc::new(Mutex::new(Ring::new(2)));
        let mut recorder = Recorder::new(ring.clone()).unwrap();
        let start = Instant::now();
        for (i, part) in tone(RATE as usize * 6).chunks(441).enumerate() {
            let at = start + time_of(441 * i);
            recorder.hear(part, at).unwrap();
        }
        let clip = ring.lock().unwrap().clip().unwrap().unwrap();
        assert_eq!(clip.length, Duration::from_secs(2));
        assert!(clip.ogg.len() < 20_000, "{}", clip.ogg.len());
        let mut reader = OggOpusReader::new(&clip.ogg[..]).unwrap();
        assert_eq!(
            (reader.head().channel_count, reader.head().pre_skip),
            (1, 3840)
        );
        let mut decoder = OpusDecoder::new(RATE as i32, 1).unwrap();
        let mut out = vec![0.0f32; 5760];
        let mut heard = Vec::new();
        while let Some(p) = reader.read_packet().unwrap() {
            let n = decoder.decode(&p.data, 5760, &mut out).unwrap();
            heard.extend_from_slice(&out[..n]);
        }
        let heard = &heard[3840..];
        assert_eq!(heard.len(), RATE as usize * 2);
        let loud = (heard.iter().map(|s| s * s).sum::<f32>() / heard.len() as f32).sqrt();
        assert!((loud - 0.3 / 2f32.sqrt()).abs() < 0.03, "{loud}");
    }

    #[test]
    fn silence_stands_for_the_time_nothing_came() {
        let ring = Arc::new(Mutex::new(Ring::new(30)));
        let mut recorder = Recorder::new(ring.clone()).unwrap();
        let start = Instant::now();
        let packets = || ring.lock().unwrap().packets();
        recorder.hear(&tone(4800), start).unwrap();
        // A little late is not silence.
        recorder
            .hear(&[], start + Duration::from_millis(400))
            .unwrap();
        assert_eq!(packets(), 5);
        recorder
            .hear(&[], start + Duration::from_millis(2100))
            .unwrap();
        assert_eq!(packets(), 100);
        recorder
            .hear(&[], start + Duration::from_millis(2200))
            .unwrap();
        assert_eq!(packets(), 100);
        // Hours of sleep are not encoded.
        recorder
            .hear(&[], start + Duration::from_secs(9000))
            .unwrap();
        assert_eq!(ring.lock().unwrap().segments.len(), 32);
    }
}
