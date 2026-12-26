//! FavoriteEmojiFirst: favourite emoji first in the emoji autocomplete (Vencord:
//! FavoriteEmojiFirst).
//!
//! Adapted from Vencord `src/plugins/favEmojiFirst/index.ts` (GPL-3.0-or-later, Copyright (c)
//! 2023 Vendicated and contributors; authors Aria, Ven). Vencord sorts the results of the `:`
//! autocomplete in the client's code, the user's favourite emoji before the rest.
//!
//! On Windows the loader sorts Phoenix's autocomplete the same way (`hooks::no_server_emojis`),
//! with the favourites this plugin read ([`shared_favorites`]). Everywhere the plugin also works on
//! the data the client ranks by (P.11). The emoji the user marked as favourite and how often each emoji is used
//! come from the account's frecency settings (`FrecencyUserSettings`, settings-proto type 2:
//! `favorite_emojis` field 5, `emoji_frecency` field 6, a map of `FrecencyItem`s with `frecency`
//! field 3 and `score` field 4; field numbers as published in dolfies/discord-protos, MIT). In
//! the settings the client is given ([`raise`]: the `/users/@me/settings-proto/2` answers and
//! `USER_SETTINGS_PROTO_UPDATE` of type 2), each favourite gets a `frecency` and `score` above
//! every other emoji's, the first favourite highest, so the client ranks them first. When the
//! client saves its frecency (`PATCH /users/@me/settings-proto/2`), each value the plugin set is
//! put back to what the account had ([`lower`]) and an entry the plugin added with no use of its
//! own is dropped, so the account, which other clients read, keeps its own scores; a use the
//! user made in between is kept.
//!
//! Unlike Vencord's, the order also shows in the emoji picker's "Frequently Used" row, which is
//! drawn from the same scores. Whether Phoenix ranks the autocomplete by these scores and
//! fetches type 2 from the API (rather than only from its own cache) is the live check of 2.5.1.
//! Settings that do not parse are left as they are. No settings, as Vencord's.
//!
//! **On an iPhone** the old client throws the saved `frecency` and `score` away and works them out
//! again: ten recent uses (`recent_uses`, field 2) count, each by its age, and an emoji without
//! one is dropped. So there each favourite also gets [`MARKS`] recent uses at [`MARK`], in front
//! of its own ([`mark`]): the highest score there is. The autocomplete multiplies it with how well
//! the name fits, so an exact name used a lot can still come first. When the client saves, the
//! marks are taken out, whether this plugin remembers them or not, and `frecency` and `score` are
//! worked out from the account's own uses as the client does it ([`unmark`]).
//!
//! That is so only while PhoeCord runs: stopped while the client still has the marks in memory, the
//! client's next save brings them into the account, where they never get old and keep those emoji
//! on top for every client. So marks that come in from the account are taken out first, on every
//! system, and out of every save: the next save through PhoeCord cleans the account.

use crate::iphone::Iphone;
use crate::state::dispatch_data_mut;
use crate::volume_booster::{base64, proto};
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Val, Verdict};
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

pub const PLUGIN_ID: &str = "favorite_emoji_first";
const ROUTE: &str = "/users/@me/settings-proto/2";
/// `FrecencyUserSettings.favorite_emojis`, `FavoriteEmojis.emojis`.
const FAVORITE_EMOJIS: u64 = 5;
const EMOJIS: u64 = 1;
/// `FrecencyUserSettings.emoji_frecency`, its map entries, an entry's key and value.
const EMOJI_FRECENCY: u64 = 6;
/// `FrecencyUserSettings.emoji_reaction_frecency`, a map like it. The plugin raises nothing there,
/// but a data migration of the client copies `emoji_frecency` into it, marks included.
const REACTION_FRECENCY: u64 = 13;
const ENTRY: u64 = 1;
const KEY: u64 = 1;
const VALUE: u64 = 2;
/// `FrecencyItem.frecency` and `.score`, the two values the plugin raises.
const RANKS: [u64; 2] = [3, 4];
/// `FrecencyItem.total_uses` and `.recent_uses` (Unix ms, the oldest first).
const TOTAL_USES: u64 = 1;
const RECENT_USES: u64 = 2;

/// The time of a recent use that is none: in the year 2286. The old client counts a time to come
/// as "just now". It also sorts the times as texts and drops the first ones when there are more
/// than ten: this one, with a digit more, sorts before every real time since 2001, so the marks go
/// and the account's own uses stay.
const MARK: u64 = 10_000_000_000_000;
/// How many recent uses the old client counts.
const MARKS: usize = 10;

/// What the plugin set for one favourite: what the account had (`frecency`, `score`; `None`
/// where the field was left out) and the value it put in both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raised {
    pub key: String,
    pub was: [Option<i32>; 2],
    pub set: i32,
}

/// The favourite emoji of each account whose settings were read, for the loader's sort of the
/// autocomplete.
#[derive(Default)]
pub struct Favorites(Mutex<HashMap<u64, Vec<String>>>);

