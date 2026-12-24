//! What a stream of yours is encoded and announced with, for WebScreenShare (P.104).
//!
//! The client keeps one struct for it, which its engine calls `DesktopVideoQuality`: seven `u32`s,
//! what gives way when the PC or the network cannot keep up, width, height, frames a second and
//! the least, first and most bits a second ([`DEGRADATION`] to [`MAX_BITRATE`]). It is made from
//! the resolution and frame rate of the Go Live window by one function, which knows 18 pairs of
//! them and refuses every other (`quality_for(out, height, fps)`, the reader of [`PRESETS`]; a
//! height and width of 0 are "Source"). From there it goes, for a new stream and for a change of
//! a running one, through two functions of the voice connection:
//!
//! - **limit**: `limit(out, &connection, &quality) -> out`, which lowers it to 720p at 30 or 480p
//!   at 15 when a level of 1 or 2 that the connection keeps says so (what sets the level was not
//!   found), and else copies it;
//! - **bitrate**: `bitrate(out, &connection, &quality) -> out`, which copies all of it but the most
//!   bits a second: 9 Mbit/s above 720p or 30 FPS, else 3.5, or what the server's tier says.
//!
//! What comes out is the engine's `SetVideoQuality` command and, in the same functions, the
//! `max_resolution`, `max_framerate` and `max_bitrate` of the `VIDEO` payload to the voice server:
//! there is no second copy to change.
//!
//! The two callers that send it get the sound of the stream too: **start**, a stream that begins,
//! and **change**, one that runs, which goes on to `start` when none does. Both are
//! `(out, &mut connection, source, kind, sound, &quality)`, the last two on the stack. `sound` is
//! an `Option` of a process and a flag in one word: the process id in the low half, [`SOUND_SOME`]
//! for "there is sound" and [`SOUND_LIVE`] for the flag, without which the engine plays nothing;
//! the client sets both for a window and for a screen. For a screen the process is
//! [`crate::soundshare::SYSTEM`], everything the PC plays but Discord. The engine's
//! `SetSoundshareSource` is made of it.
//!
//! A voice connection is a call or a stream; the byte at [`StreamPolicy::is_stream`] says which,
//! and `limit` and `bitrate` leave a call's camera as it is by it.
//!
//! Windows x64 only: Stable 2.0.101989 and 2.0.102170, Canary 2.0.102180 and 2.0.102196. Every
//! place named here is checked in the code, so a build of another shape is a miss.

use crate::{
    Found,
    index::{Funcs, Index, Isa, Op, Step, Value, op},
    locate::go_live::stack_args,
};
use std::collections::BTreeSet;

/// In the quality: what gives way first, [`KEEP_RESOLUTION`] to [`KEEP_BOTH`].
pub const DEGRADATION: usize = 0;
pub const WIDTH: usize = 4;
pub const HEIGHT: usize = 8;
pub const FPS: usize = 0xC;
/// The most bits a second.
pub const MAX_BITRATE: usize = 0x18;
/// The quality's size.
pub const QUALITY: usize = 0x1C;

/// `MaintainResolution`: the frame rate gives way. The engine scales the picture down only for
/// [`KEEP_FRAME_RATE`] and `Balanced` (2).
pub const KEEP_RESOLUTION: u32 = 0;
/// `MaintainFramerate`: the resolution gives way, what the client asks for with a fixed height.
pub const KEEP_FRAME_RATE: u32 = 1;
/// `MaintainFramerateAndResolution`, what the client asks for with "Source".
pub const KEEP_BOTH: u32 = 3;

/// In a stream's sound: there is some.
pub const SOUND_SOME: u64 = 1 << 32;
/// In a stream's sound: the flag the engine wants with every process.
pub const SOUND_LIVE: u64 = 1 << 40;

/// The `kind` of a source that is a camera or a capture card, whose sound is a microphone's.
pub const KIND_CAMERA: u8 = 2;

/// The pairs of height and frame rate the Go Live window has.
const PRESETS: [(u32, u32); 18] = [
    (0, 60),
    (0, 30),
    (0, 15),
    (0, 5),
    (1440, 60),
    (1440, 30),
    (1440, 15),
    (1080, 60),
    (1080, 30),
    (1080, 15),
    (720, 60),
    (720, 30),
    (720, 15),
    (720, 5),
    (480, 60),
    (480, 30),
    (480, 15),
    (480, 5),
];

