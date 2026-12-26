//! The Android page (5.4.4): PhoeCord put into the Discord on a phone. One step is shown at a
//! time; what happens in them is in `crate::android` and `phoecord-android-install`.

use super::discord_build::{bar, indeterminate};
use crate::android::{Done, Event, Page, export_key};
use crate::app::{App, Dialog, button_row};
use crate::motion::{self, dur};
use crate::theme::{self, color};
use crate::widgets::{self, Button, Kind, Tone};
use eframe::egui::{self, Id};
use egui_phosphor::regular as icon;
use phoecord_android_install::{
    BadFiles, Discord, Failure, Look, Picked, Problem, Put, Refusal, Step, Version,
};
use phoecord_installer::system::Os;

const MB: u64 = 1 << 20;

/// What a button on the page asks for; done after drawing, when nothing of the page is borrowed.
enum Act {
    Open(phoecord_android_install::PhoneId),
    Restart,
    Install,
    /// Discord's APKs from this computer.
    PickFiles,
    UseAnyway,
    Restore,
    Recover(Put),
    Ask,
    Cancel,
}

impl App {
    pub(crate) fn android_event(&mut self, ctx: &egui::Context, event: Event) {
        if let Some(id) = self.android.handle(event) {
            self.android.open(&self.backend, id);
        }
        if std::mem::take(&mut self.android.ask) && self.dialog.is_none() {
            self.open_dialog(Dialog::AndroidReplace);
        }
        ctx.request_repaint();
    }

    pub(crate) fn android_tab(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        if self.android.poll(&self.backend, now) {
            ctx.request_repaint_after_secs(0.5);
        }

        ui.horizontal(|ui| {
            widgets::h1(ui, self.tr.t("gui-android-title"));
            ui.add_space(theme::S2);
            let beta = self.tr.t("gui-android-beta");
            widgets::pill(ui, Id::new("android-beta"), &beta, Tone::Warn);
        });
        ui.add_space(theme::S1);
        widgets::muted(ui, self.tr.t("gui-android-sub"));
        ui.add_space(theme::S4);
        // One notice on every step: that it is a beta, and what to look for (Phoenix) before
        // anybody signs out for a client their account does not have.
        widgets::banner(
            ui,
            Tone::Warn,
            icon::FLASK,
            &self.tr.t("gui-android-beta-notice"),
            &self.tr.t("gui-android-beta-notice-body"),
            None,
        );
        ui.add_space(theme::S5);

        let act = card(ui, |ui| match &self.android.page {
            Page::Connect => self.android_connect(ui),
            Page::Opening => {
                self.android_step(ui, 1, "gui-android-connect");
                indeterminate(ui, &ui.ctx().clone());
                ui.add_space(theme::S2);
                widgets::muted(ui, self.tr.t("gui-android-opening"));
                None
            }
            Page::Phone(look) => self.android_phone(ui, look),
            Page::Working(step) => self.android_working(ui, *step),
            Page::Unknown(picked) => self.android_unknown(ui, picked),
            Page::Replace(ready) => {
                let (title, body) = match ready.put {
                    Put::PhoeCord => ("gui-android-install", "gui-android-ready"),
                    Put::Original => ("gui-android-put-back", "gui-android-back-ready"),
                };
                self.android_step(ui, 3, title);
                widgets::body(ui, self.tr.t(body));
                ui.add_space(theme::S4);
                let go = self.tr.t("gui-android-replace-open");
                let cancel = self.tr.t("gui-cancel");
                let buttons = vec![
                    Button::new(&go, Kind::Primary).icon(icon::DEVICE_MOBILE),
                    Button::new(&cancel, Kind::Ghost),
                ];
                match button_row(ui, buttons) {
                    Some(0) => Some(Act::Ask),
                    Some(_) => Some(Act::Restart),
                    None => None,
                }
            }
            Page::Done(done) => self.android_done(ui, *done),
            Page::Failed(failure) => self.android_failed(ui, failure),
        });
        match act {
            Some(Act::Open(id)) => self.android.open(&self.backend, id),
            Some(Act::Restart) => self.android.restart(),
            Some(Act::Install) => self.android.install(&self.backend),
            Some(Act::PickFiles) => {
                let files = rfd::FileDialog::new()
                    .set_title(self.tr.t("gui-android-files-pick"))
                    .add_filter("APK", &["apk", "apks", "xapk", "apkm"])
                    .pick_files();
                if let Some(files) = files {
                    self.android.update_from(&self.backend, files);
                }
            }
            Some(Act::UseAnyway) => self.android.use_anyway(&self.backend),
            Some(Act::Restore) => self.android.restore(&self.backend),
            Some(Act::Recover(put)) => self.android.recover(&self.backend, put),
            Some(Act::Ask) => self.open_dialog(Dialog::AndroidReplace),
            Some(Act::Cancel) => {
                self.android.cancel.cancel();
            }
            None => {}
        }
        ui.add_space(theme::S5);
        self.android_key(ui);
    }

