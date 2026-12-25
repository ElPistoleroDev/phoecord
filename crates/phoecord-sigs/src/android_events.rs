//! Phoenix's table of gateway events on Android, arm64 (phase 5): which function handles which
//! event, as `{name pointer, name length, handler}` records one after another.
//!
//! [`crate::registry`] takes a pointer for a handler only when the unwind table lists the function,
//! and Android's lists a few per cent of them. Here the table itself is the proof: the run of
//! records around `MESSAGE_CREATE` has to hold every event of [`NEEDED`], each once.

use crate::{Found, image::Image};

/// The events MessageLogger needs. A table without one of them is not taken.
pub const NEEDED: [&str; 4] = [
    "MESSAGE_CREATE",
    "MESSAGE_UPDATE",
    "MESSAGE_DELETE",
    "MESSAGE_DELETE_BULK",
];

const WORD: usize = 8;
const RECORD: usize = 3 * WORD;
const MAX_NAME: usize = 64;
/// More records than any build has: a longer run is not the table.
const MAX_EVENTS: usize = 1024;

/// One record of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub name: String,
    /// Where the record holds the handler's address.
    pub slot: usize,
    pub handler: usize,
}

/// The table's events in its own order; an error unless exactly one table fits.
pub fn events(image: &Image<'_>) -> Found<Vec<Event>> {
    if image.pointer_width != WORD {
        return Err("Android's event table is read on 64-bit builds only".to_owned());
    }
    let mut starts = image
        .find_data(NEEDED[0].as_bytes())
        .into_iter()
        .flat_map(|name| image.pointers_to(name))
        .filter(|&at| record(image, at).is_some_and(|event| event.name == NEEDED[0]))
        .map(|at| first_record(image, at))
        .collect::<Vec<usize>>();
    starts.sort_unstable();
    starts.dedup();
    let mut tables = starts
        .into_iter()
        .map(|start| run(image, start))
        .filter(|table| {
            NEEDED
                .iter()
                .all(|name| table.iter().filter(|event| event.name == *name).count() == 1)
        })
        .collect::<Vec<Vec<Event>>>();
    match (tables.pop(), tables.len()) {
        (Some(table), 0) => Ok(table),
        (None, _) => Err("no table holds the message events".to_owned()),
        (Some(_), more) => Err(format!("{} tables hold the message events", more + 1)),
    }
}

fn first_record(image: &Image<'_>, at: usize) -> usize {
    let mut first = at;
    for _ in 0..MAX_EVENTS {
        match first.checked_sub(RECORD) {
            Some(previous) if record(image, previous).is_some() => first = previous,
            _ => break,
        }
    }
    first
}

fn run(image: &Image<'_>, start: usize) -> Vec<Event> {
    (0..MAX_EVENTS)
        .map_while(|index| record(image, start + index * RECORD))
        .collect()
}

fn record(image: &Image<'_>, at: usize) -> Option<Event> {
    let name = image.read_usize(at)?;
    let len = image.read_usize(at + WORD)?;
    let slot = at + 2 * WORD;
    let handler = image.read_usize(slot)?;
    // An arm64 instruction is 4 bytes, aligned.
    if !(1..=MAX_NAME).contains(&len) || handler % 4 != 0 || !image.is_code(handler) {
        return None;
    }
    let name = image.read(name, len)?;
    let is_event = name
        .iter()
        .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || *byte == b'_');
    is_event.then(|| Event {
        name: String::from_utf8_lossy(name).into_owned(),
        slot,
        handler,
    })
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::{NEEDED, events};
    use crate::image::{DataHits, Format, Image, Segment};

    const CODE: usize = 0x1000;
    const NAMES: usize = 0x1800;
    const DATA: usize = 0x3000;

    /// An image whose data holds `tables`, one word of zeroes after each.
    fn image(tables: &[&[(&str, usize)]]) -> Image<'static> {
        // Android's linker puts strings and code into one executable segment.
        let mut code = vec![0u8; NAMES - CODE];
        let mut data = Vec::new();
        for table in tables {
            for (name, handler) in *table {
                for word in [CODE + code.len(), name.len(), *handler] {
                    data.extend_from_slice(&word.to_le_bytes());
                }
                code.extend_from_slice(name.as_bytes());
            }
            data.extend_from_slice(&[0; 8]);
        }
        let segment = |addr, bytes, executable| Segment {
            addr,
            bytes: Cow::Owned(bytes),
            executable,
            writable: !executable,
        };
        Image {
            path: String::new(),
            format: Format::Elf,
            build_id: None,
            segments: vec![segment(CODE, code, true), segment(DATA, data, false)],
            eh_frame_hdr: None,
            arm_exidx: None,
            pdata: None,
            pointer_width: 8,
            function_starts: None,
            data_hits: DataHits::default(),
        }
    }

    const TABLE: [(&str, usize); 5] = [
        ("READY", 0x1000),
        ("MESSAGE_CREATE", 0x1010),
        ("MESSAGE_DELETE", 0x1020),
        ("MESSAGE_DELETE_BULK", 0x1020),
        ("MESSAGE_UPDATE", 0x1030),
    ];

    #[test]
    fn the_whole_table_is_read_without_an_unwind_table() {
        let found = events(&image(&[&TABLE])).unwrap();
        let read = found
            .iter()
            .map(|event| (event.name.as_str(), event.handler))
            .collect::<Vec<_>>();
        assert_eq!(read, TABLE);
        assert_eq!(found[0].slot, DATA + 16);
        assert_eq!(found[1].slot, DATA + 40);
    }

    #[test]
    fn a_table_without_a_needed_event_is_a_miss() {
        for missing in NEEDED {
            let table = TABLE
                .into_iter()
                .filter(|(name, _)| *name != missing)
                .collect::<Vec<_>>();
            assert!(events(&image(&[&table])).is_err(), "{missing}");
        }
    }

    #[test]
    fn two_tables_are_a_miss() {
        let err = events(&image(&[&TABLE, &TABLE])).unwrap_err();
        assert!(err.starts_with("2 tables"), "{err}");
    }

    #[test]
    fn a_handler_outside_the_code_or_unaligned_ends_the_table() {
        for bad in [DATA, 0x1022, 0] {
            let mut table = TABLE;
            table[2].1 = bad;
            assert!(events(&image(&[&table])).is_err(), "{bad:#x}");
        }
    }
}
