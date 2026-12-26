//! Drawing operations as Phoenix's Rust sends them to Java: a version byte, then operations up to
//! the end. What we do not have to change is only read, with its place in the batch, and copied
//! later as it stands.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! Everything read here comes from another program: a length is checked before it is used, and
//! what is not understood makes the whole batch `None`.

use std::borrow::Cow;
use std::ops::Range;

const VERSION: u8 = 1;
/// Values inside values, at most.
const MAX_DEPTH: u32 = 32;

const CREATE: u8 = 1;
const UPDATE: u8 = 2;
const CHILDREN: u8 = 3;
const DELETE: u8 = 4;
const CHILD_EDITS: u8 = 10;

/// A tagged value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value<'a> {
    Null,
    Bool(bool),
    I32(i32),
    I64(i64),
    F64(f64),
    Str(Cow<'a, str>),
    List(Vec<Value<'a>>),
    Record(Vec<(u16, Value<'a>)>),
    /// Left, top, right, bottom.
    Rect([f32; 4]),
    /// A kind we never look into. It cannot be written.
    Other,
}

impl Value<'_> {
    pub fn str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn int(&self) -> Option<i64> {
        match self {
            Value::I32(v) => Some((*v).into()),
            Value::I64(v) => Some(*v),
            _ => None,
        }
    }

    pub fn field(&self, key: u16) -> Option<&Self> {
        match self {
            Value::Record(fields) => find(fields, key),
            _ => None,
        }
    }

    pub fn owned(&self) -> Value<'static> {
        match self {
            Value::Null => Value::Null,
            Value::Bool(v) => Value::Bool(*v),
            Value::I32(v) => Value::I32(*v),
            Value::I64(v) => Value::I64(*v),
            Value::F64(v) => Value::F64(*v),
            Value::Str(v) => Value::Str(Cow::Owned(v.to_string())),
            Value::List(v) => Value::List(v.iter().map(Value::owned).collect()),
            Value::Record(v) => Value::Record(v.iter().map(|(k, v)| (*k, v.owned())).collect()),
            Value::Rect(v) => Value::Rect(*v),
            Value::Other => Value::Other,
        }
    }
}

pub type Props<'a> = Vec<(u16, Value<'a>)>;

pub fn find<'p, 'a>(props: &'p [(u16, Value<'a>)], key: u16) -> Option<&'p Value<'a>> {
    props.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
}

