//! Quick CSS: the user's own rules over whatever theme is on.
//!
//! They are one text, `quick.css` next to `config.toml` ([`path`]), in the language of a theme's
//! `[elements]` ([`super::elements`], `docs/element-rules.md`), read as the last part of the
//! theme's sheet: a rule wins over the theme's, and `var()` reads the theme's variables. A `:root`
//! variable named as a palette token (`--text-default`) also sets that colour everywhere.
//!
//! The live reload looks at the file as it looks at the theme's ([`Watcher`]) and lays it over the
//! theme ([`over`]). A mistake leaves out its own declaration and is named by its line
//! ([`problems`]), which the Themes page shows. Nothing in the file can stop the theme: if reading
//! it fails altogether, the theme applies without it.

use super::elements::read::{Declared, Vars};
use super::elements::{Elements, ThemeMode};
use super::{Theme, parse_color, tokens};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

/// The largest file read, in bytes.
pub const MAX_BYTES: u64 = 256 * 1024;
/// How many problems are kept.
const MOST_PROBLEMS: usize = 100;

/// What could not be used, and the line it is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// From 1; 0 when it is the whole file.
    pub line: usize,
    pub why: String,
}

/// The file: `quick.css` next to `config.toml`.
pub fn path(config: &Path) -> PathBuf {
    config.with_file_name("quick.css")
}

/// The file's text; empty when there is none, and why when it cannot be read.
pub fn read(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("the file is over {} KB", MAX_BYTES / 1024));
    }
    let text = String::from_utf8(bytes).map_err(|_| "the file is not UTF-8 text".to_owned())?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

/// `theme` with `css` over it, and what of `css` could not be used. `dir` is the folder the CSS is
/// in, for its `@font-face` files.
pub fn over(theme: &Theme, css: &str, dir: Option<&Path>) -> (Theme, Vec<Problem>) {
    if css.trim().is_empty() {
        return (theme.clone(), Vec::new());
    }
    std::panic::catch_unwind(|| laid_over(theme, css, dir)).unwrap_or_else(|_| {
        let why = "PhoeCord could not read this CSS at all: it is left out".to_owned();
        (theme.clone(), vec![Problem { line: 0, why }])
    })
}

fn laid_over(theme: &Theme, css: &str, dir: Option<&Path>) -> (Theme, Vec<Problem>) {
    let mut out = theme.clone();
    let mut texts = theme.source.texts.clone();
    let own = texts.len();
    texts.push(css.to_owned());
    let read = Elements::parse(&texts, &theme.source.palette);
    let mut problems: Vec<Problem> = read
        .problems
        .iter()
        .filter(|p| p.text == own)
        .map(|p| Problem {
            line: p.line,
            why: p.why.clone(),
        })
        .collect();
    if out.elements_dir.is_none() {
        out.elements_dir = dir.map(Path::to_path_buf);
    }
    out.elements = (!read.is_empty()).then(|| Arc::new(read));

    // What `:root` names as Discord's palette does is that colour, everywhere.
    let mut mine = Declared::default();
    mine.read(css);
    let mine = mine.vars(ThemeMode::Dark, &Default::default());
    let mut all = Declared::default();
    for text in &texts {
        all.read(text);
    }
    let all = all.vars(ThemeMode::Dark, &theme.source.palette);
    let mut vars = Vars::new(&all);
    for (name, raw) in &mine {
        let Some(token) = name.strip_prefix("--") else {
            continue;
        };
        if tokens::token_index(token).is_none() {
            continue;
        }
        let colour = vars
            .expand(raw)
            .and_then(|value| parse_color(value.trim()).map_err(|e| e.to_string()));
        match colour {
            Ok(colour) => {
                out.colors.insert(token.to_owned(), colour);
            }
            Err(why) => problems.push(Problem {
                line: line_of(css, name),
                why: format!("{name}: {why}"),
            }),
        }
    }
    problems.sort_by_key(|p| p.line);
    problems.truncate(MOST_PROBLEMS);
    (out, problems)
}

/// The last line that declares `name`: the one in effect.
fn line_of(css: &str, name: &str) -> usize {
    let declares = |line: &str| {
        let line = line.to_ascii_lowercase();
        line.match_indices(name)
            .any(|(at, _)| line[at + name.len()..].trim_start().starts_with(':'))
    };
    (1..)
        .zip(css.lines())
        .filter(|(_, line)| declares(line))
        .last()
        .map_or(0, |(number, _)| number)
}

/// What the rules in effect could not use, for the Themes page.
static PROBLEMS: Mutex<Vec<Problem>> = Mutex::new(Vec::new());

