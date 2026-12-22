//! SpotifyControls' card on the account panel (task 2.3.17; Vencord: SpotifyControls): after
//! `PanelView`'s render, while a Spotify track plays, a card with its cover, title, artists and
//! a progress bar between the two times, as the topmost item of the account panel's stack: in
//! the layout above the user panel stack ([`Builders::above_stack_begin`]), the `div` that holds
//! the activity card, the voice panel and the account panel, so it takes its own room and covers
//! nothing. It is drawn from the stack's wrapper hook ([`crate::hooks::user_stack`], as the call
//! time is), not from `PanelView`'s root: that root is as large as the window with the panel
//! placed at its bottom left, so a wrapper made there put the card at the top of the window, in
//! the height of one line (#780, 2026-12-13). `PanelView`'s render only asks for the next frame.
//!
//! The track comes from the plugin's note (`phoecord_plugins::spotify_controls`), read through
//! [`NowPlaying`]. Title and artists are text elements whose strings the client never frees, so
//! they go through [`intern`] (bounded; a track costs its two strings once). The times are the
//! call timer's fixed pieces, and the bar is two blocks of a computed width: nothing else is
//! made per second. It asks for a frame every second like the timer, so the bar moves while a
//! track plays and the requests stop when it ends.
//!
//! **Layout** (as Vencord's): the cover and the title and artists on top, each line cut to the
//! card's width with an ellipsis so a long title never moves anything, then the buttons row, then
//! the progress bar between the times.
//!
//! **Buttons**: shuffle, previous, play or pause, next and repeat, as clickable blocks in a row
//! under the names ([`BUTTONS`], keys from [`SPOTIFY_KEYS`], routed by the loader to the plugin's
//! `UiEvent::PlayerAction`). Without the click functions the card has no buttons. **Not run on
//! Phoenix** (2.5.1): where the card lands, the cover, the buttons and that the frames keep
//! coming.

use crate::hooks::abi::Memory;
use crate::hooks::account::PANEL_WIDTH;
use crate::hooks::element::{Block, Builders, Child, ChildrenLayout, Click, Placement, intern};
use crate::hooks::frames::{Frames, has_come, now_ms};
use crate::hooks::guard::LogFn;
use crate::hooks::style::{Align, Border, Direction, Edges, Hsla, Justify, Length, Style};
use crate::hooks::user_stack::StackTop;
use crate::hooks::view_wrap::{RenderCall, ViewHook};
use crate::ui::spotify_player::{CARD_ID, Colours, clock, colours, ellipsize, filled, margins};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

/// The click keys of the player's buttons: past the chat bar's and the avatars'.
pub const SPOTIFY_KEYS: usize = crate::hooks::click::ROUTED_KEYS + (6 << 20);

/// The buttons, left to right: what the plugin is told (`UiEvent::PlayerAction`), the glyph,
/// the element id of the block and the client's bundled icon drawn in place of the glyph (gray
/// vectors, as Vencord's; the glyph stays where the icon cannot be built). The client has no
/// shuffle icon: its left and right arrows stand in. The card shows only while a track plays, so
/// the toggle is a pause.
pub const BUTTONS: [(&str, &str, &str, &str); 5] = [
    (
        "shuffle",
        "🔀",
        "spotify-shuffle",
        "icons/ArrowsLeftRight.svg",
    ),
    (
        "previous",
        "⏮",
        "spotify-previous",
        "icons/SkipBackward.svg",
    ),
    ("toggle", "⏯", "spotify-toggle", "icons/Pause.svg"),
    ("next", "⏭", "spotify-next", "icons/SkipForward.svg"),
    ("repeat", "🔁", "spotify-repeat", "icons/Refresh.svg"),
];

/// The side of a button's icon.
const BUTTON_ICON: f32 = 18.0;

