//! Which pages Phoenix's Rust has on each navigator, followed through the batches it sends.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! An app that runs for long makes many navigators, and those that go away in a batch nobody
//! reads stay here. So there is a limit, and what goes is the one that has not changed for the
//! longest time: a page can only come up on one that changes.

use crate::ops::{Op, edited};

const NAVIGATOR: &str = "navigator";
const MAX: usize = 32;

/// `None`: we have not seen all its pages come.
type Pages = Option<Vec<i32>>;

/// The one that changed last stands last.
#[derive(Clone, Default)]
pub struct Navigators(Vec<(i32, Pages)>);

impl Navigators {
    pub fn ids(&self) -> impl Iterator<Item = i32> {
        self.0.iter().map(|(id, _)| *id)
    }

    pub fn contains(&self, id: i32) -> bool {
        self.ids().any(|known| known == id)
    }

    pub fn pages(&self, id: i32) -> Option<&Vec<i32>> {
        self.0.iter().find(|(known, _)| *known == id)?.1.as_ref()
    }

    /// From now on `id` has these pages, and it is the newest.
    pub fn set(&mut self, id: i32, pages: Pages) {
        self.0.retain(|(known, _)| *known != id);
        self.0.push((id, pages));
        // The lowest number is the app's own navigator, made first and hardly ever changed.
        let lowest = self.ids().min();
        if self.0.len() > MAX
            && let Some(at) = self.0.iter().position(|(id, _)| Some(*id) != lowest)
        {
            self.0.remove(at);
        }
    }

    /// A batch could not be read: only of `but` are the pages still taken as known.
    pub fn forget(&mut self, but: Option<i32>) {
        for (id, pages) in &mut self.0 {
            if Some(*id) != but {
                *pages = None;
            }
        }
    }

    /// One operation of Rust's own.
    pub fn follow(&mut self, op: &Op<'_>) {
        match op {
            Op::Create { id, kind, .. } if *kind == NAVIGATOR => self.set(*id, Some(Vec::new())),
            // The number of one that is gone, used again.
            Op::Create { id, .. } => self.0.retain(|(known, _)| known != id),
            Op::Children { id, ids } if self.contains(*id) => self.set(*id, Some(ids.clone())),
            Op::ChildEdits { id, edits } if self.contains(*id) => {
                let new = self.pages(*id).and_then(|old| edited(old, edits));
                self.set(*id, new);
            }
            Op::Named { id, .. } if self.contains(*id) => self.set(*id, None),
            Op::Delete { ids } => self.0.retain(|(id, _)| !ids.contains(id)),
            _ => {}
        }
    }
}

/// Whether the batch may make a navigator: a search of its bytes, without reading it.
pub fn may_make_one(batch: &[u8]) -> bool {
    memchr::memmem::find(batch, NAVIGATOR.as_bytes()).is_some()
}
