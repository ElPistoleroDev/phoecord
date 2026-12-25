//! The Friends page's list: where its rows are gathered, how a row says who it is, and the text of
//! the page's tabs.
//!
//! `nav\friends.rs` draws the list (search field, headings, rows) in one function, the only one
//! that loads the `friends-search-results` id. It keeps what it last drew beside a key (the typed
//! text, two flags, the tab) and gathers the rows again when the key differs: the people of the tab
//! in the order of their names, those the typed text leaves out dropped, in one `Vec`. Headings
//! with their counts, the anniversaries above the friends and the virtual list are all built from
//! that `Vec` afterwards, so an order given to it as it returns is what is drawn, clicked and
//! stepped through.
//!
//! What a row holds is read from the code that uses it:
//! - the function that picks the friends for the anniversaries compares the relationship's byte
//!   with 1 (a friend) and reads the user's id;
//! - the gathering copies the status and the relationship from the list's item, one byte after the
//!   other ([`copies_bytes_side_by_side`]).
//!
//! The tabs' texts come from one function with a jump table on the tab's number; which number is
//! which tab is read from the keys its cases load.
//!
//! Windows and Linux x86-64.

use crate::{
    Found,
    index::{Func, Index, Op, Step, Value},
    one, only,
};

/// The id of the line that says how many people the search found, which only the list draws.
const RESULTS: &[u8] = b"friends-search-results";
/// The key of the All tab's text, which only the tabs' texts load.
const ALL: &[u8] = b"ALL_TAB_LABEL";
/// A friend's relationship type.
const FRIEND: u64 = 1;
/// The largest function that gathers the rows or one row of them.
const GATHER: usize = 0x800;
/// The largest function that gives a tab its text, and the most tabs it may have.
const LABEL: usize = 0x600;
const TABS: usize = 16;

/// The list and its rows; `list`, `gather` and the label's `text` are addresses.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FriendsPage {
    /// `list(out, page, window, cx) -> out` draws the list.
    pub list: usize,
    /// `gather(out, rows) -> out` writes the `Vec` of rows (capacity, pointer, length) into `out`.
    pub gather: usize,
    /// A `bool` of the key beside what the page last drew. Turned over, it makes the page gather
    /// its rows again; nothing else reads it.
    pub key: usize,
    /// Where the page keeps that key's first word, all ones while it has none.
    pub kept: usize,
    pub row_size: usize,
    /// The row's user id, status byte and relationship byte.
    pub user: usize,
    pub status: usize,
    pub relationship: usize,
    /// The tabs' texts; a miss leaves the order alone.
    pub label: Found<TabLabel>,
}

/// `text(out, tab) -> out` writes a tab's text, a `SharedString`, into `out`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TabLabel {
    pub text: usize,
    pub online: u8,
    pub all: u8,
    pub pending: u8,
    pub blocked: u8,
}

pub fn friends_page(ix: &Index<'_>) -> Found<FriendsPage> {
    let list = loader(ix, RESULTS, usize::MAX)?;
    super::floats::no_floats(ix, list.start)?;
    let steps = list.steps();
    let (kept, key) = only(cache_key(&steps), "friends page cache key")?;
    let mut callees = list.calls();
    callees.sort_unstable();
    callees.dedup();
    let callees = callees
        .into_iter()
        .filter_map(|at| ix.func(at).ok())
        .collect::<Vec<_>>();
    let (row_size, user, relationship) = only(
        callees
            .iter()
            .flat_map(|func| friend_ids(&func.steps()))
            .collect(),
        "friends page row",
    )?;
    let gathers = callees
        .iter()
        .filter(|func| func.size() <= GATHER)
        .filter(|func| gathers(ix, func, row_size))
        .map(|func| func.start)
        .collect::<Vec<_>>();
    let gather = one("friends page rows", &gathers)?;
    super::floats::no_floats(ix, gather)?;
    let field = |offset: isize| usize::try_from(offset).map_err(|e| e.to_string());
    let relationship = field(relationship)?;
    let status = relationship
        .checked_sub(1)
        .ok_or("a friends page row starts with its relationship")?;
    let user = field(user)?;
    if !user.is_multiple_of(8) || user + 8 > status || relationship >= row_size {
        return Err("friends page row fields overlap".into());
    }
    Ok(FriendsPage {
        list: list.start,
        gather,
        key: field(key)?,
        kept: field(kept)?,
        row_size,
        user,
        status,
        relationship,
        label: tab_label(ix),
    })
}

/// The one function of at most `size` bytes that loads the text `needle`.
fn loader<'ix>(ix: &'ix Index<'ix>, needle: &[u8], size: usize) -> Found<Func<'ix>> {
    let sites = ix
        .text(needle)
        .into_iter()
        .flat_map(|at| ix.loads_of(at..at + 1))
        .map(|(site, _)| site)
        .collect::<Vec<_>>();
    ix.funcs(sites)
        .filter(|func| func.size() <= size)
        .one(&String::from_utf8_lossy(needle))
}