/// The element IDs (element rules, docs/element-rules.md): the card, the track's name, its
/// artists, the row of buttons (each has its own, [`BUTTONS`]), the row with the times, and the
/// progress bar with what is played of it. A theme's rule wins over the looks written here; the
/// names are left off where the client's click functions are not located.
const TITLE_ID: &str = "phoecord-spotify-title";
const ARTIST_ID: &str = "phoecord-spotify-artist";
const BUTTONS_ID: &str = "phoecord-spotify-buttons";
const TIMES_ID: &str = "phoecord-spotify-times";
const TRACK_ID: &str = "phoecord-spotify-track";
const PROGRESS_ID: &str = "phoecord-spotify-progress";

/// `id` where the rules engine reads it: of the loader's strings it takes only the interned ones
/// for a name (`element::interned_at`). As it is where no more strings are kept.
fn themed(id: &'static str) -> &'static str {
    intern(id).unwrap_or(id)
}

/// What is playing, as the card draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playing {
    pub title: String,
    pub artists: String,
    pub cover: Option<String>,
    /// How far into the track, and how long it is, in whole seconds.
    pub position: u64,
    pub length: u64,
    /// The milliseconds into the current second, for the next frame's timing.
    pub subsec_ms: u32,
}

/// The track playing now; `None` when none is.
pub trait NowPlaying: Send + Sync + 'static {
    fn playing(&self) -> Option<Playing>;
}

impl<F: Fn() -> Option<Playing> + Send + Sync + 'static> NowPlaying for F {
    fn playing(&self) -> Option<Playing> {
        self()
    }
}

/// The surface.
pub struct SpotifyPlayerHook<M, N> {
    memory: M,
    builders: Builders,
    frames: Option<Frames>,
    now: N,
    log: LogFn,
    off: AtomicBool,
    unasked: AtomicBool,
    /// When the next frame is due ([`now_ms`]); 0 when none is pending.
    due: AtomicU32,
    /// The client image's base, to tell the wrapped element's vtable as an RVA in the log.
    base: usize,
    /// The card went into the stack during the render that is running: the milliseconds into the
    /// track's current second at that time, plus one; 0 when it did not.
    drawn: AtomicU32,
    /// The card is in the stack `begin` was last given.
    taken: AtomicBool,
    told: AtomicBool,
    layout: std::sync::OnceLock<Option<ChildrenLayout>>,
    slot_told: AtomicBool,
}

impl<M: Memory + Send + Sync + 'static, N: NowPlaying> SpotifyPlayerHook<M, N> {
    /// # Safety
    /// `builders` (with text, styling and layout) and `frames` must be the client's own
    /// functions, and the hook registered only on `PanelView`'s render in that client.
    pub unsafe fn new(
        memory: M,
        builders: Builders,
        frames: Option<Frames>,
        now: N,
        log: LogFn,
    ) -> SpotifyPlayerHook<M, N> {
        SpotifyPlayerHook {
            memory,
            builders,
            frames,
            now,
            log,
            off: AtomicBool::new(false),
            unasked: AtomicBool::new(false),
            due: AtomicU32::new(0),
            base: 0,
            drawn: AtomicU32::new(0),
            taken: AtomicBool::new(false),
            told: AtomicBool::new(false),
            layout: std::sync::OnceLock::new(),
            slot_told: AtomicBool::new(false),
        }
    }

    /// The client image's base, for the log's RVAs.
    #[must_use]
    pub fn with_base(mut self, base: usize) -> Self {
        self.base = base;
        self
    }

    fn turn_off(&self, why: &str) {
        if !self.off.swap(true, Ordering::AcqRel) {
            (self.log)(&format!("spotify player: off ({why})"));
        }
    }
}

/// Why no card is built when the string store has no room for a title.
const STRINGS_FULL: &str = "the interned strings are full";

const GAP: f32 = 8.0;
const COVER: f32 = 36.0;
const BAR_HEIGHT: f32 = 4.0;

/// How wide a line of text may be in a card `margins` pixels narrower than the panel: what the
/// card's rows have inside the border and the padding, less the cover beside the names.
fn names_width(margins: f32, has_cover: bool) -> f32 {
    let inner = PANEL_WIDTH - margins - 2.0 - 2.0 * GAP;
    let cover = if has_cover { COVER + GAP } else { 0.0 };
    (inner - cover).max(0.0)
}