impl Favorites {
    /// `account`'s favourites in their order (a custom emoji's id, a Unicode one's name); `None`
    /// before its settings were read.
    pub fn of(&self, account: u64) -> Option<Vec<String>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&account)
            .cloned()
    }

    fn put(&self, account: u64, favorites: Vec<String>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(account, favorites);
    }
}

/// The one [`Favorites`] of this process.
pub fn shared_favorites() -> &'static Favorites {
    static SHARED: std::sync::OnceLock<Favorites> = std::sync::OnceLock::new();
    SHARED.get_or_init(Favorites::default)
}

/// What the plugin last saw come in.
#[derive(Default)]
struct Seen {
    favorites: Vec<String>,
    /// The highest `frecency` or `score` of an emoji that is no favourite.
    top: i32,
    raised: Vec<Raised>,
}

/// The favourite emoji of `settings` (`FrecencyUserSettings`), in their order, without repeats;
/// `Some(None)` when it has no `favorite_emojis`, `None` if it does not parse.
pub fn favorites(settings: &[u8]) -> Option<Option<Vec<String>>> {
    let mut out: Option<Vec<String>> = None;
    for f in proto::fields(settings)? {
        if f.number != FAVORITE_EMOJIS || f.wire != proto::LEN {
            continue;
        }
        let list = out.get_or_insert_with(Vec::new);
        for e in proto::fields(f.data)? {
            if e.number == EMOJIS && e.wire == proto::LEN {
                let name = std::str::from_utf8(e.data).ok()?.to_string();
                if !list.contains(&name) {
                    list.push(name);
                }
            }
        }
    }
    Some(out)
}

/// An `int32` read from a varint field.
fn int32(data: &[u8]) -> Option<i32> {
    let mut at = 0;
    // Negative `int32`s are sign-extended to ten bytes; the low 32 bits are the value.
    Some(proto::varint(data, &mut at)? as i64 as i32)
}

/// A `FrecencyItem`'s `frecency` and `score`.
fn ranks(item: &[u8]) -> Option<[Option<i32>; 2]> {
    let mut out = [None, None];
    for f in proto::fields(item)? {
        if let Some(i) = RANKS.iter().position(|&n| n == f.number)
            && f.wire == proto::VARINT
        {
            out[i] = Some(int32(f.data)?);
        }
    }
    Some(out)
}

/// `item` with its `frecency` and `score` set to `values` (left out where `None`), after its
/// other fields.
fn with_ranks(item: &[u8], values: [Option<i32>; 2]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(item.len() + 12);
    for f in proto::fields(item)? {
        if !RANKS.contains(&f.number) {
            out.extend_from_slice(f.raw);
        }
    }
    for (number, value) in RANKS.iter().zip(values) {
        if let Some(v) = value {
            proto::put_varint(&mut out, number << 3);
            proto::put_varint(&mut out, i64::from(v) as u64);
        }
    }
    Some(out)
}

/// An item's recent uses, written packed or one by one.
fn recent_uses(item: &[u8]) -> Option<Vec<u64>> {
    let mut out = Vec::new();
    for f in proto::fields(item)? {
        if f.number == RECENT_USES && matches!(f.wire, proto::LEN | proto::VARINT) {
            let mut at = 0;
            while at < f.data.len() {
                out.push(proto::varint(f.data, &mut at)?);
            }
        }
    }
    Some(out)
}

/// `item` with its recent uses replaced, before its other fields but `total_uses`.
fn with_recent_uses(item: &[u8], uses: &[u64]) -> Option<Vec<u8>> {
    let fields = proto::fields(item)?;
    let mut out = Vec::with_capacity(item.len() + uses.len() * 7);
    for f in fields.iter().filter(|f| f.number == TOTAL_USES) {
        out.extend_from_slice(f.raw);
    }
    if !uses.is_empty() {
        let mut packed = Vec::with_capacity(uses.len() * 7);
        for &use_at in uses {
            proto::put_varint(&mut packed, use_at);
        }
        proto::put_message(&mut out, RECENT_USES, &packed);
    }
    for f in &fields {
        if !matches!(f.number, TOTAL_USES | RECENT_USES) {
            out.extend_from_slice(f.raw);
        }
    }
    Some(out)
}

/// `item` with [`MARKS`] marks in front of its own recent uses.
fn mark(item: &[u8]) -> Option<Vec<u8>> {
    let own = recent_uses(item)?.into_iter().filter(|&at| at != MARK);
    let uses: Vec<u64> = std::iter::repeat_n(MARK, MARKS).chain(own).collect();
    with_recent_uses(item, &uses)
}

/// An item without its marks, and its `frecency` and `score`.
type Unmarked = (Vec<u8>, [Option<i32>; 2]);

