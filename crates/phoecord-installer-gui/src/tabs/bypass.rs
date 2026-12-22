//! The Bypass tab: reaching Discord on networks that block it (experimental, `docs/BYPASS.md`).
//! The whole of `[bypass]`, the Flow driver, and what PhoeCord says it is doing. The logic and
//! the texts' choice are in `crate::bypass`.

use crate::app::{App, Dialog, button_row};
use crate::backend::{FlowEvent, Proxy};
use crate::bypass::{self, File, Known, Mood, Shown};
use crate::theme::{self, color};
use crate::widgets::{self, Button, Kind, Tone};
use eframe::egui::{self, Id, Sense, vec2};
use egui_phosphor::regular as icon;
use phoecord_bypass::{Mode, Phase, Settings};
use phoecord_installer::system::Os;

/// Flowseal's collection, whose strategies and fakes this is built on.
const FLOWSEAL: &str = "https://github.com/Flowseal/zapret-discord-youtube";
/// How often the status file is read while the tab is open, in seconds.
const EVERY: f64 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Job {
    #[default]
    None,
    /// Percent done.
    Installing(u8),
    Removing,
}

/// The tab's own state.
#[derive(Default)]
pub struct State {
    job: Job,
    /// The last job's failure: the text's key and what the installer said.
    failed: Option<(&'static str, String)>,
    file: Option<File>,
    read_at: Option<f64>,
}

impl State {
    /// The driver is being installed or removed: the window waits before it closes.
    pub fn busy(&self) -> bool {
        self.job != Job::None
    }
}

fn windows() -> bool {
    Os::current() == Os::Windows
}

fn tone(m: Mood) -> Tone {
    match m {
        Mood::Good => Tone::Ok,
        Mood::Warn => Tone::Warn,
        Mood::Bad => Tone::Danger,
        Mood::Busy | Mood::Quiet => Tone::Neutral,
    }
}

fn mood_icon(m: Mood) -> &'static str {
    match m {
        Mood::Good => icon::CHECK_CIRCLE,
        Mood::Busy => icon::CIRCLE_NOTCH,
        Mood::Warn => icon::PAUSE_CIRCLE,
        Mood::Bad => icon::X_CIRCLE,
        Mood::Quiet => icon::MINUS_CIRCLE,
    }
}

