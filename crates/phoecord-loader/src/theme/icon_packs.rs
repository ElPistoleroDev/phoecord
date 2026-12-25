//! Icon packs: the client's own icons drawn from someone's SVG files.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! A pack is a folder, or a zip of one, with a `manifest.json` and SVG files:
//!
//! ```json
//! {
//!   "name": "Outline",
//!   "author": "someone",
//!   "icons": { "Settings": "svg/settings.svg", "Microphone": "svg/mic.svg" }
//! }
//! ```
//!
//! `icons` names the client's icons (`icons/Settings.svg` in the client is `Settings`; the case,
//! `_`, `-`, an `ic_mana_` in front and an `Icon` at the end do not matter). Without `icons` each
//! SVG file is the icon it is named after. A manifest alone may hold its icons as
//! `data:image/svg+xml` texts.
//!
//! [`install`] reads all of it, leaves out each icon [`svg_check`] refuses, and writes a clean copy
//! to `icon-packs/<id>` in PhoeCord's data folder: `manifest.json` and `<key>.svg` files. The one in
//! use is `icon_pack` of `[looks]` ([`super::looks`]); [`load`] reads it, checking it again, since
//! anyone may put a folder there by hand. What draws them is `hooks::icon_pack`.

use super::link::{self, LinkError, Say};
use super::svg_check;
use crate::ui::themes;
use base64::Engine;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub const MANIFEST: &str = "manifest.json";
/// The largest pack taken, packed, in bytes.
pub const MAX_BYTES: u64 = 8 * 1024 * 1024;
/// The most a pack's files hold together, unpacked.
const MAX_UNPACKED: u64 = 16 * 1024 * 1024;
const MAX_MANIFEST: u64 = 4 * 1024 * 1024;
/// The most files of a zip looked at, and icons of a pack kept; the client has about 760.
const MAX_FILES: usize = 8192;
const MAX_ICONS: usize = 2048;

/// The strings this module asks for.
pub const KEYS: &[&str] = &[
    "icon-pack-err-read",
    "icon-pack-err-manifest",
    "icon-pack-err-none",
    "icon-pack-err-size",
    "icon-pack-err-unknown",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackError {
    /// The file or folder does not read: why.
    Read(String),
    /// No `manifest.json`, or one that does not read: why.
    Manifest(String),
    /// Not one icon that can be used.
    NoIcons,
    TooBig,
    Unknown,
    Link(LinkError),
}

impl PackError {
    pub fn text(&self, say: Say<'_>) -> String {
        match self {
            PackError::Read(why) => say("icon-pack-err-read", &[("why", why)]),
            PackError::Manifest(why) => say("icon-pack-err-manifest", &[("why", why)]),
            PackError::NoIcons => say("icon-pack-err-none", &[]),
            PackError::TooBig => say("icon-pack-err-size", &[]),
            PackError::Unknown => say("icon-pack-err-unknown", &[]),
            PackError::Link(e) => e.text(say),
        }
    }
}

impl From<std::io::Error> for PackError {
    fn from(e: std::io::Error) -> PackError {
        PackError::Read(e.to_string())
    }
}

#[derive(serde::Deserialize, serde::Serialize)]
struct Manifest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    version: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    icons: BTreeMap<String, String>,
    /// How many icons [`install`] wrote: the page lists the packs every second, and need not count
    /// their files.
    #[serde(default)]
    count: usize,
}

/// A pack that was read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pack {
    pub name: String,
    pub author: String,
    pub version: String,
    /// SVG by icon [`key`].
    pub icons: BTreeMap<String, Vec<u8>>,
    /// The icons left out, with why; the client's own are drawn for them.
    pub refused: Vec<(String, String)>,
}

/// A pack of the packs folder, for a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub author: String,
    /// How many SVG files it has.
    pub icons: usize,
}

/// The folder the packs are in, under PhoeCord's data folder.
pub fn folder(data: &Path) -> PathBuf {
    data.join("icon-packs")
}

/// One spelling of an icon's name, empty for a name with no letter or digit: `AngleBrackets`,
/// `ic_mana_angle_brackets` and `angle-brackets-icon` are one icon.
pub fn key(name: &str) -> String {
    let name = name.strip_prefix("ic_mana_").unwrap_or(name);
    let plain: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    match plain.strip_suffix("icon") {
        Some(rest) if !rest.is_empty() => rest.to_owned(),
        _ => plain,
    }
}

/// Where a pack's files are read from. Names are relative, with `/`.
trait Files {
    fn names(&self) -> Vec<String>;
    fn get(&mut self, name: &str, most: u64) -> Result<Vec<u8>, String>;
}

