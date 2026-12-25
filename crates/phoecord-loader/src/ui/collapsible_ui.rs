//! CollapsibleUI as plain data: what the config hides, the element rules and widths that hide it,
//! when the pointer brings a hidden list back, and the menu under the title bar's button. The
//! hooks that apply it are [`crate::hooks::collapsible_ui`].
//!
//! **What hides what.** The member list, the user panel and the extra buttons are containers with
//! IDs of their own: `display: none` takes them and their room away. The server list and the
//! channel list are not enough with that: each stands in a box Discord sizes itself (the rail's
//! width, and the sidebar's less the rail), which would stay as an empty strip. So the loader also
//! answers 0 where Discord asks for those widths ([`Effect::rail`], [`Effect::column`]), and all
//! that Discord places from them follows: the chat, the resize handle, the user panel.
//!
//! **A call.** The panel at the bottom left holds mute and "Disconnect". While you are in a call,
//! and while it is not known whether you are, it is never hidden: with the channel list gone it
//! floats over the chat's corner, and the message box moves out from under it.
//!
//! **Themes.** The rules are read after the theme's and win over them. A theme that draws the
//! lists as islands with gaps of its own (Midnight, system24) puts the server list further right
//! than Discord does, so the chat would slide under it: [`Look`] reads that from the theme's rules
//! and leaves the gap.

use crate::hooks::hotkeys::{Hotkey, parse_hotkey};
use crate::theme::elements::Elements;
use crate::theme::elements::props::{Axis, Block, Edges, Len, Prop, Sizes};
use crate::theme::elements::selector::{Level, Target};
use crate::ui::kit::{Axis as Way, Node, Press, Size, Surface, Tone};
use phoecord_plugins::collapsible_ui::{KEY_ALL, PLUGIN_ID, Part, SHOW_ON_HOVER};
use phoecord_transport::config::{Config, snake_of};
use std::fmt::Write;
use std::time::{Duration, Instant};

/// The plugin that puts the server list in a row: the list and its room are that plugin's, so the
/// list cannot be hidden then.
const ROW_PLUGIN: &str = "horizontal_server_list";

/// Discord's server list at 100% zoom.
pub const RAIL: f32 = 64.0;
/// The line between the two lists, which Discord counts in the sidebar's width.
pub const RAIL_BORDER: f32 = 1.0;
/// Between the islands of a theme that gives the server list a width of its own.
const ISLAND_GAP: f32 = 12.0;
/// The floating user panel: Discord's own place, and the least width its buttons need.
const PANEL_LEFT: f32 = 8.0;
const PANEL_WIDTH: f32 = 264.0;
/// How much of the floating panel in a call stands higher than the message box beside it.
const PANEL_OVER_BOX: f32 = 96.0;

/// Which parts are hidden.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hidden([bool; Part::ALL.len()]);

impl Hidden {
    pub fn has(self, part: Part) -> bool {
        self.0[part as usize]
    }

    pub fn set(&mut self, part: Part, hidden: bool) {
        self.0[part as usize] = hidden;
    }

    pub fn any(self) -> bool {
        self.0.contains(&true)
    }

    /// Whether one of the two lists the pointer can bring back is hidden.
    pub fn lists(self) -> bool {
        self.has(Part::Servers) || self.has(Part::Channels)
    }

    /// Without the parts this client cannot hide.
    pub fn only(mut self, can: impl Fn(Part) -> bool) -> Hidden {
        for part in Part::ALL {
            self.0[part as usize] &= can(part);
        }
        self
    }
}

/// What a press of the button's menu or of a key asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Hides the part, or shows it.
    Turn(Part),
    /// Shows everything when something is hidden, else hides everything.
    All,
}

impl Ask {
    /// What is hidden after it.
    pub fn after(self, mut hidden: Hidden) -> Hidden {
        match self {
            Ask::Turn(part) => {
                hidden.set(part, !hidden.has(part));
                hidden
            }
            Ask::All => Hidden([!hidden.any(); Part::ALL.len()]),
        }
    }
}

/// What the config says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub on: bool,
    pub hidden: Hidden,
    pub show_on_hover: bool,
    pub keys: Vec<(Ask, Hotkey)>,
    /// Keys that are written and not readable, as `setting: text`.
    pub bad_keys: Vec<String>,
    /// Whether the server list is a row.
    pub row: bool,
}