/// One step over a list of children: `keep` stay, `del` go, `ins` come. What the steps do not
/// reach stays.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub keep: usize,
    pub del: usize,
    pub ins: Vec<i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op<'a> {
    Create {
        id: i32,
        kind: &'a str,
        props: Props<'a>,
    },
    Update {
        id: i32,
        props: Props<'a>,
    },
    Children {
        id: i32,
        ids: Vec<i32>,
    },
    ChildEdits {
        id: i32,
        edits: Vec<Edit>,
    },
    Delete {
        ids: Vec<i32>,
    },
    /// One we never change. It cannot be written.
    Other,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    /// The kind of the value begun last.
    kind: Option<u8>,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Reader {
            bytes,
            at: 0,
            kind: None,
        }
    }

    fn left(&self) -> usize {
        self.bytes.len() - self.at
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let found = self.bytes.get(self.at..)?.get(..n)?;
        self.at += n;
        Some(found)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn u8(&mut self) -> Option<u8> {
        self.array().map(u8::from_le_bytes)
    }

    fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }

    fn i32(&mut self) -> Option<i32> {
        self.array().map(i32::from_le_bytes)
    }

    /// The number of items of at least `size` bytes each that follow: more than fit is a broken
    /// batch, and nothing is set aside for them.
    fn count(&mut self, size: usize) -> Option<usize> {
        let n = usize::try_from(self.i32()?).ok()?;
        (n <= self.left() / size).then_some(n)
    }

    fn str(&mut self, len: usize) -> Option<&'a str> {
        std::str::from_utf8(self.take(len)?).ok()
    }

    fn ids(&mut self) -> Option<Vec<i32>> {
        (0..self.count(4)?).map(|_| self.i32()).collect()
    }

    fn props(&mut self) -> Option<Props<'a>> {
        (0..self.u16()?)
            .map(|_| Some((self.u16()?, self.value(0)?)))
            .collect()
    }

    fn value(&mut self, depth: u32) -> Option<Value<'a>> {
        if depth > MAX_DEPTH {
            return None;
        }
        let kind = self.u8()?;
        self.kind = Some(kind);
        Some(match kind {
            0 => Value::Null,
            1 => Value::Bool(false),
            2 => Value::Bool(true),
            3 => Value::I32(self.i32()?),
            4 => Value::I64(i64::from_le_bytes(self.array()?)),
            5 => Value::F64(f64::from_le_bytes(self.array()?)),
            6 => {
                let len = self.count(1)?;
                Value::Str(Cow::Borrowed(self.str(len)?))
            }
            7 => Value::List(
                (0..self.count(1)?)
                    .map(|_| self.value(depth + 1))
                    .collect::<Option<_>>()?,
            ),
            8 => Value::Record(
                (0..self.count(3)?)
                    .map(|_| Some((self.u16()?, self.value(depth + 1)?)))
                    .collect::<Option<_>>()?,
            ),
            9 => {
                let mut sides = [0.0; 4];
                for side in &mut sides {
                    *side = f32::from_le_bytes(self.array()?);
                }
                Value::Rect(sides)
            }
            // A map with text keys.
            10 => {
                for _ in 0..self.count(5)? {
                    let len = self.count(1)?;
                    self.str(len)?;
                    self.value(depth + 1)?;
                }
                Value::Other
            }
            // A list of whole numbers: an animation's program.
            11 => {
                self.ids()?;
                Value::Other
            }
            // The same, as a change of an earlier list of this batch, named by its place. No list
            // may be added in front of it: we write none.
            12 => {
                self.i32()?;
                let changed = usize::from(self.u16()?);
                self.take(changed * 6)?;
                Value::Other
            }
            _ => return None,
        })
    }

    fn op(&mut self) -> Option<Op<'a>> {
        Some(match self.u8()? {
            CREATE => {
                let id = self.i32()?;
                let len = usize::from(self.u16()?);
                Op::Create {
                    id,
                    kind: self.str(len)?,
                    props: self.props()?,
                }
            }
            UPDATE => Op::Update {
                id: self.i32()?,
                props: self.props()?,
            },
            CHILDREN => Op::Children {
                id: self.i32()?,
                ids: self.ids()?,
            },
            DELETE => Op::Delete { ids: self.ids()? },
            // The root.
            5 => {
                self.i32()?;
                Op::Other
            }
            // The focus, or none.
            6 => {
                if self.u8()? != 0 {
                    self.i32()?;
                }
                Op::Other
            }
            // Scrolling to a place.
            7 => {
                self.i32()?;
                self.value(0)?;
                Op::Other
            }
            // A frame is wanted.
            8 => Op::Other,
            // Animations.
            9 => {
                self.ids()?;
                Op::Other
            }
            CHILD_EDITS => {
                let id = self.i32()?;
                let edits = (0..self.count(12)?)
                    .map(|_| {
                        Some(Edit {
                            keep: usize::try_from(self.i32()?).ok()?,
                            del: usize::try_from(self.i32()?).ok()?,
                            ins: self.ids()?,
                        })
                    })
                    .collect::<Option<_>>()?;
                Op::ChildEdits { id, edits }
            }
            _ => return None,
        })
    }
}

/// The operations of a batch, each with the bytes it takes there. `None`: not one we understand
/// from its first to its last byte.
pub fn decode(batch: &[u8]) -> Option<Vec<(Range<usize>, Op<'_>)>> {
    let mut reader = Reader::new(batch);
    if reader.u8()? != VERSION {
        return None;
    }
    let mut ops = Vec::new();
    while reader.left() > 0 {
        let from = reader.at;
        let op = reader.op()?;
        ops.push((from..reader.at, op));
    }
    Some(ops)
}

/// Where [`decode`] stops in `batch`, for the log: numbers only, nothing of what is on the screen.
pub fn stops_at(batch: &[u8]) -> String {
    let mut reader = Reader::new(batch);
    let version = reader.u8();
    if version != Some(VERSION) {
        return format!("version {version:?}");
    }
    let mut before = None;
    while reader.left() > 0 {
        let from = reader.at;
        reader.kind = None;
        if reader.op().is_none() {
            let (op, value) = (batch[from], reader.kind);
            let (at, len) = (reader.at - from, batch.len() - from);
            return format!(
                "operation {op} after {before:?}, last value kind {value:?}, at byte {at} of {len}"
            );
        }
        before = Some(batch[from]);
    }
    "nowhere".into()
}

/// One value that takes all of `bytes`.
pub fn value(bytes: &[u8]) -> Option<Value<'_>> {
    let mut reader = Reader::new(bytes);
    let value = reader.value(0)?;
    (reader.left() == 0).then_some(value)
}

/// Whether the batch may change the children of `id`: a search of its bytes, without reading it.
pub fn may_change_children(batch: &[u8], id: i32) -> bool {
    let id = id.to_le_bytes();
    memchr::memmem::find_iter(batch, &id)
        .any(|at| at > 0 && matches!(batch[at - 1], CHILDREN | CHILD_EDITS))
}