/// What of the file is left out now.
pub fn problems() -> Vec<Problem> {
    PROBLEMS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Tells the Themes page; whether that is something new.
pub fn note(problems: Vec<Problem>) -> bool {
    let mut noted = PROBLEMS.lock().unwrap_or_else(PoisonError::into_inner);
    let new = *noted != problems;
    *noted = problems;
    new
}

/// The file as the live reload last saw it.
#[derive(Debug, Default)]
pub struct Watcher {
    path: PathBuf,
    seen: Option<(SystemTime, u64)>,
    on: bool,
    css: String,
    /// Why the file could not be read.
    failed: Option<String>,
}

impl Watcher {
    pub fn new(path: PathBuf) -> Watcher {
        Watcher {
            path,
            ..Watcher::default()
        }
    }

    /// Looks at the file, which counts only while it is switched `on`. Whether what is in effect
    /// changed.
    pub fn poll(&mut self, on: bool) -> bool {
        let stamp = std::fs::metadata(&self.path)
            .ok()
            .and_then(|m| Some((m.modified().ok()?, m.len())));
        let switched = std::mem::replace(&mut self.on, on) != on;
        // Switched with something in the file: that comes or goes, changed or not.
        let turned = switched && !(self.css.trim().is_empty() && self.failed.is_none());
        if stamp == self.seen {
            return turned;
        }
        self.seen = stamp;
        let (css, failed) = match read(&self.path) {
            Ok(css) => (css, None),
            Err(why) => (String::new(), Some(why)),
        };
        let changed = css != self.css || failed != self.failed;
        self.css = css;
        self.failed = failed;
        turned || (changed && (on || switched))
    }

    /// `theme` with the file over it while it is on, and what of the file is left out.
    pub fn over(&self, theme: &Theme) -> (Theme, Vec<Problem>) {
        match &self.failed {
            _ if !self.on => (theme.clone(), Vec::new()),
            Some(why) => {
                let why = why.clone();
                (theme.clone(), vec![Problem { line: 0, why }])
            }
            None => over(theme, &self.css, self.path.parent()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEME: &str = "[colors]\ntext-default = \"#111111\"\n[elements]\ncss = '''\n\
        :root { --panel: #222222; }\n#a { gap: 1px; }\n'''\n";

    fn theme() -> Theme {
        Theme::from_toml(THEME, "t").unwrap().0
    }

    #[test]
    fn the_users_rules_come_after_the_themes_and_read_its_variables() {
        let css = "#a { background: var(--panel); }\n#b { color: var(--text-default); }";
        let (over, problems) = over(&theme(), css, None);
        assert_eq!(problems, []);
        let rules = &over.elements.as_ref().unwrap().dark.rules;
        let own = theme().elements.unwrap().dark.rules.len();
        assert_eq!(rules[..own], theme().elements.unwrap().dark.rules[..]);
        assert!(rules.len() > own);
        assert_eq!(over.colors, theme().colors);
    }

    #[test]
    fn a_theme_without_rules_takes_them_too() {
        let (over, problems) = over(&Theme::default(), "#a { gap: 1px; }", Some(Path::new("d")));
        assert!(problems.is_empty() && over.elements.is_some());
        assert_eq!(over.elements_dir.as_deref(), Some(Path::new("d")));
    }

    #[test]
    fn a_root_variable_named_as_a_token_is_that_colour() {
        let css = ":root {\n  --Text-Default: var(--panel);\n  --mine: #333333;\n\
            --text-muted: nonsense;\n}";
        let (over, problems) = over(&theme(), css, None);
        assert_eq!(over.colors["text-default"], parse_color("#222222").unwrap());
        assert_eq!(over.colors.len(), 1);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].line, 4);
        assert!(problems[0].why.starts_with("--text-muted"));
    }

    #[test]
    fn a_mistake_is_named_by_its_own_line_and_the_rest_applies() {
        let css = "#a { colour: red; }\n\n#b { gap: 4px }\n#c { gap: 1em; ";
        let (over, problems) = over(&theme(), css, None);
        assert!(problems.iter().any(|p| p.line == 1), "{problems:?}");
        assert!(problems.iter().any(|p| p.line == 4), "{problems:?}");
        assert!(!problems.iter().any(|p| p.line == 3), "{problems:?}");
        assert!(over.elements.unwrap().dark.rules.len() > 1);
    }

    #[test]
    fn no_text_breaks_the_reader() {
        for css in [
            "{",
            "}",
            "@",
            "/*",
            ":root{--text-default:var(--text-default)}",
            "#a::before{content:\"",
            "\u{1F600}{\u{1F600}:\u{1F600}}",
            "@media (prefers-color-scheme:dark){",
            "#a{color:var(",
            ":root{--text-default:;;:}",
            "\\",
            "\0",
        ] {
            let (_, problems) = over(&theme(), css, None);
            assert!(problems.iter().all(|p| !p.why.contains("at all")), "{css}");
        }
    }

    #[test]
    fn the_file_counts_only_while_it_is_on_and_only_when_it_changed() {
        let t = tempfile::tempdir().unwrap();
        let file = path(&t.path().join("config.toml"));
        let mut w = Watcher::new(file.clone());
        assert!(!w.poll(true), "no file");
        std::fs::write(&file, "#b { gap: 4px; }").unwrap();
        assert!(w.poll(true));
        assert!(!w.poll(true));
        assert!(w.over(&Theme::default()).0.elements.is_some());
        assert!(w.poll(false), "switched off");
        assert!(w.over(&Theme::default()).0.elements.is_none());
        std::fs::write(&file, "#b { gap: 44px; }").unwrap();
        assert!(!w.poll(false), "off: a change is nothing");
        assert!(w.poll(true));
        assert!(w.poll(false));
        // Saved again as it was, and switched on, between two looks.
        w.seen = None;
        assert!(w.poll(true), "the same text counts when it is switched on");
        std::fs::write(&file, vec![b' '; MAX_BYTES as usize + 1]).unwrap();
        assert!(w.poll(true));
        assert_eq!(w.over(&Theme::default()).1[0].line, 0);
        std::fs::remove_file(&file).unwrap();
        assert!(w.poll(true));
        assert!(w.over(&Theme::default()).1.is_empty());
    }
}
