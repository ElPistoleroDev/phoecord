//! 5.4.3: the recorder that writes down how Discord builds its screens
//! (`phoecord_android_ui::Recorder`), between the bridge and the log. It is for us, not for
//! users: on only with
//!
//! ```toml
//! [android]
//! record_screens = true
//! ```
//!
//! in `<files>/phoecord/config.toml` when Discord starts. It gets what passes and gives nothing
//! back, so that no mistake in it can change what Discord draws.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use phoecord_android_ui::Recorder;
use phoecord_transport::config::Config;

use crate::log;

/// Whether the settings in the app's folder `files` ask for the recorder.
pub fn wanted(files: &Path) -> bool {
    let config = Config::load(&files.join("phoecord").join("config.toml"));
    config.is_ok_and(|config| {
        let ours = config.extra.get("android");
        let switch = ours.and_then(|ours| ours.get("record_screens")?.as_bool());
        switch == Some(true)
    })
}

#[derive(Default)]
pub struct Watch {
    /// Read at every call on the bridge, so that a user's Discord pays one look at it.
    on: AtomicBool,
    recorder: Mutex<Option<Recorder>>,
}

impl Watch {
    pub fn start(&self, names: &[String]) {
        let mut recorder = Recorder::new(names);
        let lines = recorder.take_log();
        *self.recorder.lock().unwrap_or_else(PoisonError::into_inner) = Some(recorder);
        self.on.store(true, Ordering::Release);
        write(&lines);
    }

    /// Shows the recorder something, if there is one. After a panic there is none any more.
    pub fn see(&self, show: impl FnOnce(&mut Recorder)) {
        if !self.on.load(Ordering::Acquire) {
            return;
        }
        let seen = catch_unwind(AssertUnwindSafe(|| {
            let mut place = self.recorder.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(recorder) = place.as_mut() else {
                return Vec::new();
            };
            show(recorder);
            let lines = recorder.take_log();
            if recorder.finished() {
                self.on.store(false, Ordering::Release);
                *place = None;
            }
            lines
        }));
        match seen {
            Ok(lines) => write(&lines),
            Err(_) => {
                if self.on.swap(false, Ordering::AcqRel) {
                    log::line("screens: the recorder panicked and is off");
                }
            }
        }
    }
}

fn write(lines: &[String]) {
    for line in lines {
        log::line(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_off_until_the_file_says_so_and_saving_keeps_that() {
        let files = std::env::temp_dir().join(format!("phoecord-watch-{}", std::process::id()));
        let folder = files.join("phoecord");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("config.toml");
        assert!(!wanted(&files), "no file");
        Config::default().save(&path).unwrap();
        assert!(!wanted(&files));

        // As the test plan adds it, behind what is there.
        let text = std::fs::read_to_string(&path).unwrap();
        let with = |value: &str| format!("{text}\n[android]\nrecord_screens = {value}\n");
        for (value, on) in [("false", false), ("\"true\"", false), ("true", true)] {
            std::fs::write(&path, with(value)).unwrap();
            assert_eq!(wanted(&files), on, "{value}");
        }
        // A switch of a plugin writes the file anew.
        let mut config = Config::load(&path).unwrap();
        config.set_enabled("clear_urls", true).unwrap();
        config.save(&path).unwrap();
        assert!(wanted(&files));
        std::fs::write(&path, "[android").unwrap();
        assert!(!wanted(&files));
        std::fs::remove_dir_all(&files).unwrap();
    }

    #[test]
    fn a_panic_is_the_end_of_it_and_goes_no_further() {
        let watch = Watch::default();
        let mut seen = 0;
        watch.see(|_| seen += 1);
        assert_eq!(seen, 0, "off at first");
        watch.start(&["press".into()]);
        watch.see(|_| seen += 1);
        watch.see(|_| panic!("as the test wants"));
        watch.see(|_| seen += 1);
        assert_eq!(seen, 1);
    }
}