/// `item` without its marks, and the `frecency` and `score` its own uses give at `now` (Unix ms),
/// by the old client's rule; `None` in place of the item when it has no mark.
fn unmark(item: &[u8], now: u64) -> Option<Option<Unmarked>> {
    let mut uses = recent_uses(item)?;
    let all = uses.len();
    uses.retain(|&at| at != MARK);
    if uses.len() == all {
        return Some(None);
    }
    let mut total = 0;
    for f in proto::fields(item)? {
        if f.number == TOTAL_USES && f.wire == proto::VARINT {
            total = proto::varint(f.data, &mut 0)?;
        }
    }
    let weight = |&at: &u64| match now.saturating_sub(at) / 86_400_000 {
        0..=3 => 100,
        4..=15 => 70,
        16..=30 => 50,
        31..=45 => 30,
        46..=80 => 10,
        _ => 1u64,
    };
    let score: u64 = uses.iter().take(MARKS).map(weight).sum();
    let ranks = if uses.is_empty() {
        [None, None]
    } else {
        let frecency = total.saturating_mul(score).div_ceil(uses.len() as u64);
        [frecency, score].map(|n| Some(i32::try_from(n).unwrap_or(i32::MAX)))
    };
    Some(Some((with_recent_uses(item, &uses)?, ranks)))
}

/// `settings` with each of `favorites` that has an entry marked ([`mark`]). After [`raise`], which
/// gives an entry to those without one.
pub fn mark_all(settings: &[u8], favorites: &[String]) -> Option<Vec<u8>> {
    proto::map_messages(settings, |n| n == EMOJI_FRECENCY, &mut |_, map| {
        proto::map_messages(map, |n| n == ENTRY, &mut |_, e| {
            let (key, value) = entry_parts(e)?;
            if !favorites.contains(&key) {
                return Some(e.to_vec());
            }
            Some(entry(&key, &mark(&value)?))
        })
    })
}

/// A map entry's key and value.
fn entry_parts(entry: &[u8]) -> Option<(String, Vec<u8>)> {
    let (mut key, mut value) = (None, Vec::new());
    for f in proto::fields(entry)? {
        match (f.number, f.wire) {
            (KEY, proto::LEN) => key = Some(std::str::from_utf8(f.data).ok()?.to_string()),
            (VALUE, proto::LEN) => value = f.data.to_vec(),
            _ => {}
        }
    }
    Some((key?, value))
}

fn entry(key: &str, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    proto::put_message(&mut out, KEY, key.as_bytes());
    proto::put_message(&mut out, VALUE, value);
    out
}

/// The highest `frecency` or `score` among the entries of `frecency` (`EmojiFrecency`) whose key
/// is not in `skip`; 0 when there is none.
fn top_of(frecency: &[u8], skip: &[String]) -> Option<i32> {
    let mut top = 0;
    for f in proto::fields(frecency)? {
        if f.number != ENTRY || f.wire != proto::LEN {
            continue;
        }
        let (key, value) = entry_parts(f.data)?;
        if !skip.contains(&key) {
            top = ranks(&value)?.into_iter().flatten().fold(top, i32::max);
        }
    }
    Some(top)
}

/// `EmojiFrecency` with each of `favorites` ranked at `top` plus its place from the end (the
/// first highest); a favourite with no entry gets one when `add` is true.
fn raise_map(
    frecency: &[u8],
    favorites: &[String],
    top: i32,
    add: bool,
    raised: &mut Vec<Raised>,
) -> Option<Vec<u8>> {
    let target = |i: usize| top.saturating_add((favorites.len() - i) as i32);
    let mut out = Vec::with_capacity(frecency.len() + favorites.len() * 16);
    let mut seen = vec![false; favorites.len()];
    for f in proto::fields(frecency)? {
        let parts = (f.number == ENTRY && f.wire == proto::LEN)
            .then(|| entry_parts(f.data))
            .flatten();
        let Some(i) = parts
            .as_ref()
            .and_then(|(key, _)| favorites.iter().position(|k| k == key))
        else {
            out.extend_from_slice(f.raw);
            continue;
        };
        let (key, value) = parts?;
        seen[i] = true;
        let set = target(i);
        raised.push(Raised {
            key: key.clone(),
            was: ranks(&value)?,
            set,
        });
        proto::put_message(
            &mut out,
            ENTRY,
            &entry(&key, &with_ranks(&value, [Some(set); 2])?),
        );
    }
    if add {
        for (i, key) in favorites.iter().enumerate().filter(|&(i, _)| !seen[i]) {
            let set = target(i);
            raised.push(Raised {
                key: key.clone(),
                was: [None, None],
                set,
            });
            proto::put_message(
                &mut out,
                ENTRY,
                &entry(key, &with_ranks(&[], [Some(set); 2])?),
            );
        }
    }
    Some(out)
}

