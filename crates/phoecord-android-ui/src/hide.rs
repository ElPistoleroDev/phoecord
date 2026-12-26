//! 5.4.3. Leaves views of Discord's out of the drawing: a button beside the message box, a row in
//! Settings. A view is known by the id Discord gives it (`accessibilityId`), a [`Spot`].
//!
//! **How.** The view is made, changed and deleted as Rust says; only the list of children it
//! stands in goes to Java without it. So nothing Rust does to it later can miss, and it takes no
//! room. Java bears views that are on nothing: our own pages are taken off their navigator before
//! they are deleted (5.4.1).
//!
//! **What Rust believes.** It counts the view in its list. Every later change of that list names
//! places in it, so each is written anew with the places Java has ([`translate`]). For that only
//! the places of our views in Rust's list have to be known, not the list.
//!
//! **The same view may become something else** (a button that records with an empty box and sends
//! with a full one): with its new id it comes back at once, at its place.
//!
//! **When in doubt everything is shown**: a batch that cannot be read, or one with operation 12 on
//! what we follow, gets the views back in front of it, and nothing is hidden any more.

use std::collections::{HashMap, HashSet};

use memchr::memmem;

use crate::ops::{self, Edit, Op, Value};
use crate::{LOGOUT, Splice};

/// A view of Discord's that can be left out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// The whole `accessibilityId`.
    pub id: &'static str,
    /// Only where the list of settings is drawn: an id such as "Shop" may stand elsewhere too.
    pub in_settings: bool,
}

/// The numbers of two properties.
#[derive(Clone, Copy)]
struct Names {
    id: u16,
    /// Only a list that draws a part of its rows has it, and counts them.
    first: u16,
}

#[derive(Default)]
pub struct Hidden {
    names: Option<Names>,
    guests: HashMap<i64, Guest>,
    /// One whose handle is not known yet, as in [`crate::Screens`].
    early: Guest,
    said: HashSet<&'static str>,
    log: Vec<String>,
}

#[derive(Default)]
struct Guest {
    /// Views that had the id of a spot when they were made, and the one they have now.
    views: HashMap<i32, Option<Spot>>,
    /// Lists with such a view: where in Rust's list it stands, in order.
    lists: HashMap<i32, Vec<Child>>,
    /// Lists that draw a part of their rows: nothing is left out of them.
    partly: HashSet<i32>,
    /// What Java has is not known: nothing is hidden any more.
    off: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Child {
    at: usize,
    id: i32,
    /// Java's list lacks it.
    gone: bool,
}

impl Hidden {
    /// The app's table of view properties. Without it, or without the two names, nothing is
    /// hidden.
    pub fn set_names(&mut self, table: &[String]) -> Result<(), String> {
        let place = |name: &str| {
            let mut at = (table.iter().enumerate()).filter(|(_, n)| *n == name);
            match (at.next().map(|(i, _)| u16::try_from(i)), at.next()) {
                (Some(Ok(at)), None) => Ok(at),
                _ => Err(format!("not once in the table: {name}")),
            }
        };
        self.names = Some(Names {
            id: place("accessibilityId")?,
            first: place("first")?,
        });
        Ok(())
    }

    /// Lines for the log since the last call.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    /// The guest is destroyed, and its number may be given to another.
    pub fn closed(&mut self, guest: i64) {
        self.guests.remove(&guest);
    }

    /// Java did not get the last batch as [`Hidden::on_ops`] gave it.
    pub fn failed(&mut self, guest: Option<i64>) {
        *self.guest(guest) = Guest {
            off: true,
            ..Guest::default()
        };
        self.log
            .push("hide: Java did not take our drawing, nothing is hidden any more".into());
    }

    fn guest(&mut self, guest: Option<i64>) -> &mut Guest {
        match guest {
            None => &mut self.early,
            Some(id) => (self.guests.entry(id)).or_insert_with(|| std::mem::take(&mut self.early)),
        }
    }