const TITLE_SIZE: f32 = 14.0;
const ARTIST_SIZE: f32 = 12.0;

/// The card's rows have fixed heights, so the card's is known and the room in the stack is
/// exactly it: the cover's row, the buttons' row, the progress row.
const BUTTONS_ROW: f32 = 28.0;
const TIMES_ROW: f32 = 14.0;
const ROW_GAP: f32 = 4.0;
/// The card's height: border, padding and the three rows with their gaps.
const CARD_HEIGHT: f32 = 2.0 + 2.0 * GAP + COVER + BUTTONS_ROW + TIMES_ROW + 2.0 * ROW_GAP;
/// The stack's own gap between its panels, as measured on a screenshot (2026-12-13, owner): the
/// card ended 12 px above the voice panel with a room of the card and 8 more, so the stack puts
/// about 4 between its children itself, and the gap of the voice and account panels is as small.
const STACK_GAP: f32 = 4.0;
/// The room's own height: the card exactly, the stack's gap below it (between the room and the
/// voice panel) is the stack's, so the card is as far from the voice panel as the panels are from
/// each other.
const ROOM: f32 = CARD_HEIGHT;
/// The card sits on the stack's top left edge, as wide as the stack.
const CARD_AT: Placement = Placement {
    top: 0.0,
    right: 0.0,
    from_bottom: false,
    from_left: true,
};

fn card_style(colours: &Colours) -> Style {
    Style {
        flex: Some(Direction::Column),
        gap: Some(ROW_GAP),
        height: Some(Length::Px(CARD_HEIGHT)),
        min_width: Some(Length::Px(0.0)),
        padding: Some(Edges::all(GAP)),
        background: Some(Hsla::rgb(colours.background, 1.0)),
        border: Some(Border {
            width: 1.0,
            color: Hsla::rgb(colours.border, 1.0),
        }),
        radius: Some(8.0),
        clip: true,
        blocks_hits: true,
        ..Style::default()
    }
}

fn row_style(gap: f32) -> Style {
    Style {
        flex: Some(Direction::Row),
        align: Some(Align::Center),
        gap: Some(gap),
        ..Style::default()
    }
}

/// One line of the names: a fixed height and clipped, so it never wraps or widens its column.
fn line_style(size: f32, color: u32) -> Style {
    Style {
        height: Some(Length::Px(size + 4.0)),
        clip: true,
        text_size: Some(size),
        text_color: Some(Hsla::rgb(color, 1.0)),
        ..Style::default()
    }
}

fn bar_style(width: Length, color: u32) -> Style {
    Style {
        width: Some(width),
        height: Some(Length::Px(BAR_HEIGHT)),
        background: Some(Hsla::rgb(color, 1.0)),
        radius: Some(BAR_HEIGHT / 2.0),
        ..Style::default()
    }
}

/// The time as its pieces side by side with no gap.
fn time_style() -> Style {
    Style {
        flex: Some(Direction::Row),
        shrink: Some(0.0),
        ..Style::default()
    }
}

impl<M: Memory + Send + Sync + 'static, N: NowPlaying> ViewHook for SpotifyPlayerHook<M, N> {
    /// The card itself is put in by the stack's wrapper, inside this render; this only asks for
    /// the next second's frame when it was.
    fn after(&self, call: &RenderCall) {
        let drawn = self.drawn.swap(0, Ordering::AcqRel);
        if drawn != 0 && !self.off.load(Ordering::Acquire) {
            self.ask_for_next_second(call, drawn - 1);
        }
    }
}

/// The same hook shared with the stack's wrapper ([`crate::hooks::user_stack::set_top`]) and
/// `PanelView`'s render.
impl<M: Memory + Send + Sync + 'static, N: NowPlaying> ViewHook
    for std::sync::Arc<SpotifyPlayerHook<M, N>>
{
    fn after(&self, call: &RenderCall) {
        (**self).after(call);
    }
}