/// Where the page's key starts and the key's first `bool`: a word of the page is
/// compared with all ones (no key), then the first byte after it is read to be compared.
fn cache_key(steps: &[Step]) -> Vec<(isize, isize)> {
    /// How far past the comparison the byte is read, and how long the key is.
    const NEXT: usize = 6;
    const KEY: isize = 0x40;
    steps
        .iter()
        .enumerate()
        .filter_map(|(n, step)| {
            let Op::CmpMem {
                base: page,
                offset: kept,
                size: 8,
                value: u64::MAX,
            } = step.op
            else {
                return None;
            };
            steps[n + 1..]
                .iter()
                .take(NEXT)
                .find_map(|step| match step.op {
                    Op::Load {
                        base,
                        offset,
                        size: 1,
                        ..
                    } if base == page && (kept + 8..kept + KEY).contains(&offset) => {
                        Some((kept, offset))
                    }
                    _ => None,
                })
        })
        .collect()
}

/// The row's size and the places of its user id and relationship, in a function that walks rows,
/// takes the friends (relationship 1, first word 0) and reads their ids.
fn friend_ids(steps: &[Step]) -> Vec<(usize, isize, isize)> {
    const NEAR: usize = 8;
    steps
        .iter()
        .enumerate()
        .filter_map(|(n, step)| {
            let Op::CmpMem {
                base: row,
                offset: relationship,
                size: 1,
                value: FRIEND,
            } = step.op
            else {
                return None;
            };
            let near = &steps[n + 1..steps.len().min(n + 1 + NEAR)];
            near.iter().find(|step| {
                matches!(step.op, Op::CmpMem { base, offset: 0, size: 8, value: 0 } if base == row)
            })?;
            let size = steps.iter().find_map(|step| match step.op {
                Op::Offset { reg, base, offset } if reg == row && base == row => {
                    usize::try_from(offset).ok()
                }
                _ => None,
            })?;
            let user = steps[n + 1..].iter().find_map(|step| match step.op {
                Op::Load {
                    base,
                    offset,
                    size: 8,
                    ..
                } if base == row && offset > 0 => Some(offset),
                _ => None,
            })?;
            Some((size, user, relationship))
        })
        .collect()
}

/// Whether `func` gathers rows of `row_size` bytes: it can write an empty `Vec` (a dangling pointer
/// of the rows' alignment, 8), and it, or the step it calls for the next row, copies the item's status and relationship side by
/// side.
fn gathers(ix: &Index<'_>, func: &Func<'_>, row_size: usize) -> bool {
    let own = func.steps();
    has_constant(&own, row_size as u64)
        && writes_empty_vec(&own)
        && std::iter::once(own)
            .chain(
                func.calls()
                    .into_iter()
                    .filter_map(|at| ix.func(at).ok())
                    .filter(|next| next.size() <= GATHER)
                    .map(|next| next.steps()),
            )
            .any(|steps| copies_bytes_side_by_side(&steps))
}

/// Whether `steps` write the pointer of an empty `Vec` of 8-aligned items into its second word.
fn writes_empty_vec(steps: &[Step]) -> bool {
    steps.iter().any(|step| {
        matches!(
            step.op,
            Op::Store {
                value: Value::Imm(8),
                offset: 8,
                size: 8,
                ..
            }
        )
    })
}

fn has_constant(steps: &[Step], value: u64) -> bool {
    steps.iter().any(|step| match step.op {
        Op::Imm { value: v, .. }
        | Op::Store {
            value: Value::Imm(v),
            ..
        } => v == value,
        Op::Offset { offset, .. } => offset.unsigned_abs() as u64 == value,
        _ => false,
    })
}

/// Whether `steps` read two bytes that lie side by side through one register.
fn copies_bytes_side_by_side(steps: &[Step]) -> bool {
    let bytes = steps
        .iter()
        .filter_map(|step| match step.op {
            Op::Load {
                base,
                offset,
                size: 1,
                ..
            } => Some((base, offset)),
            _ => None,
        })
        .collect::<Vec<_>>();
    bytes
        .iter()
        .any(|&(base, offset)| bytes.contains(&(base, offset + 1)))
}

/// The tabs' texts and the numbers of the tabs that get a count.
fn tab_label(ix: &Index<'_>) -> Found<TabLabel> {
    let text = loader(ix, ALL, LABEL)?;
    let steps = text.steps();
    let table = only(tables(&steps), "friends tabs jump table")?;
    let cases = (0..TABS)
        .map_while(|n| {
            let to = ix.image.read_u32(table + 4 * n)? as i32;
            let case = table.checked_add_signed(to as isize)?;
            (text.start..text.end).contains(&case).then_some(case)
        })
        .collect::<Vec<_>>();
    let tab = |key: &[u8]| {
        let keys = ix.text(key);
        let numbers = cases
            .iter()
            .enumerate()
            .filter(|&(_, &case)| loads_one_of(&steps, case, &keys))
            .filter_map(|(n, _)| u8::try_from(n).ok())
            .collect::<Vec<_>>();
        one(&String::from_utf8_lossy(key), &numbers)
    };
    Ok(TabLabel {
        text: text.start,
        online: tab(b"STATUS_ONLINE")?,
        all: tab(ALL)?,
        pending: tab(b"PENDING")?,
        blocked: tab(b"BLOCKED")?,
    })
}

