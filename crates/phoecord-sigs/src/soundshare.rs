//! What Phoenix's media engine, `discord_media_core.dll`, makes of a stream's sound (P.104,
//! WebScreenShare's `streamAudio = "system"`).
//!
//! The client names the sound of a stream by a process and a flag. The engine has one small
//! function that turns them into what is captured:
//!
//! ```text
//! fn set_soundshare_source(&self, process: u32, live: bool) {
//!     let mode = if !live || process == 0 { 2 } else if process == 1 { 1 } else { 0 };
//!     set(self.connection + .., mode, process)
//! }
//! ```
//!
//! 2 is no sound, 0 the sound of the process and what it started, and 1 everything the PC plays
//! but Discord. So "everything" is the process number 1 and not the flag, which the client sets
//! for a window as well. Read in the engines of Stable 2.0.101989 and 2.0.102170.
//!
//! The rule is not in the client's own file, so it is looked up in the library that is loaded.
//! The function is not compared by its bytes: what stands around its first test is worked through
//! for the four cases, and exactly one place must answer all of them as above.
//!
//! Like [`crate::media_gain`], it reads raw sections: the library is over 80 MB.

use crate::{Found, media_gain::Span};
use iced_x86::{Decoder, DecoderOptions, Instruction, Mnemonic, OpKind, Register};
use memchr::memmem;

/// The process number that stands for everything the PC plays but Discord.
pub const SYSTEM: u32 = 1;

/// The most instructions the function has before it goes on to `set`.
const MOST_INSTRUCTIONS: usize = 24;
/// Functions start at multiples of this, and the test is near the start.
const ALIGN: usize = 16;

