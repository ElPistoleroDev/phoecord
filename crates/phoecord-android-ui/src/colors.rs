//! 5.4.3: Discord's greys in other colours: ClientTheme, or the palette of one of our themes.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! A colour is a whole number on a view, `0xAARRGGBB`. In every batch Rust sends, the red, green
//! and blue of the numbers in [`GREYS`] are written over in their place, and nothing else: the
//! batch keeps its length, the number its kind and the colour its opacity.
//!
//! **Which colours.** Only those of [`GREYS`], and only in the properties that hold colours. All
//! of them belong to Discord's theme "Dark" and to no other place of its light theme, so that one
//! stays as it is without our knowing which theme is on. What is left out, and why:
//! `docs/phase-5/ai/android-colors.md`.
//!
//! **What cannot be read.** Operations are read one by one. From the first that cannot be read
//! the batch goes on as it came.
//!
//! **Our own page** takes its colours from Discord's batches before they are changed, and passes
//! here like Discord's drawing. When the colour is changed on it, its views that are there
//! already get the new one ([`Colors::on_page`]). Discord's own do not: whether Java still has a
//! view we once saw is not known, so they change when Discord draws them anew.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::ops::{self, Found, Op, Value};
use crate::themes::THEMES;
use crate::{FIRST_ID, menu};

/// The views of our page. Those in the menu of a message are not remembered: a menu that is open
/// does not outlive a change of the paint, and one that went unseen must not be drawn on.
const OURS: std::ops::Range<i32> = FIRST_ID..menu::FIRST_ID;

/// Where a colour may stand.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    /// In what is behind something, or around it.
    Surface,
    /// Behind the phone's own buttons, at the lower edge of the screen.
    Bar,
    /// In texts and signs.
    Sign,
    /// In the marks at the ends of a selection.
    Handle,
}

/// The properties that were seen to hold a colour as a number (359024).
const PLACES: [(&str, Place); 9] = [
    ("background", Place::Surface),
    ("activeBackground", Place::Surface),
    ("borderColor", Place::Surface),
    ("scrimColor", Place::Surface),
    ("navScrimColor", Place::Bar),
    ("color", Place::Sign),
    ("tint", Place::Sign),
    ("placeholderColor", Place::Sign),
    ("handleColor", Place::Handle),
];

/// How many of [`GREYS`] are surfaces. They come first.
const SURFACES: usize = 4;

/// The greys that are changed, without their opacity. Seen on Discord's screens (359024): all but
/// `#202024`. That one, and what each of them is for, is read out of the app's own colour tables
/// (359204, 361204).
///
/// The surfaces are in no other theme of Discord's, so they are changed in every property; the
/// lightest text of "Dark" is the page of the light theme, so a text is changed only in a
/// [`Place::Sign`] and a [`Place::Handle`].
pub(crate) const GREYS: [u32; 6] = [
    0x12_1214, // background-base-lowest: Settings, the server list
    0x1a_1a1e, // background-base-lower: the chat
    0x20_2024, // background-base-low
    0x24_2429, // background-surface-high: cards, sheets, the message box
    0xfb_fbfb, // text-strong
    0xab_acb2, // text-subtle
];
/// The one ClientTheme's colour takes the place of; the others keep their distance from it.
const BASE: u32 = GREYS[CHAT];
const LOWEST: usize = 0;
const CHAT: usize = 1;
const SUBTLE: usize = 5;

/// The bar at the lower edge, under the message box: seen as a blackish edge above a painted
/// chat. In no table of the light theme (359204, 361204). It becomes what the chat becomes.
const BAR: u32 = 0x0f_1014;
/// The hint in the message box, times, muted names: seen. In no table of the light theme either
/// (its neighbour `#97979f` is). It becomes what the quieter texts become.
const MUTED: u32 = 0x96_979e;

/// The least contrast between the quieter texts and the two surfaces they stand on: WCAG's for
/// texts of a usual size.
const READABLE: f32 = 4.5;

/// The other greys of the app's dark tables: what the log may name when it is left as it is.
/// [`BAR`] and [`MUTED`] are left everywhere but in their one kind of place.
const LEFT: [u32; 24] = [
    0x00_0000, 0x0f_1014, 0x18_191f, 0x1e_1f22, 0x21_2125, 0x21_2229, 0x23_2428, 0x26_272f,
    0x28_282d, 0x2c_2d32, 0x2c_2d35, 0x2f_3035, 0x31_323b, 0x38_3a43, 0x43_434c, 0x46_474f,
    0x81_828a, 0x96_979e, 0x97_979f, 0x9d_9ea5, 0xc2_c2c7, 0xe4_e4e6, 0xef_eff1, 0xff_ffff,
];

/// What takes the place of each of [`GREYS`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint([u32; GREYS.len()]);

impl Paint {
    /// ClientTheme's `color` as it is set: six hex digits, or the id of one of [`Paint::themes`].
    pub fn parse(text: &str) -> Option<Paint> {
        let text = text.trim();
        let theme = THEMES.iter().find(|theme| theme.id == text);
        if let Some(theme) = theme {
            return Some(Paint(theme.colors));
        }
        let hex = text.strip_prefix('#').unwrap_or(text);
        let hex = Some(hex).filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
        Some(Paint::tint(u32::from_str_radix(hex, 16).ok()?))
    }

