//! The bytes on the bridge: a 16-byte header, the arguments as tagged values, the raw body.
//! Little-endian. The layout is read from the app's own Java
//! (`docs/phase-5/ai/android-361205.md`, "The bridge").
//!
//! Everything here comes from another program. A reader answers `None` for what it does not
//! understand, borrows instead of copying, and never trusts a length before it has the bytes.

pub const CALL: u8 = 1;
pub const EVENT: u8 = 3;
pub const BATCH: u8 = 4;
/// Bytes in front of the arguments.
pub const HEADER: usize = 16;

const NULL: u8 = 0;
const FALSE: u8 = 1;
const TRUE: u8 = 2;
const I32: u8 = 3;
const I64: u8 = 4;
const F64: u8 = 5;
const STRING: u8 = 6;
const ARRAY: u8 = 7;
const RECORD: u8 = 8;
const MAP: u8 = 10;

/// Values inside values, at most: a request needs three levels.
const MAX_DEPTH: u32 = 32;

/// A call, a reply or a host event.
#[derive(Debug, PartialEq)]
pub struct Frame<'a> {
    pub kind: u8,
    pub module: u16,
    pub method: u16,
    pub call_id: u32,
    pub args: &'a [u8],
    pub body: &'a [u8],
}

impl<'a> Frame<'a> {
    pub fn parse(bytes: &'a [u8]) -> Option<Frame<'a>> {
        let mut r = Reader(bytes);
        let kind = r.u8()?;
        r.u8()?;
        let module = r.u16()?;
        let method = r.u16()?;
        r.u16()?;
        let call_id = r.u32()?;
        let args = r.block()?;
        Some(Frame {
            kind,
            module,
            method,
            call_id,
            args,
            body: r.0,
        })
    }

    /// `None`: the arguments are too long for the format.
    pub fn encode(&self) -> Option<Vec<u8>> {
        let args_len = i32::try_from(self.args.len()).ok()?;
        let mut out = Vec::with_capacity(HEADER + self.args.len() + self.body.len());
        out.extend_from_slice(&[self.kind, 0]);
        out.extend_from_slice(&self.module.to_le_bytes());
        out.extend_from_slice(&self.method.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&self.call_id.to_le_bytes());
        out.extend_from_slice(&args_len.to_le_bytes());
        out.extend_from_slice(self.args);
        out.extend_from_slice(self.body);
        Some(out)
    }
}

/// The module and method of a call, from its header alone. Drawing operations (four zero bytes
/// in front) are no call.
pub fn called(header: &[u8]) -> Option<(u16, u16)> {
    let &[CALL, _, m0, m1, f0, f1, ..] = header else {
        return None;
    };
    Some((u16::from_le_bytes([m0, m1]), u16::from_le_bytes([f0, f1])))
}

/// The number of a host event, from its header alone.
pub fn event(header: &[u8]) -> Option<u16> {
    let &[EVENT, _, 0, 0, e0, e1, ..] = header else {
        return None;
    };
    Some(u16::from_le_bytes([e0, e1]))
}

/// Walks tagged values in place.
#[derive(Clone)]
pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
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

    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    /// Bytes with their `u32` length in front.
    fn block(&mut self) -> Option<&'a [u8]> {
        let n = usize::try_from(self.u32()?).ok()?;
        self.take(n)
    }

    /// The number of items that follow. An item has at least one byte, so more items than bytes
    /// left is a broken frame.
    fn count(&mut self) -> Option<usize> {
        let n = usize::try_from(self.u32()?).ok()?;
        (n <= self.0.len()).then_some(n)
    }

    fn tag(&mut self, wanted: u8) -> Option<()> {
        (self.u8()? == wanted).then_some(())
    }

    /// The record's fields: `f` gets each number with the reader at its value and has to read
    /// past it. As in Java, no bytes at all are a record without fields.
    pub fn record(&mut self, mut f: impl FnMut(u16, &mut Self) -> Option<()>) -> Option<()> {
        if self.0.is_empty() {
            return Some(());
        }
        self.tag(RECORD)?;
        for _ in 0..self.count()? {
            let field = self.u16()?;
            f(field, self)?;
        }
        Some(())
    }

    pub fn list(&mut self, mut f: impl FnMut(&mut Self) -> Option<()>) -> Option<()> {
        self.tag(ARRAY)?;
        for _ in 0..self.count()? {
            f(self)?;
        }
        Some(())
    }

    pub fn str(&mut self) -> Option<&'a str> {
        self.tag(STRING)?;
        std::str::from_utf8(self.block()?).ok()
    }

    /// `[name, value]`, as a request's headers come.
    pub fn pair(&mut self) -> Option<(&'a str, &'a str)> {
        self.tag(ARRAY)?;
        if self.count()? != 2 {
            return None;
        }
        Some((self.str()?, self.str()?))
    }

    /// The headers of an answer: names and texts, or pairs as in a request. A header with
    /// another kind of value is left out.
    pub fn headers(&mut self) -> Option<Vec<(&'a str, &'a str)>> {
        let mut out = Vec::new();
        if self.0.first() != Some(&MAP) {
            self.list(|header| {
                out.push(header.pair()?);
                Some(())
            })?;
            return Some(out);
        }
        self.tag(MAP)?;
        for _ in 0..self.count()? {
            let name = std::str::from_utf8(self.block()?).ok()?;
            let mut value = self.clone();
            self.skip()?;
            if let Some(value) = value.str() {
                out.push((name, value));
            }
        }
        Some(out)
    }

    /// The bytes of one value of any kind.
    pub fn raw(&mut self) -> Option<&'a [u8]> {
        let from = self.0;
        self.skip()?;
        Some(&from[..from.len() - self.0.len()])
    }

    /// An unsigned 32-bit number, in any of the three number tags, as Java takes it.
    pub fn number_u32(&mut self) -> Option<u32> {
        match self.u8()? {
            I32 => u32::try_from(self.array().map(i32::from_le_bytes)?).ok(),
            I64 => u32::try_from(self.array().map(i64::from_le_bytes)?).ok(),
            F64 => {
                let v = self.array().map(f64::from_le_bytes)?;
                (v.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&v)).then_some(v as u32)
            }
            _ => None,
        }
    }

    /// Past one value of any kind. `None` for a tag we do not know: its length is unknown too.
    pub fn skip(&mut self) -> Option<()> {
        self.skip_at(0)
    }

    fn skip_at(&mut self, depth: u32) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        match self.u8()? {
            // Java reads an optional field with this tag as absent.
            NULL | FALSE | TRUE => {}
            I32 => {
                self.take(4)?;
            }
            I64 | F64 => {
                self.take(8)?;
            }
            STRING => {
                self.block()?;
            }
            ARRAY => {
                for _ in 0..self.count()? {
                    self.skip_at(depth + 1)?;
                }
            }
            RECORD => {
                for _ in 0..self.count()? {
                    self.u16()?;
                    self.skip_at(depth + 1)?;
                }
            }
            MAP => {
                for _ in 0..self.count()? {
                    self.block()?;
                    self.skip_at(depth + 1)?;
                }
            }
            _ => return None,
        }
        Some(())
    }
}