const MBIT_9: u64 = 9_000_000;
const MBIT_3_5: u64 = 3_500_000;
/// The most bytes the reader of the presets may have (0xD7 on Canary 2.0.102196). It has no
/// unwind entry, so it ends where the next function starts.
const READER: usize = 0x180;
/// The fifth and sixth argument, from the stack pointer at entry.
const SOUND_ARG: isize = 0x28;
const QUALITY_ARG: isize = 0x30;

/// The client's functions a stream's quality and sound go through.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StreamPolicy {
    /// `limit(out, &connection, &quality) -> out`.
    pub limit: usize,
    /// `bitrate(out, &connection, &quality) -> out`; `out` starts with the quality.
    pub bitrate: usize,
    /// Where a voice connection says that it is a stream's: a `bool`.
    pub is_stream: usize,
    /// The functions the sound goes through, or why they were not found: the quality does not
    /// need them.
    pub sound: Found<StreamSound>,
}

/// The client's functions a stream's sound goes through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StreamSound {
    /// `start(out, &mut connection, source, kind, sound, &quality) -> out`.
    pub start: usize,
    /// `change(..)`, as `start`.
    pub change: usize,
}

impl StreamPolicy {
    /// Every address through `rva`.
    #[must_use]
    pub fn map(self, rva: impl Fn(usize) -> usize) -> StreamPolicy {
        StreamPolicy {
            limit: rva(self.limit),
            bitrate: rva(self.bitrate),
            is_stream: self.is_stream,
            sound: self.sound.map(|sound| StreamSound {
                start: rva(sound.start),
                change: rva(sound.change),
            }),
        }
    }
}

/// The functions a stream's quality and sound go through, or the part that was not found.
pub fn stream_policy(ix: &Index<'_>) -> Found<StreamPolicy> {
    if !matches!(ix.isa, Isa::X86_64 { win64: true }) {
        return Err("stream policy: Windows x64 only".into());
    }
    let reader = presets_reader(ix)?;
    let end = (reader + 1..reader + READER)
        .find(|&at| ix.func(at).is_ok())
        .unwrap_or(reader + READER);
    if !writes_quality(&op::decode(ix.image, ix.isa, reader, end)) {
        return Err(format!(
            "stream policy: the quality made at {reader:#x} has a layout not known"
        ));
    }
    let limits = ix
        .funcs(ix.call_sites(reader))
        .filter(|f| limits(&f.steps()))
        .one("stream policy: the limit of a stream's quality")?;
    let is_stream = stream_flag(&limits.steps())
        .ok_or("stream policy: the limit does not ask first whether it is a stream")?;

    let users = limits.callers();
    let shared = users
        .iter()
        .map(|f| f.calls().into_iter().collect::<BTreeSet<_>>())
        .reduce(|a, b| &a & &b)
        .unwrap_or_default();
    let rates = shared
        .into_iter()
        .filter(|&callee| {
            ix.func(callee).is_ok_and(|f| {
                let steps = f.steps();
                stream_flag(&steps) == Some(is_stream) && sets_bitrate(&steps)
            })
        })
        .collect::<Vec<_>>();
    let bitrate = crate::one("stream policy: the most bits a second", &rates)?;

    Ok(StreamPolicy {
        limit: limits.start,
        bitrate,
        is_stream,
        sound: stream_sound(&users),
    })
}

/// The start and the change of a stream among the `users` of the quality's limit.
fn stream_sound(users: &Funcs<'_>) -> Found<StreamSound> {
    let begins = users
        .iter()
        .filter(|f| begins(&f.steps()))
        .map(|f| f.start)
        .collect::<Vec<_>>();
    let start = crate::one("stream policy: the start of a stream", &begins)?;
    let changes = users
        .iter()
        .filter(|f| f.calls().contains(&start) && takes_sound_and_quality(&f.steps()))
        .map(|f| f.start)
        .collect::<Vec<_>>();
    let change = crate::one("stream policy: the change of a stream", &changes)?;
    Ok(StreamSound { start, change })
}