    /// "Step 2 of 3" over the step's name.
    fn android_step(&self, ui: &mut egui::Ui, n: u8, title: &str) {
        widgets::caption(ui, self.tr.f("gui-android-step", &[("n", &n.to_string())]));
        widgets::title(ui, self.tr.t(title));
        ui.add_space(theme::S3);
    }

    fn android_connect(&self, ui: &mut egui::Ui) -> Option<Act> {
        self.android_step(ui, 1, "gui-android-connect");
        if self.android.found.iter().any(|f| !f.unauthorized) {
            widgets::body(ui, self.tr.t("gui-android-choose"));
            ui.add_space(theme::S3);
            let unnamed = self.tr.t("gui-android-unnamed");
            for found in &self.android.found {
                let name = if found.name.is_empty() {
                    &unnamed
                } else {
                    &found.name
                };
                let label = format!("{name} · {}", found.id);
                let button = Button::new(&label, Kind::Secondary)
                    .icon(icon::DEVICE_MOBILE)
                    .enabled(!found.unauthorized);
                if button.show(ui).clicked() && !found.unauthorized {
                    return Some(Act::Open(found.id.clone()));
                }
                ui.add_space(theme::S1);
            }
            return None;
        }
        for (n, key) in [
            "gui-android-connect-developer",
            "gui-android-connect-debugging",
            "gui-android-connect-cable",
            "gui-android-connect-allow",
        ]
        .iter()
        .enumerate()
        {
            ui.horizontal_top(|ui| {
                widgets::body(ui, format!("{}.", n + 1));
                widgets::body(ui, self.tr.t(key));
            });
            ui.add_space(theme::S1);
        }
        let system = match Os::current() {
            Os::Windows => Some("gui-android-connect-windows"),
            Os::Linux => Some("gui-android-connect-linux"),
            Os::MacOs => None,
        };
        if let Some(key) = system {
            ui.add_space(theme::S1);
            widgets::caption(ui, self.tr.t(key));
        }
        ui.add_space(theme::S3);
        indeterminate(ui, &ui.ctx().clone());
        ui.add_space(theme::S2);
        let line = if !self.android.found.is_empty() {
            self.tr.t("gui-android-err-not-authorized")
        } else if let Some(problem) = &self.android.list_problem {
            self.android_problem(problem)
        } else {
            self.tr.t("gui-android-searching")
        };
        widgets::muted(ui, line);
        None
    }