/// The tables of 4-byte offsets `steps` jump through: an address, then a load from it by index.
fn tables(steps: &[Step]) -> Vec<usize> {
    const NEAR: usize = 4;
    steps
        .iter()
        .enumerate()
        .filter_map(|(n, step)| {
            let Op::Addr { reg, target } = step.op else {
                return None;
            };
            steps[n + 1..]
                .iter()
                .take(NEAR)
                .any(|step| {
                    matches!(step.op, Op::LoadIndexed { base, scale: 4, size: 4, .. } if base == reg)
                })
                .then_some(target)
        })
        .collect()
}

/// Whether the case at `case`, up to the jump that ends it, loads one of `keys`.
fn loads_one_of(steps: &[Step], case: usize, keys: &[usize]) -> bool {
    let from = steps.partition_point(|step| step.at < case);
    steps[from..]
        .iter()
        .take_while(|step| !matches!(step.op, Op::Jump(_) | Op::Ret))
        .any(|step| matches!(step.op, Op::Addr { target, .. } if keys.contains(&target)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{Native, Reg};

    const ROW: Reg = 1;
    const PAGE: Reg = 2;
    const OTHER: Reg = 3;

    const fn step(at: usize, op: Op) -> Step {
        Step {
            at,
            len: 1,
            op,
            writeback: None,
            writes: 0,
            native: Native::X86(iced_x86::Mnemonic::Nop),
        }
    }

    const fn load(base: Reg, offset: isize, size: u8) -> Op {
        Op::Load {
            reg: OTHER,
            base,
            offset,
            size,
        }
    }

    const fn cmp(base: Reg, offset: isize, size: u8, value: u64) -> Op {
        Op::CmpMem {
            base,
            offset,
            size,
            value,
        }
    }

    fn steps(ops: &[Op]) -> Vec<Step> {
        ops.iter().zip(1..).map(|(&op, at)| step(at, op)).collect()
    }

    #[test]
    fn the_key_is_the_first_byte_read_after_an_empty_one_was_ruled_out() {
        let code = [
            cmp(PAGE, 0x450, 8, u64::MAX),
            Op::Branch(0x100),
            load(ROW, 0x460, 1),
            load(PAGE, 0x480, 1),
            load(PAGE, 0x481, 1),
        ];
        assert_eq!(cache_key(&steps(&code)), [(0x450, 0x480)]);
        // Another word than all ones, and a byte that is not of the key.
        let other = [cmp(PAGE, 0x450, 8, 0), load(PAGE, 0x480, 1)];
        assert!(cache_key(&steps(&other)).is_empty());
        let far = [cmp(PAGE, 0x450, 8, u64::MAX), load(PAGE, 0x7b0, 1)];
        assert!(cache_key(&steps(&far)).is_empty());
    }

    #[test]
    fn a_friends_row_gives_its_size_and_fields() {
        let next = Op::Offset {
            reg: ROW,
            base: ROW,
            offset: 0x70,
        };
        let code = [
            next,
            cmp(ROW, 0x6a, 1, FRIEND),
            Op::Branch(1),
            cmp(ROW, 0, 8, 0),
            Op::Branch(1),
            load(ROW, 0x60, 8),
        ];
        assert_eq!(friend_ids(&steps(&code)), [(0x70, 0x60, 0x6a)]);
        // Without the step to the next row it is no list.
        assert!(friend_ids(&steps(&code[1..])).is_empty());
        // Without the first word it may be any list with a byte of 1.
        assert!(friend_ids(&steps(&[next, code[1], code[5]])).is_empty());
    }

    #[test]
    fn two_bytes_of_one_item_lie_side_by_side() {
        let side = [load(ROW, 0x48, 1), load(ROW, 0x49, 1)];
        assert!(copies_bytes_side_by_side(&steps(&side)));
        let apart = [load(ROW, 0x48, 1), load(PAGE, 0x49, 1), load(ROW, 0x4a, 1)];
        assert!(!copies_bytes_side_by_side(&steps(&apart)));
    }

    #[test]
    fn an_empty_vec_points_at_its_alignment() {
        let store = |value, offset| Op::Store {
            value,
            base: OTHER,
            offset,
            size: 8,
        };
        assert!(writes_empty_vec(&steps(&[store(Value::Imm(8), 8)])));
        let others = [store(Value::Imm(0), 8), store(Value::Imm(8), 0x10)];
        assert!(!writes_empty_vec(&steps(&others)));
        assert!(!writes_empty_vec(&steps(&[store(Value::Reg(0), 8)])));
    }

    #[test]
    fn a_case_ends_at_its_jump() {
        let addr = |target| Op::Addr { reg: OTHER, target };
        let code = steps(&[addr(0x500), Op::Jump(9), addr(0x600), Op::Ret]);
        assert!(loads_one_of(&code, 1, &[0x500]));
        assert!(!loads_one_of(&code, 1, &[0x600]));
        assert!(loads_one_of(&code, 3, &[0x600]));
    }
}
