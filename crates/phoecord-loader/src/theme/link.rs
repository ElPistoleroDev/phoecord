//! Themes from a link: reading what a link holds, saying what of it carries over, installing it
//! and, when the user asks, fetching it again.
//!
//! A link is `https` to a PhoeCord theme (`theme.toml`) or to a CSS theme of the web client, which
//! is converted as `phoecord theme import` converts one ([`super::import`]). A GitHub page of a
//! file is turned into the link of the file itself ([`normalize`]). The download is the caller's
//! ([`super::fetch::get`], or a test's closure), so all of this runs without a network.
//!
//! What a theme was installed from is kept in [`FILE`] in the themes folder: the link, what
//! PhoeCord wrote (so a theme the user edited is told from one that is as it came) and whether it
//! may update by itself, which is off until the user turns it on.

use super::elements::Src;
use super::{Picture, Theme, import};
use crate::ui::themes::{self, SHIPPED_FILES, ThemeError};
use phoecord_core::atomic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// The largest theme a link may hold, in bytes.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// The longest link taken.
pub const MAX_LINK: usize = 2048;
/// Where the links are kept, in the themes folder. Not a `.toml`, so it is never listed.
pub const FILE: &str = ".links.json";
/// A theme that updates by itself is looked at this often.
pub const EVERY: u64 = 24 * 60 * 60;
/// How many names a line about what is lost lists.
const NAMED: usize = 8;

/// The keys of every string this module says, so a test can check the languages have them.
pub const KEYS: &[&str] = &[
    "theme-link-err-link",
    "theme-link-err-size",
    "theme-link-err-text",
    "theme-link-err-page",
    "theme-link-err-theme",
    "theme-link-err-nothing",
    "theme-link-err-download",
    "theme-link-err-private",
    "theme-link-err-upstream",
    "theme-link-err-save",
    "theme-link-err-unknown",
    "theme-link-by",
    "theme-link-by-unknown",
    "theme-link-size",
    "theme-link-colours",
    "theme-link-rules",
    "theme-link-picture",
    "theme-link-lost-css",
    "theme-link-lost-imports",
    "theme-link-lost-vars",
    "theme-link-lost-files",
    "theme-link-lost-entries",
    "theme-link-same",
    "theme-link-updated",
    "theme-link-updated-copy",
];

/// A string of the interface by its key, with its arguments.
pub type Say<'a> = &'a dyn Fn(&str, &[(&str, &str)]) -> String;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkError {
    /// Not an `https` link PhoeCord takes.
    Link,
    /// More than this many bytes.
    TooBig(u64),
    /// Not text.
    NotText,
    /// A web page, not a file.
    WebPage,
    /// A `theme.toml` that does not read: why.
    Theme(String),
    /// CSS with no colour PhoeCord knows.
    Nothing,
    /// The download failed: why.
    Download(String),
    /// The link, or where it leads, is an address of the user's own network.
    Private,
    /// An upstream proxy is set, and links are not fetched past it.
    Upstream,
    /// The themes folder: why.
    Save(String),
    /// The theme was not installed from a link.
    Unknown,
}

impl LinkError {
    pub fn text(&self, say: Say<'_>) -> String {
        match self {
            LinkError::Link => say("theme-link-err-link", &[]),
            LinkError::TooBig(most) => {
                let kb = (most / 1024).to_string();
                say("theme-link-err-size", &[("kb", &kb)])
            }
            LinkError::NotText => say("theme-link-err-text", &[]),
            LinkError::WebPage => say("theme-link-err-page", &[]),
            LinkError::Theme(why) => say("theme-link-err-theme", &[("why", why)]),
            LinkError::Nothing => say("theme-link-err-nothing", &[]),
            LinkError::Download(why) => say("theme-link-err-download", &[("why", why)]),
            LinkError::Private => say("theme-link-err-private", &[]),
            LinkError::Upstream => say("theme-link-err-upstream", &[]),
            LinkError::Save(why) => say("theme-link-err-save", &[("why", why)]),
            LinkError::Unknown => say("theme-link-err-unknown", &[]),
        }
    }
}

