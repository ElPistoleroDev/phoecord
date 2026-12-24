//! The floats a function is given in registers, which a hook that passes on integers only loses.

use iced_x86::{Decoder, DecoderOptions, Instruction, Mnemonic, OpKind, Register};

use crate::{
    Found,
    index::{Index, Isa},
};

/// An error when the function at `at` is given a float in a register on System V: a hook that
/// passes on integers only would hand it whatever its own code left there. On Win64 a hook's
/// arguments are checked by their number alone.
pub(crate) fn no_floats(ix: &Index<'_>, at: usize) -> Found<()> {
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
    if floats_taken(&code).is_empty() {
        return Ok(());
    }
    Err(format!(
        "{at:#x} takes a float, which its hook does not pass on"
    ))
}

/// Those of `xmm0` to `xmm7` that `code` reads before it writes them or calls anything: the floats
/// a System V function takes.
pub(crate) fn floats_taken(code: &[Instruction]) -> Vec<Register> {
    let mut written = Vec::new();
    let mut taken = Vec::new();
    for insn in code {
        if insn.mnemonic() == Mnemonic::Call {
            break;
        }
        let xmm = |op: u32| {
            (op < insn.op_count() && insn.op_kind(op) == OpKind::Register)
                .then(|| insn.op_register(op))
                .filter(|reg| (Register::XMM0..=Register::XMM7).contains(reg))
        };
        // `xorps xmm0, xmm0` makes a zero of whatever was there.
        let zeroes = xmm(0).is_some() && xmm(0) == xmm(1);
        if !zeroes {
            taken.extend(
                (1..insn.op_count())
                    .filter_map(xmm)
                    .filter(|reg| !written.contains(reg)),
            );
        }
        written.extend(xmm(0));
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
}