/// A text, as Java reads it. `None`: too long for the format.
pub fn string(text: &str) -> Option<Vec<u8>> {
    let len = i32::try_from(text.len()).ok()?;
    Some([&[STRING][..], &len.to_le_bytes(), text.as_bytes()].concat())
}

/// A request's headers: a list of `[name, value]`.
pub fn header_list(headers: &[(&str, &str)]) -> Option<Vec<u8>> {
    let mut out = vec![ARRAY];
    out.extend_from_slice(&(headers.len() as u32).to_le_bytes());
    for (name, value) in headers {
        out.extend_from_slice(&[ARRAY, 2, 0, 0, 0]);
        out.extend_from_slice(&string(name)?);
        out.extend_from_slice(&string(value)?);
    }
    Some(out)
}

/// A record of values that are written already.
pub fn record_of(fields: &[(u16, &[u8])]) -> Vec<u8> {
    let mut out = vec![RECORD];
    out.extend_from_slice(&(fields.len() as u32).to_le_bytes());
    for (field, value) in fields {
        out.extend_from_slice(&field.to_le_bytes());
        out.extend_from_slice(value);
    }
    out
}

/// A record of whole numbers, written as Java writes them: 32 bits when the number fits.
pub fn number_record(fields: &[(u16, i64)]) -> Vec<u8> {
    let mut out = vec![RECORD];
    out.extend_from_slice(&(fields.len() as u32).to_le_bytes());
    for &(field, value) in fields {
        out.extend_from_slice(&field.to_le_bytes());
        out.extend_from_slice(&number_value(value));
    }
    out
}

/// A whole number, in 32 bits when it fits.
pub fn number_value(value: i64) -> Vec<u8> {
    match i32::try_from(value) {
        Ok(v) => [&[I32][..], &v.to_le_bytes()].concat(),
        Err(_) => [&[I64][..], &value.to_le_bytes()].concat(),
    }
}

/// A batch without records.
const EMPTY_BATCH: [u8; HEADER] = {
    let mut header = [0; HEADER];
    header[0] = BATCH;
    header
};