impl From<ThemeError> for LinkError {
    fn from(e: ThemeError) -> LinkError {
        LinkError::Save(e.to_string())
    }
}

impl From<std::io::Error> for LinkError {
    fn from(e: std::io::Error) -> LinkError {
        LinkError::Save(e.to_string())
    }
}

/// `https://host/path?query` in its parts, without the fragment.
fn parts(url: &str) -> Option<(&str, &str)> {
    let rest = url.split('#').next()?;
    let rest = rest
        .get(..8)
        .filter(|s| s.eq_ignore_ascii_case("https://"))
        .and(rest.get(8..))?;
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(end);
    (!host.is_empty()).then_some((host, path))
}

/// The host a link names, without its port.
pub fn host(url: &str) -> Option<&str> {
    let (authority, _) = parts(url)?;
    if authority.starts_with('[') {
        return authority.split_inclusive(']').next();
    }
    authority.split(':').next()
}

/// The link of the file a user's link means: `https` only, no spaces, no name and password in it.
/// GitHub's page of a file (`/blob/`, `/raw/`) and of a gist become the file's own link.
pub fn normalize(link: &str) -> Result<String, LinkError> {
    let link = link.trim();
    if link.len() > MAX_LINK
        || link
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b.is_ascii_control() || b"\"<>\\^`{|}".contains(&b))
    {
        return Err(LinkError::Link);
    }
    let (host, path) = parts(link).ok_or(LinkError::Link)?;
    if host.contains('@') {
        return Err(LinkError::Link);
    }
    let host = host.to_ascii_lowercase();
    let bare = path.split('?').next().unwrap_or_default();
    let steps: Vec<&str> = bare.split('/').skip(1).collect();
    Ok(match (host.as_str(), steps.as_slice()) {
        ("github.com" | "www.github.com", [owner, repo, "blob" | "raw", rest @ ..])
            if rest.len() >= 2 =>
        {
            format!(
                "https://raw.githubusercontent.com/{owner}/{repo}/{}",
                rest.join("/")
            )
        }
        ("gist.github.com", [owner, id]) if !id.is_empty() => {
            format!("https://gist.githubusercontent.com/{owner}/{id}/raw")
        }
        _ => format!("https://{host}{path}"),
    })
}

