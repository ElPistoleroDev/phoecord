//! SoundboardToVoice's place in Phoenix's media engine, `discord_media_core.dll` (2.0.x): the
//! microphone's block after noise suppression and before anything else reads it (P.72).
//!
//! The engine's capture worker takes 10 ms of the microphone at a time into one buffer of `f32`
//! from -1 to 1, interleaved, 480 frames at 48 kHz, and hands it to one function that runs the
//! echo canceller, noise suppression (WebRTC's or Krisp), the gain control and the voice gate **in
//! place**. That function ([`MicBlock::process`]) also answers whether the gate is open:
//! voice activity, or the push-to-talk key and its release delay. From that answer the worker
//! derives the speaking state, and it sends the block or not. With the microphone muted it
//! overwrites the block with zeros afterwards, whatever is in it.
//!
//! So a detour that runs the function first and then adds a sound to the block and says the gate
//! is open puts the sound into the outgoing voice, with the speaking state right by itself:
//!
//! ```text
//! fn process(out: *mut Answer, processor, block: *mut f32, samples: usize, input: *const Input)
//!     -> *mut Answer
//! ```
//!
//! Read from Stable 2.0.101989. Nothing is taken for granted: the function is found by its check
//! that the block is `channels * 480` samples for 1 to 8 channels; its one caller must pass it a
//! 48 kHz block with an input whose "muted" byte is the engine's own mute flag, and must keep the
//! answer's gate byte as the state it publishes. Anything else is a miss, and the feature is off.
//!
//! Like [`crate::media_gain`], it reads raw sections, not an [`crate::index::Index`]: the library
//! is over 80 MB.

use crate::{Found, media_gain::Span};
use iced_x86::{Code, Decoder, DecoderOptions, Instruction, Mnemonic, OpKind, Register};

/// Frames in a block, for each channel: 10 ms.
pub const FRAMES: usize = 480;
/// The block's rate.
pub const RATE: u32 = 48_000;
/// The most channels a block has.
pub const MAX_CHANNELS: usize = 8;

/// The function to detour and what the detour reads and writes besides the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MicBlock {
    /// `process`, an address in the spans' terms.
    pub process: usize,
    /// The byte of the answer that is 1 when the function failed: the block is then not
    /// processed and the rest of the answer not written.
    pub failed: usize,
    /// The byte of the answer that says the voice gate is open, 0 or 1.
    pub open: usize,
    /// The byte of the input that says the microphone is muted.
    pub muted: usize,
}

/// The library as the locator reads it.
pub struct Library<'s, 'a> {
    pub spans: &'s [Span<'a>],
    /// The module's base, in the spans' terms.
    pub base: usize,
    /// The exception directory: `(begin, end, unwind)` RVAs, sorted.
    pub functions: &'a [u8],
}

/// Finds [`MicBlock`], or says what is missing.
pub fn mic_block(library: &Library<'_, '_>) -> Found<MicBlock> {
    let mut found: Vec<usize> = library
        .size_checks()
        .into_iter()
        .filter_map(|at| library.checks_block(at))
        .collect();
    found.dedup();
    let process = crate::one("microphone block's processing", &found)?;
    if !library.entry_hookable(process) {
        return Err(format!("the processing at {process:#x} has no plain entry"));
    }
    let call = crate::one(
        "call of the microphone block's processing",
        &library.calls_of(process),
    )?;
    let (start, end) = library
        .function(call)
        .ok_or_else(|| "the capture worker is no function".to_owned())?;
    let code = library.sweep(start, end);
    let at = code
        .iter()
        .position(|insn| insn.ip() as usize == call)
        .ok_or_else(|| "the capture worker does not decode".to_owned())?;
    let (before, after) = (&code[..at], &code[at + 1..]);
    let args = arguments(before)
        .ok_or_else(|| "the block's processing is called in another way".to_owned())?;
    if !before
        .iter()
        .rev()
        .take(1200)
        .any(|insn| immediate(insn) == Some(u64::from(RATE)))
    {
        return Err(format!("the capture worker does not say {RATE} Hz"));
    }
    if !after.iter().any(|insn| {
        insn.mnemonic() == Mnemonic::Mulss
            && insn.is_ip_rel_memory_operand()
            && library.f32_at(insn.ip_rel_memory_address() as usize) == Some(32768.0)
    }) {
        return Err("the block is not read as samples from -1 to 1".to_owned());
    }
    let muted = muted(before, after, args.input).ok_or_else(|| "mute flag not found".to_owned())?;
    let open = crate::one("gate's answer", &open(after, args.out))?;
    if !frame_byte_read(after, args.out, 0) {
        return Err("the answer's failure is not read".to_owned());
    }
    Ok(MicBlock {
        process,
        failed: 0,
        open,
        muted,
    })
}

