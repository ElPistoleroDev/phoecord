//! The user panel's height as the client keeps it, for the room the channel list and the server
//! list leave under them (Windows x86-64).
//!
//! The panel stack (`user-panels-host`, [`crate::locate::user_panel`]) floats over the foot of
//! the sidebar. The sidebar's `#channels` box is padded by a height kept in an
//! `Rc<Cell<Pixels>>` that the root view and the panel's view share. The client does not measure
//! the stack for it: it measures the `user-panels` card inside, and what lies above the card in
//! the stack is a number the panel's render works out itself. On each render it refills an
//! `Rc<RefCell<_>>` with, among others, a clone of the shared height and that extra; the
//! handler of the card's bounds then sets `height = bounds.height / scale + extra`.
//!
//! So whatever else is put into the stack has to be added to `extra` (and to the height, since
//! the handler runs only when the card's own bounds change). This reads where both are from the
//! refill itself, which the render inlines:
//!
//! ```text
//! mov  rax, [args + shared]      ; the shared height's Rc
//! inc  [rax]
//! mov  [t], rax
//! lea  rcx, [KEY] ; call SCALE   ; the zoom, a thread local
//! mov  rax, [stack argument]     ; &Rc<RefCell<State>>
//! divss xmm2, xmm0
//! movss [s + e], xmm2            ; State::extra
//! mov  [s + h], t                ; State::height
//! mov  rax, [rax]
//! cmp  [rax + 10h], 0            ; borrow_mut
//! mov  [rax + 10h], -1
//! lea  rcx, [rax + 18h]
//! lea  rsi, [s] ; mov ecx, n ; rep movsq
//! ```

use iced_x86::{Decoder, DecoderOptions, Instruction, Mnemonic, OpKind, Register};

use crate::{
    Found,
    index::{Index, Isa},
};

/// Where the panel's render keeps the height above.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PanelHeight {
    /// The render's argument, not counting the return slot, that points at the state's `Rc`.
    pub state_arg: usize,
    /// In the state's `RcBox`: the `f32` added to the card's own height, in unzoomed pixels.
    pub extra: usize,
    /// In the state's `RcBox`: the shared height's `Rc` (its `f32` at [`HEIGHT`]).
    pub height: usize,
    /// The same `Rc` in the struct the render's first argument points at, for the runtime to
    /// compare.
    pub shared: usize,
    /// `LocalKey<Cell<f32>>::get`, which returns Discord's zoom when given [`Self::scale_key`].
    pub scale: usize,
    pub scale_key: usize,
}

/// The value in the shared height's `RcBox`, after the two counts.
pub const HEIGHT: usize = 0x10;
/// The borrow flag in the state's `RcBox`, after the two counts.
pub const BORROW: usize = 0x10;
/// The state itself, after the flag.
const VALUE: usize = 0x18;
/// How many instructions before the borrow the refill's values are made in, and after it the copy.
const BEFORE: usize = 60;
const AFTER: usize = 30;
/// The size of `LocalKey::get` at most.
const SCALE_SIZE: usize = 0x40;

/// [`PanelHeight`] in the panel render at `render` (`user_panel::UserPanel::render`).
pub fn panel_height(ix: &Index<'_>, render: usize) -> Found<PanelHeight> {
    if ix.isa != (Isa::X86_64 { win64: true }) {
        return Err("read on Windows x86-64 only".to_owned());
    }
    let func = ix.func(render)?;
    let code = decode(ix, func.start, func.end);
    let found = refill(&code)?;
    // The scale's getter: short, and it returns the `f32` it read.
    let getter = decode(ix, found.scale, found.scale + SCALE_SIZE);
    let ret = getter
        .iter()
        .position(|i| i.mnemonic() == Mnemonic::Ret)
        .ok_or("the scale's getter does not return")?;
    if !getter[..ret].iter().any(|i| {
        i.mnemonic() == Mnemonic::Movss
            && i.op0_register() == Register::XMM0
            && i.op1_kind() == OpKind::Memory
            && i.memory_base() == Register::RAX
            && i.memory_displacement64() == 0
    }) {
        return Err("the scale's getter returns no float".to_owned());
    }
    Ok(found)
}

