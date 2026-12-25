//! The card of a safe start (`phoecord_loader::safe_mode`) on the Install tab: Discord runs with
//! every plugin off, and the user picks what comes next. The loader in that Discord sees the choice
//! in the client's file and carries it out.

use crate::app::{App, button_row};
use crate::theme::{self, color};
use crate::widgets::{self, Button, Kind, Tone};
use eframe::egui;
use phoecord_loader::safe_mode::{self, Choice, Safe, Why};

const CHOICES: [(Choice, &str, Kind); 3] = [
    (Choice::BackOn, "phoenix-safe-back-on", Kind::Primary),
    (Choice::KeepOff, "phoenix-safe-keep-off", Kind::Secondary),
    (Choice::Never, "phoenix-safe-never", Kind::Ghost),
];

impl App {
    pub(super) fn safe_mode_cards(&mut self, ui: &mut egui::Ui) {
        let waiting = self.status.as_ref().map(|s| s.safe.clone());
        for (client, safe) in waiting.unwrap_or_default() {
            self.safe_mode_card(ui, &client, &safe);
            ui.add_space(theme::S4);
        }
    }

    fn safe_mode_card(&mut self, ui: &mut egui::Ui, client: &str, safe: &Safe) {
        egui::Frame::new()
            .fill(color::SURFACE)
            .stroke(theme::stroke(1.0, Tone::Warn.colors().0))
            .corner_radius(theme::radius(theme::R_TILE))
            .inner_margin(egui::Margin::same(20))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                widgets::title(ui, self.tr.t("phoenix-safe-title"));
                widgets::body(
                    ui,
                    self.tr.t(match safe.why {
                        Why::Failed => "phoenix-safe-failed",
                        Why::Asked => "phoenix-safe-asked",
                    }),
                );
                if let Some(id) = &safe.suspect {
                    let known = self.builtin.iter().find(|m| m.id == *id);
                    let name = known.map_or(id.as_str(), |m| m.name.as_str());
                    widgets::body(ui, self.tr.f("phoenix-safe-suspect", &[("plugin", name)]));
                }
                widgets::muted(ui, self.tr.t("phoenix-safe-hint"));
                ui.add_space(theme::S3);
                let labels = CHOICES.map(|(_, key, _)| self.tr.t(key));
                let buttons = labels.iter().zip(&CHOICES);
                let buttons = buttons.map(|(label, (.., kind))| Button::new(label, *kind));
                if let Some(i) = button_row(ui, buttons.collect()) {
                    self.safe_mode_choice(ui.ctx(), client, CHOICES[i].0);
                }
            });
    }

    fn safe_mode_choice(&mut self, ctx: &egui::Context, client: &str, choice: Choice) {
        let data = self.backend.mode.paths().data;
        let (text, tone) = match safe_mode::choose(&data, &self.store.config, client, choice) {
            Ok(config) => {
                if let Some(config) = config {
                    self.config = config;
                }
                if let Some(status) = &mut self.status {
                    status.safe.retain(|(c, _)| c != client);
                }
                let key = if choice.restarts() {
                    "gui-safe-restarting"
                } else {
                    "gui-safe-kept"
                };
                (self.tr.t(key), Tone::Ok)
            }
            Err(why) => (self.tr.f("gui-pkg-err-io", &[("why", &why)]), Tone::Danger),
        };
        self.toast(ctx, text, tone);
        self.backend.refresh();
    }
}