fn read_capped(from: impl Read, most: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    from.take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    match bytes.len() as u64 > most {
        true => Err(format!("larger than {} KB", most / 1024)),
        false => Ok(bytes),
    }
}

/// `name` as a relative path that stays inside, with `/` between its parts.
fn inside(name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    let path = Path::new(&name);
    let plain = path
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| match c {
            Component::Normal(part) => part.to_str().filter(|p| !p.contains(':')),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    (!plain.is_empty()).then(|| plain.join("/"))
}

struct Folder(PathBuf);

impl Files for Folder {
    fn names(&self) -> Vec<String> {
        fn walk(dir: &Path, under: &str, depth: usize, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let name = entry.file_name();
                let (Some(name), Ok(kind)) = (name.to_str(), entry.file_type()) else {
                    continue;
                };
                if out.len() >= MAX_FILES || name.starts_with('.') {
                    continue;
                }
                let name = format!("{under}{name}");
                // `file_type` does not follow links, so a linked folder is never walked.
                if kind.is_dir() && depth < 4 {
                    walk(&entry.path(), &format!("{name}/"), depth + 1, out);
                } else if kind.is_file() {
                    out.push(name);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.0, "", 0, &mut out);
        out.sort();
        out
    }

    fn get(&mut self, name: &str, most: u64) -> Result<Vec<u8>, String> {
        let path = self.0.join(name);
        // A link inside the pack may lead out of it.
        let root = self.0.canonicalize().map_err(|e| e.to_string())?;
        let real = path.canonicalize().map_err(|e| e.to_string())?;
        if !real.starts_with(&root) {
            return Err("outside of the pack's folder".to_owned());
        }
        let file = std::fs::File::open(real).map_err(|e| e.to_string())?;
        read_capped(file, most)
    }
}

struct Zip<'a>(zip::ZipArchive<std::io::Cursor<&'a [u8]>>);

impl Files for Zip<'_> {
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .0
            .file_names()
            .flatten()
            .map(std::borrow::Cow::into_owned)
            .collect();
        names.sort();
        names
    }

    fn get(&mut self, name: &str, most: u64) -> Result<Vec<u8>, String> {
        let file = self.0.by_name(name).map_err(|e| e.to_string())?;
        read_capped(file, most)
    }
}

/// A manifest alone: it has no files beside it.
struct Alone<'a>(&'a [u8]);

impl Files for Alone<'_> {
    fn names(&self) -> Vec<String> {
        vec![MANIFEST.to_owned()]
    }

    fn get(&mut self, name: &str, _: u64) -> Result<Vec<u8>, String> {
        match name == MANIFEST {
            true => Ok(self.0.to_vec()),
            false => Err("not in the manifest; install the pack's zip".to_owned()),
        }
    }
}

/// The SVG in a `data:` text.
fn data_svg(value: &str) -> Result<Vec<u8>, String> {
    let (kind, body) = value.split_once(',').ok_or("a broken data: text")?;
    if !kind.starts_with("data:image/svg+xml") {
        return Err("a picture other than SVG".to_owned());
    }
    if body.len() > 2 * svg_check::MAX_SVG {
        return Err("larger than 64 KB".to_owned());
    }
    if kind.ends_with(";base64") {
        return base64::engine::general_purpose::STANDARD
            .decode(body.trim())
            .map_err(|e| e.to_string());
    }
    let mut out = Vec::with_capacity(body.len());
    let mut rest = body.as_bytes();
    while let [first, after @ ..] = rest {
        rest = after;
        let hex = after.get(..2).and_then(|h| std::str::from_utf8(h).ok());
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(byte) if *first == b'%' => {
                out.push(byte);
                rest = &after[2..];
            }
            _ => out.push(*first),
        }
    }
    Ok(out)
}