fn decode(ix: &Index<'_>, start: usize, end: usize) -> Vec<Instruction> {
    let Some(bytes) = ix.image.read(start, end.saturating_sub(start)) else {
        return Vec::new();
    };
    Decoder::with_ip(64, bytes, start as u64, DecoderOptions::NONE)
        .into_iter()
        .take_while(|i| !i.is_invalid())
        .collect()
}

/// `(base, displacement)` of a plain `[base + displacement]` operand.
fn mem(i: &Instruction) -> Option<(Register, i64)> {
    (i.memory_index() == Register::None
        && i.memory_base() != Register::None
        && !i.is_ip_rel_memory_operand())
    .then(|| (i.memory_base(), i.memory_displacement64() as i64))
}

/// `mov reg, [base + d]`, 8 bytes: `(reg, base, d)`.
fn load(i: &Instruction) -> Option<(Register, Register, i64)> {
    (i.mnemonic() == Mnemonic::Mov
        && i.op0_kind() == OpKind::Register
        && i.op0_register().is_gpr64()
        && i.op1_kind() == OpKind::Memory)
        .then(|| mem(i))
        .flatten()
        .map(|(base, d)| (i.op0_register(), base, d))
}

/// `mov [base + d], reg`, 8 bytes: `(base, d, reg)`.
fn store(i: &Instruction) -> Option<(Register, i64, Register)> {
    (i.mnemonic() == Mnemonic::Mov
        && i.op0_kind() == OpKind::Memory
        && i.op1_kind() == OpKind::Register
        && i.op1_register().is_gpr64())
    .then(|| mem(i))
    .flatten()
    .map(|(base, d)| (base, d, i.op1_register()))
}

/// `lea reg, [base + d]`: `(reg, base, d)`.
fn lea(i: &Instruction) -> Option<(Register, Register, i64)> {
    (i.mnemonic() == Mnemonic::Lea)
        .then(|| mem(i))
        .flatten()
        .map(|(base, d)| (i.op0_register(), base, d))
}

/// `movss [base + d], xmm`: `(base, d, xmm)`.
fn store_float(i: &Instruction) -> Option<(Register, i64, Register)> {
    (i.mnemonic() == Mnemonic::Movss && i.op0_kind() == OpKind::Memory)
        .then(|| mem(i))
        .flatten()
        .map(|(base, d)| (base, d, i.op1_register()))
}

/// The last instruction of `code` that writes `reg` as its first operand.
fn last_write(code: &[Instruction], reg: Register) -> Option<usize> {
    code.iter().rposition(|i| {
        i.op0_kind() == OpKind::Register
            && i.op0_register().full_register() == reg.full_register()
            && !matches!(
                i.mnemonic(),
                Mnemonic::Cmp | Mnemonic::Test | Mnemonic::Ucomiss
            )
    })
}

/// How far `[rbp + d]` is from the stack pointer at entry, less `d`, read off the prologue:
/// pushes, `sub rsp, n` (or `mov eax, n; call __chkstk; sub rsp, rax`), `lea rbp, [rsp + m]`.
fn frame(code: &[Instruction]) -> Option<i64> {
    let (mut sp, mut probe) = (0i64, None);
    for i in code.iter().take(20) {
        match i.mnemonic() {
            Mnemonic::Push => sp -= 8,
            Mnemonic::Mov
                if i.op0_register() == Register::EAX && i.op1_kind() == OpKind::Immediate32 =>
            {
                probe = Some(i64::from(i.immediate32()));
            }
            Mnemonic::Sub if i.op0_register() == Register::RSP => {
                sp -= if i.op1_kind() == OpKind::Register {
                    probe?
                } else {
                    i.immediate(1) as i64
                };
            }
            Mnemonic::Lea if i.op0_register() == Register::RBP => {
                return lea(i)
                    .filter(|&(_, base, _)| base == Register::RSP)
                    .map(|(_, _, d)| sp + d);
            }
            _ => {}
        }
    }
    None
}

