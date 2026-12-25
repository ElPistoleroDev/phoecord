//! "From a link" of the PhoeCord themes on the Themes tab: the link is fetched, what it holds and
//! what does not carry over is shown, then it is installed. The logic is the loader's
//! (`phoecord_loader::theme::link`), the same the Themes page in Discord uses.

use crate::app::{App, Dialog, button_row};
use crate::backend::Msg;
use crate::sound::Sfx;
use crate::theme::{self, color};
use crate::widgets::{self, Button, Kind, Tone};
use eframe::egui;
use egui_phosphor::regular as icon;
use phoecord_loader::theme::link::{self, LinkError, Preview, Updated};
use phoecord_loader::theme::{fetch, user_theme_path};
use phoecord_proxy::config::Config;

/// What a fetch of this module ended with.
#[derive(Debug)]
pub enum Done {
    Looked(Result<Box<Preview>, LinkError>),
    Updated {
        name: String,
        result: Result<Updated, LinkError>,
    },
}

/// The "From a link" dialog's state.
#[derive(Default)]
pub struct State {
    url: String,
    error: Option<String>,
    busy: bool,
    /// What the link holds, once it is fetched.
    found: Option<Box<Preview>>,
}

impl App {
    /// How links are fetched: refused while an upstream proxy is set, or when `config.toml` does
    /// not say whether one is.
    fn theme_get(&self) -> impl Fn(&str, u64) -> Result<Vec<u8>, LinkError> + Send + 'static {
        let config = self.backend.mode.paths().config;
        let upstream = match config.is_file() {
            false => None,
            true => Config::load(&config).map_or_else(|e| Some(format!("{e:#}")), |c| c.upstream),
        };
        fetch::via(upstream.as_deref())
    }

    fn look_at_theme(&self, url: String) {
        let get = self.theme_get();
        self.backend.spawn_job("theme-link", move || {
            let found = link::look(&url, &get).map(Box::new);
            Some(Msg::Theme(Done::Looked(found)))
        });
    }

    /// "Check for updates" of a theme that came from a link.
    pub(crate) fn update_theme(&mut self, ctx: &egui::Context, id: String, name: String) {
        let paths = self.backend.mode.paths();
        let get = self.theme_get();
        let text = self.tr.t("gui-pt-busy");
        self.toast(ctx, text, Tone::Neutral);
        self.backend.spawn_job("theme-update", move || {
            let (dir, active) = (paths.data.join("themes"), user_theme_path(&paths.config));
            let result = link::update(&dir, &id, &active, false, &get);
            Some(Msg::Theme(Done::Updated { name, result }))
        });
    }

    pub(crate) fn theme_fetched(&mut self, ctx: &egui::Context, done: Done) {
        match done {
            Done::Looked(result) => {
                let said = match &result {
                    Ok(_) => None,
                    Err(e) => Some(e.text(&|key, args| self.tr.f(key, args))),
                };
                // A dialog closed meanwhile is not opened again.
                if let Some(Dialog::ThemeLink(state)) = &mut self.dialog {
                    state.busy = false;
                    state.error = said;
                    state.found = result.ok();
                }
            }
            Done::Updated { name, result } => {
                self.themes.cards.stale();
                let say = |key: &str, args: &[(&str, &str)]| self.tr.f(key, args);
                let (text, tone) = match result {
                    Ok(done) => (done.text(&name, &say), Tone::Ok),
                    Err(e) => (e.text(&say), Tone::Danger),
                };
                self.toast(ctx, text, tone);
            }
        }
    }

    /// The dialog; false when it should close.
    pub(crate) fn theme_link_dialog(&mut self, ui: &mut egui::Ui, state: &mut State) -> bool {
        match state.found.take() {
            Some(found) => {
                let stay = self.found_theme(ui, &found);
                state.found = Some(found);
                stay
            }
            None => self.ask_theme_link(ui, state),
        }
    }

    fn ask_theme_link(&mut self, ui: &mut egui::Ui, state: &mut State) -> bool {
        widgets::title(ui, self.tr.t("phoenix-themes-link-title"));
        ui.add_space(theme::S1);
        widgets::muted(ui, self.tr.t("phoenix-themes-link-hint"));
        ui.add_space(theme::S4);
        let resp = widgets::field(
            ui,
            &self.tr.t("gui-link-label"),
            &mut state.url,
            "https://…/midnight.theme.css",
        );
        if !state.busy && ui.memory(|m| m.focused().is_none()) {
            resp.request_focus();
        }
        if let Some(e) = &state.error {
            ui.add_space(theme::S1);
            let font = theme::regular(theme::T_CAPTION);
            widgets::text(ui, e.clone(), font, color::DANGER);
        }
        ui.add_space(theme::S4);
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let (look, cancel) = (
            self.tr.t("phoenix-themes-link-look"),
            self.tr.t("gui-cancel"),
        );
        let hit = button_row(
            ui,
            vec![
                Button::new(&look, Kind::Primary)
                    .icon(icon::DOWNLOAD_SIMPLE)
                    .busy(state.busy),
                Button::new(&cancel, Kind::Ghost),
            ],
        );
        if (hit == Some(0) || enter) && !state.busy && !state.url.trim().is_empty() {
            state.busy = true;
            state.error = None;
            self.look_at_theme(state.url.clone());
        }
        hit != Some(1)
    }

    /// What the link holds, and the question.
    fn found_theme(&mut self, ui: &mut egui::Ui, found: &Preview) -> bool {
        let ask = self
            .tr
            .f("phoenix-themes-link-ask", &[("name", &found.name)]);
        widgets::title(ui, ask);
        ui.add_space(theme::S2);
        for line in found.lines(&|key, args| self.tr.f(key, args)) {
            widgets::muted(ui, line);
        }
        ui.add_space(theme::S5);
        let (yes, no) = (
            self.tr.t("phoenix-themes-link-yes"),
            self.tr.t("gui-cancel"),
        );
        let hit = button_row(
            ui,
            vec![
                Button::new(&yes, Kind::Primary).icon(icon::CHECK),
                Button::new(&no, Kind::Ghost),
            ],
        );
        if hit == Some(0) {
            let dir = self.backend.mode.paths().data.join("themes");
            let (text, tone, sound) = match link::install(&dir, found) {
                Ok(_) => {
                    let text = self.tr.f("gui-pt-installed", &[("name", &found.name)]);
                    (text, Tone::Ok, Sfx::Success)
                }
                Err(e) => {
                    let text = e.text(&|key, args| self.tr.f(key, args));
                    (text, Tone::Danger, Sfx::Error)
                }
            };
            self.sounds.play(sound);
            self.themes.cards.stale();
            self.toast(&ui.ctx().clone(), text, tone);
        }
        hit.is_none()
    }
}