    /// Our themes there is a palette of, by id and name.
    pub fn themes() -> impl Iterator<Item = (&'static str, &'static str)> {
        THEMES.iter().map(|theme| (theme.id, theme.name))
    }

    /// The desktop's rule (`phoecord-loader`, `theme/tint.rs`, after Vencord's ClientTheme):
    /// `color` takes the place of the chat's background, and every grey its hue and saturation,
    /// with its own distance in lightness from that background.
    fn tint(color: u32) -> Paint {
        let (hue, saturation, light) = to_hsl(color);
        let (_, _, base) = to_hsl(BASE);
        let mut colors = GREYS.map(|grey| {
            let (_, _, own) = to_hsl(grey);
            let light = (light + (own - base)).clamp(0.0, 1.0);
            from_hsl(hue, saturation, light)
        });
        colors[SUBTLE] = readable(colors);
        Paint(colors)
    }
}

/// The quieter text of `colors`, lightened as little as gives it [`READABLE`] on the chat and on
/// the lowest page, with its hue and saturation; white where nothing lighter is left.
pub(crate) fn readable(colors: [u32; GREYS.len()]) -> u32 {
    let enough = |text: u32| {
        let on = |surface: usize| contrast(text, colors[surface]) >= READABLE;
        on(LOWEST) && on(CHAT)
    };
    let own = colors[SUBTLE];
    if enough(own) {
        return own;
    }
    let (hue, saturation, light) = to_hsl(own);
    // Steps finer than one of a channel's.
    (1..=512)
        .map(|step| from_hsl(hue, saturation, (light + step as f32 / 512.0).min(1.0)))
        .find(|text| enough(*text))
        .unwrap_or(0xff_ffff)
}

