//! The search box's menu, for BetterSearch's filters in it (P.75).
//!
//! The menu under Phoenix's search box is a list of groups of rows. One function builds the list
//! for the drawing, for the arrow keys and for Enter alike, one draws what a row shows, and one
//! turns the chosen row into what the box does next (search, or go on with another text). A
//! detour on each of the three gives the menu rows of its own (`hooks::search_menu`).
//!
//! * The drawing is the one function that loads the element id `search-popout-suggested-text`.
//!   Its only caller draws the row around it, and that one's only caller the menu.
//! * The list's builder is the only caller of the function that loads the history group's string
//!   key, and the menu calls it.
//! * The choice is the small function that asks for the filters' names, as both the drawing and
//!   the row around it do, and hands them to a function only it calls.
//!
//! Linux x86-64 (2.0.101989 to 2.0.102198) has the same functions, with the same arguments, rows
//! and nodes; only what drops the leftover nodes is told in another way ([`node_drop`]).

use crate::{
    Found,
    index::{Func, Index, Isa, Op, Step},
};

/// The element id only the row's drawing loads.
const SUGGESTED: &[u8] = b"search-popout-suggested-text";
/// The string key of the history group's header.
const HISTORY: &[u8] = b"SEARCH_GROUP_HEADER_HISTORY";
/// The most bytes the choice has: it only passes the menu's state on.
const CHOICE: usize = 0x100;
/// The tags the rows the hook knows are told by: a history entry, and "More filters".
const ENTRY_TAG: u64 = 0x8000_0000_0000_0004;
const MORE_TAG: u64 = 0x8000_0000_0000_0002;

/// The functions of the search box's menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SearchMenu {
    /// `rows(out, state, text, len) -> out`: the menu's groups of rows for the typed text.
    pub rows: usize,
    /// `draw(out, state, _, row, _, cx) -> out`: the nodes a row shows.
    pub draw: usize,
    /// `choose(out, state, row, text, len) -> out`: what choosing a row does.
    pub choose: usize,
    /// `free(nodes)`: drops the nodes left in a `vec::IntoIter`.
    pub free: usize,
}

/// Locates [`SearchMenu`].
pub fn search_menu(ix: &Index<'_>) -> Found<SearchMenu> {
    if !matches!(ix.isa, Isa::X86_64 { .. }) {
        return Err("only x86-64 is supported".to_owned());
    }
    let draw = ix.literal(SUGGESTED).one("search row drawing")?;
    let row = draw.callers().one("search row")?;
    let menu = row.callers().one("search menu")?;
    let groups = ix.literal(HISTORY).one("search groups")?;
    let rows = groups.callers().one("search rows")?;
    if !menu.calls().contains(&rows.start) {
        return Err("search rows: the menu does not ask for them".to_owned());
    }
    if !loads(&row.flat_steps(), ENTRY_TAG) {
        return Err("search row: no history entry".to_owned());
    }
    let more = groups
        .calls()
        .into_iter()
        .filter_map(|callee| ix.function(callee))
        .any(|callee| loads(&callee.flat_steps(), MORE_TAG));
    if !more {
        return Err("search groups: no \"More filters\"".to_owned());
    }
    let choose = choice(ix, &draw, &row)?;
    let free = node_drop(ix, [&draw, &row, &menu])?;
    for hooked in [rows.start, draw.start, choose] {
        crate::locate::entry_hookable(ix, hooked)?;
        super::floats::no_floats(ix, hooked)?;
    }
    Ok(SearchMenu {
        rows: rows.start,
        draw: draw.start,
        choose,
        free,
    })
}