impl App {
    pub(crate) fn bypass_tab(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ctx.data_mut(|d| d.insert_temp(Id::new("setting-n"), 0usize));
        let shown = self.bypass_shown(&ctx);
        let s = self.config.bypass.clone();
        let on = s.mode != Mode::Off;
        let driver = self.status.as_ref().and_then(|s| s.flow_driver.clone());

        widgets::h1(ui, self.tr.t("gui-bypass-title"));
        ui.add_space(theme::S1);
        widgets::muted(ui, self.tr.t("gui-bypass-sub"));
        ui.add_space(theme::S4);
        widgets::banner(
            ui,
            Tone::Warn,
            icon::FLASK,
            &self.tr.t("gui-bypass-experimental"),
            &self.tr.t("gui-bypass-experimental-body"),
            None,
        );
        ui.add_space(theme::S5);

        ui.horizontal(|ui| {
            let label = self.tr.t("gui-bypass-switch");
            if widgets::switch(ui, on, &label).clicked() {
                let mode = if on {
                    Mode::Off
                } else {
                    bypass::mode_when_on(&s)
                };
                self.save_bypass(ui.ctx(), |b| b.mode = mode);
            }
            ui.add_space(theme::S2);
            widgets::text(ui, label, theme::semibold(theme::T_BUTTON_BIG), color::TEXT);
        });
        ui.add_space(theme::S4);
        let more = windows() && self.actions.flow_driver && !(s.may_use_flow() && driver.is_some());
        self.bypass_state(ui, &shown, more);
        ui.add_space(theme::S5);

        let t = self.tr.t("gui-bypass-far");
        if windows() {
            let h = self.tr.t("gui-bypass-far-hint");
            self.setting(ui, &t, &h, |app, ui| {
                ui.add_enabled_ui(on, |ui| app.bypass_far(ui, s.mode));
            });
        } else {
            let h = self.tr.t("gui-bypass-far-hint-light");
            self.setting(ui, &t, &h, |app, ui| {
                widgets::caption(ui, app.tr.t("gui-bypass-windows-only"));
            });
        }
        // The driver stays in sight while it is installed, whatever else is chosen.
        if windows() && (s.mode == Mode::Auto || driver.is_some() || self.bypass.busy()) {
            let t = self.tr.t("gui-bypass-driver");
            let h = self.tr.t("gui-bypass-driver-hint");
            self.setting(ui, &t, &h, |app, ui| {
                app.bypass_driver(ui, s.driver, driver.as_deref())
            });
            let t = self.tr.t("gui-bypass-games");
            let h = self.tr.t("gui-bypass-games-hint");
            self.setting(ui, &t, &h, |app, ui| {
                ui.horizontal(|ui| {
                    let label = app.tr.t("gui-bypass-games-switch");
                    if widgets::switch(ui, s.pause_for_games, &label).clicked() {
                        app.save_bypass(ui.ctx(), |b| b.pause_for_games = !s.pause_for_games);
                    }
                    ui.add_space(theme::S2);
                    widgets::body(ui, label);
                });
            });
        }
        let t = self.tr.t("gui-bypass-pick");
        let h = self.tr.t("gui-bypass-pick-hint");
        self.setting(ui, &t, &h, |app, ui| {
            let label = app.tr.t("gui-bypass-pick-button");
            if Button::new(&label, Kind::Secondary)
                .icon(icon::ARROWS_CLOCKWISE)
                .enabled(on)
                .show(ui)
                .clicked()
                && app.save_bypass(ui.ctx(), |b| b.pick = b.pick.wrapping_add(1))
            {
                let t = app.tr.t("gui-bypass-pick-done");
                app.toast(ui.ctx(), t, Tone::Neutral);
            }
        });

        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(line, 0.0, color::LINE);
        ui.add_space(theme::S3);
        if Button::new(&self.tr.t("gui-bypass-credit"), Kind::Ghost)
            .icon(icon::GITHUB_LOGO)
            .show(ui)
            .clicked()
        {
            ctx.open_url(egui::OpenUrl::new_tab(FLOWSEAL));
        }
    }