/// Reads and checks a whole pack; `hint` names one whose manifest does not.
fn read(files: &mut dyn Files, hint: &str) -> Result<Pack, PackError> {
    let names = files.names();
    // The zip of a repository has everything one folder down.
    let manifest = names
        .iter()
        .filter(|n| *n == MANIFEST || n.ends_with(&format!("/{MANIFEST}")))
        .min_by_key(|n| n.matches('/').count())
        .ok_or_else(|| PackError::Manifest(format!("no {MANIFEST}")))?;
    let root = manifest[..manifest.len() - MANIFEST.len()].to_owned();
    let text = files
        .get(manifest, MAX_MANIFEST)
        .map_err(PackError::Manifest)?;
    let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&text);
    let manifest: Manifest =
        serde_json::from_slice(text).map_err(|e| PackError::Manifest(e.to_string()))?;
    let clean = |text: &str| -> String {
        let text: String = text.chars().filter(|c| !c.is_control()).take(80).collect();
        text.trim().to_owned()
    };
    let mut pack = Pack {
        name: Some(clean(&manifest.name))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| clean(hint)),
        author: clean(&manifest.author),
        version: clean(&manifest.version),
        ..Pack::default()
    };
    let wanted: Vec<(String, String)> = match manifest.icons.is_empty() {
        false => manifest.icons.into_iter().collect(),
        true => names
            .iter()
            .filter_map(|n| n.strip_prefix(&root))
            .filter_map(|n| {
                let file = n.rsplit('/').next()?;
                let (stem, end) = file.rsplit_once('.')?;
                (end.eq_ignore_ascii_case("svg")).then(|| (stem.to_owned(), n.to_owned()))
            })
            .collect(),
    };
    let mut unpacked = 0;
    for (name, value) in wanted.into_iter().take(MAX_FILES) {
        let key = key(&name);
        if key.is_empty() || pack.icons.contains_key(&key) {
            continue;
        }
        if pack.icons.len() >= MAX_ICONS {
            break;
        }
        let svg = match value.starts_with("data:") {
            true => data_svg(&value),
            false => inside(&value)
                .ok_or_else(|| "a path outside of the pack".to_owned())
                .and_then(|path| files.get(&format!("{root}{path}"), svg_check::MAX_SVG as u64)),
        };
        let svg = svg.and_then(|svg| match svg_check::check(&svg) {
            Ok(()) => Ok(svg),
            Err(why) => Err(why.to_owned()),
        });
        match svg {
            Ok(svg) => {
                unpacked += svg.len() as u64;
                if unpacked > MAX_UNPACKED {
                    return Err(PackError::TooBig);
                }
                pack.icons.insert(key, svg);
            }
            Err(why) => pack.refused.push((clean(&name), why)),
        }
    }
    match pack.icons.is_empty() {
        true => Err(PackError::NoIcons),
        false => Ok(pack),
    }
}

/// A pack from the bytes of a zip or of a manifest.
pub fn from_bytes(bytes: &[u8], hint: &str) -> Result<Pack, PackError> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(PackError::TooBig);
    }
    if !bytes.starts_with(b"PK") {
        return read(&mut Alone(bytes), hint);
    }
    let zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| PackError::Read(e.to_string()))?;
    if zip.len() > MAX_FILES {
        return Err(PackError::TooBig);
    }
    read(&mut Zip(zip), hint)
}

/// A pack from a zip, a manifest (with the files beside it) or a folder on the disk.
pub fn from_path(path: &Path) -> Result<Pack, PackError> {
    let hint = |path: &Path| {
        let stem = path.file_stem().unwrap_or_default();
        stem.to_string_lossy().into_owned()
    };
    if path.is_dir() {
        return read(&mut Folder(path.to_owned()), &hint(path));
    }
    if path.file_name().is_some_and(|n| n == MANIFEST)
        && let Some(dir) = path.parent()
    {
        return read(&mut Folder(dir.to_owned()), &hint(dir));
    }
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > MAX_BYTES {
        return Err(PackError::TooBig);
    }
    from_bytes(
        &read_capped(file, MAX_BYTES).map_err(PackError::Read)?,
        &hint(path),
    )
}

/// The zip a user's link means: GitHub's page of a repository is the zip of its default branch.
fn zip_link(url: &str) -> Option<String> {
    let path = url.strip_prefix("https://github.com/")?;
    let steps: Vec<&str> = path.trim_end_matches('/').split('/').collect();
    match steps.as_slice() {
        [owner, repo] if !repo.is_empty() => {
            let repo = repo.trim_end_matches(".git");
            Some(format!(
                "https://github.com/{owner}/{repo}/archive/HEAD.zip"
            ))
        }
        _ => None,
    }
}

/// Fetches the pack `url` leads to; `get` as [`super::fetch::via`] gives it, with its limits.
pub fn from_link(url: &str, get: link::Get<'_>) -> Result<Pack, PackError> {
    let url = link::normalize(url).map_err(PackError::Link)?;
    let url = zip_link(&url).unwrap_or(url);
    let bytes = get(&url, MAX_BYTES).map_err(PackError::Link)?;
    let head = bytes.trim_ascii_start();
    if head.starts_with(b"<") {
        return Err(PackError::Link(LinkError::WebPage));
    }
    let bare = url.split(['?', '#']).next().unwrap_or_default();
    let file = bare.rsplit('/').next().unwrap_or_default();
    let hint = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    from_bytes(&bytes, hint)
}