/// WCAG's contrast of two colours, 1 to 21.
fn contrast(a: u32, b: u32) -> f32 {
    let light = |rgb: u32| {
        let [_, r, g, b] = rgb.to_be_bytes().map(|v| {
            let v = f32::from(v) / 255.0;
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

/// `0xRRGGBB` as hue, saturation and lightness, each up to 1, as the desktop's `parse.rs` does.
fn to_hsl(rgb: u32) -> (f32, f32, f32) {
    let [_, r, g, b] = rgb.to_be_bytes().map(|v| f32::from(v) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let light = (max + min) / 2.0;
    if max == min {
        return (0.0, 0.0, light);
    }
    let spread = max - min;
    let saturation = if light > 0.5 {
        spread / (2.0 - max - min)
    } else {
        spread / (max + min)
    };
    let hue = if max == r {
        (g - b) / spread + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / spread + 2.0
    } else {
        (r - g) / spread + 4.0
    };
    (hue / 6.0, saturation, light)
}

pub(crate) fn from_hsl(hue: f32, saturation: f32, light: f32) -> u32 {
    let q = if light < 0.5 {
        light * (1.0 + saturation)
    } else {
        light + saturation - light * saturation
    };
    let p = 2.0 * light - q;
    let channel = |turn: f32| {
        let t = (hue + turn).rem_euclid(1.0);
        let value = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 1.0 / 2.0 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (value.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    u32::from_be_bytes([0, channel(1.0 / 3.0), channel(0.0), channel(-1.0 / 3.0)])
}

/// A colour on a view of ours that is there.
#[derive(Clone, Copy)]
struct Shown {
    /// As Discord's theme has it, with its opacity.
    own: u32,
    /// As Java has it.
    now: u32,
}

/// By view, then by property.
type Page = BTreeMap<i32, Vec<(u16, Shown)>>;

#[derive(Default)]
pub struct Colors {
    places: HashMap<u16, (&'static str, Place)>,
    paint: Option<Paint>,
    /// What is on our own pages, by guest; of one whose number is not known there are none.
    pages: HashMap<i64, Page>,
    /// Left as they are, each once, for the log.
    left: Option<HashSet<(u16, u32)>>,
    log: Vec<String>,
}

impl Colors {
    /// The app's table, as for [`crate::Screens::set_names`]. The names it lacks: these colours
    /// stay as they are.
    pub fn set_names(&mut self, table: &[String]) -> Vec<&'static str> {
        let mut missing = Vec::new();
        self.places.clear();
        for place in PLACES {
            let mut at = table
                .iter()
                .enumerate()
                .filter(|(_, name)| *name == place.0);
            match (at.next().map(|(i, _)| u16::try_from(i)), at.next()) {
                (Some(Ok(number)), None) => drop(self.places.insert(number, place)),
                _ => missing.push(place.0),
            }
        }
        missing
    }

    /// From now on this is what is drawn; `None`: Discord's own colours.
    pub fn set_paint(&mut self, paint: Option<Paint>) {
        self.paint = paint;
    }

    /// Writes down which greys are left as they are, for [`Colors::take_log`].
    pub fn tell_left(&mut self) {
        self.left.get_or_insert_default();
    }

    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    /// The guest is destroyed, or what of our page is on its screen is not known.
    pub fn forget(&mut self, guest: i64) {
        self.pages.remove(&guest);
    }

    /// What `argb` becomes in this place.
    fn painted(&self, place: Place, argb: u32) -> u32 {
        let Some(Paint(colors)) = &self.paint else {
            return argb;
        };
        let rgb = argb & 0xff_ffff;
        let known = match place {
            Place::Surface | Place::Bar => &GREYS[..SURFACES],
            Place::Sign | Place::Handle => &GREYS[..],
        };
        let at = match (place, rgb) {
            (Place::Bar, BAR) => Some(CHAT),
            (Place::Sign, MUTED) => Some(SUBTLE),
            _ => known.iter().position(|grey| *grey == rgb),
        };
        match at {
            Some(at) => argb & 0xff00_0000 | colors[at],
            None => argb,
        }
    }

    /// A batch on its way to Java, Discord's own or with views of ours in it (`ours`): the one to
    /// send instead, of the same length, or `None` when it stays as it is.
    pub fn on_ops(&mut self, guest: Option<i64>, batch: &[u8], ours: bool) -> Option<Vec<u8>> {
        if self.paint.is_none() && !ours {
            return None;
        }
        let (found, _) = ops::numbers(batch, |key| self.places.contains_key(&key));
        let mut page = guest.and_then(|id| self.pages.remove(&id));
        if ours && guest.is_some() {
            page.get_or_insert_default();
        }
        let mut out = None;
        for found in found {
            let (view, key, at) = match found {
                Found::Made(view) | Found::Deleted(view) => {
                    if let Some(page) = page.as_mut().filter(|_| OURS.contains(&view)) {
                        page.remove(&view);
                    }
                    continue;
                }
                Found::Prop { view, key, at } => (view, key, at),
            };
            let argb = at.and_then(|at| Some((at.start, argb(batch.get(at)?)?)));
            let (Some((at, own)), Some((name, place))) = (argb, self.places.get(&key)) else {
                continue;
            };
            let now = self.painted(*place, own);
            if let Some(page) = page.as_mut().filter(|_| OURS.contains(&view)) {
                let props = page.entry(view).or_default();
                props.retain(|(known, _)| *known != key);
                props.push((key, Shown { own, now }));
            }
            if now != own {
                // The lowest three of the four or eight bytes: blue, green, red.
                let out: &mut Vec<u8> = out.get_or_insert_with(|| batch.to_vec());
                out[at..at + 3].copy_from_slice(&now.to_le_bytes()[..3]);
            } else if self.paint.is_some()
                && let Some(left) = &mut self.left
            {
                self.log.extend(left_line(left, key, name, own));
            }
        }
        if let (Some(id), Some(page)) = (guest, page) {
            self.pages.insert(id, page);
        }
        out
    }

    /// As [`Colors::on_ops`], for a batch of ours that changes something on our page: when the
    /// paint is another one by now, what else is on the page gets it too, at the end of the batch.
    pub fn on_page(&mut self, guest: i64, batch: Vec<u8>) -> Vec<u8> {
        let mut batch = self.on_ops(Some(guest), &batch, true).unwrap_or(batch);
        let Some(mut page) = self.pages.remove(&guest) else {
            return batch;
        };
        for (id, shown) in &mut page {
            let mut props = Vec::new();
            for (key, shown) in shown {
                let Some((_, place)) = self.places.get(key) else {
                    continue;
                };
                let now = self.painted(*place, shown.own);
                if now != shown.now {
                    shown.now = now;
                    props.push((*key, Value::I64(now.into())));
                }
            }
            if !props.is_empty() {
                ops::put(&mut batch, &Op::Update { id: *id, props });
            }
        }
        self.pages.insert(guest, page);
        batch
    }
}

/// The colour in the bytes of an `int` or a `long`; a `long` that is more than a colour is none.
fn argb(bytes: &[u8]) -> Option<u32> {
    if let Ok(bytes) = bytes.try_into() {
        return Some(u32::from_le_bytes(bytes));
    }
    u32::try_from(i64::from_le_bytes(bytes.try_into().ok()?)).ok()
}

/// What the log says of a colour that stays as it is, once: only a grey, by its number if it is
/// one of the program's own.
fn left_line(said: &mut HashSet<(u16, u32)>, key: u16, name: &str, argb: u32) -> Option<String> {
    let [opacity, r, g, b] = argb.to_be_bytes();
    // The desktop's measure of a grey (`tint.rs`, MAX_CHROMA).
    if opacity == 0 || r.max(g).max(b) - r.min(g).min(b) > 24 {
        return None;
    }
    let rgb = argb & 0xff_ffff;
    let known = GREYS.contains(&rgb) || LEFT.contains(&rgb);
    // No colour has this number.
    let mark = if known { rgb } else { u32::MAX };
    said.insert((key, mark)).then(|| {
        if known {
            format!("colours: left #{rgb:06x} in {name}")
        } else {
            format!("colours: left a grey not on the list in {name}")
        }
    })
}

#[cfg(test)]
#[path = "colors_tests.rs"]
mod tests;
