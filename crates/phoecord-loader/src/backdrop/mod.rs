//! What moves behind the client: a built-in effect, or the theme's animated picture.
//!
//! One argument of the client's renderer is changed, and only while a picture shows: [`clear`]
//! has a frame start empty instead of opaque white. On Windows GPUI shows a window through
//! DirectComposition, with premultiplied alpha, in the window's *topmost* visual tree. Windows
//! gives every window a second tree, drawn **under** that one. [`layer`] puts a picture of its own
//! there, from a thread and a Direct3D device of its own, and Windows blends the client over it.
//! Older clients leave the second tree empty and the layer takes it; Discord 2.0.102170 and later
//! keep a plain colour and their web pages in it, and the picture goes between the two ([`tree`]
//! notes that tree while the client makes it). So:
//!
//! - the client draws no more often than without it: a frame here costs a small shader and one
//!   composition by Windows, never a layout or a paint of Discord;
//! - a lost device, a resize or a moved window is this thread's business only. When something
//!   fails, the layer goes away with a line in the log and the client never knows.
//!
//! The picture shows where the client's surfaces are translucent. A theme with an animated
//! `[background]` has made them so itself; for an effect over any other theme the opaque panels
//! are thinned out ([`Look::veil`]), and only while the layer really covers the window, as there
//! would be the desktop behind them otherwise.
//!
//! Linux and macOS have no such second tree: [`supported`] is `false` and the picture stays with
//! [`crate::hooks::background`].

pub mod movie;
pub mod pace;
pub mod settings;

#[cfg(all(windows, target_arch = "x86_64"))]
pub mod clear;
#[cfg(windows)]
mod layer;
#[cfg(windows)]
mod tree;
#[cfg(windows)]
pub use tree::{early_install, uninstall};

use crate::log::Logger;
use crate::theme::{Background, BackgroundFit, Picture};
use settings::{Choice, Effect, Settings};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError};

/// Whether this system can draw behind the client.
pub const fn supported() -> bool {
    cfg!(windows)
}

/// What is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scene {
    Effect(Effect),
    /// An animated picture file; `cover` fills the window, otherwise it is shown whole.
    Movie {
        file: PathBuf,
        cover: bool,
    },
}

/// What the layer is asked to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub scene: Scene,
    pub fps: u32,
    pub pause_unfocused: bool,
}

/// How far the layer is with its job.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// No job.
    #[default]
    Idle,
    /// The job is taken, nothing is on the screen yet.
    Starting,
    /// It covers every window of the client.
    Showing,
    /// The picture has one frame: the client draws it itself.
    Still,
    /// It could not be drawn, or stopped; the log says why.
    Failed,
}

/// The client's own colours the effects are drawn in, `0xRRGGBBAA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colours {
    /// The chat's background.
    pub base: u32,
    /// The bars' background.
    pub deep: u32,
    pub accent: u32,
}

impl Default for Colours {
    fn default() -> Colours {
        Colours {
            base: 0x1a1a_1eff,
            deep: 0x1212_14ff,
            accent: 0x5865_f2ff,
        }
    }
}

/// What the theme has to follow of the layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// How opaque the client's opaque panels are to be, `0..=255`; `None` leaves them alone.
    pub veil: Option<u8>,
    /// The layer shows the theme's picture: the client must not draw it too.
    pub covers: bool,
}

#[derive(Default)]
struct Shared {
    settings: Settings,
    job: Option<Job>,
    status: Status,
    colours: Option<Colours>,
    /// Counts what the layer has to look at anew.
    turn: u64,
    /// The layer's thread runs.
    running: bool,
}

/// The state both sides look at, and what wakes the layer.
struct State {
    shared: Mutex<Shared>,
    wake: Condvar,
}

fn state() -> &'static State {
    static STATE: std::sync::LazyLock<State> = std::sync::LazyLock::new(|| State {
        shared: Mutex::default(),
        wake: Condvar::new(),
    });
    &STATE
}

fn lock() -> std::sync::MutexGuard<'static, Shared> {
    state()
        .shared
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// The settings `config.toml` has now; whether they changed.
pub fn read_settings(config: &std::path::Path) -> bool {
    let Ok(config) = phoecord_transport::config::Config::load(config) else {
        return false;
    };
    let next = Settings::read(&config);
    let mut shared = lock();
    let changed = shared.settings != next;
    shared.settings = next;
    changed
}