    /// A batch of operations from Rust: the batch to send instead, or `None` to send it as it
    /// came. `wanted` is what the user hides now.
    pub fn on_ops(&mut self, guest: Option<i64>, batch: &[u8], wanted: &[Spot]) -> Option<Vec<u8>> {
        let names = self.names?;
        let g = self.guest(guest);
        if g.off || (wanted.is_empty() && g.lists.is_empty()) {
            return None;
        }
        // Most batches end here, unread.
        let has = |text: &str| memmem::find(batch, text.as_bytes()).is_some();
        let new = wanted.iter().any(|spot| has(spot.id));
        let known = (g.views.keys().chain(g.lists.keys()))
            .any(|id| memmem::find(batch, &id.to_le_bytes()).is_some());
        if !new && !known && !g.differs(wanted) {
            return None;
        }
        // What makes Java's lists the ones Rust believes in.
        let back = g.flipped(&[]);
        let Some(ops) = ops::decode(batch) else {
            if back.is_empty() {
                return None;
            }
            return self.give_up(guest, batch, &back, "a batch cannot be read");
        };
        let mut splice = Splice {
            batch,
            done: 0,
            out: Vec::new(),
        };
        // What the user has switched since the last batch.
        let switched = g.flips(wanted);
        if !switched.is_empty() {
            splice.put(1, 1, &switched);
        }
        let settings = has(LOGOUT);
        let spot = |name: &str| {
            let mut spots = wanted.iter().copied();
            spots.find(|spot| spot.id == name && (settings || !spot.in_settings))
        };
        for (range, op) in &ops {
            match op {
                Op::Create { id, props, .. } => {
                    let name = ops::find(props, names.id).and_then(Value::str);
                    match name.and_then(spot) {
                        Some(spot) => g.views.insert(*id, Some(spot)),
                        None => g.views.remove(id),
                    };
                    if ops::find(props, names.first).is_some() {
                        g.partly.insert(*id);
                    }
                }
                Op::Update { id, props } => {
                    let name = ops::find(props, names.id);
                    if let (Some(name), Some(now)) = (name, g.views.get_mut(id)) {
                        *now = name.str().and_then(spot);
                        let ops = g.flips(wanted);
                        if !ops.is_empty() {
                            splice.put(range.end, range.end, &ops);
                        }
                    }
                }
                Op::Children { id, ids } => {
                    let mut kids = Vec::new();
                    for (at, kid) in ids.iter().enumerate() {
                        kids.extend(g.child(*id, *kid, at, wanted));
                    }
                    if kids.iter().any(|kid| kid.gone) {
                        let left = |kid: &&i32| !kids.iter().any(|k| k.gone && k.id == **kid);
                        let ids = ids.iter().filter(left).copied().collect();
                        splice.put(range.start, range.end, &[Op::Children { id: *id, ids }]);
                    }
                    g.stands(*id, kids);
                }
                Op::ChildEdits { id, edits } => {
                    let old = g.lists.get(id).map_or(&[][..], Vec::as_slice);
                    let child = |kid, at| g.child(*id, kid, at, wanted);
                    let (kids, new) = translate(old, edits, child);
                    if new != *edits {
                        let op = Op::ChildEdits {
                            id: *id,
                            edits: new,
                        };
                        splice.put(range.start, range.end, &[op]);
                    }
                    g.stands(*id, kids);
                }
                // A deleted view may still be counted in a list until Rust changes that too.
                Op::Delete { ids } => {
                    for id in ids {
                        g.views.remove(id);
                        g.lists.remove(id);
                        g.partly.remove(id);
                    }
                }
                // What Java does with it is not known. The whole batch then goes as Rust meant it:
                // it may be about the operations before it.
                Op::Named { id, ids } if g.follows(*id, ids, wanted) => {
                    let why = "operation 12 on a list with a view we hide";
                    return self.give_up(guest, batch, &back, why);
                }
                Op::Named { .. } | Op::Other => {}
            }
        }
        let gone = (g.lists.values().flatten()).filter(|kid| kid.gone);
        let spots: Vec<_> = gone.filter_map(|kid| *g.views.get(&kid.id)?).collect();
        for spot in spots {
            if self.said.insert(spot.id) {
                self.log.push(format!("hide: {} is left out", spot.id));
            }
        }
        splice.finish()
    }

    /// `batch` behind `back`, which puts all views back, and nothing is hidden any more.
    fn give_up(
        &mut self,
        guest: Option<i64>,
        batch: &[u8],
        back: &[Op<'_>],
        why: &str,
    ) -> Option<Vec<u8>> {
        *self.guest(guest) = Guest {
            off: true,
            ..Guest::default()
        };
        self.log
            .push(format!("hide: {why}, nothing is hidden any more"));
        let mut splice = Splice {
            batch,
            done: 0,
            out: Vec::new(),
        };
        if !back.is_empty() {
            // Behind the version byte.
            splice.put(1, 1, back);
        }
        splice.finish()
    }
}

impl Guest {
    /// Whether `list` has one of our views in it, or one of `ids` is a view to be left out.
    fn follows(&self, list: i32, ids: &[i32], wanted: &[Spot]) -> bool {
        let hidden = |id: &i32| {
            let spot = self.views.get(id).copied().flatten();
            let gone = |kid: &Child| kid.gone && kid.id == *id;
            spot.is_some_and(|spot| wanted.contains(&spot))
                || self.lists.values().flatten().any(gone)
        };
        self.lists.contains_key(&list) || ids.iter().any(hidden)
    }