/// `settings` (`FrecencyUserSettings`) with `favorites` ranked above every other emoji (`top` at
/// least as high as `floor`), and what was raised. A `partial` update (only the fields that
/// changed) gets no entry or `emoji_frecency` it did not have. `None` if it does not parse.
pub fn raise(
    settings: &[u8],
    favorites: &[String],
    floor: i32,
    partial: bool,
) -> Option<(Vec<u8>, i32, Vec<Raised>)> {
    let mut raised = Vec::new();
    if favorites.is_empty() {
        return Some((settings.to_vec(), floor, raised));
    }
    let parts = proto::fields(settings)?;
    let maps: Vec<&[u8]> = parts
        .iter()
        .filter(|f| f.number == EMOJI_FRECENCY && f.wire == proto::LEN)
        .map(|f| f.data)
        .collect();
    let mut top = floor;
    for m in &maps {
        top = top.max(top_of(m, favorites)?);
    }
    let mut out = if maps.is_empty() {
        settings.to_vec()
    } else {
        proto::map_messages(settings, |n| n == EMOJI_FRECENCY, &mut |_, m| {
            raise_map(m, favorites, top, !partial, &mut raised)
        })?
    };
    if maps.is_empty() && !partial {
        let map = raise_map(&[], favorites, top, true, &mut raised)?;
        proto::put_message(&mut out, EMOJI_FRECENCY, &map);
    }
    Some((out, top, raised))
}

/// `settings` with each value the plugin set ([`Raised::set`], still there) put back to what the
/// account had; an entry the plugin added that is left empty is dropped, and so is an
/// `emoji_frecency` left with no entry. The old client's marks go too, known to `raised` or not
/// ([`unmark`], with `now` in Unix ms). `None` if it does not parse.
pub fn lower(settings: &[u8], raised: &[Raised], now: u64) -> Option<Vec<u8>> {
    let lower_map = |m: &[u8], raised: &[Raised]| -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(m.len());
        for f in proto::fields(m)? {
            let parts = (f.number == ENTRY && f.wire == proto::LEN)
                .then(|| entry_parts(f.data))
                .flatten();
            let Some((key, value)) = parts else {
                out.extend_from_slice(f.raw);
                continue;
            };
            let r = raised.iter().find(|r| r.key == key);
            let unmarked = unmark(&value, now)?;
            if r.is_none() && unmarked.is_none() {
                out.extend_from_slice(f.raw);
                continue;
            }
            let was = r.map_or([None, None], |r| r.was);
            let mut values = ranks(&value)?;
            // Without a use of its own there is nothing to work out: what the account had.
            let own = unmarked.as_ref().map(|(_, own)| match own {
                [None, None] => was,
                own => *own,
            });
            for (i, v) in values.iter_mut().enumerate() {
                if r.is_some_and(|r| *v == Some(r.set)) {
                    *v = was[i];
                } else if let Some(own) = own {
                    *v = own[i];
                }
            }
            let value = unmarked.map_or(value, |(value, _)| value);
            let item = with_ranks(&value, values)?;
            if item.is_empty() && was == [None, None] {
                continue;
            }
            proto::put_message(&mut out, ENTRY, &entry(&key, &item));
        }
        Some(out)
    };
    let mut out = Vec::with_capacity(settings.len());
    for f in proto::fields(settings)? {
        let raised = match f.number {
            EMOJI_FRECENCY => raised,
            _ => &[],
        };
        if matches!(f.number, EMOJI_FRECENCY | REACTION_FRECENCY) && f.wire == proto::LEN {
            let new = lower_map(f.data, raised)?;
            if new == f.data {
                out.extend_from_slice(f.raw);
            } else if !new.is_empty() {
                proto::put_message(&mut out, f.number, &new);
            }
        } else {
            out.extend_from_slice(f.raw);
        }
    }
    Some(out)
}

/// Now, in Unix ms.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub struct FavoriteEmojiFirst {
    manifest: Manifest,
    /// By account (0: not known): each saves its own frecency.
    seen: Mutex<HashMap<u64, Seen>>,
    iphone: Iphone,
}

