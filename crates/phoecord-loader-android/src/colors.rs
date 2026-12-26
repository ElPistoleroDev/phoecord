//! 5.4.3: ClientTheme on Android: which colours are chosen, and the way from the bridge to
//! `phoecord_android_ui::Colors`, which changes them in what Discord draws.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use phoecord_android_ui::{Colors, Paint};
use phoecord_plugins::client_theme::{DEFAULT_COLOR, PLUGIN_ID};
use phoecord_transport::config::Config;

use crate::log;

pub const SETTING: &str = "color";
/// What the setting is called on the page, where nothing is typed.
pub const LABEL: &str =
    "Colour. Close Discord and open it again after a change, so that all of it has the new one";

/// The colours to choose on the page, dark ones: Discord's texts stay light. Any other can be
/// given to `/phoecord clienttheme`.
const COLORS: [(&str, &str); 9] = [
    (DEFAULT_COLOR, "Grey, as on the desktop"),
    ("000000", "Black"),
    ("16243d", "Blue"),
    ("26193d", "Purple"),
    ("3a1a30", "Pink"),
    ("3a1a1c", "Red"),
    ("33241a", "Brown"),
    ("16301f", "Green"),
    ("123034", "Teal"),
];

/// The colours and themes on the page, by value and name.
pub fn choices() -> impl Iterator<Item = (&'static str, String)> {
    let colors = COLORS.map(|(value, name)| (value, name.to_string()));
    let themes = Paint::themes().map(|(id, name)| (id, format!("{name} (theme)")));
    colors.into_iter().chain(themes)
}

/// What is to be drawn: `None` while ClientTheme is off. A value that is no colour counts as the
/// default, as on the desktop.
pub fn paint(config: &Config) -> Option<Paint> {
    if !config.is_enabled(PLUGIN_ID) {
        return None;
    }
    let set = config.plugins.get(PLUGIN_ID).and_then(|t| t.get(SETTING));
    let set = set.and_then(|v| v.as_str()).and_then(Paint::parse);
    set.or_else(|| Paint::parse(DEFAULT_COLOR))
}

/// Between the bridge and [`Colors`]. A mistake in there ends it, and what it was given goes on
/// as it came.
#[derive(Default)]
pub struct Painter {
    on: AtomicBool,
    colors: Mutex<Colors>,
}

impl Painter {
    /// `names` as `view_names` gives them. `tell`: the log says which greys are left as they are.
    pub fn start(&self, names: &[String], tell: bool) {
        let missing = {
            let mut colors = self.colors.lock().unwrap_or_else(PoisonError::into_inner);
            if tell {
                colors.tell_left();
            }
            colors.set_names(names)
        };
        if !missing.is_empty() {
            let missing = missing.join(", ");
            log::line(&format!("colours: not in the table of names: {missing}"));
        }
        self.on.store(true, Ordering::Release);
    }

    pub fn started(&self) -> bool {
        self.on.load(Ordering::Acquire)
    }

    fn ask<R>(&self, ask: impl FnOnce(&mut Colors) -> R) -> Option<R> {
        if !self.started() {
            return None;
        }
        let asked = catch_unwind(AssertUnwindSafe(|| {
            let mut colors = self.colors.lock().unwrap_or_else(PoisonError::into_inner);
            (ask(&mut colors), colors.take_log())
        }));
        let Ok((result, lines)) = asked else {
            if self.on.swap(false, Ordering::AcqRel) {
                log::line("colours: a panic, Discord keeps its own until it is started again");
            }
            return None;
        };
        for line in lines {
            log::line(&line);
        }
        Some(result)
    }

    pub fn set(&self, paint: Option<Paint>) {
        self.ask(|colors| colors.set_paint(paint));
    }

    /// See [`Colors::on_ops`].
    pub fn drawn(&self, guest: Option<i64>, batch: &[u8], ours: bool) -> Option<Vec<u8>> {
        self.ask(|colors| colors.on_ops(guest, batch, ours))?
    }

    /// A batch of ours in the chosen colours. `changes`: it changes what is on our page, so the
    /// page is there, and gets a new choice at once.
    pub fn page(&self, guest: i64, batch: Vec<u8>, changes: bool) -> Vec<u8> {
        let painted = self.ask(|colors| {
            if changes {
                Some(colors.on_page(guest, batch.clone()))
            } else {
                colors.on_ops(Some(guest), &batch, true)
            }
        });
        painted.flatten().unwrap_or(batch)
    }

    pub fn closed(&self, guest: i64) {
        self.ask(|colors| colors.forget(guest));
    }

    #[cfg(test)]
    pub fn break_it(&self) {
        assert_eq!(self.ask(|_| panic!("as the test wants")), None::<()>);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_is_a_colour_and_dark() {
        let mut seen = Vec::new();
        for (value, name) in choices() {
            assert!(Paint::parse(value).is_some(), "{value}");
            assert!(!seen.contains(&name), "{name}");
            seen.push(name);
        }
        for (value, _) in COLORS {
            let rgb = u32::from_str_radix(value, 16).unwrap();
            assert!(rgb.to_be_bytes().iter().all(|c| *c <= 0x3d), "{value}");
        }
    }

    #[test]
    fn the_config_says_what_is_painted() {
        let mut config = Config::default();
        assert_eq!(paint(&config), None, "off by default");
        config
            .set_plugin_setting(PLUGIN_ID, SETTING, "midnight".into())
            .unwrap();
        assert_eq!(paint(&config), None);
        config.set_enabled(PLUGIN_ID, true).unwrap();
        assert_eq!(paint(&config), Paint::parse("midnight"));
        for wrong in ["no colour".into(), 5.into()] {
            config
                .set_plugin_setting(PLUGIN_ID, SETTING, wrong)
                .unwrap();
            assert_eq!(paint(&config), Paint::parse(DEFAULT_COLOR));
        }
    }

    #[test]
    fn a_panic_is_the_end_of_it_and_the_batch_goes_on() {
        let painter = Painter::default();
        assert_eq!(painter.page(1, vec![1], true), [1], "not started");
        painter.start(&["background".into()], false);
        assert_eq!(painter.page(1, vec![1], true), [1]);
        painter.break_it();
        assert!(!painter.started());
        assert_eq!(painter.drawn(Some(1), &[1], true), None);
        assert_eq!(painter.page(1, vec![1], true), [1]);
    }
}