/// The refill in the render's `code`, as the module docs show it.
fn refill(code: &[Instruction]) -> Found<PanelHeight> {
    let frame = frame(code).ok_or("the render's frame is not read")?;
    // `borrow_mut`: the flag tested, then set to -1.
    let borrows: Vec<(usize, Register)> = code
        .iter()
        .enumerate()
        .filter(|(_, i)| {
            i.mnemonic() == Mnemonic::Mov
                && i.op0_kind() == OpKind::Memory
                && i.op1_kind() == OpKind::Immediate32to64
                && i.immediate(1) == u64::MAX
        })
        .filter_map(|(at, i)| {
            mem(i)
                .filter(|&(_, d)| d == BORROW as i64)
                .map(|(b, _)| (at, b))
        })
        .collect();
    let [(at, state)] = borrows[..] else {
        return Err(format!("{} borrows in the render, not 1", borrows.len()));
    };
    let before = &code[at.saturating_sub(BEFORE)..at];
    let after = &code[at..code.len().min(at + AFTER)];

    // The state: `mov r, [stack argument]; mov r, [r]`.
    let deref = last_write(before, state).ok_or("the borrowed state is not loaded")?;
    let (_, holder, 0) = load(&before[deref]).ok_or("the borrowed state is not a pointer")? else {
        return Err("the borrowed state is not what the argument points at".to_owned());
    };
    let argument = last_write(&before[..deref], holder)
        .and_then(|i| load(&before[i]))
        .filter(|&(_, base, _)| base == Register::RBP)
        .map(|(_, _, d)| d + frame)
        .ok_or("the state's pointer is not on the stack")?;
    // Win64: the return address and 32 bytes of home space, then the fifth argument, which is the
    // fourth after the return slot.
    if argument < 0x28 || argument % 8 != 0 || argument >= 0x28 + 4 * 8 {
        return Err(format!("the state is not a stack argument ({argument:#x})"));
    }
    let state_arg = 4 + ((argument - 0x28) / 8) as usize;

    // The copy over the state's value: its source and length.
    if !after
        .iter()
        .any(|i| lea(i).is_some_and(|(_, base, d)| base == state && d == VALUE as i64))
    {
        return Err("the state's value is not taken after the borrow".to_owned());
    }
    let copy = after
        .iter()
        .position(|i| i.mnemonic() == Mnemonic::Movsq && i.has_rep_prefix())
        .ok_or("the state is not refilled by a copy")?;
    let source = last_write(&after[..copy], Register::RSI)
        .and_then(|i| lea(&after[i]))
        .filter(|&(_, base, _)| base == Register::RBP)
        .map(|(_, _, d)| d)
        .ok_or("the refill's source is not a local")?;
    let length = last_write(&after[..copy], Register::RCX)
        .filter(|&i| {
            after[i].mnemonic() == Mnemonic::Mov && after[i].op1_kind() == OpKind::Immediate32
        })
        .map(|i| i64::from(after[i].immediate32()) * 8)
        .ok_or("the refill's length is not read")?;
    let local = source..source + length;

    // The one float of it: a length over the scale.
    let floats: Vec<(usize, i64, Register)> = before
        .iter()
        .enumerate()
        .filter_map(|(i, ins)| store_float(ins).map(|(base, d, xmm)| (i, base, d, xmm)))
        .filter(|(_, base, d, _)| *base == Register::RBP && local.contains(d))
        .map(|(i, _, d, xmm)| (i, d, xmm))
        .collect();
    let [(put, extra, xmm)] = floats[..] else {
        return Err(format!("{} floats in the state, not 1", floats.len()));
    };
    let divided = last_write(&before[..put], xmm)
        .filter(|&i| {
            before[i].mnemonic() == Mnemonic::Divss && before[i].op1_register() == Register::XMM0
        })
        .ok_or("the state's float is not divided by the scale")?;
    let call = before[..divided]
        .iter()
        .rposition(|i| i.mnemonic() == Mnemonic::Call)
        .filter(|&i| before[i].op0_kind() == OpKind::NearBranch64)
        .ok_or("the scale is not from a call")?;
    if last_write(&before[call + 1..divided], Register::XMM0).is_some() {
        return Err("the divisor is not the call's result".to_owned());
    }
    let key = last_write(&before[..call], Register::RCX)
        .filter(|&i| before[i].mnemonic() == Mnemonic::Lea && before[i].is_ip_rel_memory_operand())
        .ok_or("the scale's key is not read")?;

    // The shared height: a clone of an `Rc` the first argument's struct holds.
    let args = code
        .iter()
        .take(60)
        .find_map(|i| store(i).filter(|&(b, _, r)| b == Register::RBP && r == Register::RDX))
        .map(|(_, d, _)| d)
        .ok_or("the render does not keep its first argument")?;
    let mut heights = Vec::new();
    for (i, ins) in before.iter().enumerate() {
        let Some((Register::RBP, to, reg)) = store(ins) else {
            continue;
        };
        if !local.contains(&to) {
            continue;
        }
        let Some(field) = cloned_from(&before[..i], reg, args) else {
            continue;
        };
        if read_as_float(code, args, field) {
            heights.push((to, field));
        }
    }
    let [(height, shared)] = heights[..] else {
        return Err(format!(
            "{} shared heights in the state, not 1",
            heights.len()
        ));
    };
    let field = |d: i64| VALUE + (d - source) as usize;
    Ok(PanelHeight {
        state_arg,
        extra: field(extra),
        height: field(height),
        shared: usize::try_from(shared).map_err(|_| "the shared height's field is negative")?,
        scale: before[call].near_branch_target() as usize,
        scale_key: before[key].ip_rel_memory_address() as usize,
    })
}