/// Finds the function that makes the sound of [`SYSTEM`] everything but Discord's; its address in
/// the spans' terms, or why it was not found.
pub fn system_sound(spans: &[Span<'_>]) -> Found<usize> {
    let mut found = Vec::new();
    for span in spans.iter().filter(|s| s.executable) {
        // `cmp r32, 1` of the eight old registers: 83 F8+r 01.
        for (at, _) in memmem::find_iter(span.bytes, &[0x01, 0x0f, 0x94]).filter_map(|at| {
            let before = span.bytes.get(at.checked_sub(2)?..at)?;
            (before[0] == 0x83 && before[1] & 0xf8 == 0xf8).then_some((at - 2, ()))
        }) {
            let near = (span.addr + at) / ALIGN * ALIGN;
            for start in [near, near.wrapping_sub(ALIGN)] {
                if let Some(code) = start
                    .checked_sub(span.addr)
                    .and_then(|from| span.bytes.get(from..))
                    && follows_the_rule(code)
                {
                    found.push(start);
                }
            }
        }
    }
    found.sort_unstable();
    found.dedup();
    crate::one("engine's choice of a stream's sound", &found)
}

/// Whether the function at the start of `code` answers the four cases as the engine does.
fn follows_the_rule(code: &[u8]) -> bool {
    [
        ((1452, true), 0),
        ((SYSTEM, true), 1),
        ((0, true), 2),
        ((1452, false), 2),
    ]
    .into_iter()
    .all(|((process, live), mode)| answer(code, process, live) == Some((mode, process)))
}

/// What the function passes on for a process and the flag: the mode and the process, its second
/// and third argument at the jump that ends it. `None` for an instruction it would not have.
fn answer(code: &[u8], process: u32, live: bool) -> Option<(u32, u32)> {
    const PROCESS: Register = Register::EDX;
    const LIVE: Register = Register::R8D;
    let code = &code[..code.len().min(MOST_INSTRUCTIONS * 15)];
    let mut regs = [None::<u32>; 16];
    let number = |r: Register| r.full_register32().number();
    regs[number(PROCESS)] = Some(process);
    regs[number(LIVE)] = Some(u32::from(live));
    // Of the last comparison: whether it was equal.
    let mut equal = None::<bool>;
    let mut insn = Instruction::default();
    let mut decoder = Decoder::new(64, code, DecoderOptions::NONE);
    for _ in 0..MOST_INSTRUCTIONS {
        if !decoder.can_decode() {
            return None;
        }
        decoder.decode_out(&mut insn);
        let to = insn.op0_register();
        let from = |regs: &[Option<u32>; 16]| match insn.op1_kind() {
            OpKind::Register if insn.op1_register().is_gpr() => regs[number(insn.op1_register())],
            OpKind::Immediate8 | OpKind::Immediate8to32 | OpKind::Immediate32 => {
                Some(insn.immediate(1) as u32)
            }
            _ => None,
        };
        let register = insn.op0_kind() == OpKind::Register && to.is_gpr();
        let narrow = register && to.size() == 1;
        match insn.mnemonic() {
            Mnemonic::Jmp => {
                return Some((regs[number(Register::EDX)]?, regs[number(Register::R8D)]?));
            }
            Mnemonic::Mov if register && !narrow => regs[number(to)] = from(&regs),
            Mnemonic::Xor if register && insn.op1_register() == to => {
                regs[number(to)] = Some(0);
                equal = Some(true);
            }
            Mnemonic::Cmp if register && !narrow => {
                equal = Some(regs[number(to)]? == from(&regs)?);
            }
            Mnemonic::Test if register && insn.op1_register() == to => {
                equal = Some(regs[number(to)]? == 0);
            }
            // The rest of the register was cleared before.
            Mnemonic::Sete if narrow && regs[number(to)]? <= 1 => {
                regs[number(to)] = Some(u32::from(equal?));
            }
            Mnemonic::Cmove if register => {
                if equal? {
                    regs[number(to)] = from(&regs);
                }
            }
            Mnemonic::Cmovne if register => {
                if !equal? {
                    regs[number(to)] = from(&regs);
                }
            }
            // The way to the connection.
            Mnemonic::Add | Mnemonic::Lea if register && !narrow => {
                regs[number(to)] = None;
                equal = None;
            }
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule, written anew: `mov eax, edx; xor edx, edx; cmp eax, 1; sete dl; test eax, eax;
    /// mov r9d, 2; cmove edx, r9d; test r8b, r8b; cmove edx, r9d; mov rcx, [rcx+a0h];
    /// mov r8d, eax; jmp`. `all` is the process that stands for everything.
    fn setter(all: u8) -> Vec<u8> {
        let mut code = vec![0x89, 0xd0, 0x31, 0xd2, 0x83, 0xf8, all, 0x0f, 0x94, 0xc2];
        code.extend([0x85, 0xc0, 0x41, 0xb9, 2, 0, 0, 0, 0x41, 0x0f, 0x44, 0xd1]);
        code.extend([0x45, 0x84, 0xc0, 0x41, 0x0f, 0x44, 0xd1]);
        code.extend([0x48, 0x8b, 0x89, 0xa0, 0, 0, 0, 0x41, 0x89, 0xc0]);
        code.extend([0xe9, 0, 0, 0, 0]);
        code.resize(code.len().next_multiple_of(ALIGN), 0xcc);
        code
    }

    fn find(bytes: &[u8]) -> Found<usize> {
        system_sound(&[Span {
            addr: 0x1000,
            bytes,
            executable: true,
        }])
    }

    #[test]
    fn the_rule_is_found_where_it_stands_once() {
        let code = [vec![0xcc; 0x20], setter(1)].concat();
        assert_eq!(find(&code), Ok(0x1020));
        assert!(find(&[setter(1), setter(1)].concat()).is_err(), "two");
        assert!(find(&[0xcc; 0x40]).is_err(), "none");
    }

    #[test]
    fn another_rule_is_refused() {
        assert!(find(&setter(3)).is_err(), "another process for everything");
        // Without the flag's test, a window's sound could not be turned off by it.
        let mut code = setter(1);
        code[22..25].copy_from_slice(&[0x90; 3]);
        assert!(find(&code).is_err());
    }

    #[test]
    fn the_cases_are_answered_as_the_engine_does() {
        let code = setter(1);
        assert_eq!(answer(&code, 7, true), Some((0, 7)));
        assert_eq!(answer(&code, SYSTEM, true), Some((1, 1)));
        assert_eq!(answer(&code, SYSTEM, false), Some((2, 1)));
        assert_eq!(answer(&code, 0, true), Some((2, 0)));
    }
}