/// The `@name` or another field of the header comment of a Vencord or BetterDiscord theme.
pub fn header(css: &str, field: &str) -> Option<String> {
    css.lines().take(40).find_map(|line| {
        let rest = line.trim_start().trim_start_matches(['*', '/', ' ']);
        let value = rest.strip_prefix('@')?.strip_prefix(field)?;
        let value = value.strip_prefix([' ', '\t'])?.trim();
        let value = value.trim_end_matches("*/");
        let value: String = value.chars().filter(|c| !c.is_control()).take(80).collect();
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

/// What a link holds, read and not installed yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    /// The link it was fetched from ([`normalize`]d), which is kept.
    pub url: String,
    pub name: String,
    pub author: Option<String>,
    /// The size of what the link holds.
    pub bytes: usize,
    /// The `theme.toml` that would be saved.
    pub text: String,
    /// It was CSS for the web client.
    pub css: bool,
    pub colours: usize,
    /// Element rules.
    pub rules: usize,
    /// The host the background picture is loaded from.
    pub picture: Option<String>,
    /// CSS variables with no counterpart or no readable colour.
    pub lost_vars: Vec<String>,
    /// Stylesheets the CSS `@import`s.
    pub lost_imports: usize,
    /// Files the theme names that the link does not bring.
    pub lost_files: Vec<String>,
    /// Entries of the `theme.toml` that are skipped.
    pub lost_entries: Vec<String>,
}

fn listed(names: &[String]) -> String {
    let mut out = names
        .iter()
        .take(NAMED)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if names.len() > NAMED {
        out.push_str(", …");
    }
    out
}

impl Preview {
    /// What is said before it is installed: who made it, how big it is, what it holds and what
    /// does not carry over.
    pub fn lines(&self, say: Say<'_>) -> Vec<String> {
        let mut out = vec![match &self.author {
            Some(author) => say("theme-link-by", &[("author", author)]),
            None => say("theme-link-by-unknown", &[]),
        }];
        let kb = self.bytes.div_ceil(1024).to_string();
        let from = host(&self.url).unwrap_or_default();
        out.push(say("theme-link-size", &[("kb", &kb), ("host", from)]));
        let count = self.colours.to_string();
        out.push(say("theme-link-colours", &[("count", &count)]));
        if self.rules > 0 {
            let count = self.rules.to_string();
            out.push(say("theme-link-rules", &[("count", &count)]));
        }
        if let Some(host) = &self.picture {
            out.push(say("theme-link-picture", &[("host", host)]));
        }
        if self.css {
            out.push(say("theme-link-lost-css", &[]));
        }
        if self.lost_imports > 0 {
            let count = self.lost_imports.to_string();
            out.push(say("theme-link-lost-imports", &[("count", &count)]));
        }
        for (key, names) in [
            ("theme-link-lost-vars", &self.lost_vars),
            ("theme-link-lost-files", &self.lost_files),
            ("theme-link-lost-entries", &self.lost_entries),
        ] {
            if !names.is_empty() {
                let count = names.len().to_string();
                out.push(say(key, &[("count", &count), ("names", &listed(names))]));
            }
        }
        out
    }
}

/// The file name a link ends in, without `.theme.css`, `.css` or `.toml`.
fn stem(url: &str) -> String {
    let path = parts(url).map_or("", |(_, path)| path);
    let path = path.split('?').next().unwrap_or_default();
    let file = path.rsplit('/').next().unwrap_or_default();
    let file = file.trim_end_matches(".toml").trim_end_matches(".css");
    let file = file.trim_end_matches(".theme").replace("%20", " ");
    match file.trim() {
        "" => "theme".into(),
        file => file.chars().take(80).collect(),
    }
}

/// Whether `text` is a `theme.toml`: TOML with a table a theme has.
fn is_theme(text: &str) -> bool {
    text.parse::<toml::Table>().is_ok_and(|table| {
        ["colors", "elements", "background", "remap"]
            .iter()
            .any(|key| table.contains_key(*key))
    })
}

/// Reads what `url` (a [`normalize`]d link) holds.
pub fn read(url: &str, bytes: &[u8]) -> Result<Preview, LinkError> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(LinkError::TooBig(MAX_BYTES));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| LinkError::NotText)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.contains('\0') {
        return Err(LinkError::NotText);
    }
    let start: String = text.trim_start().chars().take(15).collect();
    let start = start.to_ascii_lowercase();
    if start.starts_with("<!doctype") || start.starts_with("<html") {
        return Err(LinkError::WebPage);
    }
    let path = parts(url).map_or("", |(_, path)| path);
    let toml = path
        .split('?')
        .next()
        .unwrap_or_default()
        .ends_with(".toml");
    if toml || is_theme(text) {
        read_toml(url, text)
    } else {
        read_css(url, text)
    }
}

fn read_css(url: &str, css: &str) -> Result<Preview, LinkError> {
    let read = import::import(css);
    if read.colors.is_empty() {
        return Err(LinkError::Nothing);
    }
    let name = header(css, "name").unwrap_or_else(|| stem(url));
    let author = header(css, "author");
    let text = read.to_toml_by(&name, author.as_deref());
    Ok(Preview {
        url: url.to_string(),
        name,
        author,
        bytes: css.len(),
        text,
        css: true,
        colours: read.colors.len(),
        rules: 0,
        picture: None,
        lost_vars: read.unsupported.into_iter().chain(read.bad).collect(),
        lost_imports: css.matches("@import").count(),
        lost_files: Vec::new(),
        lost_entries: Vec::new(),
    })
}

