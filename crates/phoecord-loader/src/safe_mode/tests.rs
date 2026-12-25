use super::*;

fn start(at: u64, on: &[&str]) -> Start {
    Start {
        at,
        build: "2.0.1".into(),
        phoecord: "1.5.12".into(),
        on: on
            .iter()
            .map(|id| (id.to_string(), "1".to_string()))
            .collect(),
    }
}

const SHOWN: Look = Look {
    hung: false,
    window: Some(true),
};
const HUNG: Look = Look {
    hung: true,
    window: Some(true),
};
const NO_WINDOW: Look = Look {
    hung: false,
    window: Some(false),
};

/// A client on a fake clock.
#[derive(Default)]
struct Run {
    session: Session,
    now: Duration,
    events: Vec<Event>,
}

impl Run {
    /// `look` every [`LOOK`] for `time`.
    fn sees(mut self, time: Duration, look: Look) -> Run {
        let end = self.now + time;
        while self.now < end {
            self.now += LOOK;
            self.events.extend(self.session.look(self.now, look));
        }
        self
    }

    /// The watcher does not run for `time`.
    fn sleeps(mut self, time: Duration) -> Run {
        self.now += time;
        self
    }

    fn ends(mut self, crash: bool) -> Vec<Event> {
        self.events.extend(self.session.ended(crash, false));
        assert!(self.session.is_done());
        self.events
    }
}

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

const CRASHED: Event = Event::Failed(Kind::Crashed);
const FROZEN: Event = Event::Failed(Kind::Frozen);

#[test]
fn a_crash_soon_after_the_start_is_a_bad_start() {
    assert_eq!(Run::default().ends(true), [CRASHED]);
    assert_eq!(
        Run::default().sees(secs(3), NO_WINDOW).ends(true),
        [CRASHED],
        "before its window"
    );
    assert_eq!(
        Run::default().sees(secs(20), SHOWN).ends(true),
        [CRASHED],
        "with its window"
    );
    // The window goes a moment before the crashed process does.
    let run = Run::default().sees(secs(20), SHOWN).sees(LOOK, NO_WINDOW);
    assert_eq!(run.ends(true), [CRASHED]);
}

#[test]
fn a_start_is_good_after_a_while_and_a_later_crash_is_not_its_own() {
    let run = Run::default()
        .sees(secs(5), NO_WINDOW)
        .sees(secs(75), SHOWN);
    assert_eq!(run.events, [Event::Good]);
    assert_eq!(run.ends(true), [Event::Good]);
    // Started into the tray.
    let run = Run::default().sees(secs(80), NO_WINDOW);
    assert_eq!(run.events, [Event::Good]);
}

#[test]
fn quitting_early_is_no_bad_start() {
    let quick = || Run::default().sees(secs(4), SHOWN);
    assert!(quick().ends(false).is_empty());
    // Discord fell over while it was closing.
    assert!(quick().sees(secs(1), NO_WINDOW).ends(true).is_empty());
    let mut run = quick();
    assert_eq!(run.session.ended(true, true), None, "the PC shuts down");
}

#[test]
fn a_freeze_counts_once_and_only_when_it_lasts() {
    let frozen = || {
        Run::default()
            .sees(secs(10), SHOWN)
            .sees(FREEZE + LOOK, HUNG)
    };
    assert_eq!(frozen().events, [FROZEN]);
    // Ended by the Task Manager, or by Windows as a crash: still one bad start.
    assert_eq!(frozen().ends(false), [FROZEN]);
    assert_eq!(frozen().ends(true), [FROZEN]);
    // It answers again: taken back, and good in the end.
    let run = frozen().sees(secs(60), SHOWN);
    assert_eq!(run.events, [FROZEN, Event::Recovered, Event::Good]);
    // A slow start, several times.
    let mut run = Run::default();
    for _ in 0..3 {
        run = run.sees(secs(20), HUNG).sees(LOOK, SHOWN);
    }
    assert!(run.ends(false).is_empty());
}

#[test]
fn a_freeze_that_began_early_is_waited_out() {
    let run = Run::default().sees(secs(60), SHOWN).sees(secs(29), HUNG);
    assert!(run.events.is_empty(), "past 75 s, but not good");
    assert_eq!(run.sees(secs(2), HUNG).ends(false), [FROZEN]);
}