/// What the settings and the theme's `[background]` ask for.
fn wanted(settings: &Settings, background: Option<&Background>) -> Option<Job> {
    let of_theme = || {
        let background = background?;
        match (&background.effect, &background.image) {
            (Some(effect), _) => Some(Scene::Effect(*effect)),
            (None, Some(Picture::File(file))) if movie::may_move(file) => Some(Scene::Movie {
                file: file.clone(),
                cover: background.fit == BackgroundFit::Cover,
            }),
            _ => None,
        }
    };
    let scene = match settings.choice {
        Choice::Off => None,
        Choice::Theme => of_theme(),
        Choice::Effect(effect) => Some(Scene::Effect(effect)),
    }?;
    Some(Job {
        scene,
        fps: settings.fps,
        pause_unfocused: settings.pause_unfocused,
    })
}

/// Gives the layer what the settings and the theme ask for now, and says how the theme is to
/// look. Cheap when nothing changed: the live reload calls it at every poll.
pub fn follow(background: Option<&Background>) -> Look {
    if !supported() {
        return Look::default();
    }
    let mut shared = lock();
    let job = wanted(&shared.settings, background);
    if job != shared.job {
        // A slower or faster frame rate goes on with what is shown.
        let same = match (&job, &shared.job) {
            (Some(a), Some(b)) => a.scene == b.scene,
            _ => false,
        };
        shared.status = match &job {
            None => Status::Idle,
            Some(_) if same => shared.status,
            Some(_) => Status::Starting,
        };
        shared.job = job;
        shared.turn += 1;
        state().wake.notify_all();
        #[cfg(windows)]
        if shared.job.is_some() && !shared.running {
            shared.running = layer::spawn();
            if !shared.running {
                shared.status = Status::Failed;
            }
        }
    }
    let look = look(&shared);
    #[cfg(all(windows, target_arch = "x86_64"))]
    clear::shown(look.covers);
    look
}

fn look(shared: &Shared) -> Look {
    let showing = shared.status == Status::Showing;
    let effect = matches!(
        shared.job,
        Some(Job {
            scene: Scene::Effect(_),
            ..
        })
    );
    Look {
        veil: (showing && effect).then(|| veil(shared.settings.panels)),
        covers: showing,
    }
}

/// The opacity of each panel, `0..=255`, for `percent` of all of them together: Discord fills a
/// place three to six times over, one panel in another, and [`STACKED`] of them give `percent`.
fn veil(percent: u32) -> u8 {
    let seen = 1.0 - f64::from(percent.min(100)) / 100.0;
    (255.0 * (1.0 - seen.powf(1.0 / STACKED))).round() as u8
}

/// The title bar's panels, the fewest there are.
const STACKED: f64 = 3.0;

/// How the layer is doing, for the Themes page.
pub fn status() -> Status {
    lock().status
}

/// The colours the client shows now, as the palette hook reads them; the effects follow.
pub fn note_colours(colours: Colours) {
    let mut shared = lock();
    if shared.colours != Some(colours) {
        shared.colours = Some(colours);
        if shared.running {
            shared.turn += 1;
            state().wake.notify_all();
        }
    }
}

/// The colours the client shows, when the palette hook has read them.
pub fn colours() -> Option<Colours> {
    lock().colours
}

/// The layer's thread says how it is doing with `scene`. A change the theme has to follow is
/// applied at once, not at the live reload's next poll. Never called with [`lock`] held.
#[cfg(windows)]
fn report(scene: &Scene, status: Status) {
    let changed = {
        let mut shared = lock();
        let current = shared.job.as_ref().is_some_and(|job| job.scene == *scene);
        let before = look(&shared);
        if current {
            shared.status = status;
        }
        let after = look(&shared);
        #[cfg(target_arch = "x86_64")]
        clear::shown(after.covers);
        after != before
    };
    if changed {
        crate::theme::RELOAD.now();
    }
}

/// The CSS that keeps Discord's own settings and the user panel readable while the panels are
/// thinned out: they lie over the chat and the lists, which would show through. Its text is read
/// under the theme's own rules.
pub fn settings_layer_css(colours: Colours) -> String {
    format!(
        "#layer-trap-user-settings, #user-panels {{ background: #{:06x}; }}",
        colours.base >> 8
    )
}

/// `theme` as it is to be applied with `look`: [`Look::veil`], and the rule of
/// [`settings_layer_css`] under the theme's own.
pub fn dress(theme: &crate::theme::Theme, look: Look) -> crate::theme::Theme {
    use crate::theme::elements::Elements;
    let mut theme = theme.clone();
    theme.veil = look.veil;
    if look.veil.is_some() {
        let css = settings_layer_css(colours().unwrap_or_default());
        let under = Elements::parse(&[css], &Default::default());
        let over = theme.elements.take();
        theme.elements = Some(Arc::new(match over {
            Some(over) => Elements::clone(&over).over(under),
            None => under,
        }));
    }
    theme
}