/// The records of a batch, each without its length.
pub struct Records<'a>(Reader<'a>);

impl<'a> Iterator for Records<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        self.0.block()
    }
}

/// `None`: not a batch, or a length in it is wrong. Copies nothing.
pub fn records(batch: &[u8]) -> Option<Records<'_>> {
    let records = Reader(batch.strip_prefix(&EMPTY_BATCH)?);
    let mut rest = records.clone();
    while !rest.0.is_empty() {
        rest.block()?;
    }
    Some(Records(records))
}

/// A batch with some of its records changed and others put between them. Everything else is
/// copied as it stands.
pub struct Rewrite<'a> {
    batch: &'a [u8],
    /// How much of `batch` is in `out`, or was replaced there.
    done: usize,
    /// Empty: nothing has changed.
    out: Vec<u8>,
}

impl<'a> Rewrite<'a> {
    pub fn new(batch: &'a [u8]) -> Rewrite<'a> {
        Rewrite {
            batch,
            done: 0,
            out: Vec::new(),
        }
    }

    /// Puts `record` in place of the bytes `from..to` of the batch; calls come in the batch's
    /// order. `None`: the record is too long for the format.
    pub fn put(&mut self, from: usize, to: usize, record: &[u8]) -> Option<()> {
        let len = i32::try_from(record.len()).ok()?;
        self.out.extend_from_slice(self.batch.get(self.done..from)?);
        self.out.extend_from_slice(&len.to_le_bytes());
        self.out.extend_from_slice(record);
        self.done = to;
        Some(())
    }

    /// Leaves the bytes `from..to` out; in the batch's order, as [`Rewrite::put`].
    pub fn cut(&mut self, from: usize, to: usize) -> Option<()> {
        self.out.extend_from_slice(self.batch.get(self.done..from)?);
        self.done = to;
        Some(())
    }

    /// `None`: nothing was put or cut.
    pub fn finish(mut self) -> Option<Vec<u8>> {
        if self.out.is_empty() {
            return None;
        }
        self.out.extend_from_slice(self.batch.get(self.done..)?);
        Some(self.out)
    }
}

/// See [`crate::with_events`].
pub fn append_to_batch(batch: &[u8], events: &[Vec<u8>]) -> Option<Vec<u8>> {
    if events.is_empty() {
        return Some(batch.to_vec());
    }
    let batch = if batch.is_empty() {
        &EMPTY_BATCH
    } else {
        batch
    };
    records(batch)?;
    let added: usize = events.iter().map(|e| 4 + e.len()).sum();
    let mut out = Vec::with_capacity(batch.len() + added);
    out.extend_from_slice(batch);
    for event in events {
        out.extend_from_slice(&i32::try_from(event.len()).ok()?.to_le_bytes());
        out.extend_from_slice(event);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skipped(bytes: &[u8]) -> Option<usize> {
        let mut r = Reader(bytes);
        r.skip().map(|()| bytes.len() - r.0.len())
    }

    /// `depth` arrays of one item around a `true`.
    fn nested(depth: usize) -> Vec<u8> {
        let mut out = [ARRAY, 1, 0, 0, 0].repeat(depth);
        out.push(TRUE);
        out
    }

    #[test]
    fn a_frame_is_read_and_written_as_java_lays_it_out() {
        let bytes = [
            1, 0, 43, 0, 168, 0, 0, 0, 7, 0, 0, 0, 2, 0, 0, 0, 0xaa, 0xbb, 0xcc,
        ];
        let frame = Frame::parse(&bytes).unwrap();
        assert_eq!((frame.kind, frame.module, frame.method), (CALL, 43, 168));
        assert_eq!(
            (frame.call_id, frame.args, frame.body),
            (7, &[0xaa, 0xbb][..], &[0xcc][..])
        );
        assert_eq!(frame.encode().unwrap(), bytes);
        assert_eq!(called(&bytes[..HEADER]), Some((43, 168)));
        assert_eq!(called(&[0; HEADER]), None);
        assert_eq!(called(&bytes[..5]), None);
        for cut in 0..18 {
            assert_eq!(Frame::parse(&bytes[..cut]), None, "{cut}");
        }
    }

    #[test]
    fn every_known_value_is_stepped_over_and_an_unknown_one_is_not() {
        let mut all = vec![ARRAY, 10, 0, 0, 0, NULL, FALSE, TRUE];
        all.extend([I32, 1, 0, 0, 0]);
        all.extend([I64, 1, 0, 0, 0, 0, 0, 0, 0]);
        all.extend([F64, 0, 0, 0, 0, 0, 0, 0xf0, 0x3f]);
        all.extend([STRING, 2, 0, 0, 0, b'h', b'i']);
        all.extend([ARRAY, 1, 0, 0, 0, TRUE]);
        all.extend([RECORD, 1, 0, 0, 0, 9, 0, FALSE]);
        all.extend([MAP, 1, 0, 0, 0, 1, 0, 0, 0, b'k', TRUE]);
        assert_eq!(skipped(&all), Some(all.len()));
        for cut in 0..all.len() {
            assert_eq!(skipped(&all[..cut]), None, "{cut}");
        }
        for tag in [9, 11, 12, 255] {
            assert_eq!(skipped(&[tag, 0, 0, 0, 0, 0, 0, 0, 0]), None, "{tag}");
        }
    }

    #[test]
    fn lengths_and_nesting_are_limited() {
        for tag in [STRING, ARRAY, RECORD, MAP] {
            assert_eq!(skipped(&[tag, 0xff, 0xff, 0xff, 0xff, 1, 1]), None, "{tag}");
        }
        let deepest = nested(MAX_DEPTH as usize);
        assert_eq!(skipped(&deepest), Some(deepest.len()));
        assert_eq!(skipped(&nested(MAX_DEPTH as usize + 1)), None);
        assert_eq!(skipped(&nested(200_000)), None);
    }

    #[test]
    fn a_number_comes_in_any_number_tag() {
        let read = |bytes: &[u8]| Reader(bytes).number_u32();
        let float = |v: f64| [&[F64][..], &v.to_le_bytes()].concat();
        assert_eq!(read(&[I32, 5, 0, 0, 0]), Some(5));
        assert_eq!(read(&[I32, 0xff, 0xff, 0xff, 0xff]), None);
        assert_eq!(
            read(&[I64, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]),
            Some(u32::MAX)
        );
        assert_eq!(read(&[I64, 0, 0, 0, 0, 1, 0, 0, 0]), None);
        assert_eq!(read(&float(12.0)), Some(12));
        for bad in [0.5, -1.0, f64::NAN, f64::INFINITY, 4294967296.0] {
            assert_eq!(read(&float(bad)), None, "{bad}");
        }
        assert_eq!(read(&[TRUE]), None);
    }

    #[test]
    fn events_go_behind_the_records_of_a_batch() {
        let head = [4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let batch = [&head[..], &[2, 0, 0, 0, 8, 9]].concat();
        let events = [vec![1, 2, 3], vec![]];
        let added = [3, 0, 0, 0, 1, 2, 3, 0, 0, 0, 0];
        assert_eq!(
            append_to_batch(&batch, &events).unwrap(),
            [&batch[..], &added].concat()
        );
        assert_eq!(
            append_to_batch(&[], &events).unwrap(),
            [&head[..], &added].concat()
        );
        assert_eq!(append_to_batch(&batch, &[]).unwrap(), batch);
        for cut in 1..batch.len() {
            // Cut behind the header it is a batch without records.
            assert_eq!(
                append_to_batch(&batch[..cut], &events).is_some(),
                cut == HEADER
            );
        }
        let mut call = batch.clone();
        call[0] = CALL;
        assert_eq!(append_to_batch(&call, &events), None);
        let huge = [&head[..], &[0xff, 0xff, 0xff, 0xff, 0]].concat();
        assert_eq!(append_to_batch(&huge, &events), None);
    }

    #[test]
    fn a_batch_is_rewritten_around_what_changed() {
        let batch = append_to_batch(&[], &[vec![1], vec![2, 2], vec![3]]).unwrap();
        let all: Vec<_> = records(&batch).unwrap().collect();
        assert_eq!(all, [&[1][..], &[2, 2], &[3]]);
        assert_eq!(Rewrite::new(&batch).finish(), None);

        let (second, third) = (HEADER + 5, HEADER + 5 + 6);
        let mut new = Rewrite::new(&batch);
        new.put(second, second, &[7]).unwrap();
        new.put(second, third, &[8, 8, 8]).unwrap();
        new.put(third, third, &[]).unwrap();
        let expected = [vec![1], vec![7], vec![8, 8, 8], vec![], vec![3]];
        assert_eq!(
            new.finish().unwrap(),
            append_to_batch(&[], &expected).unwrap()
        );
    }

    #[test]
    fn an_event_is_known_by_its_header() {
        assert_eq!(event(&[3, 0, 0, 0, 0x7a, 1]), Some(378));
        for other in [&[3, 0, 1, 0, 0x7a, 1][..], &[1, 0, 0, 0, 0x7a, 1], &[3, 0]] {
            assert_eq!(event(other), None);
        }
    }
}