fn read_toml(url: &str, text: &str) -> Result<Preview, LinkError> {
    let table: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| LinkError::Theme(e.message().to_string()))?;
    if !is_theme(text) {
        return Err(LinkError::Theme("[colors]".into()));
    }
    // The rules a file beside the theme holds are not in the link: read without it, so nothing
    // of this computer's is looked at for a theme that is not installed.
    let mut alone = table.clone();
    let mut lost_files = Vec::new();
    if let Some(toml::Value::Table(elements)) = alone.get_mut("elements")
        && let Some(file) = elements.remove("file")
        && let Some(file) = file.as_str()
    {
        lost_files.push(file.to_string());
    }
    let alone = toml::to_string(&alone).map_err(|e| LinkError::Theme(e.to_string()))?;
    let (theme, problems) =
        Theme::from_toml(&alone, &stem(url)).map_err(|e| LinkError::Theme(e.to_string()))?;
    let mut picture = None;
    match theme.background.as_ref().and_then(|b| b.image.as_ref()) {
        Some(Picture::File(file)) => lost_files.push(file.display().to_string()),
        Some(Picture::Url(link)) => picture = host(link).map(str::to_string),
        None => {}
    }
    for face in theme.elements.iter().flat_map(|e| &e.faces) {
        // The fonts of the shipped themes are in the folder already.
        if let Src::Url(file) = &face.src
            && !SHIPPED_FILES.iter().any(|(name, _)| name == file)
            && !lost_files.contains(file)
        {
            lost_files.push(file.clone());
        }
    }
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).take(80).collect();
    Ok(Preview {
        url: url.to_string(),
        name: clean(&theme.name),
        author: theme.author.as_deref().map(clean),
        bytes: text.len(),
        text: text.to_string(),
        css: false,
        colours: theme.colors.len(),
        rules: theme.elements.as_ref().map_or(0, |e| e.dark.rules.len()),
        picture,
        lost_vars: Vec::new(),
        lost_imports: 0,
        lost_files,
        lost_entries: problems.into_iter().map(|p| p.key).collect(),
    })
}

/// How a link's bytes are got: [`super::fetch::get`], or a test's own.
pub type Get<'a> = &'a dyn Fn(&str, u64) -> Result<Vec<u8>, LinkError>;

/// Fetches and reads what the user's `link` holds; nothing is installed.
pub fn look(link: &str, get: Get<'_>) -> Result<Preview, LinkError> {
    let url = normalize(link)?;
    let bytes = get(&url, MAX_BYTES)?;
    read(&url, &bytes)
}

/// Where one theme came from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub url: String,
    /// The hash of what PhoeCord wrote: a theme file with another one was edited.
    #[serde(default)]
    pub hash: String,
    /// It may update by itself.
    #[serde(default)]
    pub auto: bool,
    /// When it was last looked at, in seconds since 1970.
    #[serde(default)]
    pub checked: u64,
}

/// One change of [`FILE`] at a time.
static WRITING: Mutex<()> = Mutex::new(());