/// `old` after `edits`; `None` when they do not fit it.
pub fn edited(old: &[i32], edits: &[Edit]) -> Option<Vec<i32>> {
    let mut rest = old;
    let mut new = Vec::with_capacity(old.len());
    for edit in edits {
        let (kept, after) = rest.split_at_checked(edit.keep)?;
        new.extend_from_slice(kept);
        rest = after.get(edit.del..)?;
        new.extend_from_slice(&edit.ins);
    }
    new.extend_from_slice(rest);
    Some(new)
}

fn put_len(out: &mut Vec<u8>, len: usize) {
    // Only for what we write ourselves, which is never this long.
    let len = i32::try_from(len).unwrap_or(i32::MAX);
    out.extend_from_slice(&len.to_le_bytes());
}

fn put_value(out: &mut Vec<u8>, value: &Value<'_>) {
    match value {
        Value::Null => out.push(0),
        Value::Bool(v) => out.push(1 + u8::from(*v)),
        Value::I32(v) => {
            out.push(3);
            out.extend_from_slice(&v.to_le_bytes());
        }
        Value::I64(v) => {
            out.push(4);
            out.extend_from_slice(&v.to_le_bytes());
        }
        Value::F64(v) => {
            out.push(5);
            out.extend_from_slice(&v.to_le_bytes());
        }
        Value::Str(v) => {
            out.push(6);
            put_len(out, v.len());
            out.extend_from_slice(v.as_bytes());
        }
        Value::List(items) => {
            out.push(7);
            put_len(out, items.len());
            for item in items {
                put_value(out, item);
            }
        }
        Value::Record(fields) => {
            out.push(8);
            put_len(out, fields.len());
            for (key, value) in fields {
                out.extend_from_slice(&key.to_le_bytes());
                put_value(out, value);
            }
        }
        Value::Rect(sides) => {
            out.push(9);
            for side in sides {
                out.extend_from_slice(&side.to_le_bytes());
            }
        }
        Value::Other => {
            debug_assert!(false, "only read, never written");
            out.push(0);
        }
    }
}

fn put_ids(out: &mut Vec<u8>, ids: &[i32]) {
    put_len(out, ids.len());
    for id in ids {
        out.extend_from_slice(&id.to_le_bytes());
    }
}