/// Writes `pack` into the packs folder `dir`, over an earlier one of the same name. Returns its id.
pub fn install(dir: &Path, pack: &Pack) -> Result<String, PackError> {
    let id = themes::slug(&pack.name);
    let stage = dir.join(format!(".new-{id}"));
    let old = dir.join(format!(".old-{id}"));
    let _ = std::fs::remove_dir_all(&stage);
    let _ = std::fs::remove_dir_all(&old);
    std::fs::create_dir_all(&stage)?;
    let written = (|| -> std::io::Result<()> {
        let manifest = Manifest {
            name: pack.name.clone(),
            author: pack.author.clone(),
            version: pack.version.clone(),
            icons: BTreeMap::new(),
            count: pack.icons.len(),
        };
        let text = serde_json::to_vec_pretty(&manifest).map_err(std::io::Error::other)?;
        std::fs::write(stage.join(MANIFEST), text)?;
        for (key, svg) in &pack.icons {
            // The end keeps a name such as `con` from being a device of Windows'.
            std::fs::write(stage.join(format!("{key}_icon.svg")), svg)?;
        }
        let to = dir.join(&id);
        if to.exists() {
            std::fs::rename(&to, &old)?;
        }
        std::fs::rename(&stage, &to).inspect_err(|_| {
            // The earlier pack stays when the new one cannot take its place.
            let _ = std::fs::rename(&old, &to);
        })
    })();
    let _ = std::fs::remove_dir_all(&stage);
    let _ = std::fs::remove_dir_all(&old);
    written?;
    Ok(id)
}

/// Whether `id` names a pack's folder.
fn is_id(id: &str) -> bool {
    themes::is_bare_id(id) && !id.starts_with('.')
}

/// The pack `id` of the packs folder.
pub fn load(dir: &Path, id: &str) -> Result<Pack, PackError> {
    let path = dir.join(id);
    if !is_id(id) || !path.is_dir() {
        return Err(PackError::Unknown);
    }
    read(&mut Folder(path), id)
}

/// Deletes the pack `id`.
pub fn remove(dir: &Path, id: &str) -> Result<(), PackError> {
    let path = dir.join(id);
    if !is_id(id) || !path.join(MANIFEST).is_file() {
        return Err(PackError::Unknown);
    }
    Ok(std::fs::remove_dir_all(path)?)
}

