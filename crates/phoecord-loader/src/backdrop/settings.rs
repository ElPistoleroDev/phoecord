//! `[background_effect]` of `config.toml`: what the Themes page sets of the animated background.
//!
//! ```toml
//! [background_effect]
//! effect = "theme"        # "theme" (default: what the theme's [background] says), "none",
//!                         # "gradient", "waves", "stars" or "aurora"
//! fps = 30                # 10 to 60
//! panels = 65             # how opaque Discord's panels are over an effect, 20 to 100 percent
//! pause_unfocused = true
//! ```

pub use crate::theme::Effect;
use phoecord_transport::config::Config;

/// The table in `config.toml`.
pub const TABLE: &str = "background_effect";

pub const FPS: std::ops::RangeInclusive<u32> = 10..=60;
pub const FPS_STEP: i32 = 5;
pub const PANELS: std::ops::RangeInclusive<u32> = 20..=100;
pub const PANELS_STEP: i32 = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Choice {
    /// What the theme's `[background]` says; no shipped theme says anything.
    #[default]
    Theme,
    /// Nothing moves: an animated picture of a theme shows its first frame.
    Off,
    Effect(Effect),
}

impl Choice {
    pub fn all() -> impl Iterator<Item = Choice> {
        [Choice::Theme, Choice::Off]
            .into_iter()
            .chain(Effect::ALL.map(Choice::Effect))
    }

    pub fn name(self) -> &'static str {
        match self {
            Choice::Theme => "theme",
            Choice::Off => "none",
            Choice::Effect(effect) => effect.name(),
        }
    }

    fn parse(text: &str) -> Choice {
        match Effect::parse(text) {
            Some(effect) => Choice::Effect(effect),
            None if text.trim().eq_ignore_ascii_case("none") => Choice::Off,
            None => Choice::Theme,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub choice: Choice,
    pub fps: u32,
    /// Percent.
    pub panels: u32,
    pub pause_unfocused: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            choice: Choice::Theme,
            fps: 30,
            panels: 65,
            pause_unfocused: true,
        }
    }
}

/// What the user changed on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edit {
    Choice(Choice),
    /// Moves the frame rate cap by so much.
    Fps(i32),
    Panels(i32),
    PauseUnfocused(bool),
}

fn moved(value: u32, by: i32, range: std::ops::RangeInclusive<u32>) -> u32 {
    value
        .saturating_add_signed(by)
        .clamp(*range.start(), *range.end())
}

impl Settings {
    /// The settings of `config`; a value that does not read is its default.
    pub fn read(config: &Config) -> Settings {
        let d = Settings::default();
        let Some(t) = config.extra.get(TABLE).and_then(|t| t.as_table()) else {
            return d;
        };
        let number = |key: &str, default: u32, range: std::ops::RangeInclusive<u32>| {
            t.get(key)
                .and_then(|v| v.as_integer())
                .map_or(default, |n| {
                    n.clamp((*range.start()).into(), (*range.end()).into()) as u32
                })
        };
        Settings {
            choice: t
                .get("effect")
                .and_then(|v| v.as_str())
                .map_or(d.choice, Choice::parse),
            fps: number("fps", d.fps, FPS),
            panels: number("panels", d.panels, PANELS),
            pause_unfocused: t
                .get("pause_unfocused")
                .and_then(|v| v.as_bool())
                .unwrap_or(d.pause_unfocused),
        }
    }

    /// `edit` applied to `config`; the table's other keys stay.
    pub fn apply(config: &mut Config, edit: &Edit) {
        let mut s = Settings::read(config);
        match *edit {
            Edit::Choice(choice) => s.choice = choice,
            Edit::Fps(by) => s.fps = moved(s.fps, by, FPS),
            Edit::Panels(by) => s.panels = moved(s.panels, by, PANELS),
            Edit::PauseUnfocused(on) => s.pause_unfocused = on,
        }
        let table = config
            .extra
            .entry(TABLE)
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        if !table.is_table() {
            *table = toml::Value::Table(toml::Table::new());
        }
        let Some(t) = table.as_table_mut() else {
            return;
        };
        t.insert("effect".into(), s.choice.name().into());
        t.insert("fps".into(), i64::from(s.fps).into());
        t.insert("panels".into(), i64::from(s.panels).into());
        t.insert("pause_unfocused".into(), s.pause_unfocused.into());
    }
}

/// What the Themes page shows of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub settings: Settings,
    pub status: super::Status,
}

impl View {
    /// `None` where nothing can be drawn behind the client.
    pub fn read(config: &std::path::Path) -> Option<View> {
        super::supported().then(|| View {
            settings: Config::load(config)
                .map_or_else(|_| Settings::default(), |c| Settings::read(&c)),
            status: super::status(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(text: &str) -> Config {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn every_choice_is_read_back_as_it_was_written() {
        let mut c = config("[background_effect]\nnote = \"mine\"\n");
        for choice in Choice::all() {
            Settings::apply(&mut c, &Edit::Choice(choice));
            assert_eq!(Settings::read(&c).choice, choice);
        }
        assert_eq!(c.extra[TABLE]["note"].as_str(), Some("mine"));
    }

    #[test]
    fn values_stay_in_their_range() {
        let mut c = config("[background_effect]\nfps = 900\npanels = -4\neffect = \"lava\"\n");
        let s = Settings::read(&c);
        assert_eq!((s.fps, s.panels, s.choice), (60, 20, Choice::Theme));
        Settings::apply(&mut c, &Edit::Fps(FPS_STEP));
        Settings::apply(&mut c, &Edit::Panels(-PANELS_STEP));
        assert_eq!(Settings::read(&c).fps, 60);
        assert_eq!(Settings::read(&c).panels, 20);
        assert_eq!(Settings::read(&config("")), Settings::default());
        assert_eq!(Settings::default().choice, Choice::Theme);
    }
}