impl FavoriteEmojiFirst {
    pub fn new() -> FavoriteEmojiFirst {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "FavoriteEmojiFirst",
            env!("CARGO_PKG_VERSION"),
            "Favourite emoji first in the emoji autocomplete",
        );
        m.authors = vec!["Aria".into(), "Ven".into()];
        m.vencord = Some("FavoriteEmojiFirst".into());
        FavoriteEmojiFirst {
            manifest: m,
            seen: Mutex::default(),
            iphone: Iphone::default(),
        }
    }

    fn seen(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Seen>> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The base64 settings in `value` given to the client: favourites raised. Whether it changed.
    fn coming_in(&self, host: &mut dyn Host, value: &mut Val, partial: bool) -> bool {
        let Some(came) = value.as_str().and_then(base64::decode) else {
            return false;
        };
        // Marks a save past PhoeCord left in the account: what it has without them counts.
        let Some(settings) = lower(&came, &[], now()) else {
            return false;
        };
        if settings != came {
            host.log("favorite_emoji_first: the account had made-up uses, taken out");
        }
        let Some(listed) = favorites(&settings) else {
            return false;
        };
        let mut all = self.seen();
        let seen = all.entry(host.self_id().unwrap_or(0)).or_default();
        let favs = match listed {
            Some(f) => f,
            // A partial update without the favourites: the last ones still hold.
            None if partial => seen.favorites.clone(),
            None => Vec::new(),
        };
        shared_favorites().put(host.self_id().unwrap_or(0), favs.clone());
        let floor = if partial { seen.top } else { 0 };
        let Some((new, top, raised)) = raise(&settings, &favs, floor, partial) else {
            return false;
        };
        let new = if self.iphone.is() {
            mark_all(&new, &favs).unwrap_or(new)
        } else {
            new
        };
        // Counts only: how a live run tells "no favourites" from "not applied".
        host.log(&format!(
            "favorite_emoji_first: {} favourite(s), {} raised above {top}{}",
            favs.len(),
            raised.len(),
            if partial { " (partial)" } else { "" }
        ));
        if partial {
            seen.raised
                .retain(|r| !raised.iter().any(|n| n.key == r.key));
            seen.raised.extend(raised);
        } else {
            seen.raised = raised;
        }
        seen.favorites = favs;
        seen.top = top;
        drop(all);
        if new == came {
            return false;
        }
        *value = Val::Str(base64::encode(&new));
        true
    }

    /// The base64 settings in `value` the client sends: the account's own values put back.
    fn going_out(&self, host: &dyn Host, value: &mut Val) -> bool {
        let account = host.self_id().unwrap_or(0);
        let raised = match self.seen().get(&account) {
            Some(seen) => seen.raised.clone(),
            None => Vec::new(),
        };
        let Some(settings) = value.as_str().and_then(base64::decode) else {
            return false;
        };
        let Some(new) = lower(&settings, &raised, now()) else {
            return false;
        };
        if new == settings {
            return false;
        }
        *value = Val::Str(base64::encode(&new));
        true
    }
}

fn verdict(changed: bool) -> Verdict {
    if changed {
        Verdict::Changed
    } else {
        Verdict::Pass
    }
}

impl Default for FavoriteEmojiFirst {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for FavoriteEmojiFirst {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        match event {
            EventKind::RestRequest { method, route } => *method == "PATCH" && *route == ROUTE,
            EventKind::RestResponse { method, route } => {
                matches!(*method, "GET" | "PATCH") && *route == ROUTE
            }
            EventKind::Dispatch { name } => *name == "USER_SETTINGS_PROTO_UPDATE",
            event => Iphone::wants(event),
        }
    }