#[test]
fn a_pc_that_slept_is_no_freeze_and_no_good_start() {
    let run = Run::default()
        .sees(secs(5), SHOWN)
        .sees(secs(5), HUNG)
        .sleeps(secs(3600))
        .sees(secs(20), HUNG);
    assert!(run.events.is_empty());
    let run = Run::default()
        .sees(secs(5), SHOWN)
        .sleeps(secs(3600))
        .sees(secs(30), SHOWN);
    assert!(run.events.is_empty());
    assert_eq!(
        run.ends(true),
        [CRASHED],
        "35 s in, whatever the clock says"
    );
}

#[test]
fn only_a_crashs_exit_codes_are_crashes() {
    for code in [0, 1, 2, 0xFFFF_FFFF] {
        assert!(!is_crash(code), "{code:#x}");
    }
    assert!(is_crash(101));
    if cfg!(windows) {
        for code in [0xC000_0005, 0xC000_0409, 0xC000_041D] {
            assert!(is_crash(code), "{code:#x}");
        }
        // Sign-out, Ctrl+C, no desktop left to start on.
        for code in [0x4001_0004, 0xC000_013A, 0xC000_0142, 0xC000_026B] {
            assert!(!is_crash(code), "{code:#x}");
        }
    } else {
        assert!(is_crash(128 + 11) && is_crash(128 + 6));
        // SIGHUP, SIGINT, SIGKILL, SIGTERM.
        for signal in [1, 2, 9, 15] {
            assert!(!is_crash(128 + signal), "{signal}");
        }
    }
}

fn failed_twice(on: &[&str]) -> State {
    let mut s = State::default();
    for at in [100, 200] {
        let start = start(at, on);
        assert_eq!(s.why(&start, false, true), None);
        s.begin(&start, None, 1);
        s.note(&start, CRASHED);
    }
    s
}

#[test]
fn two_bad_starts_in_a_row_make_the_next_one_safe() {
    let mut s = failed_twice(&["a"]);
    let next = start(300, &["a"]);
    assert_eq!(s.why(&next, false, true), Some(Why::Failed));
    assert_eq!(s.why(&next, false, false), None, "switched off");
    assert_eq!(s.why(&next, true, false), Some(Why::Asked));
    s.note(&start(250, &["a"]), Event::Good);
    assert_eq!(s.why(&next, false, true), None, "a good one between");
}

#[test]
fn a_start_nobody_judged_leaves_the_count() {
    let mut s = State::default();
    s.note(&start(100, &["a"]), CRASHED);
    // Quit early, killed, or the power went: nothing is noted.
    s.begin(&start(200, &["a"]), None, 1);
    let next = start(300, &["a"]);
    assert_eq!(s.why(&next, false, true), None);
    s.note(&next, FROZEN);
    assert_eq!(s.why(&start(400, &["a"]), false, true), Some(Why::Failed));
}

#[test]
fn a_freeze_that_ended_is_taken_back() {
    let mut s = State::default();
    s.note(&start(100, &["a"]), CRASHED);
    let second = start(200, &["a"]);
    s.note(&second, FROZEN);
    s.note(&second, Event::Recovered);
    assert_eq!(s.failures.len(), 1);
}

#[test]
fn another_build_version_or_plugin_choice_starts_the_count_anew() {
    let s = failed_twice(&["a", "b"]);
    let same = start(300, &["a", "b"]);
    assert!(s.why(&same, false, true).is_some());
    let discord = Start {
        build: "2.0.2".into(),
        ..same.clone()
    };
    let phoecord = Start {
        phoecord: "1.5.13".into(),
        ..same.clone()
    };
    let switched_off = start(300, &["a"]);
    let late = start(201 + KEEP.as_secs(), &["a", "b"]);
    for other in [discord, phoecord, switched_off, late, start(300, &[])] {
        assert_eq!(s.why(&other, false, true), None, "{other:?}");
    }
    // One more switched on is no excuse.
    assert!(s.why(&start(300, &["a", "b", "c"]), false, true).is_some());
}

#[test]
fn a_safe_start_gives_the_plugins_one_more_chance() {
    let mut s = failed_twice(&["a"]);
    let safe = start(300, &["a"]);
    s.begin(&safe, Some(Why::Failed), 7);
    assert_eq!(s.safe.as_ref().map(|s| s.watcher), Some(7));
    s.end(299);
    assert!(s.safe.is_some(), "another start's end");
    s.end(300);
    assert!(s.safe.is_none());
    let next = start(400, &["a"]);
    assert_eq!(s.why(&next, false, true), None);
    s.begin(&next, None, 1);
    s.note(&next, CRASHED);
    assert_eq!(s.why(&start(500, &["a"]), false, true), Some(Why::Failed));
}