impl Settings {
    pub fn of(config: &Config) -> Settings {
        let table = config.plugins.get(PLUGIN_ID);
        let get = |key: &str| {
            let table = table?;
            table.get(key).or_else(|| table.get(&snake_of(key)))
        };
        let on =
            |key: &str, default: bool| get(key).and_then(toml::Value::as_bool).unwrap_or(default);
        let mut hidden = Hidden::default();
        for part in Part::ALL {
            hidden.set(part, on(part.setting(), false));
        }
        let (mut keys, mut bad_keys) = (Vec::new(), Vec::new());
        let asks = Part::ALL
            .into_iter()
            .map(|part| (Ask::Turn(part), part.key_setting(), part.default_key()))
            .chain([(Ask::All, KEY_ALL, "")]);
        for (ask, setting, default) in asks {
            let text = get(setting)
                .map_or(Some(default), toml::Value::as_str)
                .unwrap_or_default()
                .trim();
            match parse_hotkey(text) {
                Some(key) => keys.push((ask, key)),
                None if text.is_empty() => {}
                None => bad_keys.push(format!("{setting}: {text}")),
            }
        }
        Settings {
            on: config.is_enabled(PLUGIN_ID),
            hidden,
            show_on_hover: on(SHOW_ON_HOVER, true),
            keys,
            bad_keys,
            row: config.is_enabled(ROW_PLUGIN),
        }
    }

    /// What `key` asks for.
    pub fn key(&self, key: Hotkey) -> Option<Ask> {
        self.keys
            .iter()
            .find(|(_, k)| *k == key)
            .map(|(ask, _)| *ask)
    }
}

/// What Discord draws the member list's place with, apart from the list: a frame over the chat's
/// right side that stays when the list is gone. It has no name, and the pages of friends and
/// forums are at a path like it, so it is made invisible, never taken away.
const PANEL_FRAME: &str = "#app-body > div:not([id]) > \
                           div:not([id]):not(:first-child):not(:last-child)";

/// How the theme in effect places what CollapsibleUI moves; all 0 and `false` for Discord's own
/// look and for a theme that leaves the places alone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// The room between the window's edge and the server list's island.
    pub rail_margin: f32,
    /// A width the theme gives the server list.
    pub rail_width: Option<f32>,
    /// Whether the user panel is inset in its place, a card in the channel list's island.
    pub inset_panel: bool,
}

impl Look {
    /// Read from the rules in effect, the dark sheet (`hooks::element_rules`); of two rules the
    /// later one wins.
    pub fn of(theme: Option<&Elements>) -> Look {
        let mut look = Look::default();
        let Some(theme) = theme else {
            return look;
        };
        let named = |name: &'static str| Level {
            name: name.as_bytes(),
            ..Level::EMPTY
        };
        let props = |id: &'static str| {
            let path = [named("app-body"), Level::EMPTY, named(id)];
            let rules = theme.dark.rules.iter().filter(move |rule| {
                rule.block == Block::Set
                    && rule.selector.target() == Target::Div
                    && rule.selector.matches(&path)
            });
            rules.flat_map(|rule| rule.props.iter())
        };
        let px = |len: &Len| match len {
            Len::Px(px) | Len::Dpx(px) => *px,
            _ => 0.0,
        };
        const LEFT: u8 = 3;
        for prop in props("rail-nav") {
            match prop {
                Prop::Edge(Edges::Margin, LEFT, len) => look.rail_margin = px(len),
                Prop::Size(Sizes::Size, Axis::Width, len) => {
                    look.rail_width = Some(px(len)).filter(|w| *w > 0.0);
                }
                _ => {}
            }
        }
        for prop in props("user-panels-host") {
            if let Prop::Edge(Edges::Padding, LEFT, len) = prop {
                look.inset_panel = px(len) > 0.0;
            }
        }
        look
    }

    /// How wide the hidden channel list's place stays, so that the chat clears what is left of it.
    fn gap(self, servers_hidden: bool) -> f32 {
        if servers_hidden {
            return self.rail_margin.max(0.0);
        }
        if self.rail_margin > 0.0 {
            // The island is that much further right, and the same room is right of it.
            return 2.0 * self.rail_margin;
        }
        match self.rail_width {
            Some(width) if width > RAIL => width - RAIL - RAIL_BORDER + ISLAND_GAP,
            _ => 0.0,
        }
    }
}