/// The field of the struct whose address waits at `[rbp + args]` that `reg` is a clone of at the
/// end of `code`: `mov p, [rbp + args]; mov r, [p + field]; inc [r]`, by way of one local.
fn cloned_from(code: &[Instruction], reg: Register, args: i64) -> Option<i64> {
    let from = last_write(code, reg)?;
    let (_, Register::RBP, slot) = load(&code[from])? else {
        return None;
    };
    let kept = code[..from]
        .iter()
        .rposition(|i| store(i).is_some_and(|(b, d, _)| b == Register::RBP && d == slot))?;
    let (_, _, rc) = store(&code[kept])?;
    let loaded = last_write(&code[..kept], rc)?;
    let (_, holder, field) = load(&code[loaded])?;
    let counted = code[loaded + 1..kept]
        .iter()
        .any(|i| i.mnemonic() == Mnemonic::Inc && mem(i) == Some((rc, 0)));
    let held = last_write(&code[..loaded], holder).and_then(|i| load(&code[i]))?;
    (counted && held.1 == Register::RBP && held.2 == args).then_some(field)
}

/// Whether the render reads `field` of the struct at `[rbp + args]` as an `Rc<Cell<f32>>`:
/// `mov p, [rbp + args]; lea a, [p + field]; mov r, [a]; movss xmm, [r + 10h]`.
fn read_as_float(code: &[Instruction], args: i64, field: i64) -> bool {
    code.iter().enumerate().any(|(at, i)| {
        let float = i.mnemonic() == Mnemonic::Movss && i.op0_kind() == OpKind::Register;
        let Some((rc, _)) = mem(i).filter(|&(_, d)| float && d == HEIGHT as i64) else {
            return false;
        };
        let code = &code[at.saturating_sub(8)..at];
        let Some((loaded, (_, base, d))) =
            last_write(code, rc).and_then(|l| Some((l, load(&code[l])?)))
        else {
            return false;
        };
        // The field's address may be taken first, to be used again.
        let code = &code[..loaded];
        let taken = last_write(code, base).and_then(|l| Some((l, lea(&code[l])?)));
        let (code, holder, d) = match taken {
            Some((l, (_, holder, by))) => (&code[..l], holder, d + by),
            None => (code, base, d),
        };
        d == field
            && last_write(code, holder)
                .and_then(|l| load(&code[l]))
                .is_some_and(|(_, b, slot)| b == Register::RBP && slot == args)
    })
}