#[test]
fn the_one_new_plugin_is_named() {
    let mut s = State::default();
    assert_eq!(s.suspect(&start(1, &["a"])), None, "no good start known");
    s.note(&start(1, &["a", "b"]), Event::Good);
    let at = |on: &[&str]| s.suspect(&start(2, on));
    assert_eq!(at(&["a", "b"]), None);
    assert_eq!(at(&["a"]), None);
    assert_eq!(at(&["a", "b", "c"]).as_deref(), Some("c"));
    assert_eq!(at(&["a", "b", "c", "d"]), None, "two of them");
    let mut updated = start(2, &["a", "b"]);
    updated.on.insert("b".into(), "2".into());
    assert_eq!(s.suspect(&updated).as_deref(), Some("b"));
}

#[test]
fn stable_and_canary_count_on_their_own() {
    let t = tempfile::tempdir().unwrap();
    let (stable, canary) = (path(t.path(), "stable"), path(t.path(), "canary"));
    for at in [100, 200] {
        State::change(&stable, |s| s.note(&start(at, &["a"]), CRASHED)).unwrap();
        State::change(&canary, |s| s.note(&start(at, &["a"]), Event::Good)).unwrap();
    }
    let next = start(300, &["a"]);
    let why = |p: &Path| State::load(p).why(&next, false, true);
    assert_eq!(why(&stable), Some(Why::Failed));
    assert_eq!(why(&canary), None);
    // Only a safe start whose watcher runs is one the window tells about.
    let me = std::process::id();
    State::change(&stable, |s| s.begin(&next, Some(Why::Failed), me)).unwrap();
    State::change(&canary, |s| {
        s.begin(&next, Some(Why::Asked), u32::MAX - 1);
    })
    .unwrap();
    let names: Vec<String> = waiting(t.path()).into_iter().map(|(c, _)| c).collect();
    assert_eq!(names, ["stable"]);
}

#[test]
fn a_power_cut_between_writes_leaves_a_whole_file() {
    let t = tempfile::tempdir().unwrap();
    let file = path(t.path(), "stable");
    let first = State::change(&file, |s| s.note(&start(100, &["a"]), CRASHED)).unwrap();
    // The power went before the new file took the old one's place.
    let half = file.with_file_name(".stable.json.1-0.tmp");
    std::fs::write(&half, b"{\"failures\":[{\"at\":2").unwrap();
    assert_eq!(State::load(&file), first);
    assert!(waiting(t.path()).is_empty(), "the half file is nobody's");
    State::change(&file, |s| s.note(&start(200, &["a"]), CRASHED)).unwrap();
    assert_eq!(State::load(&file).failures.len(), 2);
    // A file a broken disk left is no reason for a safe start.
    std::fs::write(&file, b"\0\0\0").unwrap();
    assert_eq!(State::load(&file), State::default());
}

#[test]
fn a_choice_clears_the_count_and_changes_only_its_part_of_the_config() {
    let t = tempfile::tempdir().unwrap();
    let config = t.path().join("config.toml");
    let mut c = Config::default();
    c.set_enabled("clear_urls", true).unwrap();
    c.save(&config).unwrap();
    let file = path(t.path(), "stable");
    let mut s = failed_twice(&["clear_urls"]);
    s.begin(&start(300, &["clear_urls"]), Some(Why::Failed), 1);
    State::change(&file, |f| *f = s).unwrap();

    let before = std::fs::read(&config).unwrap();
    choose(t.path(), &config, "stable", Choice::BackOn).unwrap();
    assert_eq!(std::fs::read(&config).unwrap(), before, "not touched");
    let state = State::load(&file);
    assert!(state.failures.is_empty());
    assert_eq!(state.safe.unwrap().choice, Some(Choice::BackOn));

    let saved = choose(t.path(), &config, "stable", Choice::Never)
        .unwrap()
        .unwrap();
    assert!(!saved.phoenix.safe_mode && saved.switched_on("clear_urls"));
    assert!(!Config::load(&config).unwrap().phoenix.safe_mode);

    let saved = choose(t.path(), &config, "stable", Choice::KeepOff)
        .unwrap()
        .unwrap();
    assert!(!saved.switched_on("clear_urls") && !saved.switched_on("no_track"));
    let mut back = Config::load(&config).unwrap();
    back.turn_back_on().unwrap();
    assert!(back.switched_on("clear_urls") && back.switched_on("no_track"));
}

#[test]
fn a_name_is_a_plain_word() {
    assert!(is_name("stable"));
    for bad in ["", "../x", "Stable", "a b"] {
        assert!(!is_name(bad), "{bad:?}");
    }
}