/// The function that looks its pair up in [`PRESETS`]. It calls nothing and has no unwind entry,
/// so it is named by what calls it: a function that starts right before the table is loaded.
fn presets_reader(ix: &Index<'_>) -> Found<usize> {
    let table = PRESETS
        .iter()
        .flat_map(|(height, fps)| [height.to_le_bytes(), fps.to_le_bytes()].concat())
        .collect::<Vec<_>>();
    let mut readers = ix
        .image
        .find_data(&table)
        .into_iter()
        .flat_map(|at| ix.loads_of(at..at + 1))
        .filter_map(|(site, _)| {
            (site.saturating_sub(0x10)..=site)
                .rev()
                .find(|&at| !ix.call_sites(at).is_empty())
        })
        .collect::<Vec<_>>();
    readers.sort_unstable();
    readers.dedup();
    crate::one("stream policy: the reader of the presets", &readers)
}

/// Whether the reader of the presets writes a quality as named here: the height and frame rate it
/// was asked for at their places, the most bits a second at its own, and both kinds of what gives
/// way.
fn writes_quality(steps: &[Step]) -> bool {
    let win64 = Isa::X86_64 { win64: true };
    let stores = |offset: usize, from: Option<u8>| {
        steps.iter().any(|s| {
            matches!(s.op, Op::Store { value: Value::Reg(reg), offset: at, size: 4, .. }
                if at == offset.cast_signed() && from.is_none_or(|want| want == reg))
        })
    };
    stores(DEGRADATION, None)
        && stores(WIDTH, None)
        && stores(HEIGHT, win64.arg(1))
        && stores(FPS, win64.arg(2))
        && stores(MAX_BITRATE, None)
        && has_imms(
            steps,
            &[
                MBIT_9,
                MBIT_3_5,
                u64::from(KEEP_FRAME_RATE),
                u64::from(KEEP_BOTH),
            ],
        )
}

fn has_imms(steps: &[Step], imms: &[u64]) -> bool {
    imms.iter().all(|&imm| {
        steps
            .iter()
            .any(|s| matches!(s.op, Op::Imm { value, .. } if value == imm))
    })
}

/// Whether these are the steps of `limit`: down to 720p at 30, or 480p at 15.
fn limits(steps: &[Step]) -> bool {
    has_imms(steps, &[720, 30, 480, 15])
}

/// Whether these are the steps of `bitrate`: 9 and 3.5 Mbit/s, and the most bits a second written
/// at its place.
fn sets_bitrate(steps: &[Step]) -> bool {
    has_imms(steps, &[MBIT_9, MBIT_3_5])
        && steps.iter().any(|s| {
            matches!(s.op, Op::Store { value: Value::Reg(_), offset, size: 4, .. }
                if offset == MAX_BITRATE.cast_signed())
        })
}

/// The place of the byte of its second argument a function tests first, before it calls.
fn stream_flag(steps: &[Step]) -> Option<usize> {
    let connection = Isa::X86_64 { win64: true }.arg(1)?;
    steps
        .iter()
        .take_while(|s| !matches!(s.op, Op::Call(_) | Op::Branch(_) | Op::Jump(_)))
        .find_map(|s| match s.op {
            Op::CmpMem {
                base,
                offset,
                size: 1,
                value: 0,
            } if base == connection => usize::try_from(offset).ok(),
            _ => None,
        })
}

/// Whether these are the steps of `start`: it takes the sound and the quality from the stack, asks
/// for a camera, and tests [`SOUND_SOME`] and [`SOUND_LIVE`] at once.
fn begins(steps: &[Step]) -> bool {
    has_imms(steps, &[SOUND_SOME | SOUND_LIVE])
        && steps
            .iter()
            .any(|s| matches!(s.op, Op::Cmp { value, .. } if value == u64::from(KIND_CAMERA)))
        && takes_sound_and_quality(steps)
}