fn read_links(dir: &Path) -> BTreeMap<String, Link> {
    std::fs::read(dir.join(FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn change(dir: &Path, change: impl FnOnce(&mut BTreeMap<String, Link>)) -> std::io::Result<()> {
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let before = read_links(dir);
    let mut links = before.clone();
    change(&mut links);
    if links == before {
        return Ok(());
    }
    let text = serde_json::to_vec_pretty(&links).map_err(std::io::Error::other)?;
    atomic::write(&dir.join(FILE), &text)
}

/// The themes of `dir` that came from a link, by id.
pub fn links(dir: &Path) -> BTreeMap<String, Link> {
    let mut links = read_links(dir);
    links.retain(|id, link| {
        themes::is_bare_id(id)
            && normalize(&link.url).is_ok()
            && dir.join(format!("{id}.toml")).is_file()
    });
    links
}

/// The theme `id` is not the link's any more: it was deleted, or its name is another theme's now.
pub fn forget(dir: &Path, id: &str) {
    if dir.join(FILE).is_file() {
        let _ = change(dir, |links| {
            links.remove(id);
        });
    }
}

/// Whether the theme `id` may update by itself.
pub fn set_auto(dir: &Path, id: &str, on: bool) -> Result<(), LinkError> {
    Ok(change(dir, |links| {
        if let Some(link) = links.get_mut(id) {
            link.auto = on;
        }
    })?)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Saves what [`look`] found as a new theme of `dir` and keeps its link. Returns the theme's id.
pub fn install(dir: &Path, preview: &Preview) -> Result<String, LinkError> {
    // Before the folder is made, so a first run still gets the shipped themes.
    themes::seed(dir)?;
    let id = themes::save_new(dir, &preview.name, &preview.text)?;
    let link = Link {
        url: preview.url.clone(),
        hash: themes::digest(preview.text.as_bytes()),
        auto: false,
        checked: now(),
    };
    change(dir, |links| {
        links.insert(id.clone(), link);
    })?;
    Ok(id)
}

/// What a look for updates did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Updated {
    /// The link holds what the theme is.
    Same,
    /// The theme is the link's new text.
    New {
        /// The user had edited it: the edited one was saved as this theme.
        copy: Option<String>,
    },
    /// It would have updated by itself, but the user edited it: it stays.
    Edited,
}

impl Updated {
    /// What is said about the theme called `name`.
    pub fn text(&self, name: &str, say: Say<'_>) -> String {
        match self {
            Updated::Same | Updated::Edited => say("theme-link-same", &[("name", name)]),
            Updated::New { copy: None } => say("theme-link-updated", &[("name", name)]),
            Updated::New { copy: Some(copy) } => {
                say("theme-link-updated-copy", &[("name", name), ("copy", copy)])
            }
        }
    }
}

/// Fetches the theme `id` again from its link. `active` is the file the client's theme is read
/// from: a copy of the old text there becomes the new one. With `by_itself` a theme the user
/// edited is left alone; else the edited one is saved beside it first.
pub fn update(
    dir: &Path,
    id: &str,
    active: &Path,
    by_itself: bool,
    get: Get<'_>,
) -> Result<Updated, LinkError> {
    let link = links(dir).remove(id).ok_or(LinkError::Unknown)?;
    // Also when it fails: a link that is gone is not asked every minute.
    change(dir, |links| {
        if let Some(link) = links.get_mut(id) {
            link.checked = now();
        }
    })?;
    let path = dir.join(format!("{id}.toml"));
    let old = std::fs::read(&path)?;
    let edited = themes::digest(&old) != link.hash;
    if edited && by_itself {
        return Ok(Updated::Edited);
    }
    let preview = look(&link.url, get)?;
    let new = preview.text.as_bytes();
    let hash = themes::digest(new);
    if themes::digest(&old) == hash {
        change(dir, |links| {
            if let Some(link) = links.get_mut(id) {
                link.hash = hash;
            }
        })?;
        return Ok(Updated::Same);
    }
    let copy = match edited {
        true => {
            let text = String::from_utf8_lossy(&old);
            Some(themes::save_new(dir, &format!("{id}-edited"), &text)?)
        }
        false => None,
    };
    if std::fs::read(active).is_ok_and(|text| text == old) {
        atomic::write(active, new)?;
    }
    atomic::write(&path, new)?;
    change(dir, |links| {
        if let Some(link) = links.get_mut(id) {
            link.hash = hash;
        }
    })?;
    Ok(Updated::New { copy })
}

/// The themes that update by themselves and were not looked at for [`EVERY`] seconds.
pub fn due(dir: &Path) -> Vec<String> {
    let now = now();
    links(dir)
        .into_iter()
        // A clock set back does not stop the updates for good.
        .filter(|(_, l)| l.auto && (l.checked > now || now - l.checked >= EVERY))
        .map(|(id, _)| id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const TOML: &str = "name = \"Sea\"\nauthor = \"Ann\"\n\n[colors]\ntext-default = \"#ffffff\"\n";
    const CSS: &str = "/**\n * @name Night Sky\n * @author Bob\n */\n@import url(x.css);\n\
        :root { --background-primary: #202225; --made-up-colour: #123456; }\n";

    fn say(key: &str, args: &[(&str, &str)]) -> String {
        format!("{key}{args:?}")
    }

    fn folder() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("themes");
        let active = t.path().join("theme.toml");
        (t, dir, active)
    }

    #[test]
    fn a_page_of_a_file_becomes_the_files_link() {
        for (link, file) in [
            (
                "https://github.com/a/b/blob/main/x/y.theme.css#L3",
                "https://raw.githubusercontent.com/a/b/main/x/y.theme.css",
            ),
            (
                " https://GitHub.com/a/b/raw/v1/t.toml?raw=true ",
                "https://raw.githubusercontent.com/a/b/v1/t.toml",
            ),
            (
                "https://gist.github.com/a/0123",
                "https://gist.githubusercontent.com/a/0123/raw",
            ),
            (
                "HTTPS://Example.com/t.css?v=2",
                "https://example.com/t.css?v=2",
            ),
        ] {
            assert_eq!(normalize(link).as_deref(), Ok(file));
        }
    }

    #[test]
    fn only_plain_https_links_are_taken() {
        for link in [
            "",
            "http://example.com/t.css",
            "file:///C:/t.toml",
            "https://",
            "https:///t.css",
            "https://me:pw@example.com/t.css",
            "https://example.com/a b.css",
            "https://example.com\\t.css",
            "https://example.com/\nt.css",
            "\u{442}\u{435}\u{43c}\u{430}",
        ] {
            assert_eq!(normalize(link), Err(LinkError::Link), "{link}");
        }
        let long = format!("https://example.com/{}", "a".repeat(MAX_LINK));
        assert_eq!(normalize(&long), Err(LinkError::Link));
        assert_eq!(host("https://[::1]:8/x"), Some("[::1]"));
        assert_eq!(host("https://a.b:8/x"), Some("a.b"));
    }

    #[test]
    fn a_theme_file_is_read_with_its_author_and_what_it_lacks() {
        let text = "name = \"Sea\"\nauthor = \"Ann\"\nodd = 1\n[colors]\ntext-default = \"#fff\"\n\
            [background]\nimage = \"sea.png\"\n[elements]\nfile = \"sea.css\"\n\
            css = '''@font-face { font-family: \"X\"; src: url(\"x.ttf\"); }\n\
            @font-face { font-family: \"Figtree\"; src: url(\"fonts/Figtree-Regular.ttf\"); }\n\
            #a { gap: 1px; }'''\n";
        let p = read("https://example.com/sea.toml", text.as_bytes()).unwrap();
        assert_eq!((p.name.as_str(), p.author.as_deref()), ("Sea", Some("Ann")));
        assert_eq!((p.colours, p.rules, p.css), (1, 1, false));
        assert_eq!(p.lost_files, ["sea.css", "sea.png", "x.ttf"]);
        assert_eq!(p.lost_entries, ["odd"]);
        assert_eq!(p.text, text);
        let link = "[colors]\n[background]\nimage = \"https://pics.example/a.png\"\n";
        let p = read("https://example.com/raw", link.as_bytes()).unwrap();
        assert_eq!(p.picture.as_deref(), Some("pics.example"));
        assert_eq!(p.name, "raw");
    }

    #[test]
    fn a_css_theme_is_converted_and_says_what_is_lost() {
        let p = read("https://example.com/t.theme.css", CSS.as_bytes()).unwrap();
        assert_eq!(p.name, "Night Sky");
        assert_eq!(p.author.as_deref(), Some("Bob"));
        assert!(p.css && p.colours > 0 && p.lost_imports == 1);
        assert!(
            p.lost_vars.contains(&"--made-up-colour".to_string()),
            "{:?}",
            p.lost_vars
        );
        let (theme, problems) = Theme::from_toml(&p.text, "x").unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(theme.author.as_deref(), Some("Bob"));
        let lines = p.lines(&say);
        assert!(lines.iter().any(|l| l.starts_with("theme-link-lost-css")));
        assert!(lines.iter().any(|l| l.contains("--made-up-colour")));
    }

    #[test]
    fn what_is_no_theme_is_refused() {
        let at = "https://example.com/x";
        let big = vec![b' '; MAX_BYTES as usize + 1];
        for (bytes, why) in [
            (&big[..], LinkError::TooBig(MAX_BYTES)),
            (b"\xff\xfe\x00", LinkError::NotText),
            (b"a\0b", LinkError::NotText),
            (b"\n<!DOCTYPE html><html>", LinkError::WebPage),
            (b".a { color: red; }", LinkError::Nothing),
        ] {
            assert_eq!(read(at, bytes), Err(why));
        }
        assert!(matches!(
            read("https://example.com/x.toml", b"[colors"),
            Err(LinkError::Theme(_))
        ));
        assert!(matches!(
            read("https://example.com/x.toml", b"[plugins]\na = 1"),
            Err(LinkError::Theme(_))
        ));
    }

    #[test]
    fn an_installed_theme_keeps_its_link_and_is_fetched_again() {
        let (_t, dir, active) = folder();
        let get = |url: &str, _: u64| {
            assert_eq!(url, "https://example.com/sea.toml");
            Ok(TOML.as_bytes().to_vec())
        };
        let found = look("https://example.com/sea.toml", &get).unwrap();
        let id = install(&dir, &found).unwrap();
        assert_eq!(id, "sea");
        assert!(dir.join("default.toml").is_file(), "the shipped themes too");
        assert!(!links(&dir)["sea"].auto && due(&dir).is_empty());
        themes::select(&dir, "sea", &active).unwrap();

        assert_eq!(update(&dir, "sea", &active, false, &get), Ok(Updated::Same));
        let new = TOML.replace("#ffffff", "#eeeeee");
        let get = |_: &str, _: u64| Ok(new.clone().into_bytes());
        assert_eq!(
            update(&dir, "sea", &active, false, &get),
            Ok(Updated::New { copy: None })
        );
        assert_eq!(std::fs::read_to_string(&active).unwrap(), new);
        assert_eq!(std::fs::read_to_string(dir.join("sea.toml")).unwrap(), new);
    }

    #[test]
    fn an_edited_theme_is_kept() {
        let (_t, dir, active) = folder();
        let get = |_: &str, _: u64| Ok(TOML.as_bytes().to_vec());
        let id = install(&dir, &look("https://example.com/sea.toml", &get).unwrap()).unwrap();
        std::fs::write(dir.join("sea.toml"), "name = \"Mine\"\n[colors]\n").unwrap();
        assert_eq!(update(&dir, &id, &active, true, &get), Ok(Updated::Edited));
        let copy = Some("sea-edited".to_string());
        assert_eq!(
            update(&dir, &id, &active, false, &get),
            Ok(Updated::New { copy })
        );
        let kept = std::fs::read_to_string(dir.join("sea-edited.toml")).unwrap();
        assert!(kept.contains("Mine"));
    }

    #[test]
    fn a_theme_updates_by_itself_only_when_switched_on_and_once_a_day() {
        let (_t, dir, active) = folder();
        let get = |_: &str, _: u64| Ok(TOML.as_bytes().to_vec());
        install(&dir, &look("https://example.com/sea.toml", &get).unwrap()).unwrap();
        set_auto(&dir, "sea", true).unwrap();
        assert!(due(&dir).is_empty(), "just fetched");
        let old = |links: &mut BTreeMap<String, Link>| links.get_mut("sea").unwrap().checked = 1;
        change(&dir, old).unwrap();
        assert_eq!(due(&dir), ["sea"]);
        // A link that fails waits a day too.
        let gone = |_: &str, _: u64| Err(LinkError::Download("404".into()));
        assert!(update(&dir, "sea", &active, true, &gone).is_err());
        assert!(due(&dir).is_empty());
    }

    #[test]
    fn a_new_theme_of_a_deleted_ones_name_is_not_its_links() {
        let (_t, dir, _) = folder();
        let get = |_: &str, _: u64| Ok(TOML.as_bytes().to_vec());
        install(&dir, &look("https://example.com/sea.toml", &get).unwrap()).unwrap();
        std::fs::remove_file(dir.join("sea.toml")).unwrap();
        assert!(links(&dir).is_empty());
        themes::save_new(&dir, "Sea", "name = \"Sea\"\n[colors]\n").unwrap();
        assert!(links(&dir).is_empty());
    }

    #[test]
    fn a_broken_links_file_is_no_links() {
        let (_t, dir, _) = folder();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE), "{").unwrap();
        assert!(links(&dir).is_empty());
    }
}