/// What is so now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Now {
    pub hidden: Hidden,
    /// The pointer brought the lists back for a while.
    pub revealed: bool,
    /// Whether you are in a call, when known.
    pub in_call: Option<bool>,
    /// Whether the server list is a row.
    pub row: bool,
}

/// What the loader applies.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effect {
    /// The rules over the theme's; `None` when nothing is hidden.
    pub css: Option<String>,
    /// Whether Discord is told that the server list is 0 wide.
    pub rail: bool,
    /// The channel column's width it is told, when not its own.
    pub column: Option<f32>,
    /// The user panel floats over the page: the lists, which it stands in, are painted after it.
    pub over: bool,
}

impl Effect {
    pub fn of(now: Now, look: Look) -> Effect {
        let Now { hidden, .. } = now;
        if !hidden.any() {
            return Effect::default();
        }
        let gone = |part| hidden.has(part) && !now.revealed;
        let (servers, channels) = (gone(Part::Servers) && !now.row, gone(Part::Channels));
        let gap = look.gap(servers || now.row);
        let keep_panel = now.in_call != Some(false);
        // Matches nothing: it keeps the engine's hooks in while the lists are back for a while, so
        // that the pointer never waits for them.
        let mut css = String::from("#phoecord-collapsible { opacity: 1; }\n");
        let mut hide = |ids: &str| {
            let _ = writeln!(css, "{ids} {{ display: none; }}");
        };
        if servers {
            hide("#rail-nav");
        }
        if servers || channels {
            // Dragged with a list gone, it would save a wrong width.
            hide("#channel-sidebar-resize");
        }
        if channels {
            hide("#sidebar-nav");
        }
        if hidden.has(Part::Members) {
            hide(
                "#side-panel-members, #side-panel-dm-profile, #member-list-aside, \
                 #dm-profile-aside, #friends-active-now",
            );
        }
        // The panel stands in the channel list's column.
        let panel = !keep_panel && (hidden.has(Part::UserPanel) || channels);
        if panel {
            hide("#user-panels-host");
        }
        if hidden.has(Part::MessageButtons) {
            hide(
                "#composer-scroller #gift, #composer-scroller #gif, #composer-scroller #sticker, \
                 #composer-scroller #emoji, #composer-scroller #apps, #phoecord-chat-bar-buttons",
            );
        }
        if hidden.has(Part::TitleButtons) {
            hide(
                "#title-bar #nav-back, #title-bar #nav-forward, #title-bar #inbox, \
                 #title-bar #bug-reporter",
            );
        }
        if hidden.has(Part::Members) {
            let _ = write!(
                css,
                "{PANEL_FRAME} {{ background: transparent; border-width: 0; border-color: \
                 transparent; }}\n{PANEL_FRAME} > SurfaceFill > div {{ display: none; }}\n",
            );
        }
        if servers {
            // Midnight draws the list's island on the window itself.
            css.push_str("#workspace::before { opacity: 0; }\n");
        }
        if panel && !channels {
            // Room Discord keeps under the channels for the panel.
            css.push_str("#sidebar-nav > #channels { padding-bottom: 0; }\n");
        }
        if channels && keep_panel {
            let chat = if servers || now.row { 0.0 } else { RAIL } + RAIL_BORDER + gap;
            let _ = write!(
                css,
                "#user-panels-host {{ left: {PANEL_LEFT}px; bottom: {PANEL_LEFT}px; width: \
                 {PANEL_WIDTH}px; margin: 0; padding: 0; }}\n\
                 #phoecord-spotify-card {{ margin: 0; }}\n\
                 #composer-area {{ padding-left: {}px; margin-top: {PANEL_OVER_BOX}px; }}\n",
                2.0 * PANEL_LEFT + PANEL_WIDTH - chat,
            );
        } else if servers && !panel && look.inset_panel {
            // Midnight's insets count the server list's width in: the card keeps to the channel
            // list's island without it.
            css.push_str(
                "#user-panels-host { margin-left: 0; padding-left: 10px; padding-right: 20px; }\n\
                 #phoecord-spotify-card { margin: 0 20px 0 10px; }\n",
            );
        }
        Effect {
            css: Some(css),
            rail: servers,
            column: channels.then_some(gap),
            over: channels && keep_panel,
        }
    }
}