/// Where the caller keeps the answer and the input, as offsets from its `rbp`.
struct Args {
    out: i64,
    input: i64,
}

/// The five arguments before the call: `lea rcx, [rbp + out]`, `r8` and `r9` loaded, and
/// `[rsp + 20h]` a `lea [rbp + input]`.
fn arguments(before: &[Instruction]) -> Option<Args> {
    let near = &before[before.len().saturating_sub(12)..];
    let out = near
        .iter()
        .rev()
        .find(|insn| writes(insn, Register::RCX))
        .and_then(frame_lea)?;
    for reg in [Register::RDX, Register::R8, Register::R9] {
        near.iter().rev().find(|insn| writes(insn, reg))?;
    }
    let stored = near.iter().rposition(|insn| {
        insn.code() == Code::Mov_rm64_r64
            && insn.op0_kind() == OpKind::Memory
            && insn.memory_base() == Register::RSP
            && insn.memory_displacement64() == 0x20
    })?;
    let source = near[stored].op1_register();
    let input = near[..stored]
        .iter()
        .rev()
        .find(|insn| writes(insn, source))
        .and_then(frame_lea)?;
    Some(Args { out, input })
}

/// The offset in the input of the microphone's mute flag.
///
/// The worker reads the engine's shared flag, `movzx r, [flag]; test r, r; setne [field]`, and
/// copies the field into the input. That the flag is the mute is read from what it does: the
/// worker keeps it over the call and, when it is set, overwrites the block with zeros
/// ([`silences`]).
fn muted(before: &[Instruction], after: &[Instruction], input: i64) -> Option<usize> {
    let mut fields: Vec<i64> = Vec::new();
    for (i, w) in before.windows(3).enumerate() {
        let Some((loaded, base, _)) = byte_load(&w[0]) else {
            continue;
        };
        let tested = tests_itself(&w[1]) == Some(loaded);
        let set = w[2].mnemonic() == Mnemonic::Setne
            && w[2].op0_kind() == OpKind::Memory
            && !is_frame(w[2].memory_base());
        if is_frame(base) || !tested || !set {
            continue;
        }
        let kept = before[i + 3..]
            .iter()
            .take(8)
            .filter_map(byte_store)
            .find(|&(source, base, _)| source == loaded && base == Register::RBP);
        if kept.is_some_and(|(_, _, slot)| silences(after, slot)) {
            fields.push(w[2].memory_displacement64() as i64);
        }
    }
    let [field] = fields[..] else { return None };
    let near = &before[before.len().saturating_sub(200)..];
    let mut offsets: Vec<usize> = Vec::new();
    for (i, insn) in near.iter().enumerate() {
        let Some((source, Register::RBP, to)) = byte_store(insn) else {
            continue;
        };
        if !(input..input + 0x10).contains(&to) {
            continue;
        }
        let from = near[..i].iter().rev().find(|w| writes(w, source));
        if from
            .and_then(byte_load)
            .is_some_and(|(_, base, at)| !is_frame(base) && at == field)
        {
            offsets.push((to - input) as usize);
        }
    }
    offsets.sort_unstable();
    offsets.dedup();
    match offsets[..] {
        [at] => Some(at),
        _ => None,
    }
}