/// Whether the constant `value` is loaded, or, as the Linux builds do, one that the next
/// instruction makes `value` by adding to it.
fn loads(steps: &[Step], value: u64) -> bool {
    let direct = steps
        .iter()
        .any(|step| matches!(step.op, Op::Imm { value: v, .. } if v == value));
    direct
        || steps.windows(2).any(|pair| {
            matches!(
                (pair[0].op, pair[1].op),
                (Op::Imm { reg, value: v }, Op::Offset { reg: to, base, offset })
                    if reg == base && to == base && v.wrapping_add_signed(offset as i64) == value
            )
        })
}

/// The callees `funcs` have in common.
fn common(funcs: &[&Func<'_>]) -> Vec<usize> {
    let mut callees = funcs.first().map(|func| func.calls()).unwrap_or_default();
    callees.sort_unstable();
    callees.dedup();
    for func in funcs {
        let calls = func.calls();
        callees.retain(|callee| calls.contains(callee));
    }
    callees
}

/// The small function that, like `draw` and `row`, asks for the filters' names, and hands them to
/// a function that only it calls and that writes a filter's key as `draw` does.
fn choice(ix: &Index<'_>, draw: &Func<'_>, row: &Func<'_>) -> Found<usize> {
    let drawn = draw.calls();
    let mut found = Vec::new();
    for names in common(&[draw, row]) {
        let Some(names) = ix.function(names) else {
            continue;
        };
        let callers = names.callers();
        // The client's everyday helpers have hundreds of callers.
        if callers.len() > 32 {
            continue;
        }
        for caller in callers.iter().filter(|func| func.size() <= CHOICE) {
            let hands_on = caller.calls().into_iter().any(|callee| {
                callee != names.start
                    && ix.call_sites(callee).len() == 1
                    && ix.function(callee).is_some_and(|callee| {
                        callee.size() > CHOICE
                            && callee.calls().iter().any(|deeper| drawn.contains(deeper))
                    })
            });
            if hands_on {
                found.push(caller.start);
            }
        }
    }
    crate::only(found, "search choice")
}

/// What drops the nodes left over: the last call of the function that gives a node its children,
/// which all of `drawing` use. That one walks the nodes, so it calls one helper twice or more, and
/// what it ends with is small and used all over the client. A Linux build has a copy of its own for
/// each crate, so there it is told by running in the cleanup after a panic too, as only a drop does.
fn node_drop(ix: &Index<'_>, drawing: [&Func<'_>; 3]) -> Found<usize> {
    let mut found = Vec::new();
    for callee in common(&drawing) {
        let Some(children) = ix.function(callee) else {
            continue;
        };
        let calls = children.calls();
        let Some(&last) = calls.last() else {
            continue;
        };
        let walks = calls.len() >= 4
            && calls[..calls.len() - 1]
                .iter()
                .any(|a| calls.iter().filter(|b| a == *b).count() >= 2);
        let jumps_back = children
            .flat_steps()
            .iter()
            .any(|step| matches!(step.op, Op::Branch(to) if to < step.at && to >= children.start));
        let sites = ix.call_sites(last);
        let (size, dropped) = if ix.isa == (Isa::X86_64 { win64: false }) {
            let here = |&&site: &&usize| (children.start..children.end).contains(&site);
            (0x90, sites.iter().filter(here).count() >= 2)
        } else {
            (0x70, sites.len() > 20)
        };
        let small = ix.function(last).is_some_and(|func| func.size() <= size);
        if walks && jumps_back && small && dropped {
            found.push(last);
        }
    }
    crate::only(found, "node drop")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        image::{Format, Segment, test_eh_frame},
        index::{
            op,
            test_image::{BASE, image},
        },
    };
    use std::borrow::Cow;

    const WIN64: Isa = Isa::X86_64 { win64: true };
    const SYSV: Isa = Isa::X86_64 { win64: false };

    #[test]
    fn a_tag_is_loaded_whole_or_made_by_adding_to_another() {
        let tagged = |isa, code: &[u8]| {
            let img = image(Format::Elf, code.to_vec());
            loads(&op::decode(&img, isa, BASE, BASE + code.len()), ENTRY_TAG)
        };
        // `mov rax, 8000000000000004h`.
        let whole = [0x48, 0xB8, 4, 0, 0, 0, 0, 0, 0, 0x80];
        assert!(tagged(WIN64, &whole));
        assert!(tagged(SYSV, &whole));
        // `mov rax, 8000000000000007h`; `add rax, -3`.
        let mut made = [
            0x48, 0xB8, 7, 0, 0, 0, 0, 0, 0, 0x80, 0x48, 0x83, 0xC0, 0xFD,
        ];
        assert!(tagged(SYSV, &made));
        // `add rcx, -3`; `add rax, -2`.
        made[12] = 0xC1;
        assert!(!tagged(SYSV, &made));
        made[12..].copy_from_slice(&[0xC0, 0xFE]);
        assert!(!tagged(SYSV, &made));
    }

    /// The node drop of a made-up client: three functions that give a node its children through
    /// one that walks them, which drops the rest at its end and, with `cleanup`, after a panic.
    /// `others` more calls of the drop are elsewhere.
    fn dropped(isa: Isa, cleanup: bool, others: usize) -> Found<usize> {
        const EH: usize = 0x8000;
        const CHILDREN: usize = BASE + 0x100;
        const HELPER: usize = BASE + 0x200;
        const OTHER: usize = BASE + 0x280;
        const DROP: usize = BASE + 0x300;
        const ELSEWHERE: usize = BASE + 0x400;
        let mut text = vec![0xCC; 0x600];
        let mut funcs = Vec::new();
        let mut put = |at: usize, calls: &[usize], end: &[u8]| {
            let mut to = at;
            for target in calls {
                let rel = i32::try_from(*target as isize - (to + 5) as isize).unwrap();
                text[to - BASE] = 0xE8;
                text[to - BASE + 1..to - BASE + 5].copy_from_slice(&rel.to_le_bytes());
                to += 5;
            }
            text[to - BASE..to - BASE + end.len()].copy_from_slice(end);
            to + end.len()
        };
        for n in 0..3 {
            let at = BASE + 0x40 * n;
            funcs.push((at, put(at, &[CHILDREN], &[0xC3]), None));
        }
        // The walk, `jne` back to its start, the drop, `ret`; the cleanup, `ud2`.
        let walked = put(CHILDREN, &[HELPER, HELPER, OTHER], &[0x75, 0xEF]);
        let pad = put(walked, &[DROP], &[0xC3]);
        let after: &[usize] = if cleanup { &[DROP] } else { &[OTHER] };
        funcs.push((CHILDREN, put(pad, after, &[0x0F, 0x0B]), Some(pad)));
        for at in [HELPER, OTHER, DROP] {
            funcs.push((at, put(at, &[], &[0xC3]), None));
        }
        funcs.push((
            ELSEWHERE,
            put(ELSEWHERE, &vec![DROP; others], &[0xC3]),
            None,
        ));
        let mut img = image(Format::Elf, text);
        img.segments.push(Segment {
            addr: EH,
            bytes: Cow::Owned(test_eh_frame(EH, &funcs)),
            executable: false,
            writable: false,
        });
        img.eh_frame_hdr = Some(EH);
        let ix = Index::new(&img, isa);
        let [a, b, c] = [0, 1, 2].map(|n| ix.func(BASE + 0x40 * n).unwrap());
        node_drop(&ix, [&a, &b, &c]).map(|at| at - BASE)
    }

    #[test]
    fn the_node_drop_is_told_by_its_many_callers_on_windows() {
        assert_eq!(dropped(WIN64, true, 30), Ok(0x300));
        assert!(dropped(WIN64, true, 5).is_err());
    }

    #[test]
    fn the_node_drop_is_told_by_the_cleanup_on_linux() {
        assert_eq!(dropped(SYSV, true, 0), Ok(0x300));
        assert!(dropped(SYSV, false, 30).is_err());
    }
}