/// The width Discord's getter answers for the two lists and the line between them: `saved`, the
/// user's own, where nothing is hidden.
pub fn sidebar_width(saved: f32, rail: f32, hide_rail: bool, column: Option<f32>) -> f32 {
    if !hide_rail && column.is_none() {
        return saved;
    }
    let column = column.unwrap_or_else(|| (saved - rail - RAIL_BORDER).max(0.0));
    let rail = if hide_rail { 0.0 } else { rail };
    rail + RAIL_BORDER + column
}

/// How near the pointer has to come to where a hidden list was: past the strip in which Windows
/// resizes the window.
const EDGE: f32 = 14.0;
/// How far past the lists it may go before they leave.
const PAST: f32 = 24.0;
/// How long it may be there.
pub const LINGER: Duration = Duration::from_millis(350);
/// Discord's title bar, which is no edge.
const TITLE: f32 = 32.0;

/// Whether the pointer at `x`, `y` (at 100% zoom, from the window's corner) brings the hidden
/// lists back. With the server list on screen the channel list was right of it.
pub fn at_edge(hidden: Hidden, row: bool, x: f32, y: f32) -> bool {
    if y < TITLE || !hidden.lists() {
        return false;
    }
    let edge = if hidden.has(Part::Servers) || row {
        0.0
    } else {
        RAIL
    };
    x < edge + EDGE && (edge == 0.0 || x >= edge - EDGE / 2.0)
}

/// Whether the pointer is still on the lists that came back: `right` is where they end.
pub fn on_lists(right: f32, x: f32) -> bool {
    x < right + PAST
}

/// Where the lists that came back end, with the user's own sidebar `width`.
pub fn lists_end(hidden: Hidden, row: bool, width: f32) -> f32 {
    if hidden.has(Part::Channels) || row {
        width
    } else {
        RAIL
    }
}

/// Lists the pointer brought back, until it has been elsewhere for [`LINGER`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reveal {
    pub on: bool,
    left: Option<Instant>,
}

impl Reveal {
    pub fn start(&mut self) {
        *self = Reveal {
            on: true,
            left: None,
        };
    }

    /// One look at the pointer; `stay` while it is on the lists or drags something.
    pub fn look(&mut self, stay: bool, now: Instant) {
        if !self.on {
            return;
        }
        if stay {
            self.left = None;
            return;
        }
        let left = *self.left.get_or_insert(now);
        if now.saturating_duration_since(left) >= LINGER {
            *self = Reveal::default();
        }
    }
}

/// The texts of the button and its menu, in the user's language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    pub title: String,
    pub parts: [String; Part::ALL.len()],
    pub shown: String,
    pub hidden: String,
    pub hide_all: String,
    pub show_all: String,
}

impl Texts {
    /// `t` looks a string up.
    pub fn of(t: impl Fn(&str) -> String) -> Texts {
        let part = |part| {
            t(match part {
                Part::Servers => "collapsible-ui-servers",
                Part::Channels => "collapsible-ui-channels",
                Part::Members => "collapsible-ui-members",
                Part::UserPanel => "collapsible-ui-user-panel",
                Part::MessageButtons => "collapsible-ui-message-buttons",
                Part::TitleButtons => "collapsible-ui-title-buttons",
            })
        };
        Texts {
            title: t("collapsible-ui-title"),
            parts: Part::ALL.map(part),
            shown: t("collapsible-ui-shown"),
            hidden: t("collapsible-ui-hidden"),
            hide_all: t("collapsible-ui-hide-all"),
            show_all: t("collapsible-ui-show-all"),
        }
    }
}

/// The menu's click key of "everything"; a part's is its place in [`Part::ALL`].
pub const KEY_EVERYTHING: usize = Part::ALL.len();

/// What the menu's click `key` asks for.
pub fn asked(key: usize) -> Option<Ask> {
    if key == KEY_EVERYTHING {
        return Some(Ask::All);
    }
    Part::ALL.get(key).map(|part| Ask::Turn(*part))
}

/// The title bar's button (its click `key`): in the accent colour while something is hidden.
pub fn button(texts: &Texts, hidden: Hidden, open: bool, key: usize) -> Node {
    let arrow = if open { "\u{25b4}" } else { "\u{25be}" };
    let tone = if hidden.any() {
        Tone::Accent
    } else {
        Tone::Text
    };
    Node::button(
        format!("{} {arrow}", texts.title),
        tone,
        Press {
            id: "title-bar-panels".into(),
            key,
        },
    )
}

