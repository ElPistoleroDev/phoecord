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
    /// It is held (`later.rs`) and not in this batch any more.
    pub held: bool,
}

/// `None`: the batch goes on as it came. No bytes at all: nothing is left of it.
pub fn on_dispatch(bridge: &Bridge, guest: i64, batch: &[u8]) -> Option<Vec<u8>> {
    let names = &bridge.names;
    // The length of its header and arguments, and the edit.
    let edit_of = |record: &[u8]| {
        let event = wire::event(record)?;
        if event != names.ws && event != names.http {
            return None;
        }
        let frame = Frame::parse(record).filter(|f| f.body.len() <= MAX_BODY)?;
        let edit = if event == names.ws {
            gateway::on_event(bridge, guest, &frame)?
        } else {
            request::on_answer(bridge, guest, record, &frame)?
        };
        Some((HEADER + frame.args.len(), edit))
    };
    let mut new = Rewrite::new(batch);
    let (mut from, mut left) = (HEADER, false);
    for record in wire::records(batch)? {
        let to = from + 4 + record.len();
        let edit = edit_of(record);
        if edit.as_ref().is_some_and(|(_, edit)| edit.held) {
            new.cut(from, to)?;
            from = to;
            continue;
        }
        left = true;
        if let Some((head, edit)) = edit {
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
    let new = new.finish()?;
    Some(if left { new } else { Vec::new() })
}