/// A line in the loader's log; in a test on the screen, not in the log of this computer's PhoeCord.
#[cfg(windows)]
fn say(line: &str) {
    let line = format!("animated background: {line}");
    if cfg!(test) {
        println!("{line}");
    } else {
        Logger::from_env().log(&line);
    }
}

/// Reads the settings at the client's start and gives the layer its first job.
pub fn start(config: &std::path::Path, background: Option<&Background>, log: &Logger) -> Look {
    read_settings(config);
    let look = follow(background);
    if let Some(job) = &lock().job {
        log.log(&format!("animated background: {:?}", job.scene));
    }
    look
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(name: &str) -> Background {
        Background {
            image: Some(Picture::File(name.into())),
            effect: None,
            fit: BackgroundFit::Contain,
        }
    }

    #[test]
    fn nothing_is_wanted_until_something_is_chosen() {
        let plain = Settings::default();
        assert_eq!(wanted(&plain, None), None);
        // A picture that cannot move, and one the client loads itself.
        assert_eq!(wanted(&plain, Some(&picture("a.jpg"))), None);
        let link = Background {
            image: Some(Picture::Url("https://example.com/a.gif".into())),
            ..picture("")
        };
        assert_eq!(wanted(&plain, Some(&link)), None);
    }

    #[test]
    fn the_users_choice_goes_over_the_themes() {
        let theme = Background {
            effect: Some(Effect::Waves),
            ..picture("a.gif")
        };
        let of = |choice| {
            let settings = Settings {
                choice,
                ..Settings::default()
            };
            wanted(&settings, Some(&theme)).map(|job| job.scene)
        };
        assert_eq!(of(Choice::Theme), Some(Scene::Effect(Effect::Waves)));
        assert_eq!(
            of(Choice::Effect(Effect::Stars)),
            Some(Scene::Effect(Effect::Stars))
        );
        assert_eq!(of(Choice::Off), None);
        let gif = wanted(&Settings::default(), Some(&picture("a.gif"))).unwrap();
        assert_eq!(
            gif.scene,
            Scene::Movie {
                file: "a.gif".into(),
                cover: false
            }
        );
        assert_eq!(gif.fps, 30);
    }

    /// The desktop would show through thinned panels with nothing behind them.
    #[test]
    fn the_panels_are_thinned_only_while_an_effect_covers_the_window() {
        let mut shared = Shared {
            job: Some(Job {
                scene: Scene::Effect(Effect::Stars),
                fps: 30,
                pause_unfocused: true,
            }),
            ..Shared::default()
        };
        for status in [
            Status::Idle,
            Status::Starting,
            Status::Still,
            Status::Failed,
        ] {
            shared.status = status;
            assert_eq!(look(&shared), Look::default(), "{status:?}");
        }
        shared.status = Status::Showing;
        // Three panels of this are 65 percent opaque.
        assert_eq!(look(&shared).veil, Some(75));
        assert_eq!((veil(100), veil(0)), (255, 0));
        // A theme with a picture has made its own surfaces translucent.
        shared.job = Some(Job {
            scene: Scene::Movie {
                file: "a.gif".into(),
                cover: true,
            },
            fps: 30,
            pause_unfocused: true,
        });
        assert_eq!(
            look(&shared),
            Look {
                veil: None,
                covers: true
            }
        );
    }

    #[test]
    fn the_settings_layer_is_solid_under_the_themes_own_rules() {
        let look = Look {
            veil: Some(190),
            covers: true,
        };
        let bare = crate::theme::Theme::default();
        let dressed = dress(&bare, look);
        assert_eq!(dressed.veil, Some(190));
        assert_eq!(dressed.elements.unwrap().dark.rules.len(), 2);
        let text = "[elements]\ncss = '''\n#sidebar-nav { gap: 4px; }\n'''\n";
        let (own, _) = crate::theme::Theme::from_toml(text, "t").unwrap();
        let dressed = dress(&own, look).elements.unwrap();
        assert_eq!(dressed.dark.rules.len(), 3);
        // The theme's own rule is read last, so it wins.
        assert_eq!(
            dressed.dark.rules[2],
            own.elements.as_ref().unwrap().dark.rules[0]
        );
        assert_eq!(dress(&own, Look::default()), own);
    }
}
