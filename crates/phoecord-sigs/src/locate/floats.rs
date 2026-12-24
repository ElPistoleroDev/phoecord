//! The floats a function is given in registers, which a hook that passes on integers only loses.

use iced_x86::{
    Decoder, DecoderOptions, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind,
    Register,
};

use crate::{
    Found,
    index::{Index, Isa},
};

/// An error when the function at `at` is given a float in a register on System V: a hook that
/// passes on integers only would hand it whatever its own code left there. On Win64 a hook's
/// arguments are checked by their number alone.
pub(crate) fn no_floats(ix: &Index<'_>, at: usize) -> Found<()> {
    only_floats(ix, at, &[])
}

/// An error when the function at `at` is given other floats in registers than `passed`, those its
/// hook passes on, on System V.
pub(crate) fn only_floats(ix: &Index<'_>, at: usize, passed: &[Register]) -> Found<()> {
    if ix.isa != (Isa::X86_64 { win64: false }) {
        return Ok(());
    }
    let func = ix.func(at)?;
    let bytes = ix
        .image
        .read(func.start, func.end - func.start)
        .ok_or_else(|| format!("the code at {at:#x} is not readable"))?;
    let code: Vec<Instruction> =
        Decoder::with_ip(64, bytes, func.start as u64, DecoderOptions::NONE)
            .into_iter()
            .collect();
    let taken = floats_taken(&code);
    if taken == passed {
        return Ok(());
    }
    Err(if passed.is_empty() {
        format!("{at:#x} takes a float, which its hook does not pass on")
    } else {
        format!("{at:#x} takes the floats {taken:?}, its hook passes on {passed:?}")
    })
}

/// Those of `xmm0` to `xmm7` that `code` reads before it writes them or calls anything: the floats
/// a System V function takes.
pub(crate) fn floats_taken(code: &[Instruction]) -> Vec<Register> {
    let mut info = InstructionInfoFactory::new();
    let (mut written, mut taken) = (Vec::new(), Vec::new());
    for insn in code {
        if insn.mnemonic() == Mnemonic::Call {
            break;
        }
        // `xorps xmm0, xmm0` makes a zero of whatever was there, `pcmpeqd xmm0, xmm0` all ones.
        let constant = insn.op_count() == 2
            && insn.op_kind(0) == OpKind::Register
            && insn.op_kind(1) == OpKind::Register
            && insn.op_register(0) == insn.op_register(1)
            && matches!(
                insn.mnemonic(),
                Mnemonic::Xorps
                    | Mnemonic::Xorpd
                    | Mnemonic::Pxor
                    | Mnemonic::Pcmpeqb
                    | Mnemonic::Pcmpeqw
                    | Mnemonic::Pcmpeqd
            );
        let info = info.info(insn);
        let xmm = (0..insn.op_count())
            .filter(|&op| insn.op_kind(op) == OpKind::Register)
            .map(|op| (insn.op_register(op), info.op_access(op)))
            .filter(|(reg, _)| (Register::XMM0..=Register::XMM7).contains(reg))
            .collect::<Vec<_>>();
        if !constant {
            taken.extend(
                xmm.iter()
                    .filter(|(_, access)| {
                        matches!(
                            access,
                            OpAccess::Read
                                | OpAccess::CondRead
                                | OpAccess::ReadWrite
                                | OpAccess::ReadCondWrite
                        )
                    })
                    .map(|&(reg, _)| reg)
                    .filter(|reg| !written.contains(reg)),
            );
        }
        written.extend(
            xmm.iter()
                .filter(|(_, access)| matches!(access, OpAccess::Write | OpAccess::ReadWrite))
                .map(|&(reg, _)| reg),
        );
    }
    taken.sort_unstable();
    taken.dedup();
    taken
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taken(code: &[&[u8]]) -> Vec<Register> {
        let code = code.concat();
        let code: Vec<Instruction> = Decoder::with_ip(64, &code, 0x1000, DecoderOptions::NONE)
            .into_iter()
            .collect();
        floats_taken(&code)
    }

    #[test]
    fn a_float_read_before_it_is_written_is_an_argument() {
        // movss [rsp + 8], xmm0; xorps xmm0, xmm0; call rax.
        let store: &[u8] = &[0xF3, 0x0F, 0x11, 0x44, 0x24, 0x08];
        let zero: &[u8] = &[0x0F, 0x57, 0xC0];
        let call: &[u8] = &[0xFF, 0xD0];
        assert_eq!(taken(&[store]), [Register::XMM0]);
        assert!(taken(&[zero, store]).is_empty(), "a zero made here");
        assert!(taken(&[call, store]).is_empty(), "what a call returned");
    }

    #[test]
    fn a_float_first_used_as_the_first_operand_is_an_argument() {
        let mul: &[u8] = &[0xF3, 0x0F, 0x59, 0x07]; // mulss xmm0, [rdi]
        let compare: &[u8] = &[0x0F, 0x2E, 0xC1]; // ucomiss xmm0, xmm1
        let widen: &[u8] = &[0xF3, 0x0F, 0x5A, 0xC0]; // cvtss2sd xmm0, xmm0
        let load: &[u8] = &[0xF3, 0x0F, 0x10, 0x07]; // movss xmm0, [rdi]
        let ones: &[u8] = &[0x66, 0x0F, 0x76, 0xC0]; // pcmpeqd xmm0, xmm0
        assert_eq!(taken(&[mul]), [Register::XMM0]);
        assert_eq!(taken(&[compare]), [Register::XMM0, Register::XMM1]);
        assert_eq!(taken(&[widen]), [Register::XMM0]);
        assert!(taken(&[load, mul, widen]).is_empty(), "loaded here");
        assert!(taken(&[ones, mul]).is_empty(), "made here");
    }
}