impl<M: Memory + Send + Sync + 'static, N: NowPlaying> StackTop for SpotifyPlayerHook<M, N> {
    unsafe fn begin(&self, stack: usize) {
        self.taken.store(false, Ordering::Release);
        if self.off.load(Ordering::Acquire) {
            return;
        }
        let Some(playing) = self.now.playing() else {
            return;
        };
        // Checked before anything is built.
        if stack == 0 || !stack.is_multiple_of(8) || self.memory.word(stack).is_none() {
            self.turn_off("the panel stack is not a div");
            return;
        }
        // SAFETY: `new`'s contract: the functions are the client's own, and this runs from the
        // wrapper of the user panel render, before its last call, on the UI thread, with `stack`
        // that render's live `Div`. Each element built here is used once.
        let placed = unsafe { self.place(stack, &playing) };
        match placed {
            Ok(()) => {
                self.taken.store(true, Ordering::Release);
                self.drawn.store(playing.subsec_ms + 1, Ordering::Release);
            }
            // No room for a new title: no card for this track, the next may have been kept.
            Err(why) if why == STRINGS_FULL => {}
            Err(why) => self.turn_off(&why),
        }
    }

    fn room(&self) -> f32 {
        // What `begin` will add: the room, when a track plays and the card is not off.
        if self.off.load(Ordering::Acquire) || self.now.playing().is_none() {
            0.0
        } else {
            ROOM + STACK_GAP
        }
    }

    fn taken(&self) -> f32 {
        if self.taken.load(Ordering::Acquire) {
            ROOM + STACK_GAP
        } else {
            0.0
        }
    }

    unsafe fn end(&self, slot: usize) {
        if self.slot_told.swap(true, Ordering::AcqRel) || self.drawn.load(Ordering::Acquire) == 0 {
            return;
        }
        let words: Vec<String> = (0..6)
            .map(|i| match self.memory.word(slot + 8 * i) {
                Some(w) if w >= self.base && w - self.base < 0x4000_0000 => {
                    format!("{w:#x} (rva {:#x})", w - self.base)
                }
                Some(w) => format!("{w:#x}"),
                None => "unreadable".into(),
            })
            .collect();
        (self.log)(&format!(
            "spotify player: the stack wrapper returned [{}]",
            words.join(", ")
        ));
    }
}