    /// Reads the status file again when it is due.
    fn bypass_shown(&mut self, ctx: &egui::Context) -> Shown {
        let time = ctx.input(|i| i.time);
        if self.bypass.read_at.is_none_or(|t| time - t >= EVERY) {
            self.bypass.read_at = Some(time);
            self.bypass.file = bypass::read(&self.backend.mode.paths().data);
        }
        if self.config.bypass.mode != Mode::Off {
            ctx.request_repaint_after_secs(EVERY as f32);
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        bypass::shown(
            &self.config.bypass,
            self.config.upstream.as_deref(),
            self.status
                .as_ref()
                .map(|s| matches!(s.proxy, Proxy::Running(_))),
            self.bypass.file.clone(),
            now,
        )
    }

    /// Writes `[bypass]`; says why when it did not work. The proxy reads it again by itself.
    fn save_bypass(&mut self, ctx: &egui::Context, change: impl FnOnce(&mut Settings)) -> bool {
        let path = self.store.config.clone();
        let done =
            bypass::write(&path, change).and_then(|()| phoecord_proxy::config::Config::load(&path));
        match done {
            Ok(c) => {
                self.config = c;
                true
            }
            Err(e) => {
                let t = self.tr.f("gui-pkg-err-io", &[("why", &format!("{e:#}"))]);
                self.toast(ctx, t, Tone::Danger);
                false
            }
        }
    }

    /// The card with what PhoeCord is doing now.
    fn bypass_state(&mut self, ui: &mut egui::Ui, shown: &Shown, more: bool) {
        let w = bypass::words(shown, more);
        egui::Frame::new()
            .fill(color::SURFACE)
            .stroke(theme::stroke(1.0, color::LINE))
            .corner_radius(theme::radius(theme::R_TILE))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                self.state_row(ui, w.mood, |app, ui| {
                    widgets::text(
                        ui,
                        app.tr.t(w.title),
                        theme::semibold(theme::T_BODY),
                        color::TEXT,
                    );
                });
                let sub = match shown {
                    Shown::Live(f) => self.tr.f(
                        w.sub,
                        &[("n", &f.tried.to_string()), ("total", &f.of.to_string())],
                    ),
                    _ => self.tr.t(w.sub),
                };
                widgets::caption(ui, sub);
                let Shown::Live(f) = shown else { return };
                if f.phase == Known::Is(Phase::Off) {
                    return;
                }
                ui.add_space(theme::S3);
                for ((part, _, name), health) in bypass::PARTS.iter().zip(&f.health) {
                    let (mood, words) = bypass::health_words(*part, health);
                    self.state_row(ui, mood, |app, ui| {
                        let name = app.tr.t(name);
                        let words = app.tr.t(words);
                        ui.scope(|ui| {
                            ui.set_width(150.0);
                            widgets::body(ui, name);
                        });
                        widgets::text(
                            ui,
                            words,
                            theme::regular(theme::T_BODY),
                            tone(mood).colors().0,
                        );
                    });
                }
                for (step, key) in [
                    (&f.step, "gui-bypass-step"),
                    (&f.voice_step, "gui-bypass-voice-step"),
                ] {
                    if let Some(step) = step {
                        let (words, name) = bypass::step_words(step);
                        let words = self.tr.f(words, &[("name", name)]);
                        ui.add_space(theme::S1);
                        widgets::caption(ui, self.tr.f(key, &[("step", &words)]));
                    }
                }
            });
    }

    /// An icon in the mood's colour and what comes after it.
    fn state_row(
        &mut self,
        ui: &mut egui::Ui,
        mood: Mood,
        rest: impl FnOnce(&mut App, &mut egui::Ui),
    ) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(18.0, 22.0), Sense::hover());
            let col = tone(mood).colors().0;
            if mood == Mood::Busy {
                let ctx = ui.ctx().clone();
                widgets::spinner(ui.painter(), r.center(), 6.0, color::ROSE, &ctx);
            } else {
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    mood_icon(mood),
                    theme::icon(17.0),
                    col,
                );
            }
            ui.add_space(theme::S1);
            rest(self, ui);
        });
    }

    /// How far PhoeCord may go.
    fn bypass_far(&mut self, ui: &mut egui::Ui, mode: Mode) {
        let labels = [
            self.tr.t("gui-bypass-far-light"),
            self.tr.t("gui-bypass-far-auto"),
        ];
        let idx = usize::from(mode == Mode::Auto);
        if let Some(i) = widgets::tabs(ui, Id::new("bypass-far"), &labels, idx, 16.0) {
            let mode = if i == 0 { Mode::Light } else { Mode::Auto };
            self.save_bypass(ui.ctx(), |b| b.mode = mode);
        }
    }

    /// The Flow driver: install, progress, what went wrong, remove.
    fn bypass_driver(&mut self, ui: &mut egui::Ui, allowed: bool, installed: Option<&str>) {
        match self.bypass.job {
            Job::Installing(p) => {
                // Until the first step is done the user may still be answering Windows.
                let t = if p == 0 {
                    self.tr.t("gui-bypass-driver-installing")
                } else {
                    self.tr
                        .f("gui-bypass-driver-progress", &[("percent", &p.to_string())])
                };
                widgets::body(ui, &t);
                ui.add_space(theme::S2);
                super::discord_build::bar(ui, f32::from(p) / 100.0, &t);
                return;
            }
            Job::Removing => {
                let t = self.tr.t("gui-bypass-driver-removing");
                self.state_row(ui, Mood::Busy, |_, ui| {
                    widgets::body(ui, t);
                });
                return;
            }
            Job::None => {}
        }
        let Some(version) = installed else {
            if !self.actions.flow_driver {
                widgets::caption(ui, self.tr.t("gui-portable-note"));
                return;
            }
            widgets::caption(ui, self.tr.t("gui-bypass-driver-none"));
            ui.add_space(theme::S2);
            let install = self.tr.t("gui-bypass-driver-install");
            let b = Button::new(&install, Kind::Secondary).icon(icon::SHIELD_CHECK);
            if button_row(ui, vec![b]) == Some(0) {
                self.open_dialog(Dialog::FlowInstall);
            }
            self.bypass_failure(ui);
            return;
        };
        let line = if allowed {
            "gui-bypass-driver-installed"
        } else {
            "gui-bypass-driver-unused"
        };
        widgets::caption(ui, self.tr.f(line, &[("version", version)]));
        ui.add_space(theme::S2);
        let allow = self.tr.t("gui-bypass-driver-allow");
        let remove = self.tr.t("gui-bypass-driver-remove");
        let mut buttons = Vec::new();
        if !allowed {
            buttons.push(Button::new(&allow, Kind::Secondary).icon(icon::CHECK));
        }
        buttons.push(Button::new(&remove, Kind::Danger).icon(icon::TRASH));
        let last = buttons.len() - 1;
        match button_row(ui, buttons) {
            Some(i) if i == last => self.flow_remove(ui.ctx()),
            Some(_) => {
                self.save_bypass(ui.ctx(), |b| b.driver = true);
            }
            None => {}
        }
        self.bypass_failure(ui);
    }

    fn bypass_failure(&mut self, ui: &mut egui::Ui) {
        if let Some((key, why)) = &self.bypass.failed {
            ui.add_space(theme::S2);
            let t = self.tr.f(key, &[("why", why)]);
            widgets::text(ui, t, theme::regular(theme::T_CAPTION), color::DANGER);
        }
    }

    /// PhoeCord lets go of Flow first (`driver = false`), then everything is taken off the PC.
    fn flow_remove(&mut self, ctx: &egui::Context) {
        if self.save_bypass(ctx, |b| b.driver = false) {
            self.bypass.failed = None;
            self.bypass.job = Job::Removing;
            self.backend.flow_remove();
        }
    }

    pub(crate) fn flow_driver(&mut self, ctx: &egui::Context, e: FlowEvent) {
        let (r, now, failed) = match e {
            FlowEvent::Progress(p) => {
                if let Job::Installing(at) = &mut self.bypass.job {
                    *at = p.min(100);
                }
                return;
            }
            FlowEvent::Installed(r, now) => {
                if r.is_ok() {
                    self.save_bypass(ctx, |b| b.driver = true);
                }
                (r, now, "gui-bypass-driver-failed")
            }
            FlowEvent::Removed(r, now) => (r, now, "gui-bypass-driver-remove-failed"),
        };
        self.bypass.job = Job::None;
        // The buttons follow at once, not with the next look at the PC.
        if let Some(s) = &mut self.status {
            s.flow_driver = now;
        }
        self.bypass.failed = r.err().map(|why| (failed, why));
    }

    /// Says what will be installed before Windows asks for administrator rights.
    pub(crate) fn flow_install_dialog(&mut self, ui: &mut egui::Ui) -> bool {
        widgets::title(ui, self.tr.t("gui-bypass-ask-title"));
        ui.add_space(theme::S2);
        widgets::body(ui, self.tr.t("gui-bypass-ask-body"));
        ui.add_space(theme::S2);
        for key in [
            "gui-bypass-ask-service",
            "gui-bypass-ask-driver",
            "gui-bypass-ask-folder",
        ] {
            ui.horizontal_top(|ui| {
                widgets::muted(ui, "•");
                widgets::muted(ui, self.tr.t(key));
            });
        }
        ui.add_space(theme::S3);
        for key in [
            "gui-bypass-ask-antivirus",
            "gui-bypass-ask-games",
            "gui-bypass-ask-remove",
        ] {
            widgets::muted(ui, self.tr.t(key));
            ui.add_space(theme::S1);
        }
        ui.add_space(theme::S4);
        let install = self.tr.t("gui-bypass-driver-install");
        let cancel = self.tr.t("gui-cancel");
        match button_row(
            ui,
            vec![
                Button::new(&install, Kind::Primary).icon(icon::SHIELD_CHECK),
                Button::new(&cancel, Kind::Ghost),
            ],
        ) {
            Some(0) => {
                self.bypass.failed = None;
                self.bypass.job = Job::Installing(0);
                self.backend.flow_install();
                false
            }
            Some(1) => false,
            _ => true,
        }
    }
}