    fn android_phone(&self, ui: &mut egui::Ui, look: &Look) -> Option<Act> {
        let vars = [("phone", &*look.phone), ("android", &*look.android)];
        let phone = self.tr.f("gui-android-phone", &vars);
        let version = |v: &Version| v.name.clone();
        match &look.state {
            Discord::Installed {
                version: v,
                patched,
            } => {
                let (title, hint, action) = if *patched {
                    (
                        "gui-android-update",
                        "gui-android-update-hint",
                        "gui-android-update",
                    )
                } else {
                    (
                        "gui-android-install",
                        "gui-android-install-hint",
                        "gui-android-install",
                    )
                };
                self.android_step(ui, 3, title);
                fact(ui, icon::DEVICE_MOBILE, &phone);
                let key = if *patched {
                    "gui-android-discord-patched"
                } else {
                    "gui-android-discord"
                };
                let discord = self.tr.f(key, &[("version", &version(v))]);
                fact(ui, icon::CHECK_CIRCLE, &discord);
                ui.add_space(theme::S3);
                widgets::muted(ui, self.tr.t(hint));
                ui.add_space(theme::S4);
                let label = self.tr.t(action);
                let button = Button::new(&label, Kind::Primary).icon(icon::DOWNLOAD_SIMPLE);
                let act = button_row(ui, vec![button]).map(|_| Act::Install);
                if !patched {
                    return act;
                }
                act.or(self.android_section(
                    ui,
                    "gui-android-files",
                    "gui-android-files-hint",
                    Button::new(&self.tr.t("gui-android-files-choose"), Kind::Secondary)
                        .icon(icon::FOLDER_OPEN),
                    Act::PickFiles,
                ))
                .or(self.android_section(
                    ui,
                    "gui-android-back",
                    "gui-android-back-hint",
                    Button::new(&self.tr.t("gui-android-back-open"), Kind::Secondary)
                        .icon(icon::ARROW_COUNTER_CLOCKWISE),
                    Act::Restore,
                ))
            }
            Discord::Waiting(v, put) => {
                self.android_step(ui, 3, putting_title(*put));
                fact(ui, icon::DEVICE_MOBILE, &phone);
                ui.add_space(theme::S3);
                let text = self
                    .tr
                    .f("gui-android-waiting", &[("version", &version(v))]);
                widgets::text(ui, text, theme::regular(theme::T_BODY), color::WARN);
                self.android_recovery(ui, *put)
            }
            Discord::Missing => {
                self.android_step(ui, 2, "gui-android-find");
                fact(ui, icon::DEVICE_MOBILE, &phone);
                ui.add_space(theme::S3);
                widgets::muted(ui, self.tr.t("gui-android-err-no-discord"));
                self.android_again(ui)
            }
        }
    }

    /// Something else that can be done with this phone, under the main thing.
    fn android_section(
        &self,
        ui: &mut egui::Ui,
        title: &str,
        hint: &str,
        button: Button<'_>,
        act: Act,
    ) -> Option<Act> {
        ui.add_space(theme::S5);
        widgets::text(
            ui,
            self.tr.t(title),
            theme::semibold(theme::T_BODY),
            color::TEXT,
        );
        ui.add_space(theme::S1);
        widgets::muted(ui, self.tr.t(hint));
        ui.add_space(theme::S3);
        button_row(ui, vec![button]).map(|_| act)
    }

    /// A Discord signed by nobody knows whom.
    fn android_unknown(&self, ui: &mut egui::Ui, picked: &Picked) -> Option<Act> {
        let (title, body) = if picked.is_from_phone() {
            ("gui-android-strange", "gui-android-strange-body")
        } else {
            ("gui-android-unknown", "gui-android-unknown-body")
        };
        widgets::banner(
            ui,
            Tone::Warn,
            icon::WARNING_CIRCLE,
            &self.tr.t(title),
            &self.tr.t(body),
            None,
        );
        ui.add_space(theme::S3);
        let version = [("version", &*picked.version().name)];
        fact(
            ui,
            icon::PACKAGE,
            &self.tr.f("gui-android-discord", &version),
        );
        ui.add_space(theme::S1);
        match picked.certificate() {
            Ok(certificate) => {
                widgets::caption(ui, self.tr.t("gui-android-unknown-certificate"));
                let font = egui::FontId::monospace(theme::T_CAPTION);
                widgets::text(ui, certificate, font, color::MUTED);
            }
            Err(why) => {
                let why = [("why", why)];
                widgets::caption(ui, self.tr.f("gui-android-unknown-unreadable", &why));
            }
        }
        ui.add_space(theme::S4);
        let cancel = self.tr.t("gui-cancel");
        let go = self.tr.t(if picked.is_from_phone() {
            "gui-android-strange-go"
        } else {
            "gui-android-unknown-go"
        });
        let buttons = vec![
            Button::new(&cancel, Kind::Primary),
            Button::new(&go, Kind::Ghost),
        ];
        match button_row(ui, buttons)? {
            0 => Some(Act::Restart),
            _ => Some(Act::UseAnyway),
        }
    }