impl<M: Memory + Send + Sync + 'static, N: NowPlaying> SpotifyPlayerHook<M, N> {
    /// Puts the room for the card first in the stack's children, and the card over it, pinned
    /// to the stack's top left edge: the room is in the flow, so the stack grows by it, and the
    /// card, pinned after the client's children, is painted over whatever background they have
    /// (as the call time is).
    ///
    /// # Safety
    /// As [`StackTop::begin`].
    unsafe fn place(&self, stack: usize, playing: &Playing) -> Result<(), String> {
        let b = &self.builders;
        // SAFETY: the caller's contract.
        let (card, room) = unsafe { self.build_card(playing)? };
        // How the client keeps children, found from its own push, once.
        let layout = self.layout.get_or_init(|| {
            // SAFETY: as above; the probe's `Div` is of this render's frame.
            let found = unsafe { b.probe_children(&self.memory) };
            match &found {
                Ok(layout) => (self.log)(&format!("spotify player: children layout {layout:?}")),
                Err(why) => {
                    (self.log)(&format!("spotify player: children layout not found: {why}"))
                }
            }
            found.ok()
        });
        let Some(layout) = layout else {
            return Err("the layout of a div's children was not found".into());
        };
        // SAFETY: as above.
        match unsafe { b.push_first(&self.memory, layout, stack, room) } {
            Ok(true) => {}
            Ok(false) => {
                // SAFETY: as above.
                let style = unsafe { b.describe_div(&self.memory, stack) }.unwrap_or_default();
                let seen = b.explain_children(&self.memory, stack, Some(layout), self.base);
                return Err(format!(
                    "the stack's children are not as expected: {seen}; stack style: {style}"
                ));
            }
            Err(e) => return Err(format!("no room made at the top of the stack: {e:?}")),
        }
        // SAFETY: as above.
        match unsafe { b.pin_into_wide(stack, &[card], CARD_AT) } {
            Ok(true) => {}
            Ok(false) => return Err("the card cannot be pinned onto the stack".into()),
            Err(e) => return Err(format!("the card was not pinned onto the stack: {e:?}")),
        }
        if !self.told.swap(true, Ordering::AcqRel) {
            // SAFETY: as above.
            let style = unsafe { b.describe_div(&self.memory, stack) }.unwrap_or_default();
            (self.log)(&format!(
                "spotify player: room made first in the panel stack and the card pinned on it; stack style: {style}"
            ));
        }
        Ok(())
    }

    /// The card for `playing` and the empty room that holds its place in the stack, both built
    /// (not yet put anywhere) as elements.
    ///
    /// # Safety
    /// As [`StackTop::begin`].
    unsafe fn build_card(&self, playing: &Playing) -> Result<(Child, Child), String> {
        let b = &self.builders;
        let colours = colours();
        let named = |id: Option<&'static str>, style: Style, children: &[Child]| {
            // SAFETY: the caller's contract.
            match unsafe {
                b.block(&Block {
                    style,
                    children,
                    id: id.map(themed),
                    ..Block::default()
                })
            } {
                Ok(built) if built.styled => Ok(built.element),
                Ok(_) => Err("the style layout is not in this client".into()),
                Err(e) => Err(format!("nothing added: {e:?}")),
            }
        };
        let block = |style: Style, children: &[Child]| named(None, style, children);
        let text = |s: &str| intern(s).map(Child::Text);

        let has_cover = playing.cover.is_some();
        let names_width = names_width(margins(), has_cover);
        let mut lines = Vec::new();
        for (id, line, size, color) in [
            (TITLE_ID, &playing.title, TITLE_SIZE, colours.text),
            (ARTIST_ID, &playing.artists, ARTIST_SIZE, colours.quiet),
        ] {
            let t = text(&ellipsize(line, names_width, size))
                .ok_or_else(|| STRINGS_FULL.to_string())?;
            lines.push(named(Some(id), line_style(size, color), &[t])?);
        }
        let names = block(
            Style {
                flex: Some(Direction::Column),
                grow: Some(1.0),
                min_width: Some(Length::Px(0.0)),
                clip: true,
                ..Style::default()
            },
            &lines,
        )?;

        let mut top = Vec::new();
        if let Some(cover) = &playing.cover
            // SAFETY: the caller's contract.
            && let Some(image) = unsafe { b.image(cover, COVER, COVER) }
        {
            top.push(image);
        }
        top.push(names);
        let top = block(
            Style {
                height: Some(Length::Px(COVER)),
                ..row_style(GAP)
            },
            &top,
        )?;

        let mut rows = vec![top];
        if b.clicks.is_some() {
            let mut buttons = Vec::new();
            for (i, (_, glyph, id, icon)) in BUTTONS.iter().enumerate() {
                let style = Style {
                    padding: Some(Edges::xy(8.0, 4.0)),
                    pointer: true,
                    text_size: Some(16.0),
                    text_color: Some(Hsla::rgb(colours.text, 1.0)),
                    ..Style::default()
                };
                // SAFETY: the caller's contract.
                let child = unsafe { b.icon(icon, BUTTON_ICON, colours.icon) }
                    .unwrap_or(Child::Text(glyph));
                // SAFETY: the caller's contract.
                let built = unsafe {
                    b.block(&Block {
                        style,
                        click: Some(Click {
                            id: themed(id),
                            key: SPOTIFY_KEYS + i,
                        }),
                        children: &[child],
                        ..Block::default()
                    })
                }
                .map_err(|e| format!("nothing added: {e:?}"))?;
                buttons.push(built.element);
            }
            rows.push(named(
                Some(BUTTONS_ID),
                Style {
                    justify: Some(Justify::Center),
                    height: Some(Length::Px(BUTTONS_ROW)),
                    ..row_style(GAP)
                },
                &buttons,
            )?);
        }

        let fill = named(
            Some(PROGRESS_ID),
            bar_style(
                Length::Fraction(filled(playing.position, playing.length, 1.0)),
                colours.fill,
            ),
            &[],
        )?;
        let track = named(
            Some(TRACK_ID),
            Style {
                grow: Some(1.0),
                min_width: Some(Length::Px(0.0)),
                ..bar_style(Length::Auto, colours.track)
            },
            &[fill],
        )?;
        let elapsed = block(
            time_style(),
            &clock(playing.position)
                .into_iter()
                .map(Child::Text)
                .collect::<Vec<_>>(),
        )?;
        let length = block(
            time_style(),
            &clock(playing.length)
                .into_iter()
                .map(Child::Text)
                .collect::<Vec<_>>(),
        )?;
        let bottom = named(
            Some(TIMES_ID),
            Style {
                text_size: Some(11.0),
                text_color: Some(Hsla::rgb(colours.quiet, 1.0)),
                height: Some(Length::Px(TIMES_ROW)),
                ..row_style(GAP)
            },
            &[elapsed, track, length],
        )?;
        rows.push(bottom);
        let card = named(Some(CARD_ID), card_style(&colours), &rows)?;
        let room = block(
            Style {
                height: Some(Length::Px(ROOM)),
                shrink: Some(0.0),
                ..Style::default()
            },
            &[],
        )?;
        Ok((card, room))
    }

    /// Asks for this view to be rendered at the next whole second of the track, unless a request
    /// made earlier has not come due yet (renders for other reasons must not pile requests up).
    fn ask_for_next_second(&self, call: &RenderCall, subsec_ms: u32) {
        let Some(frames) = &self.frames else {
            return;
        };
        let now = now_ms();
        let due = self.due.load(Ordering::Acquire);
        if due != 0 && !has_come(now, due) {
            return;
        }
        let wait = Duration::from_millis(1000 - u64::from(subsec_ms.min(999)));
        // 0 means "none pending", so a deadline that lands on it is moved by a millisecond.
        let deadline = now.wrapping_add(wait.as_millis() as u32).max(1);
        // SAFETY: the window and context of the render that is running now.
        match unsafe { frames.request_in(&self.memory, call.window, call.cx, wait) } {
            Ok(()) => self.due.store(deadline, Ordering::Release),
            Err(e) => {
                if !self.unasked.swap(true, Ordering::AcqRel) {
                    (self.log)(&format!("spotify player: no next frame ({e:?})"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::found::View;
    use crate::hooks::element::{interned_at, stand_in};
    use std::sync::{Arc, Mutex};

    #[test]
    fn a_name_is_cut_to_the_card_the_theme_leaves() {
        // Without a theme's margins, as before they were read.
        assert_eq!(names_width(0.0, false), 341.0);
        assert_eq!(names_width(0.0, true), 297.0);
        assert_eq!(names_width(94.0, true), 203.0);
        assert_eq!(names_width(1000.0, true), 0.0);
        let title = "x".repeat(40);
        let wide = ellipsize(&title, names_width(0.0, true), TITLE_SIZE);
        let narrow = ellipsize(&title, names_width(94.0, true), TITLE_SIZE);
        assert!(narrow.ends_with('…') && narrow.chars().count() < wide.chars().count());
    }

    /// Reads the test's own memory: the stand-in `Div`s and elements are real allocations here.
    struct Local;

    impl Memory for Local {
        fn read(&self, addr: usize, buf: &mut [u8]) -> bool {
            if addr == 0 {
                return false;
            }
            // SAFETY: the tests only pass addresses of live stand-in `Div`s and arrays.
            unsafe {
                std::ptr::copy_nonoverlapping(addr as *const u8, buf.as_mut_ptr(), buf.len())
            };
            true
        }
    }

    fn playing() -> Playing {
        Playing {
            title: "A song".into(),
            artists: "Someone".into(),
            cover: None,
            position: 62,
            length: 200,
            subsec_ms: 250,
        }
    }

    fn hook(
        builders: Builders,
        now: Option<Playing>,
    ) -> (
        SpotifyPlayerHook<Local, impl NowPlaying>,
        Arc<Mutex<Vec<String>>>,
    ) {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let sink = lines.clone();
        let log: LogFn = Arc::new(move |line: &str| sink.lock().unwrap().push(line.into()));
        // SAFETY: the builders are the stand-ins; nothing is registered in a client.
        let hook =
            unsafe { SpotifyPlayerHook::new(Local, builders, None, move || now.clone(), log) };
        (hook, lines)
    }

    /// A stand-in `Div` (what the user panel render's last call is given).
    fn stack() -> Box<[u64; 0x90 / 8]> {
        let mut div = Box::new([0u64; 0x90 / 8]);
        let location = [0u64; 4];
        // SAFETY: the stand-in `div` fills the slot and reads the location's line.
        unsafe { (stand_in::STORING.div)(div.as_mut_ptr() as usize, location.as_ptr() as usize) };
        div
    }

    fn texts() -> Vec<String> {
        stand_in::take()
            .into_iter()
            .filter_map(|c| match c {
                stand_in::Call::Text { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_playing_track_gets_room_first_in_the_stack_and_its_card_pinned_on_it() {
        let mut stack = stack();
        let at = stack.as_mut_ptr() as usize;
        let (h, lines) = hook(stand_in::STORING, Some(playing()));
        stand_in::take();
        // SAFETY: the stand-in builders over a stand-in stack.
        unsafe { h.begin(at) };
        let drawn = texts();
        assert!(drawn.iter().any(|t| t == "A song"), "{drawn:?}");
        assert!(drawn.iter().any(|t| t == "Someone"), "{drawn:?}");
        assert_eq!(drawn.concat(), "A songSomeone🔀⏮⏯⏭🔁1:023:20");
        // The room is first among the stack's children, the pinned card after it.
        let (ptr, len) = (stack[9] as *const [u64; 4], stack[10] as usize);
        assert_eq!(len, 2, "{:?}", lines.lock().unwrap());
        // SAFETY: the stand-in push keeps `len` elements at `ptr`.
        let first = unsafe { ptr.read() };
        assert_ne!(first, [0; 4]);
        let lines = lines.lock().unwrap();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].contains("children layout"), "{lines:?}");
        assert!(lines[1].contains("room made first"), "{lines:?}");
        assert!(lines[1].contains("stack style"), "{lines:?}");
    }

    #[test]
    fn the_render_asks_for_a_frame_only_when_the_card_went_in() {
        let mut stack = stack();
        let (h, _) = hook(stand_in::STORING, Some(playing()));
        let call = RenderCall {
            view: View::AccountPanel,
            out: 0,
            state: 0x10,
            window: 0x20,
            cx: 0x40,
        };
        // No frame functions in the test: nothing to ask, but the mark is read and cleared.
        h.after(&call);
        assert_eq!(h.drawn.load(Ordering::Acquire), 0);
        // SAFETY: as above.
        unsafe {
            h.begin(stack.as_mut_ptr() as usize);
            assert_eq!(h.drawn.load(Ordering::Acquire), 251);
        }
        h.after(&call);
        assert_eq!(h.drawn.load(Ordering::Acquire), 0);
    }

    #[test]
    fn the_buttons_are_drawn_when_clicks_are_there_and_key_to_their_actions() {
        let mut stack = stack();
        let (h, _) = hook(stand_in::STORING, Some(playing()));
        stand_in::take();
        // SAFETY: as above.
        unsafe { h.begin(stack.as_mut_ptr() as usize) };
        let drawn = texts();
        for (_, glyph, _, _) in BUTTONS {
            assert!(drawn.iter().any(|t| t == glyph), "{glyph}: {drawn:?}");
        }
        assert_eq!(
            BUTTONS.map(|b| b.0),
            ["shuffle", "previous", "toggle", "next", "repeat"]
        );
        // No click functions, no buttons; the card itself stays.
        let none = Builders {
            clicks: None,
            ..stand_in::STORING
        };
        let mut stack = self::stack();
        let (h, _) = hook(none, Some(playing()));
        stand_in::take();
        // SAFETY: as above.
        unsafe { h.begin(stack.as_mut_ptr() as usize) };
        let drawn = texts();
        assert!(drawn.iter().any(|t| t == "A song"));
        assert!(!drawn.iter().any(|t| t == "⏯"), "{drawn:?}");
    }

    #[test]
    fn with_nothing_playing_nothing_is_built() {
        let mut stack = stack();
        let (h, lines) = hook(stand_in::STORING, None);
        stand_in::take();
        // SAFETY: as above.
        unsafe { h.begin(stack.as_mut_ptr() as usize) };
        assert_eq!(h.drawn.load(Ordering::Acquire), 0);
        assert!(stand_in::take().is_empty());
        assert!(lines.lock().unwrap().is_empty());
    }

    #[test]
    fn without_the_style_layout_nothing_is_drawn_and_it_says_so_once() {
        let mut stack = stack();
        let plain = Builders {
            layout: false,
            ..stand_in::STORING
        };
        let (h, lines) = hook(plain, Some(playing()));
        // SAFETY: as above.
        unsafe {
            h.begin(stack.as_mut_ptr() as usize);
            h.begin(stack.as_mut_ptr() as usize);
        }
        assert_eq!(lines.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_stack_that_is_no_div_turns_the_surface_off_before_building() {
        let (h, lines) = hook(stand_in::STORING, Some(playing()));
        stand_in::take();
        // SAFETY: nothing is read at address 0 and 4.
        unsafe {
            h.begin(0);
            h.begin(4);
        }
        assert!(stand_in::take().is_empty());
        assert_eq!(lines.lock().unwrap().len(), 1);
    }

    #[test]
    fn children_that_are_not_as_expected_turn_it_off_with_nothing_pinned() {
        let mut stack = stack();
        stack[8] = 9;
        stack[9] = 0x1000;
        stack[10] = 1_000_000;
        let (h, lines) = hook(stand_in::STORING, Some(playing()));
        stand_in::take();
        // SAFETY: as above.
        unsafe { h.begin(stack.as_mut_ptr() as usize) };
        assert_eq!(h.drawn.load(Ordering::Acquire), 0);
        assert_eq!(lines.lock().unwrap().len(), 2);
        let at = stack.as_ptr() as usize + crate::hooks::element::CHILDREN;
        assert!(
            !stand_in::take()
                .iter()
                .any(|c| matches!(c, stand_in::Call::Push { children, .. } if *children == at)),
            "nothing is pushed onto the stack"
        );
    }

    /// The rules engine passes over a name of the loader's own image that is not interned.
    #[test]
    fn the_cards_element_ids_are_ones_the_rules_engine_reads() {
        for id in [CARD_ID, PROGRESS_ID]
            .into_iter()
            .chain(BUTTONS.map(|b| b.2))
        {
            let kept = themed(id);
            assert_eq!(kept, id);
            assert!(interned_at(kept.as_ptr() as usize, kept.len()), "{id}");
        }
    }

    /// What a theme's rules name: each its own ID, and in the documentation's table.
    #[test]
    fn the_cards_element_ids_are_distinct_and_documented() {
        let docs = include_str!("../../../../docs/element-rules.md");
        let mut ids = vec![
            CARD_ID,
            TITLE_ID,
            ARTIST_ID,
            BUTTONS_ID,
            TIMES_ID,
            TRACK_ID,
            PROGRESS_ID,
        ];
        ids.extend(BUTTONS.map(|b| b.2));
        for id in &ids {
            assert!(docs.contains(&format!("`#{id}`")), "{id}");
        }
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 7 + BUTTONS.len());
    }

    #[test]
    fn what_the_wrapper_returned_is_logged_once() {
        let mut stack = stack();
        let slot = [0x1000u64, 0x22, 0x1234, 0x5, 0, 0];
        let at = (&raw const slot) as usize;
        let (mut h, lines) = hook(stand_in::STORING, Some(playing()));
        h.base = 0x1000;
        // SAFETY: as above; the slot is readable for six words.
        unsafe {
            h.begin(stack.as_mut_ptr() as usize);
            h.end(at);
            h.end(at);
        }
        let lines = lines.lock().unwrap();
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[2].contains("0x1234 (rva 0x234)"), "{lines:?}");
    }
}