/// Whether the byte in the frame slot `slot`, when it is not 0, has a buffer filled with zeros:
/// `movzx r, [slot]`, later `test r, r; je`, then a call with `xmm2` cleared and no other call
/// before it.
fn silences(after: &[Instruction], slot: i64) -> bool {
    let kept: Vec<Register> = after
        .iter()
        .filter_map(byte_load)
        .filter(|&(_, base, at)| base == Register::RBP && at == slot)
        .map(|(reg, _, _)| reg)
        .collect();
    after.windows(8).any(|w| {
        let Some(call) = w.iter().position(|insn| insn.mnemonic() == Mnemonic::Call) else {
            return false;
        };
        tests_itself(&w[0]).is_some_and(|reg| kept.contains(&reg))
            && w[1].mnemonic() == Mnemonic::Je
            && [Register::RCX, Register::RDX]
                .iter()
                .all(|&reg| w[2..call.max(2)].iter().any(|insn| writes(insn, reg)))
            && w[2..call.max(2)].iter().any(|insn| {
                matches!(insn.mnemonic(), Mnemonic::Pxor | Mnemonic::Xorps)
                    && insn.op0_register() == Register::XMM2
                    && insn.op1_kind() == OpKind::Register
                    && insn.op1_register() == Register::XMM2
            })
    })
}

/// The full register of `test r, r`.
fn tests_itself(insn: &Instruction) -> Option<Register> {
    (insn.mnemonic() == Mnemonic::Test
        && insn.op0_kind() == OpKind::Register
        && insn.op1_kind() == OpKind::Register
        && insn.op0_register() == insn.op1_register())
    .then(|| insn.op0_register().full_register())
}