    /// First what was being done.
    fn android_recovery(&self, ui: &mut egui::Ui, first: Put) -> Option<Act> {
        ui.add_space(theme::S4);
        let finish = self.tr.t("gui-android-finish");
        let back = self.tr.t("gui-android-put-back");
        let mut puts = [Put::PhoeCord, Put::Original];
        if first == Put::Original {
            puts.reverse();
        }
        let again = self.tr.t("gui-check-again");
        let buttons = puts.iter().enumerate().map(|(i, put)| {
            let kind = if i == 0 {
                Kind::Primary
            } else {
                Kind::Secondary
            };
            match put {
                Put::PhoeCord => Button::new(&finish, kind).icon(icon::DOWNLOAD_SIMPLE),
                Put::Original => Button::new(&back, kind).icon(icon::ARROW_COUNTER_CLOCKWISE),
            }
        });
        let again = Button::new(&again, Kind::Ghost).icon(icon::ARROWS_CLOCKWISE);
        let buttons = buttons.chain([again]).collect();
        button_row(ui, buttons).map(|i| puts.get(i).map_or(Act::Restart, |put| Act::Recover(*put)))
    }

    fn android_again(&self, ui: &mut egui::Ui) -> Option<Act> {
        ui.add_space(theme::S4);
        let again = self.tr.t("gui-check-again");
        let button = Button::new(&again, Kind::Secondary).icon(icon::ARROWS_CLOCKWISE);
        button_row(ui, vec![button]).map(|_| Act::Restart)
    }

    fn android_working(&self, ui: &mut egui::Ui, step: Step) -> Option<Act> {
        let title = if self.android.updating && self.android.putting == Put::PhoeCord {
            "gui-android-update"
        } else {
            putting_title(self.android.putting)
        };
        self.android_step(ui, 3, title);
        let part = |done: u64, total: u64| match total {
            0 => None,
            _ => Some(done as f32 / total as f32),
        };
        let mb = |bytes: u64| (bytes / MB).to_string();
        let (key, done, vars) = match step {
            Step::Copying { done, total } => (
                "gui-android-copying",
                part(done, total),
                Some((mb(done), mb(total))),
            ),
            Step::Reading => ("gui-android-reading", None, None),
            Step::Checking { done, total } => (
                "gui-android-checking",
                part(done as u64, total as u64),
                Some((done.to_string(), total.to_string())),
            ),
            Step::Patching { done, total } => (
                "gui-android-patching",
                part(done as u64, total as u64),
                Some((done.to_string(), total.to_string())),
            ),
            Step::Sending { done, total } => (
                "gui-android-sending",
                part(done, total),
                Some((mb(done), mb(total))),
            ),
            Step::Installing => ("gui-android-installing", None, None),
            Step::Removing => ("gui-android-removing", None, None),
        };
        let line = match &vars {
            Some((done, total)) => self.tr.f(key, &[("done", done), ("total", total)]),
            None => self.tr.t(key),
        };
        match done {
            Some(done) => {
                let id = Id::new(("android-bar", key));
                let shown = motion::tween(ui.ctx(), id, done, dur::SMALL, motion::out_cubic);
                bar(ui, shown, &line);
            }
            None => indeterminate(ui, &ui.ctx().clone()),
        }
        ui.add_space(theme::S2);
        widgets::muted(ui, line);
        ui.add_space(theme::S4);
        if matches!(step, Step::Installing | Step::Removing) {
            widgets::text(
                ui,
                self.tr.t("gui-android-stay"),
                theme::semibold(theme::T_CAPTION),
                color::WARN,
            );
            return None;
        }
        let cancel = self.tr.t("gui-cancel");
        let button = Button::new(&cancel, Kind::Ghost)
            .icon(icon::X)
            .enabled(!self.android.cancel.is_cancelled());
        button_row(ui, vec![button]).map(|_| Act::Cancel)
    }