/// The menu: a row per part `can` be hidden, saying whether it is shown, and one for everything.
pub fn menu(texts: &Texts, hidden: Hidden, can: impl Fn(Part) -> bool) -> Node {
    let mut rows: Vec<Node> = Part::ALL
        .into_iter()
        .enumerate()
        .filter(|(_, part)| can(*part))
        .map(|(i, part)| {
            let (tone, state) = if hidden.has(part) {
                (Tone::Muted, &texts.hidden)
            } else {
                (Tone::Success, &texts.shown)
            };
            Node::row(
                12.0,
                vec![
                    Node::text(texts.parts[i].clone(), Tone::Text, Size::Body),
                    Node::pill(state.clone(), tone),
                ],
            )
            .surface(Surface::Button(Tone::Muted))
            .press(Press {
                id: format!("panels-{}", part.setting()),
                key: i,
            })
            .fill()
        })
        .collect();
    let everything = if hidden.any() {
        &texts.show_all
    } else {
        &texts.hide_all
    };
    rows.push(
        Node::button(
            everything.clone(),
            Tone::Accent,
            Press {
                id: "panels-everything".into(),
                key: KEY_EVERYTHING,
            },
        )
        .fill(),
    );
    Node::stack(Way::Column, 4.0, rows)
        .surface(Surface::Floating)
        .occlude()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn hidden(parts: &[Part]) -> Hidden {
        let mut hidden = Hidden::default();
        for part in parts {
            hidden.set(*part, true);
        }
        hidden
    }

    fn now(parts: &[Part]) -> Now {
        Now {
            hidden: hidden(parts),
            in_call: Some(false),
            ..Now::default()
        }
    }

    fn parse(css: &str) -> Elements {
        let read = Elements::parse(&[css.to_owned()], &BTreeMap::new());
        assert!(read.problems.is_empty(), "{:?}", read.problems);
        read
    }

    /// Whether the last rule of `rules` with an answer hides the container at `path`.
    fn hides(rules: &Elements, path: &[&'static str]) -> bool {
        let path: Vec<Level> = path
            .iter()
            .map(|name| match *name {
                "div" => Level::EMPTY,
                name => Level {
                    name: name.as_bytes(),
                    ..Level::EMPTY
                },
            })
            .collect();
        rules.dark.rules.iter().any(|rule| {
            rule.selector.target() == Target::Div
                && rule.selector.matches(&path)
                && rule.props.contains(&Prop::Hidden)
        })
    }

    fn theme(text: &str) -> Look {
        let (theme, _) = crate::theme::Theme::from_toml(text, "t").unwrap();
        Look::of(theme.elements.as_deref())
    }

    const HOST: [&str; 3] = ["app-body", "div", "user-panels-host"];
    const RAIL_NAV: [&str; 3] = ["app-body", "div", "rail-nav"];
    const SIDEBAR: [&str; 3] = ["app-body", "div", "sidebar-nav"];

    #[test]
    fn the_hidden_member_list_takes_its_frame_out_of_sight() {
        let css = Effect::of(now(&[Part::Members]), Look::default()).css;
        let rules = parse(&css.unwrap());
        let level = |name: &'static str, place, target| Level {
            name: name.as_bytes(),
            place,
            target,
            ..Level::EMPTY
        };
        let frame = [
            level("app-body", None, Target::Div),
            level("", Some((1, 2)), Target::Div),
            // A component draws it, so it has no number among its parent's children.
            level("", None, Target::Div),
        ];
        let hit = |path: &[Level], hidden| {
            rules.dark.rules.iter().any(|rule| {
                rule.selector.target() == Target::Div
                    && rule.selector.matches(path)
                    && rule.props.contains(&Prop::Hidden) == hidden
            })
        };
        assert!(hit(&frame, false), "drawn with nothing");
        assert!(
            !hit(&frame, true),
            "pages of friends and forums are there too"
        );
        let chat = [frame[0], frame[1], level("chat", None, Target::Div)];
        assert!(!hit(&chat, false) && !hit(&chat, true));
        let first = [frame[0], frame[1], level("", Some((1, 3)), Target::Div)];
        assert!(!hit(&first, false), "the lists' own columns stay");
        let shown = Effect::of(now(&[Part::Servers]), Look::default()).css;
        assert!(!shown.unwrap().contains(PANEL_FRAME));
    }

    #[test]
    fn nothing_hidden_changes_nothing() {
        assert_eq!(Effect::of(now(&[]), Look::default()), Effect::default());
        assert_eq!(sidebar_width(345.6, 64.0, false, None), 345.6);
    }

    #[test]
    fn a_hidden_list_gives_its_room_to_the_chat() {
        let e = Effect::of(now(&[Part::Channels]), Look::default());
        assert_eq!((e.rail, e.column), (false, Some(0.0)));
        let css = parse(e.css.as_deref().unwrap());
        assert!(hides(&css, &SIDEBAR) && !hides(&css, &RAIL_NAV));
        assert!(hides(
            &css,
            &["app-body", "ResizeHandle", "channel-sidebar-resize"]
        ));
        assert_eq!(sidebar_width(345.0, 64.0, false, Some(0.0)), 65.0);

        let e = Effect::of(now(&[Part::Servers]), Look::default());
        assert_eq!((e.rail, e.column), (true, None));
        let css = parse(e.css.as_deref().unwrap());
        assert!(hides(&css, &RAIL_NAV) && !hides(&css, &SIDEBAR) && !hides(&css, &HOST));
        // The channel column keeps the user's width: Discord takes the rail (now 0) and 1 off.
        assert_eq!(sidebar_width(345.0, 64.0, true, None), 281.0);
        assert_eq!(sidebar_width(345.0, 64.0, true, Some(0.0)), 1.0);
    }

    /// The one way to leave a call is never hidden, nor is the panel while a call is only possible.
    #[test]
    fn in_a_call_the_user_panel_stays() {
        for parts in [
            &[Part::UserPanel][..],
            &[Part::Channels],
            &[Part::Servers, Part::Channels],
            &Part::ALL,
        ] {
            for in_call in [Some(true), None] {
                let e = Effect::of(
                    Now {
                        in_call,
                        ..now(parts)
                    },
                    Look::default(),
                );
                let css = parse(e.css.as_deref().unwrap());
                assert!(!hides(&css, &HOST), "{parts:?} {in_call:?}");
                assert!(!hides(&css, &["user-panels-host", "user-panels"]));
                // Out of the column it has a width of its own, and the message box moves over.
                let floats = e.css.unwrap().contains("width: 264px");
                assert_eq!(floats, parts.contains(&Part::Channels), "{parts:?}");
                assert_eq!(e.over, floats, "{parts:?}");
            }
            let e = Effect::of(now(parts), Look::default());
            assert!(hides(&parse(e.css.as_deref().unwrap()), &HOST), "{parts:?}");
        }
    }

    #[test]
    fn the_message_box_clears_the_floating_panel() {
        let css = |parts: &[Part]| {
            let n = Now {
                in_call: Some(true),
                ..now(parts)
            };
            Effect::of(n, Look::default()).css.unwrap()
        };
        // The panel ends at 272; the chat starts at 65, or at 1 without the server list.
        assert!(css(&[Part::Channels]).contains("padding-left: 215px"));
        assert!(css(&[Part::Servers, Part::Channels]).contains("padding-left: 279px"));
    }

    #[test]
    fn the_pointer_brings_the_lists_back_and_nothing_else() {
        let all = Now {
            revealed: true,
            ..now(&Part::ALL)
        };
        let e = Effect::of(all, Look::default());
        assert_eq!((e.rail, e.column), (false, None));
        let css = parse(e.css.as_deref().unwrap());
        assert!(!hides(&css, &RAIL_NAV) && !hides(&css, &SIDEBAR));
        assert!(hides(&css, &HOST), "hidden by its own switch");
        assert!(hides(&css, &["div", "side-panel-members"]));
        // Hidden only with the channel list, the panel comes back with it.
        let e = Effect::of(
            Now {
                revealed: true,
                ..now(&[Part::Channels])
            },
            Look::default(),
        );
        assert!(!hides(&parse(e.css.as_deref().unwrap()), &HOST));
        assert!(e.css.is_some(), "the hooks stay in");
    }

    #[test]
    fn the_title_bars_own_button_is_never_hidden() {
        let e = Effect::of(now(&Part::ALL), Look::default());
        let css = parse(e.css.as_deref().unwrap());
        for id in [
            "phoecord-title-buttons",
            "phoecord-panels-menu",
            "title-bar",
        ] {
            assert!(!hides(&css, &["workspace", "app-title", "div", id]), "{id}");
        }
        assert!(hides(&css, &["title-bar", "div", "inbox"]));
        assert!(hides(
            &css,
            &["composer-scroller", "div", "gif-prefetch", "gif"]
        ));
        assert!(!hides(&css, &["composer-scroller", "div", "attach"]));
    }

    /// Against paths recorded on 2.0.101989 (`theme/*/element-paths.txt`).
    #[test]
    fn the_rules_meet_discords_own_containers() {
        let css = parse(&Effect::of(now(&Part::ALL), Look::default()).css.unwrap());
        let recorded = [
            include_str!("../theme/builtin_101989/element-paths.txt"),
            include_str!("../theme/modern_glass/element-paths.txt"),
            include_str!("../theme/midnight/element-paths.txt"),
            include_str!("../theme/system24/element-paths.txt"),
            include_str!("../theme/clearvision/element-paths.txt"),
            include_str!("../theme/cyberpunk/element-paths.txt"),
        ];
        for id in [
            "rail-nav",
            "sidebar-nav",
            "channel-sidebar-resize",
            "side-panel-members",
            "side-panel-dm-profile",
            "friends-active-now",
            "user-panels-host",
            "nav-back",
            "nav-forward",
            "inbox",
            "bug-reporter",
        ] {
            let mut met = 0;
            for line in recorded.iter().flat_map(|text| text.lines()) {
                let mut path: Vec<&'static str> = line.split(" > ").collect();
                let Some(at) = path.iter().position(|name| *name == id) else {
                    continue;
                };
                path.truncate(at + 1);
                for name in &mut path {
                    if name.starts_with("div:") {
                        *name = "div";
                    }
                }
                assert!(hides(&css, &path), "{line}");
                met += 1;
            }
            assert!(met > 0, "{id} was never recorded");
        }
    }

    /// The row and its room are that plugin's.
    #[test]
    fn a_server_list_in_a_row_is_left_alone() {
        let row = |parts: &[Part]| {
            Effect::of(
                Now {
                    row: true,
                    ..now(parts)
                },
                Look::default(),
            )
        };
        let e = row(&[Part::Servers]);
        assert_eq!((e.rail, e.column), (false, None));
        assert!(!hides(&parse(e.css.as_deref().unwrap()), &RAIL_NAV));
        assert_eq!(row(&[Part::Channels]).column, Some(0.0));
        // Discord takes 0 for the list and 1 off it for the column.
        assert_eq!(sidebar_width(345.0, 0.0, false, Some(0.0)), 1.0);
    }

    #[test]
    fn the_built_in_themes_places_are_read_from_their_rules() {
        let midnight = theme(include_str!("../../../../themes/midnight.toml"));
        assert_eq!(midnight.rail_margin, 12.0);
        assert!(midnight.inset_panel);
        // The server list's island ends at 12 + 64; the chat starts at 65 and the gap, 12 or 13
        // after it, and 12 or 13 from the window's edge with both lists gone.
        assert_eq!(midnight.gap(false), 24.0);
        assert_eq!(midnight.gap(true), 12.0);
        let system24 = theme(include_str!("../../../../themes/system24.toml"));
        assert_eq!(system24.rail_width, Some(68.0));
        // Discord starts the chat at 65: 12 past the list's 68.
        assert_eq!(system24.gap(false), 15.0);
        for (name, text) in [
            (
                "modern-glass",
                include_str!("../../../../themes/modern-glass.toml"),
            ),
            (
                "clearvision",
                include_str!("../../../../themes/clearvision.toml"),
            ),
            (
                "cyberpunk",
                include_str!("../../../../themes/cyberpunk.toml"),
            ),
        ] {
            assert_eq!(theme(text), Look::default(), "{name}");
        }
    }

    /// Whatever the built-in themes say of a part, the rules over them hide it.
    #[test]
    fn hiding_wins_over_every_built_in_theme() {
        let own = Effect::of(now(&Part::ALL), Look::default()).css.unwrap();
        for text in [
            include_str!("../../../../themes/midnight.toml"),
            include_str!("../../../../themes/modern-glass.toml"),
            include_str!("../../../../themes/system24.toml"),
            include_str!("../../../../themes/clearvision.toml"),
            include_str!("../../../../themes/cyberpunk.toml"),
        ] {
            let (theme, _) = crate::theme::Theme::from_toml(text, "t").unwrap();
            let theme = theme.elements.unwrap();
            let both = theme.under(&parse(&own));
            assert_eq!(
                both.dark.rules.len(),
                theme.dark.rules.len() + parse(&own).dark.rules.len()
            );
            for path in [HOST, RAIL_NAV, SIDEBAR] {
                assert!(hides(&both, &path), "{path:?}");
            }
        }
    }

    #[test]
    fn the_settings_say_what_is_hidden_and_the_keys() {
        let of = |text: &str| Settings::of(&toml::from_str::<Config>(text).unwrap());
        let none = of("");
        assert!(!none.on && !none.hidden.any() && none.show_on_hover);
        let key = |text: &str| parse_hotkey(text).unwrap();
        assert_eq!(
            none.key(key("ctrl+shift+b")),
            Some(Ask::Turn(Part::Channels))
        );
        let set = of(
            "[plugins.collapsible_ui]\nenabled = true\nservers = true\nuserPanel = true\n\
             showOnHover = false\nkeyChannels = \"\"\nkeyAll = \"Ctrl + F9\"\nkeyMembers = \"b\"",
        );
        assert!(set.on && !set.show_on_hover);
        assert_eq!(set.hidden, hidden(&[Part::Servers, Part::UserPanel]));
        assert_eq!(set.key(key("ctrl+shift+b")), None);
        assert_eq!(set.key(key("ctrl+f9")), Some(Ask::All));
        assert_eq!(
            set.bad_keys,
            ["keyMembers: b"],
            "it would be taken from typing"
        );
    }

    #[test]
    fn everything_shows_all_when_something_is_hidden() {
        let one = Ask::Turn(Part::Members).after(Hidden::default());
        assert_eq!(one, hidden(&[Part::Members]));
        assert!(!Ask::Turn(Part::Members).after(one).any());
        assert!(!Ask::All.after(one).any());
        assert_eq!(Ask::All.after(Hidden::default()), hidden(&Part::ALL));
    }

    #[test]
    fn the_edge_is_where_the_hidden_list_was() {
        let servers = hidden(&[Part::Servers]);
        let channels = hidden(&[Part::Channels]);
        assert!(at_edge(servers, false, 3.0, 400.0));
        assert!(!at_edge(servers, false, 40.0, 400.0));
        assert!(!at_edge(servers, false, 3.0, 10.0), "the title bar");
        assert!(!at_edge(channels, false, 3.0, 400.0), "on the server list");
        assert!(at_edge(channels, false, 66.0, 400.0));
        assert!(!at_edge(channels, false, 120.0, 400.0));
        assert!(at_edge(channels, true, 3.0, 400.0), "the servers are a row");
        assert!(!at_edge(hidden(&[Part::Members]), false, 3.0, 400.0));
        assert_eq!(lists_end(servers, false, 345.0), 64.0);
        assert_eq!(lists_end(channels, false, 345.0), 345.0);
        assert!(on_lists(345.0, 350.0) && !on_lists(345.0, 400.0));
    }

    #[test]
    fn the_lists_leave_only_after_the_pointer_has_been_away() {
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let mut r = Reveal::default();
        r.look(false, t);
        assert!(!r.on);
        r.start();
        r.look(false, ms(0));
        r.look(false, ms(200));
        assert!(r.on);
        r.look(true, ms(300));
        r.look(false, ms(400));
        r.look(false, ms(700));
        assert!(r.on, "it came back in between");
        r.look(false, ms(760));
        assert!(!r.on);
    }

    #[test]
    fn the_menu_has_a_row_per_part_that_can_be_hidden() {
        let texts = Texts::of(str::to_owned);
        let all = menu(&texts, hidden(&[Part::Members]), |_| true);
        let keys: Vec<usize> = all.presses().iter().map(|p| p.key).collect();
        assert_eq!(keys, [0, 1, 2, 3, 4, 5, 6]);
        let words = all.texts();
        assert_eq!(
            words
                .iter()
                .filter(|t| **t == "collapsible-ui-hidden")
                .count(),
            1
        );
        assert!(words.contains(&"collapsible-ui-show-all"));
        let few = menu(&texts, Hidden::default(), |p| {
            !matches!(p, Part::Servers | Part::Channels)
        });
        let keys: Vec<usize> = few.presses().iter().map(|p| p.key).collect();
        assert_eq!(keys, [2, 3, 4, 5, 6]);
        assert_eq!(asked(1), Some(Ask::Turn(Part::Channels)));
        assert_eq!(asked(KEY_EVERYTHING), Some(Ask::All));
        assert_eq!(asked(99), None);
    }
}