    /// The operations of [`Guest::flips`], with nothing changed here.
    fn flipped(&self, wanted: &[Spot]) -> Vec<Op<'static>> {
        let mut copy = Guest {
            views: self.views.clone(),
            lists: self.lists.clone(),
            partly: self.partly.clone(),
            off: self.off,
        };
        copy.flips(wanted)
    }

    /// Whether the view is to be hidden in `list`; `None` for one that is not there any more.
    fn hides(&self, list: i32, view: i32, wanted: &[Spot]) -> Option<bool> {
        let spot = self.views.get(&view)?;
        let asked = spot.is_some_and(|spot| wanted.contains(&spot));
        Some(asked && !self.partly.contains(&list))
    }

    /// The view as a child that comes into `list`, if it is one of ours.
    fn child(&self, list: i32, view: i32, at: usize, wanted: &[Spot]) -> Option<Child> {
        let gone = self.hides(list, view, wanted)?;
        Some(Child { at, id: view, gone })
    }

    fn stands(&mut self, list: i32, kids: Vec<Child>) {
        if kids.is_empty() {
            self.lists.remove(&list);
        } else {
            self.lists.insert(list, kids);
        }
    }

    /// Whether [`Guest::flips`] has something to do.
    fn differs(&self, wanted: &[Spot]) -> bool {
        self.lists.iter().any(|(list, kids)| {
            let other = |kid: &Child| self.hides(*list, kid.id, wanted) == Some(!kid.gone);
            kids.iter().any(other)
        })
    }

    /// Takes the views out of Java's lists, or puts them back, as `wanted` says.
    fn flips(&mut self, wanted: &[Spot]) -> Vec<Op<'static>> {
        let mut ops = Vec::new();
        let mut lists = std::mem::take(&mut self.lists);
        for (list, kids) in &mut lists {
            let mut before = 0;
            for kid in kids {
                let gone = self.hides(*list, kid.id, wanted).unwrap_or(kid.gone);
                if gone != kid.gone {
                    kid.gone = gone;
                    let edit = Edit {
                        keep: kid.at - before,
                        del: usize::from(gone),
                        ins: if gone { Vec::new() } else { vec![kid.id] },
                    };
                    ops.push(Op::ChildEdits {
                        id: *list,
                        edits: vec![edit],
                    });
                }
                before += usize::from(kid.gone);
            }
        }
        self.lists = lists;
        ops
    }
}

/// Edits of Rust's list as edits of Java's, which lacks those of `old` that are gone, and where
/// our views stand in Rust's list afterwards. `child` says what a view that comes in is to us.
fn translate(
    old: &[Child],
    edits: &[Edit],
    child: impl Fn(i32, usize) -> Option<Child>,
) -> (Vec<Child>, Vec<Edit>) {
    let mut old = old.iter().copied().peekable();
    let mut kids = Vec::new();
    let mut new = Vec::with_capacity(edits.len());
    // How far we are in Rust's list as it was and as it becomes.
    let (mut from, mut to) = (0usize, 0usize);
    for edit in edits {
        let mut out = edit.clone();
        while let Some(kid) = old.next_if(|kid| kid.at < from + edit.keep) {
            out.keep -= usize::from(kid.gone);
            let at = kid.at - from + to;
            kids.push(Child { at, ..kid });
        }
        from += edit.keep;
        to += edit.keep;
        while let Some(kid) = old.next_if(|kid| kid.at < from + edit.del) {
            out.del -= usize::from(kid.gone);
        }
        from += edit.del;
        out.ins.clear();
        for id in &edit.ins {
            let kid = child(*id, to);
            if !kid.is_some_and(|kid| kid.gone) {
                out.ins.push(*id);
            }
            kids.extend(kid);
            to += 1;
        }
        new.push(out);
    }
    // What the edits do not reach stays.
    kids.extend(old.map(|kid| Child {
        at: kid.at - from + to,
        ..kid
    }));
    (kids, new)
}

#[cfg(test)]
#[path = "hide_tests.rs"]
mod tests;