    fn android_done(&self, ui: &mut egui::Ui, done: Done) -> Option<Act> {
        let (title, body) = match done {
            Done::Installed => ("gui-android-done", "gui-android-done-sign-in"),
            Done::Updated => ("gui-android-updated", "gui-android-updated-body"),
            Done::PutBack => ("gui-android-restored", "gui-android-restored-body"),
        };
        widgets::banner(
            ui,
            Tone::Ok,
            icon::CHECK_CIRCLE,
            &self.tr.t(title),
            &self.tr.t(body),
            None,
        );
        if done == Done::Installed {
            ui.add_space(theme::S3);
            widgets::muted(ui, self.tr.t("gui-android-done-key"));
        }
        self.android_again(ui)
    }

    fn android_failed(&self, ui: &mut egui::Ui, failure: &Failure) -> Option<Act> {
        let title = if failure.removed {
            "gui-android-failed-removed"
        } else if matches!(failure.problem, Problem::Unclear(_)) {
            "gui-android-unclear"
        } else {
            "gui-android-failed"
        };
        widgets::banner(
            ui,
            Tone::Danger,
            icon::WARNING_CIRCLE,
            &self.tr.t(title),
            &self.android_problem(&failure.problem),
            None,
        );
        if failure.removed {
            ui.add_space(theme::S3);
            widgets::body(ui, self.tr.t("gui-android-failed-removed-body"));
            if self.android.seen_gone {
                return self.android_recovery(ui, self.android.putting);
            }
            // Discord may be there all the same, or the new one. The page looks by itself.
            ui.add_space(theme::S2);
            widgets::muted(ui, self.tr.t("gui-android-failed-look"));
            ui.add_space(theme::S4);
            let again = self.tr.t("gui-check-again");
            let button = Button::new(&again, Kind::Secondary)
                .icon(icon::ARROWS_CLOCKWISE)
                .enabled(!self.android.looking);
            return button_row(ui, vec![button]).map(|_| Act::Restart);
        }
        // What files can mend, or other files.
        if matches!(
            failure.problem,
            Problem::NoOriginal { .. } | Problem::Files(_)
        ) {
            ui.add_space(theme::S4);
            let choose = self.tr.t("gui-android-files-choose");
            let again = self.tr.t("gui-check-again");
            let buttons = vec![
                Button::new(&choose, Kind::Secondary).icon(icon::FOLDER_OPEN),
                Button::new(&again, Kind::Secondary).icon(icon::ARROWS_CLOCKWISE),
            ];
            return button_row(ui, buttons).map(|i| match i {
                0 => Act::PickFiles,
                _ => Act::Restart,
            });
        }
        self.android_again(ui)
    }

    /// Plain words for what went wrong, with what to do next.
    fn android_problem(&self, problem: &Problem) -> String {
        let why = |key: &str, why: &str| self.tr.f(key, &[("why", why)]);
        let key = match problem {
            Problem::NotAuthorized => "gui-android-err-not-authorized",
            Problem::Busy => "gui-android-err-busy",
            Problem::NoDriver(e) => return why("gui-android-err-driver", e),
            Problem::NoAccess(e) => {
                let key = match Os::current() {
                    Os::Windows => "gui-android-err-access-windows",
                    Os::Linux => "gui-android-err-access-linux",
                    Os::MacOs => "gui-android-err-gone",
                };
                return why(key, e);
            }
            Problem::Gone(e) => return why("gui-android-err-gone", e),
            Problem::TooOld(v) => {
                return self.tr.f("gui-android-err-too-old", &[("version", v)]);
            }
            Problem::NotArm64 => "gui-android-err-arm64",
            Problem::NoDiscord => "gui-android-err-no-discord",
            Problem::SystemDiscord => "gui-android-err-system",
            Problem::NoOriginal { version, folder } => {
                let folder = folder.display().to_string();
                let vars = [("version", &**version), ("folder", &*folder)];
                return self.tr.f("gui-android-err-no-original", &vars);
            }
            Problem::Files(bad) => return self.android_bad_files(bad),
            Problem::Unclear(e) => return why("gui-android-err-unclear", e),
            Problem::OtherProfile => "gui-android-err-other-profile",
            Problem::Nameless => "gui-android-err-nameless",
            Problem::Changed => "gui-android-err-changed",
            Problem::PhoneSpace { need, free } => {
                let need = need.div_ceil(MB).to_string();
                let Some(free) = free else {
                    return self.tr.f("gui-android-err-space", &[("need", &need)]);
                };
                let free = (free / MB).to_string();
                let vars = [("need", &*need), ("free", &*free)];
                return self.tr.f("gui-android-err-space-free", &vars);
            }
            Problem::ComputerSpace => "gui-android-err-computer-space",
            Problem::NoLoader(path) => {
                let path = path.display().to_string();
                return self.tr.f("gui-android-err-loader", &[("path", &path)]);
            }
            Problem::Patcher(e) => return why("gui-android-err-patcher", e),
            Problem::Refused(refusal) => {
                let vars = [("code", said(refusal))];
                return self.tr.f(refused_key(&refusal.code), &vars);
            }
            Problem::NotRemoved(refusal) => {
                let vars = [("code", said(refusal))];
                return self.tr.f("gui-android-err-not-removed", &vars);
            }
            Problem::Answer(e) => return why("gui-android-err-answer", e),
            Problem::File(e) => return why("gui-android-err-file", e),
            Problem::Cancelled => "gui-android-err-cancelled",
        };
        self.tr.t(key)
    }