fn put_props(out: &mut Vec<u8>, props: &[(u16, Value<'_>)]) {
    out.extend_from_slice(&(props.len() as u16).to_le_bytes());
    for (key, value) in props {
        out.extend_from_slice(&key.to_le_bytes());
        put_value(out, value);
    }
}

pub fn put(out: &mut Vec<u8>, op: &Op<'_>) {
    match op {
        Op::Create { id, kind, props } => {
            out.push(CREATE);
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&(kind.len() as u16).to_le_bytes());
            out.extend_from_slice(kind.as_bytes());
            put_props(out, props);
        }
        Op::Update { id, props } => {
            out.push(UPDATE);
            out.extend_from_slice(&id.to_le_bytes());
            put_props(out, props);
        }
        Op::Children { id, ids } => {
            out.push(CHILDREN);
            out.extend_from_slice(&id.to_le_bytes());
            put_ids(out, ids);
        }
        Op::Delete { ids } => {
            out.push(DELETE);
            put_ids(out, ids);
        }
        Op::ChildEdits { id, edits } => {
            out.push(CHILD_EDITS);
            out.extend_from_slice(&id.to_le_bytes());
            put_len(out, edits.len());
            for edit in edits {
                put_len(out, edit.keep);
                put_len(out, edit.del);
                put_ids(out, &edit.ins);
            }
        }
        Op::Other => debug_assert!(false, "only read, never written"),
    }
}

/// A batch of our own.
pub fn encode(ops: &[Op<'_>]) -> Vec<u8> {
    let mut out = vec![VERSION];
    for op in ops {
        put(&mut out, op);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Op<'static>> {
        vec![
            Op::Create {
                id: 7,
                kind: "view",
                props: vec![
                    (1, Value::Null),
                    (2, Value::Bool(true)),
                    (3, Value::Bool(false)),
                    (4, Value::I32(-5)),
                    (5, Value::I64(0xff00_0000)),
                    (6, Value::F64(1.5)),
                    (7, Value::Str("héllo".into())),
                    (8, Value::List(vec![Value::Str("press".into())])),
                    (9, Value::Record(vec![(4, Value::I32(1))])),
                    (10, Value::Rect([1.0, 2.0, 3.0, 4.0])),
                ],
            },
            Op::Update {
                id: 7,
                props: vec![(4, Value::I32(6))],
            },
            Op::Children {
                id: 7,
                ids: vec![8, 9],
            },
            Op::ChildEdits {
                id: 7,
                edits: vec![Edit {
                    keep: 1,
                    del: 1,
                    ins: vec![10],
                }],
            },
            Op::Delete { ids: vec![9] },
        ]
    }

    #[test]
    fn a_batch_is_read_as_it_was_written_and_a_cut_one_is_refused() {
        let batch = encode(&sample());
        let read = decode(&batch).unwrap();
        assert!(read.iter().map(|(_, op)| op).eq(&sample()));
        // The ranges follow each other without a gap.
        let mut at = 1;
        for (range, _) in &read {
            assert_eq!(range.start, at);
            at = range.end;
        }
        assert_eq!(at, batch.len());
        let ends: Vec<usize> = read.iter().map(|(r, _)| r.end).chain([1]).collect();
        for cut in 0..batch.len() {
            assert_eq!(
                decode(&batch[..cut]).is_some(),
                ends.contains(&cut),
                "{cut}"
            );
        }
    }

    #[test]
    fn operations_we_do_not_change_are_stepped_over() {
        let mut batch = vec![VERSION];
        batch.extend([5, 1, 0, 0, 0]);
        batch.extend([6, 0]);
        batch.extend([6, 1, 1, 0, 0, 0]);
        batch.extend([7, 1, 0, 0, 0, 2]);
        batch.push(8);
        batch.extend([9, 1, 0, 0, 0, 9, 9, 9, 9]);
        // An update with a map, a list of numbers and a change of one.
        batch.extend([2, 1, 0, 0, 0, 3, 0]);
        batch.extend([1, 0, 10, 1, 0, 0, 0, 1, 0, 0, 0, b'k', 2]);
        batch.extend([2, 0, 11, 1, 0, 0, 0, 1, 1, 1, 1]);
        batch.extend([3, 0, 12, 0, 0, 0, 0, 1, 0, 0, 0, 5, 0, 0, 0]);
        let ops = decode(&batch).unwrap();
        assert_eq!(ops.len(), 7);
        let Op::Update { props, .. } = &ops[6].1 else {
            panic!("the update");
        };
        assert!(props.iter().all(|(_, v)| *v == Value::Other));
    }

    #[test]
    fn what_is_not_known_or_too_long_is_refused() {
        assert_eq!(decode(&[]), None);
        assert_eq!(decode(&[2, 8]), None, "another version");
        assert_eq!(decode(&[1, 11]), None, "another operation");
        assert_eq!(stops_at(&[2, 8]), "version Some(2)");
        assert_eq!(
            stops_at(&[1, 8, 11, 0]),
            "operation 11 after Some(8), last value kind None, at byte 1 of 2"
        );
        // An update of view 1 whose only value has a kind nobody knows.
        assert_eq!(
            stops_at(&[1, 2, 1, 0, 0, 0, 1, 0, 5, 0, 99]),
            "operation 2 after None, last value kind Some(99), at byte 10 of 10"
        );
        // Four thousand million children, and a value nested without end.
        assert_eq!(decode(&[1, 3, 1, 0, 0, 0, 0xff, 0xff, 0xff, 0x7f]), None);
        let mut deep = vec![1, 7, 1, 0, 0, 0];
        deep.extend([7, 1, 0, 0, 0].repeat(100_000));
        deep.push(0);
        assert_eq!(decode(&deep), None);
    }

    #[test]
    fn edits_give_the_list_java_makes_of_them() {
        let edit = |keep, del, ins: &[i32]| Edit {
            keep,
            del,
            ins: ins.to_vec(),
        };
        let old = [1, 2, 3, 4];
        assert_eq!(edited(&old, &[]).unwrap(), old);
        assert_eq!(edited(&old, &[edit(4, 0, &[5])]).unwrap(), [1, 2, 3, 4, 5]);
        assert_eq!(
            edited(&old, &[edit(1, 1, &[9]), edit(1, 1, &[])]).unwrap(),
            [1, 9, 3]
        );
        assert_eq!(edited(&old, &[edit(5, 0, &[])]), None);
        assert_eq!(edited(&old, &[edit(4, 1, &[])]), None);
    }

    #[test]
    fn a_change_of_children_is_seen_in_the_bytes() {
        let batch = encode(&sample());
        assert!(may_change_children(&batch, 7));
        assert!(!may_change_children(&batch, 9), "only a child");
        assert!(!may_change_children(&batch, 70));
    }
}
