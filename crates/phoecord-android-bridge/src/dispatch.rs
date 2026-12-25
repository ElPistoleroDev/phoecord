//! `nativeDispatch` batches: the events plugins read and change in them.

use crate::wire::{self, Frame, HEADER, Rewrite};
use crate::{Bridge, gateway, request};

/// The biggest body read, as on the desktop: a `READY` is megabytes.
const MAX_BODY: usize = 64 << 20;

/// What becomes of one event.
#[derive(Default)]
pub struct Edit {
    /// Event frames of our own to put in front of it.
    pub before: Vec<Vec<u8>>,
    /// Its new body. The rest of it stays.
    pub body: Option<Vec<u8>>,
    /// Event frames of our own to put behind it.
    pub after: Vec<Vec<u8>>,
}

/// `None`: the batch goes on as it came.
pub fn on_dispatch(bridge: &Bridge, guest: i64, batch: &[u8]) -> Option<Vec<u8>> {
    let names = &bridge.names;
    // The length of its header and arguments, and the edit.
    let edit_of = |record: &[u8]| {
        let read = match wire::event(record)? {
            event if event == names.ws => gateway::on_event,
            event if event == names.http => request::on_answer,
            _ => return None,
        };
        let frame = Frame::parse(record).filter(|f| f.body.len() <= MAX_BODY)?;
        let edit = read(bridge, guest, &frame)?;
        Some((HEADER + frame.args.len(), edit))
    };
    let mut new = Rewrite::new(batch);
    let mut from = HEADER;
    for record in wire::records(batch)? {
        let to = from + 4 + record.len();
        if let Some((head, edit)) = edit_of(record) {
            for event in &edit.before {
                new.put(from, from, event)?;
            }
            if let Some(body) = edit.body {
                new.put(from, to, &[&record[..head], &body].concat())?;
            }
            for event in &edit.after {
                new.put(to, to, event)?;
            }
        }
        from = to;
    }
    new.finish()
}