    /// Why the user's files are not taken.
    fn android_bad_files(&self, bad: &BadFiles) -> String {
        let file = |key: &str, file: &str| self.tr.f(key, &[("file", file)]);
        let (key, name, why) = match bad {
            BadFiles::NotApk { file, why } => ("gui-android-bad-not-apk", file, why),
            BadFiles::Signature { file, why } => ("gui-android-bad-signature", file, why),
            BadFiles::NotDiscord(name) => return file("gui-android-bad-package", name),
            BadFiles::Patched(name) => return file("gui-android-bad-patched", name),
            BadFiles::MixedCertificates(name) => {
                return file("gui-android-bad-mixed-signers", name);
            }
            BadFiles::Twice(name) => return file("gui-android-bad-twice", name),
            BadFiles::Missing(name) => return file("gui-android-bad-missing", name),
            BadFiles::TooLarge => return self.tr.t("gui-android-bad-large"),
            BadFiles::MixedVersions => return self.tr.t("gui-android-bad-mixed-versions"),
            BadFiles::NoBase => return self.tr.t("gui-android-bad-no-base"),
            BadFiles::NoArm64 => return self.tr.t("gui-android-bad-no-arm64"),
            BadFiles::Older { files, phone } => {
                let vars = [("files", &**files), ("phone", &**phone)];
                return self.tr.f("gui-android-bad-older", &vars);
            }
        };
        self.tr.f(key, &[("file", name), ("why", why)])
    }

    /// Where the signing key is, and a copy of it for the user.
    fn android_key(&mut self, ui: &mut egui::Ui) {
        ui.ctx()
            .data_mut(|d| d.insert_temp(Id::new("setting-n"), 0usize));
        let title = self.tr.t("gui-android-key");
        let hint = self.tr.t("gui-android-key-hint");
        self.setting(ui, &title, &hint, |app, ui| {
            let key = app.android.keystore().to_path_buf();
            let made = key.is_file();
            widgets::text(
                ui,
                key.display().to_string(),
                egui::FontId::monospace(theme::T_CAPTION),
                color::MUTED,
            );
            ui.add_space(theme::S1);
            if !made {
                widgets::caption(ui, app.tr.t("gui-android-key-none"));
                return;
            }
            widgets::caption(ui, app.tr.t("gui-android-key-private"));
            ui.add_space(theme::S2);
            let save = app.tr.t("gui-android-key-save");
            let button = Button::new(&save, Kind::Secondary).icon(icon::KEY);
            if button_row(ui, vec![button]).is_none() {
                return;
            }
            let Some(to) = rfd::FileDialog::new()
                .set_title(app.tr.t("gui-android-key-save"))
                .set_file_name("phoecord-android-signing.jks")
                .save_file()
            else {
                return;
            };
            let (text, tone) = match export_key(&key, &to) {
                Ok(()) => (app.tr.t("gui-android-key-saved"), Tone::Ok),
                Err(e) => (app.tr.f("gui-pkg-err-io", &[("why", &e)]), Tone::Danger),
            };
            app.toast(ui.ctx(), text, tone);
        });
    }