/// Whether a function takes six arguments: the fifth and sixth from the stack, and no seventh.
fn takes_sound_and_quality(steps: &[Step]) -> bool {
    stack_args(steps, false) == [SOUND_ARG, QUALITY_ARG]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        image::Format,
        index::test_image::{BASE, image},
    };

    fn steps(bytes: &[u8]) -> Vec<Step> {
        let img = image(Format::Pe, bytes.to_vec());
        op::decode(&img, Isa::X86_64 { win64: true }, BASE, BASE + bytes.len())
    }

    /// `mov eax, value` for each of `values`.
    fn imms(values: &[u32]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|v| [&[0xb8][..], &v.to_le_bytes()].concat())
            .collect()
    }

    /// `cmp byte [rdx+at], 0`.
    fn asks(at: u32) -> Vec<u8> {
        [&[0x80, 0xba][..], &at.to_le_bytes(), &[0]].concat()
    }

    #[test]
    fn the_stream_flag_is_the_byte_tested_before_anything_is_called() {
        assert_eq!(stream_flag(&steps(&asks(0x350))), Some(0x350));
        let after_a_call = [vec![0xe8, 0, 0, 0, 0], asks(0x350)].concat();
        assert_eq!(stream_flag(&steps(&after_a_call)), None);
        // cmp byte [rcx+350h], 0: of the first argument.
        assert_eq!(stream_flag(&steps(&[0x80, 0xb9, 0x50, 3, 0, 0, 0])), None);
    }

    #[test]
    fn the_limit_has_both_of_its_steps_down() {
        assert!(limits(&steps(&imms(&[720, 30, 480, 15]))));
        assert!(!limits(&steps(&imms(&[720, 30]))));
    }

    #[test]
    fn the_bitrate_is_written_at_its_place() {
        let code = |at: u8| [imms(&[9_000_000, 3_500_000]), vec![0x89, 0x41, at]].concat();
        assert!(sets_bitrate(&steps(&code(0x18)))); // mov [rcx+18h], eax
        assert!(!sets_bitrate(&steps(&code(0x14))));
    }

    /// The writes of the reader of the presets, the height at `height`.
    fn reader(height: u8) -> Vec<u8> {
        let mut code = imms(&[9_000_000, 3_500_000, 1, 3]);
        code.extend([0x44, 0x89, 0x08]); // mov [rax], r9d
        code.extend([0x89, 0x48, 0x04]); // mov [rax+4], ecx
        code.extend([0x89, 0x50, height]); // mov [rax+height], edx
        code.extend([0x44, 0x89, 0x40, 0x0c]); // mov [rax+0ch], r8d
        code.extend([0x44, 0x89, 0x58, 0x18]); // mov [rax+18h], r11d
        code
    }

    #[test]
    fn a_quality_of_another_layout_is_refused() {
        assert!(writes_quality(&steps(&reader(8))));
        assert!(!writes_quality(&steps(&reader(0x10))));
    }

    /// `push rbp; sub rsp, 80h; lea rbp, [rsp+80h]`, a `mov rax, [rbp+at]` for each of `args`,
    /// `mov rdx, 10100000000h` and `cmp r13b, kind`.
    fn start(args: &[u32], kind: u8) -> Vec<u8> {
        let mut code = vec![0x55, 0x48, 0x81, 0xec, 0x80, 0, 0, 0];
        code.extend([0x48, 0x8d, 0xac, 0x24, 0x80, 0, 0, 0]);
        for at in args {
            code.extend([0x48, 0x8b, 0x85]);
            code.extend(at.to_le_bytes());
        }
        code.extend([0x48, 0xba]);
        code.extend((SOUND_SOME | SOUND_LIVE).to_le_bytes());
        code.extend([0x41, 0x80, 0xfd, kind]);
        code
    }

    #[test]
    fn the_start_takes_six_arguments_and_knows_a_camera() {
        // The entry's stack pointer is rbp + 8, so the fifth argument is at rbp + 30h.
        assert!(begins(&steps(&start(&[0x30, 0x38], KIND_CAMERA))));
        assert!(!begins(&steps(&start(&[0x30, 0x38], 3))));
        assert!(!begins(&steps(&start(&[0x30], KIND_CAMERA))));
        assert!(!begins(&steps(&start(&[0x30, 0x38, 0x40], KIND_CAMERA))));
    }

    #[test]
    fn other_platforms_are_a_miss() {
        let img = image(Format::Elf, vec![0xc3; 0x40]);
        let ix = Index::new(&img, Isa::X86_64 { win64: false });
        assert!(stream_policy(&ix).is_err());
    }
}
