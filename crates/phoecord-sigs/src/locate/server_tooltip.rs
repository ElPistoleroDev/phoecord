//! What draws a server's tooltip in the server list.

use crate::{
    Found,
    index::{Func, Index, Op, flow},
    one,
};

/// The id of what the render shows for a server you have questions to answer in, which it alone
/// loads.
const ANSWERS: &[u8] = b"guild-tooltip-affinity-answers";
/// A line for a pending request to join the server: the render loads it itself, or from Canary
/// 2.0.102223 on through a function of its own that the server list's other card calls too.
const JOIN_PENDING: &[u8] = b"GUILD_JOIN_REQUEST_STATUS_TOOLTIP_PENDING";

/// What draws a server's tooltip.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Tooltip {
    /// `fn(out: &mut Option<AnyElement>, &self, window, cx) -> out`, what the
    /// tooltip shows under its line: who is in the server's voice channels
    /// and streams, or nothing.
    pub render: usize,
    /// Where `self` keeps the server's id.
    pub guild: isize,
}

/// The tooltip's render: the function loading [`JOIN_PENDING`] or, where that one is only called for
/// the line, the one loading [`ANSWERS`], which must call it.
pub(crate) fn render<'a>(ix: &'a Index<'a>) -> Found<Func<'a>> {
    let line = loader(ix, JOIN_PENDING)?;
    if ix.text(ANSWERS).is_empty() {
        return ix.func(line);
    }
    let render = ix.func(loader(ix, ANSWERS)?)?;
    if render.start != line && !render.calls().contains(&line) {
        return Err(format!(
            "the tooltip render {:#x} does not show the join request line of {line:#x}",
            render.start
        ));
    }
    Ok(render)
}

/// The tooltip's [`render`] and the server id, the one field of `self` it passes to a call.
pub fn tooltip(ix: &Index<'_>) -> Found<Tooltip> {
    let render = render(ix)?;
    render.callers().one("the tooltip render's caller")?;
    let this = ix.isa.slot_arg(0).ok_or("no register for self")?;
    let steps = render.flat_steps();
    let (mut seen, mut loads) = (0, Vec::new());
    // Stub steps keep their own addresses, so steps are counted, not compared.
    flow::follow(ix.isa, &steps, this, |step, holds| {
        seen += 1;
        if let Op::Load {
            reg,
            base,
            offset: offset @ 1..,
            size: 8,
        } = step.op
            && holds(base)
        {
            loads.push((seen, reg, offset));
        }
    });
    let mut passed = loads
        .into_iter()
        .filter(|&(after, id, _)| {
            let mut reaches = false;
            flow::follow(ix.isa, &steps[after..], id, |step, holds| {
                reaches |=
                    flow::calls(step) && (1..4).any(|index| ix.isa.arg(index).is_some_and(holds));
            });
            reaches
        })
        .map(|(.., offset)| offset)
        .collect::<Vec<_>>();
    passed.sort_unstable();
    passed.dedup();
    let [guild] = passed[..] else {
        return Err(format!(
            "{:#x} passes fields {passed:#x?} of self to calls",
            render.start
        ));
    };
    crate::locate::entry_hookable(ix, render.start)?;
    Ok(Tooltip {
        render: render.start,
        guild,
    })
}

/// The function loading `key`. Keys sit back to back without a NUL, so this
/// counts loads of the key's first byte, as `counts` does for UI ids.
fn loader(ix: &Index<'_>, key: &[u8]) -> Found<usize> {
    let name = String::from_utf8_lossy(key);
    let loads = ix
        .text(key)
        .into_iter()
        .flat_map(|at| ix.loads_of(at..at + 1))
        .map(|(site, _)| site)
        .collect::<Vec<_>>();
    let load = one(&format!("{name} load"), &loads)?;
    ix.function(load)
        .map(|func| func.start)
        .ok_or_else(|| format!("the {name} load at {load:#x} is in no function"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        image::{DataHits, Format, Image, Segment, test_eh_frame},
        index::Isa,
    };
    use std::borrow::Cow;

    const LINE: usize = 0x10_0000;
    const RENDER: usize = LINE + 0x10;
    const OTHER: usize = LINE + 0x20;
    const TEXT: usize = LINE + 0x1000;
    const EH: usize = LINE + 0x2000;

    /// `lea rax, [target]` at `at`.
    fn lea(at: usize, target: usize) -> Vec<u8> {
        let rel = u32::try_from(target - at - 7).unwrap().to_le_bytes();
        [&[0x48, 0x8D, 0x05], &rel[..]].concat()
    }

    /// `call target; ret` at `at`.
    fn call(at: usize, target: usize) -> Vec<u8> {
        let rel = i32::try_from(target as isize - at as isize - 5).unwrap();
        [&[0xE8], &rel.to_le_bytes()[..], &[0xC3]].concat()
    }

    /// Canary 2.0.102223's three functions: the line, `render` and another that calls the line.
    fn found(render_code: &[u8]) -> Found<usize> {
        let mut code = [lea(LINE, TEXT), vec![0xC3]].concat();
        code.resize(0x10, 0xCC);
        code.extend(render_code);
        code.resize(0x20, 0xCC);
        code.extend(call(OTHER, LINE));
        let funcs = [
            (LINE, LINE + 8, None),
            (RENDER, RENDER + render_code.len(), None),
            (OTHER, OTHER + 6, None),
        ];
        let segment = |addr, bytes, executable| Segment {
            addr,
            bytes: Cow::Owned(bytes),
            executable,
            writable: false,
        };
        let image = Image {
            path: "mock".into(),
            format: Format::Elf,
            build_id: None,
            segments: vec![
                segment(LINE, code, true),
                segment(TEXT, [JOIN_PENDING, ANSWERS].concat(), false),
                segment(EH, test_eh_frame(EH, &funcs), false),
            ],
            eh_frame_hdr: Some(EH),
            arm_exidx: None,
            pdata: None,
            pointer_width: 8,
            function_starts: None,
            data_hits: DataHits::default(),
        };
        let ix = Index::new(&image, Isa::X86_64 { win64: false });
        render(&ix).map(|f| f.start)
    }

    #[test]
    fn the_render_is_told_from_another_caller_of_the_line() {
        let answers = lea(RENDER, TEXT + JOIN_PENDING.len());
        let render = [answers.clone(), call(RENDER + 7, LINE)].concat();
        assert_eq!(found(&render), Ok(RENDER));
        // It loads the answers' id, but shows no join request.
        assert!(found(&[answers, vec![0xC3]].concat()).is_err());
    }
}