    /// Exactly what the user loses. `false` closes it.
    pub(crate) fn android_replace_dialog(&mut self, ui: &mut egui::Ui) -> bool {
        // The closing dialog is drawn a few more times after the work began.
        let ready = match &self.android.page {
            Page::Replace(ready) => {
                let kept = if ready.is_discords {
                    "gui-android-replace-kept"
                } else if ready.is_from_phone() {
                    "gui-android-replace-kept-strange"
                } else {
                    "gui-android-replace-kept-files"
                };
                Some((ready.version().name.clone(), ready.other_key, kept))
            }
            _ => None,
        };
        let (version, other_key, replace_kept) =
            ready.unwrap_or((String::new(), false, "gui-android-replace-kept"));
        let back = match &self.android.page {
            Page::Replace(ready) => ready.put,
            _ => self.android.putting,
        } == Put::Original;
        let (body, kept, go) = if back {
            (
                "gui-android-back-body",
                "gui-android-back-kept",
                "gui-android-back-go",
            )
        } else if other_key {
            (
                "gui-android-replace-other-key",
                replace_kept,
                "gui-android-replace-go",
            )
        } else {
            (
                "gui-android-replace-body",
                replace_kept,
                "gui-android-replace-go",
            )
        };
        widgets::title(ui, self.tr.t("gui-android-replace-title"));
        ui.add_space(theme::S2);
        if !back {
            widgets::text(
                ui,
                self.tr.t("gui-android-replace-beta"),
                theme::semibold(theme::T_BODY),
                color::WARN,
            );
            ui.add_space(theme::S2);
        }
        widgets::body(ui, self.tr.t(body));
        ui.add_space(theme::S2);
        let mut lost = vec![
            "gui-android-replace-signed-out",
            "gui-android-replace-data",
            "gui-android-replace-profiles",
        ];
        if !back {
            lost.push("gui-android-replace-store");
        }
        for key in lost {
            ui.horizontal_top(|ui| {
                widgets::body(ui, "•");
                widgets::body(ui, self.tr.t(key));
            });
        }
        ui.add_space(theme::S3);
        widgets::muted(ui, self.tr.f(kept, &[("version", &version)]));
        ui.add_space(theme::S5);
        let go = self.tr.t(go);
        let cancel = self.tr.t("gui-cancel");
        match button_row(
            ui,
            vec![
                Button::new(&cancel, Kind::Primary),
                Button::new(&go, Kind::Danger).icon(icon::TRASH),
            ],
        ) {
            Some(1) => {
                self.android.replace(&self.backend);
                false
            }
            Some(_) => false,
            None => true,
        }
    }
}

fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(color::SURFACE)
        .stroke(theme::stroke(1.0, color::LINE))
        .corner_radius(theme::radius(theme::R_TILE))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// The headline of the work.
fn putting_title(put: Put) -> &'static str {
    match put {
        Put::PhoeCord => "gui-android-install",
        Put::Original => "gui-android-put-back",
    }
}

/// Something that was found: an icon and a line.
fn fact(ui: &mut egui::Ui, icon: &str, text: &str) {
    ui.horizontal(|ui| {
        widgets::text(ui, icon, theme::icon(18.0), color::ROSE);
        widgets::body(ui, text);
    });
}

/// The phone's own code, or its words when it gave none.
fn said(refusal: &Refusal) -> &str {
    if refusal.code.is_empty() {
        &refusal.text
    } else {
        &refusal.code
    }
}

/// The refusals people can do something about.
fn refused_key(code: &str) -> &'static str {
    match code {
        "INSTALL_FAILED_USER_RESTRICTED" | "INSTALL_FAILED_ABORTED" => {
            "gui-android-err-refused-user"
        }
        "INSTALL_FAILED_VERIFICATION_FAILURE" | "INSTALL_FAILED_VERIFICATION_TIMEOUT" => {
            "gui-android-err-refused-protect"
        }
        _ => "gui-android-err-refused",
    }
}