/// The packs of the packs folder, by name. Reads their manifests only.
pub fn list(dir: &Path) -> Vec<Installed> {
    let mut packs: Vec<Installed> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let id = entry
                .file_name()
                .into_string()
                .ok()
                .filter(|id| is_id(id))?;
            let mut files = Folder(entry.path());
            let text = files.get(MANIFEST, MAX_MANIFEST).ok()?;
            let manifest: Manifest = serde_json::from_slice(&text).ok()?;
            let icons = match manifest.icons.len() {
                0 if manifest.count > 0 => manifest.count,
                0 => files.names().iter().filter(|n| n.ends_with(".svg")).count(),
                count => count,
            };
            Some(Installed {
                name: match manifest.name.trim() {
                    "" => id.clone(),
                    name => name.chars().filter(|c| !c.is_control()).take(80).collect(),
                },
                author: manifest.author.chars().take(80).collect(),
                icons,
                id,
            })
        })
        .collect();
    packs.sort_by(|a, b| (a.name.to_lowercase(), &a.id).cmp(&(b.name.to_lowercase(), &b.id)));
    packs
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const SVG: &str = "<svg viewBox=\"0 0 24 24\"><path d=\"M0 0h24v24z\"/></svg>";

    fn zipped(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn an_icon_has_one_key_however_it_is_spelled() {
        for name in [
            "AngleBrackets",
            "ic_mana_angle_brackets",
            "angle-brackets-icon",
            "AngleBracketsIcon",
        ] {
            assert_eq!(key(name), "anglebrackets", "{name}");
        }
        assert_eq!(key("Icon"), "icon");
        assert_eq!(key("--"), "");
    }

    #[test]
    fn a_zip_is_installed_clean_listed_loaded_and_removed() {
        let temp = tempfile::tempdir().unwrap();
        let dir = folder(temp.path());
        let bytes = zipped(&[
            (
                "pack-main/manifest.json",
                r#"{"name":"My Pack","author":"me","icons":{"Settings":"svg/a.svg","Bad":"svg/b.svg",
                   "Up":"../../a.svg","Gone":"no.svg","Png":"data:image/png;base64,AA=="}}"#,
            ),
            ("pack-main/svg/a.svg", SVG),
            ("pack-main/svg/b.svg", "<svg><script/></svg>"),
            ("pack-main/run.exe", "MZ"),
        ]);
        let pack = from_bytes(&bytes, "hint").unwrap();
        assert_eq!(pack.icons.keys().collect::<Vec<_>>(), ["settings"]);
        let refused: Vec<&str> = pack.refused.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(refused, ["Bad", "Gone", "Png", "Up"]);
        let id = install(&dir, &pack).unwrap();
        assert_eq!(id, "my-pack");
        // Again over itself.
        assert_eq!(install(&dir, &pack).unwrap(), id);
        let listed = list(&dir);
        assert_eq!(listed.len(), 1, "{listed:?}");
        assert_eq!((listed[0].name.as_str(), listed[0].icons), ("My Pack", 1));
        let loaded = load(&dir, &id).unwrap();
        assert_eq!((loaded.icons, loaded.author), (pack.icons, "me".into()));
        assert_eq!(remove(&dir, ".."), Err(PackError::Unknown));
        remove(&dir, &id).unwrap();
        assert_eq!(load(&dir, &id), Err(PackError::Unknown));
        assert!(list(&dir).is_empty());
    }

    #[test]
    fn files_named_after_the_icons_need_no_list() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join(MANIFEST), "{}").unwrap();
        std::fs::write(temp.path().join("Microphone.svg"), SVG).unwrap();
        for path in [temp.path().to_owned(), temp.path().join(MANIFEST)] {
            let pack = from_path(&path).unwrap();
            assert!(pack.icons.contains_key("microphone"), "{pack:?}");
            assert!(!pack.name.is_empty());
        }
    }

    #[test]
    fn a_link_leads_to_a_zip_or_a_manifest_with_its_icons_in_it() {
        let text = format!(
            "{{\"icons\":{{\"A\":\"data:image/svg+xml,{}\",\"B\":\"data:image/svg+xml;base64,{}\"}}}}",
            SVG.replace('"', "%22"),
            base64::engine::general_purpose::STANDARD.encode(SVG)
        );
        let get = |url: &str, most: u64| {
            assert_eq!(most, MAX_BYTES);
            assert_eq!(url, "https://a.example/outline.json?x=1");
            Ok(text.clone().into_bytes())
        };
        let pack = from_link("https://a.example/outline.json?x=1", &get).unwrap();
        assert_eq!((pack.name.as_str(), pack.icons.len()), ("outline", 2));
        assert_eq!(pack.icons["a"], SVG.as_bytes());
        let get = |url: &str, _: u64| {
            assert_eq!(url, "https://github.com/a/b/archive/HEAD.zip");
            Ok(b"<!DOCTYPE html>".to_vec())
        };
        assert_eq!(
            from_link("https://github.com/a/b", &get),
            Err(PackError::Link(LinkError::WebPage))
        );
        let never = |_: &str, _: u64| panic!("fetched");
        assert_eq!(
            from_link("http://a.example/p.zip", &never),
            Err(PackError::Link(LinkError::Link))
        );
    }

    #[test]
    fn broken_and_oversized_packs_say_why() {
        assert!(matches!(from_bytes(b"{", ""), Err(PackError::Manifest(_))));
        assert_eq!(from_bytes(b"{}", ""), Err(PackError::NoIcons));
        assert!(matches!(from_bytes(b"PK??", ""), Err(PackError::Read(_))));
        let no_manifest = zipped(&[("a.svg", SVG)]);
        let read = from_bytes(&no_manifest, "");
        assert!(matches!(read, Err(PackError::Manifest(_))));
        let big = vec![b' '; MAX_BYTES as usize + 1];
        assert_eq!(from_bytes(&big, ""), Err(PackError::TooBig));
        let long = " ".repeat(svg_check::MAX_SVG + 1);
        let zip = zipped(&[(MANIFEST, "{}"), ("A.svg", &long), ("B.svg", SVG)]);
        let pack = from_bytes(&zip, "").unwrap();
        assert_eq!((pack.icons.len(), pack.refused.len()), (1, 1));
    }

    #[test]
    fn paths_stay_inside() {
        assert_eq!(inside("./a\\b.svg").as_deref(), Some("a/b.svg"));
        for out in ["../a", "a/../../b", "/etc/x", "C:/x", "c:x", ""] {
            assert_eq!(inside(out), None, "{out}");
        }
    }
}