    fn wants_gateway(&self) -> bool {
        true
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        self.iphone.see(&event);
        match event {
            Event::RestRequest {
                method: "PATCH",
                route: ROUTE,
                body: Some(body),
            } => verdict(
                body.get_mut("settings")
                    .is_some_and(|s| self.going_out(&*host, s)),
            ),
            Event::RestResponse {
                method: "GET" | "PATCH",
                route: ROUTE,
                status: 200..=299,
                body,
            } => verdict(
                body.get_mut("settings")
                    .is_some_and(|s| self.coming_in(host, s, false)),
            ),
            Event::Dispatch {
                name: "USER_SETTINGS_PROTO_UPDATE",
                payload,
                ..
            } => {
                let data = dispatch_data_mut(payload);
                let partial = data.get("partial").and_then(Val::as_bool) == Some(true);
                // Type 2 is `FrecencyUserSettings`.
                let settings = data
                    .get_mut("settings")
                    .filter(|s| s.get("type").and_then(Val::as_i64) == Some(2))
                    .and_then(|s| s.get_mut("proto"));
                verdict(settings.is_some_and(|s| self.coming_in(host, s, partial)))
            }
            _ => Verdict::Pass,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `FrecencyItem`: `total_uses`, then `frecency` and `score` when given.
    fn item(uses: u8, ranks: [Option<i32>; 2]) -> Vec<u8> {
        let mut out = vec![0x08, uses];
        out = with_ranks(&out, ranks).unwrap();
        out
    }

    /// `FrecencyUserSettings`: versions, then the favourites (if any), then the emoji frecency
    /// (if any).
    fn settings(favs: Option<&[&str]>, map: Option<&[(&str, Vec<u8>)]>) -> Vec<u8> {
        let mut out = Vec::new();
        proto::put_message(&mut out, 1, &[0x08, 0x01]);
        if let Some(favs) = favs {
            let mut f = Vec::new();
            for e in favs {
                proto::put_message(&mut f, EMOJIS, e.as_bytes());
            }
            proto::put_message(&mut out, FAVORITE_EMOJIS, &f);
        }
        if let Some(map) = map {
            let mut m = Vec::new();
            for (k, v) in map {
                proto::put_message(&mut m, ENTRY, &entry(k, v));
            }
            proto::put_message(&mut out, EMOJI_FRECENCY, &m);
        }
        out
    }

    const NOW: u64 = 1_798_390_000_000;
    const DAY: u64 = 86_400_000;

    /// An item as the old client leaves it: what it counted, and what it made of that.
    fn used(total: u8, uses: &[u64], ranks: [Option<i32>; 2]) -> Vec<u8> {
        let item = with_recent_uses(&[0x08, total], uses).unwrap();
        with_ranks(&item, ranks).unwrap()
    }

    #[test]
    fn on_an_iphone_favourites_get_ten_recent_uses_and_the_account_none_of_them() {
        let old = NOW - 20 * DAY;
        let account = settings(
            Some(&["cat2", "fire"]),
            Some(&[
                ("joy", used(9, &[old], [Some(450), Some(50)])),
                ("fire", used(2, &[old, old + 1], [Some(100), Some(100)])),
            ]),
        );
        let favs = names(&["cat2", "fire"]);
        let (new, _, raised) = raise(&account, &favs, 0, false).unwrap();
        let shown = mark_all(&new, &favs).unwrap();
        let uses = |settings: &[u8], key: &str| {
            let fields = proto::fields(settings).unwrap();
            let map = fields.iter().find(|f| f.number == EMOJI_FRECENCY).unwrap();
            let entries = proto::fields(map.data).unwrap();
            let mut parts = entries.iter().map(|e| entry_parts(e.data).unwrap());
            recent_uses(&parts.find(|(k, _)| k == key).unwrap().1).unwrap()
        };
        assert_eq!(uses(&shown, "cat2"), [MARK; 10]);
        assert_eq!(uses(&shown, "fire")[..10], [MARK; 10]);
        assert_eq!(uses(&shown, "fire")[10..], [old, old + 1]);
        assert_eq!(uses(&shown, "joy"), [old]);
        assert_eq!(mark_all(&shown, &favs).unwrap(), shown, "marked once");
        // Saved as it came: the account's own settings, byte for byte.
        assert_eq!(lower(&shown, &raised, NOW).unwrap(), account);

        // The client worked its own numbers out, and "fire" was used once more: the marks in
        // front were dropped until ten uses were left.
        let mut fire = vec![MARK; 7];
        fire.extend([old, old + 1, NOW]);
        let saved = settings(
            Some(&["cat2", "fire"]),
            Some(&[
                ("joy", used(9, &[old], [Some(450), Some(50)])),
                ("fire", used(3, &fire, [Some(270), Some(900)])),
                (
                    "cat2",
                    with_recent_uses(&with_ranks(&[], [None, Some(1000)]).unwrap(), &[MARK; 10])
                        .unwrap(),
                ),
            ]),
        );
        let kept = settings(
            Some(&["cat2", "fire"]),
            Some(&[
                ("joy", used(9, &[old], [Some(450), Some(50)])),
                // 50 + 50 + 100 over three uses.
                (
                    "fire",
                    used(3, &[old, old + 1, NOW], [Some(200), Some(200)]),
                ),
            ]),
        );
        assert_eq!(lower(&saved, &raised, NOW).unwrap(), kept);
        // A PhoeCord that started anew remembers nothing and still sends no mark.
        assert_eq!(lower(&saved, &[], NOW).unwrap(), kept);
    }

    #[test]
    fn the_mark_goes_before_real_uses_when_the_client_sorts_them_as_texts() {
        let mut uses = [NOW.to_string(), MARK.to_string(), "1000000000001".into()];
        uses.sort();
        assert_eq!(uses[0], MARK.to_string());
    }

    #[test]
    fn marks_left_in_the_account_are_taken_out_on_every_system() {
        let old = now() - 200 * DAY;
        let marked = |own: &[u64]| [&[MARK; 10][..], own].concat();
        let reactions = |list: &[(&str, Vec<u8>)]| {
            let map: Vec<u8> = list.iter().fold(Vec::new(), |mut m, (key, item)| {
                proto::put_message(&mut m, ENTRY, &entry(key, item));
                m
            });
            let mut out = Vec::new();
            proto::put_message(&mut out, REACTION_FRECENCY, &map);
            out
        };
        // Saved past PhoeCord: "cat2" was never used, "fire" once and "joy" is no favourite now.
        let left = [
            settings(
                Some(&["cat2", "fire"]),
                Some(&[
                    (
                        "cat2",
                        used(1, &marked(&[]), [Some(100), Some(1000)])[2..].to_vec(),
                    ),
                    ("fire", used(1, &marked(&[old]), [Some(91), Some(1000)])),
                    (
                        "joy",
                        used(2, &marked(&[old, old]), [Some(182), Some(1000)]),
                    ),
                    ("sob", used(1, &[old], [Some(1), Some(1)])),
                ]),
            ),
            reactions(&[("fire", used(1, &marked(&[old]), [Some(91), Some(1000)]))]),
        ]
        .concat();
        let clean = [
            settings(
                Some(&["cat2", "fire"]),
                Some(&[
                    ("fire", used(1, &[old], [Some(1), Some(1)])),
                    ("joy", used(2, &[old, old], [Some(2), Some(2)])),
                    ("sob", used(1, &[old], [Some(1), Some(1)])),
                ]),
            ),
            reactions(&[("fire", used(1, &[old], [Some(1), Some(1)]))]),
        ]
        .concat();
        let favs = names(&["cat2", "fire"]);
        for os in crate::iphone::OTHERS.into_iter().chain(["iOS"]) {
            let p = FavoriteEmojiFirst::new();
            crate::iphone::identify(&p, os);
            let mut h = crate::testutil::Rec::default();
            let mut patch = |settings: &[u8]| {
                let mut body = Val::map();
                body.set("settings", Val::Str(base64::encode(settings)));
                p.on_event(
                    &mut h,
                    Event::RestRequest {
                        method: "PATCH",
                        route: ROUTE,
                        body: Some(&mut body),
                    },
                );
                base64::decode(body.str_at(&["settings"]).unwrap()).unwrap()
            };
            // Before anything came in, as when PhoeCord started after the client.
            assert_eq!(patch(&left), clean, "{os}");
            assert_eq!(patch(&clean), clean, "{os}");
            let mut answer = Val::map();
            answer.set("settings", Val::Str(base64::encode(&left)));
            p.on_event(
                &mut h,
                Event::RestResponse {
                    method: "GET",
                    route: ROUTE,
                    status: 200,
                    body: &mut answer,
                },
            );
            let shown = base64::decode(answer.str_at(&["settings"]).unwrap()).unwrap();
            let raised = raise(&clean, &favs, 0, false).unwrap().0;
            let expected = match os {
                "iOS" => mark_all(&raised, &favs).unwrap(),
                _ => raised,
            };
            assert_eq!(shown, expected, "{os}");
            // The save that follows cleans the account.
            let mut body = Val::map();
            body.set("settings", Val::Str(base64::encode(&shown)));
            p.on_event(
                &mut h,
                Event::RestRequest {
                    method: "PATCH",
                    route: ROUTE,
                    body: Some(&mut body),
                },
            );
            let saved = base64::decode(body.str_at(&["settings"]).unwrap()).unwrap();
            assert_eq!(saved, clean, "{os}");
        }
    }

    #[test]
    fn marks_are_for_an_iphone_only() {
        let p = FavoriteEmojiFirst::new();
        let mut h = crate::testutil::Rec::default();
        let account = settings(Some(&["fire"]), None);
        let mut shown = |os: &str| {
            crate::iphone::identify(&p, os);
            let mut answer = Val::map();
            answer.set("settings", Val::Str(base64::encode(&account)));
            p.on_event(
                &mut h,
                Event::RestResponse {
                    method: "GET",
                    route: ROUTE,
                    status: 200,
                    body: &mut answer,
                },
            );
            base64::decode(answer.str_at(&["settings"]).unwrap()).unwrap()
        };
        let plain = raise(&account, &names(&["fire"]), 0, false).unwrap().0;
        let marked = mark_all(&plain, &names(&["fire"])).unwrap();
        assert_ne!(marked, plain);
        for os in crate::iphone::OTHERS {
            assert_eq!(shown("iOS"), marked);
            // As before there was anything for an iPhone, byte for byte.
            assert_eq!(shown(os), plain, "{os}");
        }
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn favourites_are_ranked_first_and_the_account_gets_its_scores_back() {
        let account = settings(
            Some(&["fire", "1234"]),
            Some(&[
                ("joy", item(9, [Some(40), Some(50)])),
                ("fire", item(3, [Some(10), Some(10)])),
                ("sob", item(2, [Some(-5), None])),
            ]),
        );
        let favs = favorites(&account).unwrap().unwrap();
        assert_eq!(favs, names(&["fire", "1234"]));
        let (shown, top, raised) = raise(&account, &favs, 0, false).unwrap();
        assert_eq!(top, 50);
        assert_eq!(
            shown,
            settings(
                Some(&["fire", "1234"]),
                Some(&[
                    ("joy", item(9, [Some(40), Some(50)])),
                    ("fire", item(3, [Some(52), Some(52)])),
                    ("sob", item(2, [Some(-5), None])),
                    ("1234", with_ranks(&[], [Some(51); 2]).unwrap()),
                ]),
            )
        );
        // Saved unchanged: the account's own settings, byte for byte.
        assert_eq!(lower(&shown, &raised, NOW).unwrap(), account);
        // The user used "1234" once in between: the use is kept, the plugin's ranks are not.
        let used = settings(
            Some(&["fire", "1234"]),
            Some(&[
                ("joy", item(9, [Some(40), Some(50)])),
                ("fire", item(3, [Some(52), Some(52)])),
                ("1234", item(1, [Some(30), Some(51)])),
            ]),
        );
        assert_eq!(
            lower(&used, &raised, NOW).unwrap(),
            settings(
                Some(&["fire", "1234"]),
                Some(&[
                    ("joy", item(9, [Some(40), Some(50)])),
                    ("fire", item(3, [Some(10), Some(10)])),
                    ("1234", item(1, [Some(30), None])),
                ]),
            )
        );
    }

    #[test]
    fn settings_without_a_frecency_map_get_one_unless_the_update_is_partial() {
        let account = settings(Some(&["fire"]), None);
        let favs = names(&["fire"]);
        let (shown, _, raised) = raise(&account, &favs, 0, false).unwrap();
        assert_eq!(
            shown,
            settings(
                Some(&["fire"]),
                Some(&[("fire", with_ranks(&[], [Some(1); 2]).unwrap())])
            )
        );
        assert_eq!(lower(&shown, &raised, NOW).unwrap(), account);
        // A partial update adds nothing it did not carry; the last top still holds.
        let (same, _, none) = raise(&account, &favs, 70, true).unwrap();
        assert_eq!((same, none), (account.clone(), vec![]));
        let part = settings(None, Some(&[("fire", item(4, [Some(1), Some(1)]))]));
        let (new, top, _) = raise(&part, &favs, 70, true).unwrap();
        assert_eq!(top, 70);
        assert_eq!(
            new,
            settings(None, Some(&[("fire", item(4, [Some(71), Some(71)]))]))
        );
        // No favourites, or settings that do not parse: left as they are.
        let plain = settings(None, Some(&[("joy", item(1, [Some(3), None]))]));
        assert_eq!(favorites(&plain), Some(None));
        assert_eq!(raise(&plain, &[], 0, false).unwrap().0, plain);
        assert_eq!(favorites(&[0xff]), None);
    }

    #[test]
    fn the_settings_answer_and_the_patch_are_rewritten() {
        let p = FavoriteEmojiFirst::new();
        let account = settings(
            Some(&["fire"]),
            Some(&[
                ("joy", item(9, [Some(40), Some(50)])),
                ("fire", item(3, [Some(10), Some(10)])),
            ]),
        );
        let mut h = crate::testutil::Rec::default();
        let patch = |p: &FavoriteEmojiFirst, h: &mut crate::testutil::Rec, body: &mut Val| {
            p.on_event(
                h,
                Event::RestRequest {
                    method: "PATCH",
                    route: ROUTE,
                    body: Some(body),
                },
            )
        };
        // Nothing seen yet: the client's PATCH is sent as it is.
        let mut body = Val::map();
        body.set("settings", Val::Str(base64::encode(&account)));
        assert!(p.wants(&EventKind::RestRequest {
            method: "PATCH",
            route: ROUTE
        }));
        assert_eq!(patch(&p, &mut h, &mut body), Verdict::Pass);
        // The GET answer: "fire" raised above "joy".
        let mut answer = Val::map();
        answer.set("settings", Val::Str(base64::encode(&account)));
        assert!(p.wants(&EventKind::RestResponse {
            method: "GET",
            route: ROUTE
        }));
        let v = p.on_event(
            &mut h,
            Event::RestResponse {
                method: "GET",
                route: ROUTE,
                status: 200,
                body: &mut answer,
            },
        );
        assert_eq!(v, Verdict::Changed);
        let shown = settings(
            Some(&["fire"]),
            Some(&[
                ("joy", item(9, [Some(40), Some(50)])),
                ("fire", item(3, [Some(51), Some(51)])),
            ]),
        );
        assert_eq!(
            answer.str_at(&["settings"]),
            Some(base64::encode(&shown).as_str())
        );
        // The client saves what it was shown: the account's values go back.
        body.set("settings", Val::Str(base64::encode(&shown)));
        assert_eq!(patch(&p, &mut h, &mut body), Verdict::Changed);
        assert_eq!(
            body.str_at(&["settings"]),
            Some(base64::encode(&account).as_str())
        );
        // The other account's favourites do not touch what this one saves.
        h.self_id = Some(0x5eed_0002);
        let other = settings(
            Some(&["fire"]),
            Some(&[
                ("joy", item(1, [Some(50), Some(50)])),
                ("fire", item(1, [Some(2), Some(2)])),
            ]),
        );
        answer.set("settings", Val::Str(base64::encode(&other)));
        p.on_event(
            &mut h,
            Event::RestResponse {
                method: "GET",
                route: ROUTE,
                status: 200,
                body: &mut answer,
            },
        );
        h.self_id = None;
        // The loader is told each account's own.
        assert_eq!(
            shared_favorites().of(0x5eed_0002),
            Some(vec!["fire".to_string()])
        );
        assert_eq!(shared_favorites().of(0x5eed_0003), None);
        body.set("settings", Val::Str(base64::encode(&shown)));
        assert_eq!(patch(&p, &mut h, &mut body), Verdict::Changed);
        assert_eq!(
            body.str_at(&["settings"]),
            Some(base64::encode(&account).as_str())
        );
        // A type 1 update is another plugin's business, not this one's.
        let mut update = Val::map();
        let mut d = Val::map();
        let mut s = Val::map();
        s.set("type", Val::from_json(serde_json::json!(1)));
        s.set("proto", Val::Str(base64::encode(&account)));
        d.set("settings", s);
        update.set("d", d);
        let v = p.on_event(
            &mut h,
            Event::Dispatch {
                name: "USER_SETTINGS_PROTO_UPDATE",
                payload: &mut update,
                extra: &mut Vec::new(),
            },
        );
        assert_eq!(v, Verdict::Pass);
    }
}
