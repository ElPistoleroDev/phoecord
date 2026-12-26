//! The Android page's state and its background work. The steps themselves are in
//! `phoecord-android-install`; the page is drawn by `tabs/android.rs`.

use crate::backend::{Backend, Mode, Msg};
use phoecord_android_install::{
    Adb, Cancel, DISCORD_CERTIFICATE, Discord, Failure, Found, Installer, Look, Outcome, PhoneId,
    Phones, Picked, Problem, Put, Ready, Run, Step, default_keystore,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// PhoeCord's library for the phone. The releases do not carry it yet; the page is hidden without
/// it (`docs/phase-5/README.md`, 5.4.4).
const LOADER: &str = "libpcl.so";
const LOADER_VAR: &str = "PHOECORD_ANDROID_LOADER";

/// What the page shows.
#[derive(Default)]
pub enum Page {
    /// No phone yet, or several to choose from.
    #[default]
    Connect,
    Opening,
    Phone(Look),
    Working(Step),
    /// A Discord, on the phone or from files, that is not signed as Discord's is known to be.
    Unknown(Picked),
    /// Patched and accepted by the phone, but Discord has to be removed first.
    Replace(Ready),
    Done(Done),
    Failed(Failure),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Done {
    /// Discord was replaced: the user has to sign in again.
    Installed,
    Updated,
    PutBack,
}

/// What the background work reports.
#[derive(Debug)]
pub enum Event {
    List(Result<Vec<Found>, Problem>),
    Looked(Result<Look, Problem>),
    Step(Step),
    Installed(Result<Outcome, Problem>),
    /// After the user agreed, now or in an earlier run that was interrupted.
    Replaced(Result<(), Failure>),
}

pub struct State {
    /// The page is offered.
    pub available: bool,
    pub page: Page,
    pub found: Vec<Found>,
    /// The phones could not be listed.
    pub list_problem: Option<Problem>,
    pub chosen: Option<PhoneId>,
    /// What the work puts on the phone, also after it failed.
    pub putting: Put,
    /// The work is an update of the PhoeCord that is on the phone.
    pub updating: bool,
    /// The page has just come to `Page::Replace`: the question is opened once.
    pub ask: bool,
    /// Discord went, or may have, and no phone has been looked at since.
    removed: bool,
    /// A look after such a failure saw that Discord is gone: only now is there something to finish.
    pub seen_gone: bool,
    /// That look is under way. The page keeps showing the failure.
    pub looking: bool,
    /// The work finishes an earlier one.
    recovering: bool,
    pub cancel: Arc<Cancel>,
    installer: Installer,
    phones: Option<Arc<dyn Phones>>,
    listing: bool,
    listed_at: Option<f64>,
}

/// Seconds between two looks at what is connected.
const EVERY: f64 = 1.5;

impl State {
    pub fn new(mode: &Mode) -> State {
        let paths = mode.paths();
        let data = paths.data.join("android");
        // A dry run and a portable copy keep to their own folder.
        let keystore = if mode.is_dry() || mode.portable() {
            None
        } else {
            default_keystore().ok()
        };
        let loader = loader();
        State {
            available: loader.is_some(),
            page: Page::Connect,
            found: Vec::new(),
            list_problem: None,
            chosen: None,
            putting: Put::PhoeCord,
            updating: false,
            ask: false,
            removed: false,
            seen_gone: false,
            looking: false,
            recovering: false,
            cancel: Arc::default(),
            phones: (!mode.is_dry()).then(|| Arc::new(Adb::new(&data)) as Arc<dyn Phones>),
            installer: Installer {
                keystore: keystore.unwrap_or_else(|| paths.data.join("android-signing.jks")),
                data,
                loader: loader.unwrap_or_else(|| LOADER.into()),
                certificate: DISCORD_CERTIFICATE.into(),
            },
            listing: false,
            listed_at: None,
        }
    }

    pub fn keystore(&self) -> &Path {
        &self.installer.keystore
    }

    pub fn busy(&self) -> bool {
        matches!(self.page, Page::Working(_))
    }

    /// Looks what is connected when it is time. Returns whether the page has to look again later.
    pub fn poll(&mut self, backend: &Backend, now: f64) -> bool {
        if self.looking || matches!(self.page, Page::Opening | Page::Working(_)) {
            return false;
        }
        if !self.listing && self.listed_at.is_none_or(|at| now - at >= EVERY) {
            self.listing = true;
            self.listed_at = Some(now);
            let phones = self.phones.clone();
            backend.spawn_job("android-list", move || {
                let list = phones.map_or_else(|| Ok(vec![demo_phone()]), |phones| phones.list());
                Some(Msg::Android(Event::List(list)))
            });
        }
        true
    }

    /// Takes a report. The phone to open next, if it is clear which.
    pub fn handle(&mut self, event: Event) -> Option<PhoneId> {
        match event {
            Event::List(list) => {
                self.listing = false;
                match list {
                    Ok(found) => {
                        self.found = found;
                        self.list_problem = None;
                    }
                    Err(problem) => {
                        self.found.clear();
                        self.list_problem = Some(problem);
                    }
                }
                let there = |id: &PhoneId| self.found.iter().any(|f| f.id == *id);
                if self.chosen.as_ref().is_some_and(|id| !there(id)) {
                    self.chosen = None;
                    // It may come back with another state.
                    self.seen_gone = false;
                    // Work and its results stay on the page; a phone that is gone does not.
                    if matches!(self.page, Page::Phone(_)) {
                        self.page = Page::Connect;
                    }
                }
                if self.may_be_gone() {
                    if self.seen_gone {
                        return None;
                    }
                    // The error does not say what is on the phone. The same phone, if it is there.
                    let chosen = self
                        .found
                        .iter()
                        .find(|f| Some(&f.id) == self.chosen.as_ref());
                    if let Some(found) = chosen {
                        return (!found.unauthorized).then(|| found.id.clone());
                    }
                } else if !matches!(self.page, Page::Connect) {
                    return None;
                }
                match &self.found[..] {
                    [one] if !one.unauthorized => Some(one.id.clone()),
                    _ => None,
                }
            }
            Event::Looked(result) => {
                if std::mem::take(&mut self.looking) {
                    match &result {
                        // The page says why, and now it can offer to finish.
                        Ok(look) if matches!(look.state, Discord::Waiting(..)) => {
                            self.seen_gone = true;
                            return None;
                        }
                        // Discord is there: this is a look like any other.
                        Ok(_) => {}
                        Err(Problem::SystemDiscord) => self.removed = false,
                        // Still not known. The next list tries again.
                        Err(_) => return None,
                    }
                }
                self.page = match result {
                    Ok(look) => {
                        self.removed = false;
                        Page::Phone(look)
                    }
                    Err(problem) => Page::Failed(Failure {
                        problem,
                        removed: self.removed,
                    }),
                };
                None
            }
            Event::Step(step) => {
                if self.busy() {
                    self.page = Page::Working(step);
                }
                None
            }
            Event::Installed(Ok(Outcome::Installed)) => self.done(match self.putting {
                Put::PhoeCord => Done::Updated,
                Put::Original => Done::PutBack,
            }),
            Event::Installed(Ok(Outcome::MustReplace(ready))) => {
                self.page = Page::Replace(ready);
                self.ask = true;
                None
            }
            Event::Installed(Ok(Outcome::Unknown(picked))) => {
                self.page = Page::Unknown(picked);
                None
            }
            Event::Installed(Err(problem)) => self.fail(problem.into()),
            Event::Replaced(Ok(())) => self.done(match self.putting {
                Put::PhoeCord => Done::Installed,
                Put::Original => Done::PutBack,
            }),
            Event::Replaced(Err(failure)) => self.fail(failure),
        }
    }

    fn done(&mut self, done: Done) -> Option<PhoneId> {
        self.page = Page::Done(done);
        self.removed = false;
        None
    }

    fn fail(&mut self, failure: Failure) -> Option<PhoneId> {
        self.removed = failure.removed;
        self.seen_gone = false;
        // There was nothing to finish: the page shows what the phone has instead.
        if self.recovering && failure.problem == Problem::Changed {
            self.page = Page::Connect;
            return self.chosen.clone();
        }
        self.page = Page::Failed(failure);
        // Stopped by the user: back to what the phone has now.
        match &self.page {
            Page::Failed(Failure {
                problem: Problem::Cancelled,
                ..
            }) => {
                self.page = Page::Connect;
                self.chosen.clone()
            }
            _ => None,
        }
    }

    /// The page shows a failure after which Discord may be gone.
    fn may_be_gone(&self) -> bool {
        matches!(&self.page, Page::Failed(failure) if failure.removed)
    }

    /// Back to the start: the phone is looked at anew.
    pub fn restart(&mut self) {
        self.page = Page::Connect;
        self.chosen = None;
        self.listed_at = None;
    }

    /// What the page shows while the phone is looked at.
    fn opening(&mut self, id: PhoneId) {
        if self.may_be_gone() {
            self.looking = true;
        } else {
            self.page = Page::Opening;
        }
        self.chosen = Some(id);
    }

    pub fn open(&mut self, backend: &Backend, id: PhoneId) {
        self.opening(id.clone());
        self.cancel = Arc::default();
        let (phones, installer) = (self.phones.clone(), self.installer.clone());
        let cancel = self.cancel.clone();
        backend.spawn_job("android-look", move || {
            let look = match phones {
                Some(phones) => phones
                    .open(&id, &cancel)
                    .and_then(|mut phone| installer.look(phone.as_mut(), &cancel)),
                None => Ok(demo_look(false)),
            };
            Some(Msg::Android(Event::Looked(look)))
        });
    }

    pub fn install(&mut self, backend: &Backend) {
        self.putting = Put::PhoeCord;
        self.updating = has_phoecord(&self.page);
        let first = Step::Copying { done: 0, total: 0 };
        self.work(
            backend,
            first,
            |installer, phone, run| installer.install(phone, run),
            Event::Installed,
        );
    }

    /// A newer Discord from the user's files.
    pub fn update_from(&mut self, backend: &Backend, files: Vec<PathBuf>) {
        // After a failure the phone may be in another port.
        self.find_again();
        self.putting = Put::PhoeCord;
        self.updating = true;
        self.work(
            backend,
            Step::Reading,
            move |installer, phone, run| installer.update_from(phone, &files, run),
            Event::Installed,
        );
    }

    /// The user takes this Discord as it is.
    pub fn use_anyway(&mut self, backend: &Backend) {
        self.find_again();
        let Page::Unknown(picked) = std::mem::take(&mut self.page) else {
            return;
        };
        self.work(
            backend,
            Step::Patching { done: 0, total: 0 },
            move |installer, phone, run| installer.use_anyway(phone, picked, run),
            Event::Installed,
        );
    }

    /// Discord's own copy in place of PhoeCord's: up to the question.
    pub fn restore(&mut self, backend: &Backend) {
        self.putting = Put::Original;
        self.work(
            backend,
            Step::Sending { done: 0, total: 0 },
            |installer, phone, run| installer.restore(phone, run),
            Event::Installed,
        );
    }

    /// The user agreed to lose what is on the phone.
    pub fn replace(&mut self, backend: &Backend) {
        self.find_again();
        let Page::Replace(ready) = std::mem::take(&mut self.page) else {
            return;
        };
        self.putting = ready.put;
        self.updating = false;
        let first = Step::Sending { done: 0, total: 0 };
        self.work(
            backend,
            first,
            move |installer, phone, run| installer.replace(phone, &ready, run),
            Event::Replaced,
        );
    }

    pub fn recover(&mut self, backend: &Backend, put: Put) {
        if !self.find_again() {
            // The user has to say which; the note on the disk says what it waits for.
            return self.restart();
        }
        self.putting = put;
        self.updating = false;
        let first = Step::Sending { done: 0, total: 0 };
        self.work(
            backend,
            first,
            move |installer, phone, run| installer.recover(phone, put, run).map_err(Recovery),
            // Discord is gone already, so not reaching the phone changes nothing about that.
            |result: Result<(), Recovery>| Event::Replaced(result.map_err(|r| r.0)),
        );
        self.recovering = true;
    }

    /// The phone may have been unplugged since, and be in another port now. Whether it is the same
    /// one is checked by its serial number before anything is done to it.
    fn find_again(&mut self) -> bool {
        if self.chosen.is_none()
            && let [one] = &self.found[..]
        {
            self.chosen = Some(one.id.clone());
        }
        self.chosen.is_some()
    }

    fn work<T: 'static, E: From<Problem> + 'static>(
        &mut self,
        backend: &Backend,
        first: Step,
        job: impl FnOnce(
            &Installer,
            &mut dyn phoecord_android_install::Phone,
            &mut Run<'_>,
        ) -> Result<T, E>
        + Send
        + 'static,
        done: impl FnOnce(Result<T, E>) -> Event + Send + 'static,
    ) {
        self.page = Page::Working(first);
        self.recovering = false;
        self.cancel = Arc::default();
        let (phones, installer) = (self.phones.clone(), self.installer.clone());
        let (id, cancel) = (self.chosen.clone(), self.cancel.clone());
        backend.spawn("android-install", move |b| {
            let mut last = first;
            let mut report = |step| {
                if is_news(last, step) {
                    last = step;
                    b.send(Msg::Android(Event::Step(step)));
                }
            };
            let mut run = Run {
                cancel: &cancel,
                report: &mut report,
            };
            let result = match (&phones, &id) {
                (Some(phones), Some(id)) => phones
                    .open(id, &cancel)
                    .map_err(E::from)
                    .and_then(|mut phone| job(&installer, phone.as_mut(), &mut run)),
                (Some(_), None) => Err(Problem::Gone("no phone is chosen".into()).into()),
                (None, _) => Err(demo_work(&mut run).into()),
            };
            b.send(Msg::Android(done(result)));
        });
    }

    /// Debug pictures (`crate::devshot`): the page in a state that needs a real phone.
    #[cfg(debug_assertions)]
    pub fn pretend(&mut self, what: &str) {
        use phoecord_android_install::{BadFiles, Refusal};
        self.available = true;
        // No list may change the page.
        self.listing = true;
        let refused = |code: &str| {
            Problem::Refused(Refusal {
                code: code.into(),
                text: String::new(),
            })
        };
        let half = Step::Sending {
            done: 131_000_000,
            total: 262_000_000,
        };
        self.seen_gone = what == "removed";
        if matches!(what, "back" | "replace-back") {
            self.putting = Put::Original;
        }
        self.page = match what {
            "several" => {
                let mut other = demo_phone();
                other.id = PhoneId::Server("R58N12ABCDE".into());
                other.name = "SM S911B".into();
                self.found = vec![demo_phone(), other];
                Page::Connect
            }
            "opening" => Page::Opening,
            "phone" => Page::Phone(demo_look(false)),
            "update" => Page::Phone(demo_look(true)),
            "waiting" => {
                let mut look = demo_look(false);
                if let Discord::Installed { version, .. } = look.state {
                    look.state = Discord::Waiting(version, Put::PhoeCord);
                }
                Page::Phone(look)
            }
            "back" => {
                let mut look = demo_look(true);
                if let Discord::Installed { version, .. } = look.state {
                    look.state = Discord::Waiting(version, Put::Original);
                }
                Page::Phone(look)
            }
            "working" => Page::Working(half),
            "checking" => Page::Working(Step::Checking { done: 2, total: 4 }),
            "files" => Page::Failed(Problem::Files(BadFiles::NoArm64).into()),
            "unclear" => Page::Failed(Problem::Unclear("not connected".into()).into()),
            "removing" => Page::Working(Step::Removing),
            "done" => Page::Done(Done::Installed),
            "refused" => Page::Failed(refused("INSTALL_FAILED_USER_RESTRICTED").into()),
            "removed" | "cut" => Page::Failed(Failure {
                problem: Problem::Gone("the phone does not answer".into()),
                removed: true,
            }),
            _ => Page::Connect,
        };
    }
}

/// A failure of `Installer::recover`. A problem before it, such as a phone that can't be opened, is
/// one too.
struct Recovery(Failure);

impl From<Problem> for Recovery {
    fn from(problem: Problem) -> Self {
        Self(Failure {
            problem,
            removed: true,
        })
    }
}

fn has_phoecord(page: &Page) -> bool {
    let Page::Phone(look) = page else {
        return false;
    };
    matches!(look.state, Discord::Installed { patched: true, .. })
}

/// A step worth drawing: another one, or a percent more of the same.
fn is_news(last: Step, now: Step) -> bool {
    let percent = |done: u64, total: u64| (done * 100).checked_div(total);
    match (last, now) {
        (Step::Copying { done: a, total: b }, Step::Copying { done: c, total: d })
        | (Step::Sending { done: a, total: b }, Step::Sending { done: c, total: d }) => {
            percent(a, b) != percent(c, d)
        }
        (last, now) => last != now,
    }
}

/// `PHOECORD_ANDROID_LOADER`, or beside this program and where its packages keep libraries.
fn loader() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(LOADER_VAR).filter(|path| !path.is_empty()) {
        return Some(PathBuf::from(path)).filter(|path| path.is_file());
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    [".", "../Resources", "../lib/phoecord-installer"]
        .iter()
        .map(|place| dir.join(place).join(LOADER))
        .find(|path| path.is_file())
}

/// Copies the key to where the user wants it. Never onto itself, which would empty it.
pub fn export_key(key: &Path, to: &Path) -> Result<(), String> {
    let same = to
        .canonicalize()
        .ok()
        .is_some_and(|to| key.canonicalize().is_ok_and(|key| key == to));
    if same {
        return Ok(());
    }
    std::fs::copy(key, to).map(drop).map_err(|e| e.to_string())
}

fn demo_phone() -> Found {
    Found {
        id: PhoneId::Server("dry-run".into()),
        name: "Pixel 8 (dry run)".into(),
        unauthorized: false,
    }
}

fn demo_look(patched: bool) -> Look {
    Look {
        phone: "Google Pixel 8 (dry run)".into(),
        android: "15".into(),
        state: Discord::Installed {
            version: phoecord_android_install::Version {
                code: 359_024,
                name: "359.24 - Stable".into(),
            },
            patched,
        },
    }
}

/// `--dry-run`: some seconds of progress, and an end that changes nothing.
fn demo_work(run: &mut Run<'_>) -> Problem {
    let total = 262_000_000;
    for part in 0..=40 {
        if run.cancel.is_cancelled() {
            return Problem::Cancelled;
        }
        std::thread::sleep(Duration::from_millis(60));
        let done = total * part / 40;
        (run.report)(Step::Copying { done, total });
    }
    Problem::Gone("dry run".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> (tempfile::TempDir, State) {
        let dir = tempfile::tempdir().unwrap();
        let mode = Mode {
            sandbox: Some(dir.path().into()),
            ..Default::default()
        };
        let state = State::new(&mode);
        assert!(state.installer.keystore.starts_with(dir.path()));
        assert!(state.phones.is_none(), "a dry run never looks for a phone");
        (dir, state)
    }

    fn phone(serial: &str) -> Found {
        Found {
            id: PhoneId::Server(serial.into()),
            name: String::new(),
            unauthorized: false,
        }
    }

    #[test]
    fn one_phone_is_opened_and_of_several_none() {
        let (_dir, mut state) = state();
        assert!(state.handle(Event::List(Ok(vec![]))).is_none());
        let two = vec![phone("a"), phone("b")];
        assert!(state.handle(Event::List(Ok(two))).is_none());
        assert_eq!(
            state.handle(Event::List(Ok(vec![phone("a")]))),
            Some(phone("a").id)
        );
        let mut waiting = phone("a");
        waiting.unauthorized = true;
        assert!(state.handle(Event::List(Ok(vec![waiting]))).is_none());
        assert!(state.handle(Event::List(Err(Problem::Busy))).is_none());
        assert_eq!(state.list_problem, Some(Problem::Busy));
    }

    #[test]
    fn a_phone_that_is_unplugged_leaves_the_page_but_not_its_failure() {
        let (_dir, mut state) = state();
        state.chosen = Some(phone("a").id);
        state.page = Page::Phone(demo_look(false));
        state.handle(Event::List(Ok(vec![phone("a"), phone("b")])));
        assert!(matches!(state.page, Page::Phone(_)));
        state.handle(Event::List(Ok(vec![])));
        assert!(matches!(state.page, Page::Connect));

        let failure = Failure {
            problem: Problem::Gone(String::new()),
            removed: true,
        };
        state.chosen = Some(phone("a").id);
        state.page = Page::Working(Step::Removing);
        state.handle(Event::Replaced(Err(failure)));
        state.handle(Event::List(Ok(vec![])));
        assert!(matches!(&state.page, Page::Failed(f) if f.removed));
        assert!(!state.busy());
    }

    #[test]
    fn a_phone_that_comes_back_in_another_port_is_taken() {
        let (_dir, mut state) = state();
        state.page = Page::Working(Step::Removing);
        state.handle(Event::List(Ok(vec![phone("b")])));
        assert!(state.find_again());
        assert_eq!(state.chosen, Some(phone("b").id));
        state.chosen = None;
        state.handle(Event::List(Ok(vec![phone("a"), phone("b")])));
        assert!(!state.find_again());
    }

    #[test]
    fn stopping_goes_back_to_the_phone() {
        let (_dir, mut state) = state();
        state.chosen = Some(phone("a").id);
        state.page = Page::Working(Step::Installing);
        let next = state.handle(Event::Installed(Err(Problem::Cancelled)));
        assert_eq!(next, Some(phone("a").id));
        // A report that was on its way does not bring the work back.
        state.page = Page::Opening;
        state.handle(Event::Step(Step::Removing));
        assert!(matches!(state.page, Page::Opening));
    }

    #[test]
    fn the_end_says_what_was_put_on_the_phone() {
        let (_dir, mut state) = state();
        for (put, installed, replaced) in [
            (Put::PhoeCord, Done::Updated, Done::Installed),
            (Put::Original, Done::PutBack, Done::PutBack),
        ] {
            state.putting = put;
            state.handle(Event::Installed(Ok(Outcome::Installed)));
            assert!(matches!(state.page, Page::Done(done) if done == installed));
            state.handle(Event::Replaced(Ok(())));
            assert!(matches!(state.page, Page::Done(done) if done == replaced));
        }
    }

    #[test]
    fn the_question_opens_once_and_not_with_every_list() {
        let (_dir, mut state) = state();
        let ready = Ready::sample(Put::PhoeCord);
        state.handle(Event::Installed(Ok(Outcome::MustReplace(ready))));
        assert!(std::mem::take(&mut state.ask));
        for _ in 0..3 {
            state.handle(Event::List(Ok(vec![phone("a")])));
            assert!(!state.ask);
        }
        assert!(matches!(state.page, Page::Replace(_)));
    }

    #[test]
    fn a_recovery_that_cannot_reach_the_phone_keeps_its_buttons() {
        let gone = || Problem::Gone(String::new());
        assert!(Recovery::from(gone()).0.removed);

        let (_dir, mut state) = state();
        state.handle(Event::Replaced(Err(Recovery::from(gone()).0)));
        // Trying to look at it again fails too.
        state.handle(Event::Looked(Err(gone())));
        assert!(matches!(&state.page, Page::Failed(f) if f.removed));
        state.handle(Event::Looked(Ok(demo_look(false))));
        state.handle(Event::Looked(Err(gone())));
        assert!(matches!(&state.page, Page::Failed(f) if !f.removed));
    }

    #[test]
    fn a_broken_replacement_is_looked_at_again_by_itself() {
        let (_dir, mut state) = state();
        state.chosen = Some(phone("a").id);
        state.page = Page::Working(Step::Installing);
        let failure = Recovery::from(Problem::Gone(String::new())).0;
        state.handle(Event::Replaced(Err(failure)));
        assert!(state.handle(Event::List(Ok(vec![]))).is_none());
        assert!(!state.seen_gone, "nothing to finish is offered yet");
        let next = state.handle(Event::List(Ok(vec![phone("b")])));
        assert_eq!(next, Some(phone("b").id));

        // Not reached: the failure stays, and the next list tries again.
        state.opening(phone("b").id);
        state.handle(Event::Looked(Err(Problem::Gone(String::new()))));
        assert!(state.may_be_gone() && !state.seen_gone && !state.looking);
        let both = || Event::List(Ok(vec![phone("a"), phone("b")]));
        assert_eq!(state.handle(both()), Some(phone("b").id));

        // Gone it is. The page keeps the reason and offers to finish.
        let mut look = demo_look(false);
        if let Discord::Installed { version, .. } = look.state {
            look.state = Discord::Waiting(version, Put::PhoeCord);
        }
        state.opening(phone("b").id);
        state.handle(Event::Looked(Ok(look)));
        assert!(state.may_be_gone() && state.seen_gone);
        assert!(state.handle(both()).is_none());

        // Unplugged and back: another look, and it went through after all.
        state.handle(Event::List(Ok(vec![])));
        assert!(!state.seen_gone);
        assert!(state.handle(Event::List(Ok(vec![phone("b")]))).is_some());
        state.opening(phone("b").id);
        state.handle(Event::Looked(Ok(demo_look(true))));
        assert!(has_phoecord(&state.page));
        assert!(!state.removed);
    }

    #[test]
    fn nothing_to_finish_shows_what_the_phone_has() {
        let (_dir, mut state) = state();
        state.chosen = Some(phone("a").id);
        state.page = Page::Working(Step::Installing);
        state.recovering = true;
        let next = state.handle(Event::Replaced(Err(Problem::Changed.into())));
        assert_eq!(next, Some(phone("a").id));
        assert!(matches!(state.page, Page::Connect));

        // Before the uninstall it is a reason to stop, and is said.
        state.page = Page::Working(Step::Sending { done: 0, total: 0 });
        state.recovering = false;
        let next = state.handle(Event::Replaced(Err(Problem::Changed.into())));
        assert!(next.is_none());
        assert!(matches!(&state.page, Page::Failed(f) if !f.removed));
    }

    #[test]
    fn an_update_is_told_from_an_install() {
        assert!(has_phoecord(&Page::Phone(demo_look(true))));
        assert!(!has_phoecord(&Page::Phone(demo_look(false))));
        assert!(!has_phoecord(&Page::Connect));
    }

    #[test]
    fn progress_is_told_by_the_percent() {
        let sent = |done| Step::Sending { done, total: 1000 };
        assert!(!is_news(sent(10), sent(19)));
        assert!(is_news(sent(10), sent(20)));
        assert!(is_news(sent(1000), Step::Removing));
        let empty = Step::Copying { done: 0, total: 0 };
        assert!(is_news(empty, Step::Copying { done: 0, total: 9 }));
        assert!(!is_news(empty, empty));
    }

    #[test]
    fn the_key_is_never_copied_onto_itself() {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("key.jks");
        std::fs::write(&key, "key").unwrap();
        export_key(&key, &dir.path().join(".").join("key.jks")).unwrap();
        assert_eq!(std::fs::read(&key).unwrap(), b"key");
        let copy = dir.path().join("copy.jks");
        export_key(&key, &copy).unwrap();
        assert_eq!(std::fs::read(&copy).unwrap(), b"key");
        assert!(export_key(&dir.path().join("none"), &copy).is_err());
    }
}