/// Offsets of the answer's bytes that become the state the worker publishes: loaded into a
/// register, moved to another with `mov`, compared with 2 there ("no answer"), and stored from it
/// to the worker's own state and at once to the shared one.
fn open(after: &[Instruction], out: i64) -> Vec<usize> {
    let mut found = Vec::new();
    for (i, insn) in after.iter().enumerate().take(400) {
        let Some((gate, Register::RBP, at)) = byte_load(insn) else {
            continue;
        };
        if !(out + 1..out + 0x40).contains(&at) {
            continue;
        }
        let rest = &after[i + 1..];
        let kept = rest
            .iter()
            .take_while(|w| !writes(w, gate))
            .enumerate()
            .filter(|(_, w)| {
                w.mnemonic() == Mnemonic::Mov
                    && w.op0_kind() == OpKind::Register
                    && w.op1_kind() == OpKind::Register
                    && w.op1_register().full_register() == gate
            })
            .any(|(j, w)| {
                let state = w.op0_register().full_register();
                publishes(&rest[j + 1..], state)
            });
        if kept {
            found.push((at - out) as usize);
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

fn publishes(code: &[Instruction], state: Register) -> bool {
    let store = |insn: &Instruction| {
        byte_store(insn).is_some_and(|(source, base, _)| source == state && !is_frame(base))
    };
    let compared = code.iter().take(600).any(|w| {
        w.mnemonic() == Mnemonic::Cmp
            && w.op0_kind() == OpKind::Register
            && w.op0_register().full_register() == state
            && immediate(w) == Some(2)
    });
    compared
        && code
            .windows(3)
            .take(1500)
            .any(|w| store(&w[0]) && store(&w[2]))
}

/// Whether the byte at `out + at` of the caller's frame is loaded soon after the call.
fn frame_byte_read(after: &[Instruction], out: i64, at: i64) -> bool {
    after
        .iter()
        .take(80)
        .filter_map(byte_load)
        .any(|(_, base, disp)| base == Register::RBP && disp == out + at)
}

fn is_frame(base: Register) -> bool {
    matches!(base, Register::RBP | Register::RSP)
}

/// `lea r, [rbp + disp]`.
fn frame_lea(insn: &Instruction) -> Option<i64> {
    (insn.mnemonic() == Mnemonic::Lea
        && insn.memory_base() == Register::RBP
        && insn.memory_index() == Register::None)
        .then(|| insn.memory_displacement64() as i64)
}

/// `movzx r32, byte [base + disp]`: the full register, the base and the displacement.
fn byte_load(insn: &Instruction) -> Option<(Register, Register, i64)> {
    (insn.code() == Code::Movzx_r32_rm8
        && insn.op1_kind() == OpKind::Memory
        && insn.memory_index() == Register::None)
        .then(|| {
            (
                insn.op0_register().full_register(),
                insn.memory_base(),
                insn.memory_displacement64() as i64,
            )
        })
}

/// `mov byte [base + disp], r8`: the full register, the base and the displacement.
fn byte_store(insn: &Instruction) -> Option<(Register, Register, i64)> {
    (insn.code() == Code::Mov_rm8_r8
        && insn.op0_kind() == OpKind::Memory
        && insn.memory_index() == Register::None)
        .then(|| {
            (
                insn.op1_register().full_register(),
                insn.memory_base(),
                insn.memory_displacement64() as i64,
            )
        })
}

/// Whether `insn` writes the register `reg` (a full one) as its first operand.
fn writes(insn: &Instruction, reg: Register) -> bool {
    insn.op_count() >= 1
        && insn.op0_kind() == OpKind::Register
        && insn.op0_register().full_register() == reg
        && !matches!(
            insn.mnemonic(),
            Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Push
        )
}

fn immediate(insn: &Instruction) -> Option<u64> {
    let last = insn.op_count().checked_sub(1)?;
    matches!(
        insn.op_kind(last),
        OpKind::Immediate8
            | OpKind::Immediate32
            | OpKind::Immediate64
            | OpKind::Immediate8to32
            | OpKind::Immediate8to64
            | OpKind::Immediate32to64
    )
    .then(|| insn.immediate(last))
}

impl Library<'_, '_> {
    fn span(&self, addr: usize) -> Option<&Span<'_>> {
        self.spans
            .iter()
            .find(|s| addr >= s.addr && addr - s.addr < s.bytes.len())
    }

    fn f32_at(&self, addr: usize) -> Option<f32> {
        let span = self.span(addr)?;
        let word = span.bytes.get(addr - span.addr..)?.first_chunk::<4>()?;
        Some(f32::from_le_bytes(*word))
    }

    /// The instructions from `start` to `end`, decoded straight through; short when one does not
    /// decode.
    fn sweep(&self, start: usize, end: usize) -> Vec<Instruction> {
        let Some(span) = self.span(start).filter(|s| s.executable) else {
            return Vec::new();
        };
        let bytes = &span.bytes[start - span.addr..];
        let bytes = &bytes[..bytes.len().min(end.saturating_sub(start))];
        Decoder::with_ip(64, bytes, start as u64, DecoderOptions::NONE)
            .into_iter()
            .take_while(|insn| insn.code() != Code::INVALID)
            .collect()
    }

    /// The function of the exception directory `addr` is in.
    fn function(&self, addr: usize) -> Option<(usize, usize)> {
        let rva = u32::try_from(addr.checked_sub(self.base)?).ok()?;
        let entries = self.functions.as_chunks::<12>().0;
        let word = |entry: &[u8; 12], at: usize| {
            u32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]])
        };
        // Padding entries are zeros, at the end.
        let after = entries.partition_point(|e| word(e, 0) != 0 && word(e, 0) <= rva);
        let entry = &entries[after.checked_sub(1)?];
        let (begin, end) = (word(entry, 0), word(entry, 4));
        (rva < end).then(|| (self.base + begin as usize, self.base + end as usize))
    }

    /// Every `imul r64, r64, 480`.
    fn size_checks(&self) -> Vec<usize> {
        let mut found = Vec::new();
        for span in self.spans.iter().filter(|s| s.executable) {
            for at in memchr::memmem::find_iter(span.bytes, &(FRAMES as u32).to_le_bytes()) {
                let Some(start) = at.checked_sub(3) else {
                    continue;
                };
                if span.bytes[start] & 0xF8 == 0x48
                    && span.bytes[start + 1] == 0x69
                    && span.bytes[start + 2] >= 0xC0
                {
                    found.push(span.addr + start);
                }
            }
        }
        found
    }

    /// The function's start, when the `imul` at `at` is its check of the block: near its start,
    /// `ch = [rdx + disp]; t = ch - 9; t < -8` refuses all but 1 to 8 channels, and
    /// `ch * 480 != r9` refuses another length.
    fn checks_block(&self, at: usize) -> Option<usize> {
        let (start, _) = self.function(at).filter(|(s, _)| at - s < 0x120)?;
        let head = self.sweep(start, at + 0x20);
        let i = head.iter().position(|insn| insn.ip() as usize == at)?;
        let (size, channels) = (head[i].op0_register(), head[i].op1_register());
        let compared = head[i + 1..].iter().take(3).any(|insn| {
            insn.mnemonic() == Mnemonic::Cmp
                && insn.op0_kind() == OpKind::Register
                && insn.op1_kind() == OpKind::Register
                && [
                    (insn.op0_register(), insn.op1_register()),
                    (insn.op1_register(), insn.op0_register()),
                ]
                .contains(&(size, Register::R9))
        });
        let refused = head[i + 1..]
            .iter()
            .take(4)
            .any(|insn| insn.mnemonic() == Mnemonic::Jne);
        let loaded = head[..i]
            .iter()
            .rev()
            .find(|insn| writes(insn, channels))
            .is_some_and(|insn| {
                insn.code() == Code::Mov_r64_rm64 && insn.memory_base() == Register::RDX
            });
        let range = head[..i].windows(3).any(|w| {
            w[0].mnemonic() == Mnemonic::Lea
                && w[0].memory_base() == channels
                && w[0].memory_index() == Register::None
                && w[0].memory_displacement64() as i64 == -(MAX_CHANNELS as i64 + 1)
                && w[1..].iter().any(|insn| {
                    insn.mnemonic() == Mnemonic::Cmp
                        && insn.op0_kind() == OpKind::Register
                        && insn.op0_register() == w[0].op0_register()
                        && immediate(insn) == Some(-(MAX_CHANNELS as i64) as u64)
                })
        });
        (compared && refused && loaded && range && self.fifth_argument(start)).then_some(start)
    }

    /// Whether the function reads a fifth argument, `[rsp + 28h]` at its entry.
    fn fifth_argument(&self, start: usize) -> bool {
        let Some((_, end)) = self.function(start) else {
            return false;
        };
        let mut depth = 0u64;
        for insn in self.sweep(start, end.min(start + 0x400)) {
            match insn.mnemonic() {
                Mnemonic::Push => depth += 8,
                Mnemonic::Sub if insn.op0_register() == Register::RSP => {
                    depth += immediate(&insn).unwrap_or(0);
                }
                Mnemonic::Pop | Mnemonic::Ret => return false,
                Mnemonic::Mov
                    if insn.code() == Code::Mov_r64_rm64
                        && insn.op1_kind() == OpKind::Memory
                        && insn.memory_base() == Register::RSP
                        && insn.memory_index() == Register::None
                        && insn.memory_displacement64() == depth + 0x28 =>
                {
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// Whether the first bytes, which a detour moves, are plain instructions.
    fn entry_hookable(&self, start: usize) -> bool {
        let head = self.sweep(start, start + 0x20);
        let mut len = 0;
        for insn in &head {
            if len >= 16 {
                return true;
            }
            if insn.is_ip_rel_memory_operand() || insn.flow_control() != iced_x86::FlowControl::Next
            {
                return false;
            }
            len += insn.len();
        }
        false
    }

    /// Every `call rel32` whose target is `target`.
    fn calls_of(&self, target: usize) -> Vec<usize> {
        let mut found = Vec::new();
        for span in self.spans.iter().filter(|s| s.executable) {
            for at in memchr::memchr_iter(0xE8, span.bytes) {
                let Some(rel) = span.bytes[at + 1..].first_chunk::<4>() else {
                    continue;
                };
                let next = span.addr + at + 5;
                if next.checked_add_signed(i32::from_le_bytes(*rel) as isize) == Some(target) {
                    found.push(span.addr + at);
                }
            }
        }
        found
    }
}
