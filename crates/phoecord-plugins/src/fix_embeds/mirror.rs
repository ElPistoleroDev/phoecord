//! What a mirror's page says about a post, and the embed made of it.
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! The page is a stranger's text: only its Open Graph tags are read, texts are cut short and lose
//! what Discord would draw as a mention, a masked link, a spoiler, a heading or code, and media
//! may only come from the hosts [`Post::media`] knows.

use super::post::{Post, Site};
use phoecord_core::Val;
use std::collections::HashMap;

/// How much of a page is read, in bytes. The tags are at its start.
pub(super) const PAGE: usize = 512 * 1024;
/// The longest texts, in characters, and the most lines of a description.
const TITLE: usize = 200;
const DESCRIPTION: usize = 1000;
const LINES: usize = 25;
const SITE: usize = 40;
/// The longest side of a picture or video believed.
const WIDEST: i64 = 1 << 14;
/// The longest entity read, `&#x10FFFF;`.
const ENTITY: usize = 10;

pub(super) type Size = (i64, i64);

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Media {
    pub url: String,
    /// `None`: the page did not say.
    pub size: Option<Size>,
}

/// What a page offers.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Preview {
    title: Option<String>,
    description: Option<String>,
    color: Option<i64>,
    site: Option<String>,
    video: Option<Media>,
    pub picture: Option<Media>,
    /// The page wants its picture small, beside the text.
    small: bool,
}

impl Preview {
    /// The preview in `page`, `None` when there is nothing to show.
    pub fn read(page: &str, post: &Post) -> Option<Preview> {
        let tags = tags(cut(page, PAGE));
        let get = |name: &str| tags.get(name).map(String::as_str);
        let line = |name, most| {
            let text = tame(get(name)?, most, 1);
            (!text.is_empty()).then_some(text)
        };
        let side = |name: &str| {
            let side = get(name)?.parse::<i64>().ok()?;
            (1..=WIDEST).contains(&side).then_some(side)
        };
        let media = |url: Option<String>, width: &str, height: &str| {
            url.map(|url| Media {
                url,
                size: side(width).zip(side(height)),
            })
        };
        let link = |name: &str| post.media(get(name)?);
        let video = media(
            link("og:video:secure_url").or_else(|| link("og:video")),
            "og:video:width",
            "og:video:height",
        );
        let picture = media(link("og:image"), "og:image:width", "og:image:height")
            // The client asks for every picture with a size and a format in the address; these
            // refuse any query. The text goes without the author's face.
            .filter(|p| !p.url.starts_with("https://pbs.twimg.com/profile_images/"));
        let description = get("og:description")
            .map(|d| tame(d, DESCRIPTION, LINES))
            .filter(|d| !d.is_empty());
        if video.is_none() && picture.is_none() && description.is_none() {
            return None;
        }
        Some(Preview {
            title: line("og:title", TITLE),
            description,
            color: get("theme-color")
                .and_then(|c| c.strip_prefix('#'))
                .filter(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()))
                .and_then(|c| i64::from_str_radix(c, 16).ok()),
            site: line("og:site_name", SITE),
            video,
            picture,
            small: get("twitter:card") == Some("summary"),
        })
    }

    /// Whether it has a video or a picture.
    pub fn has_media(&self) -> bool {
        self.video.is_some() || self.picture.is_some()
    }

    /// The picture whose size only the picture itself tells. Beside a video it takes the video's.
    pub fn unsized_picture(&self) -> Option<&str> {
        let picture = self.picture.as_ref().filter(|p| p.size.is_none())?;
        self.video.is_none().then_some(picture.url.as_str())
    }

    /// The embed for `link`, as Discord sends one.
    pub fn embed(&self, link: &str, post: &Post) -> Val {
        let mut e = Val::map();
        e.set("type", Val::Str("rich".into()));
        e.set("url", Val::Str(link.into()));
        for (key, text) in [("title", &self.title), ("description", &self.description)] {
            if let Some(text) = text {
                e.set(key, Val::Str(text.clone()));
            }
        }
        if let Some(color) = self.color {
            e.set("color", Val::Int(color));
        }
        if let Some(site) = &self.site {
            let mut provider = Val::map();
            provider.set("name", Val::Str(site.clone()));
            e.set("provider", provider);
        }
        let video = self.video.as_ref().map(|v| v.size.unwrap_or((1280, 720)));
        if let (Some(v), Some(size)) = (&self.video, video) {
            e.set("video", media(&v.url, &v.url, size));
        }
        if let Some(p) = &self.picture {
            // Discord stretches a picture to the size it is told.
            let size =
                video
                    .or(p.size)
                    .unwrap_or(if self.small { (200, 200) } else { (1200, 675) });
            let key = if video.is_some() || self.small {
                "thumbnail"
            } else {
                "image"
            };
            e.set(key, media(&p.url, &loadable(&p.url, post), size));
        }
        e
    }
}

/// The address the client loads a post's picture from. X's photo host answers 404 to the size and
/// format the client adds; the mirror's own photo address drops them and leads to the same photo.
fn loadable(url: &str, post: &Post) -> String {
    match post.page.strip_prefix("https://") {
        Some(page)
            if post.site == Site::Twitter && url.starts_with("https://pbs.twimg.com/media/") =>
        {
            format!("https://d.{page}")
        }
        _ => url.to_string(),
    }
}

fn media(url: &str, proxy_url: &str, (width, height): Size) -> Val {
    let mut m = Val::map();
    m.set("url", Val::Str(url.into()));
    m.set("proxy_url", Val::Str(proxy_url.into()));
    m.set("width", Val::Int(width));
    m.set("height", Val::Int(height));
    m
}

/// The first `most` bytes of `text`, or a little fewer: never half a character.
fn cut(text: &str, most: usize) -> &str {
    let mut end = most.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// `text` as it may stand in an embed: at most `most` characters and `lines` lines, no control or
/// direction characters, and an invisible space inside everything that would become a mention, a
/// masked link, a spoiler, a heading, a quote, a list or code.
fn tame(text: &str, most: usize, lines: usize) -> String {
    let mut kept = Vec::new();
    for line in text.lines().map(clean) {
        // One empty line in a row.
        if line.is_empty() && kept.last().is_none_or(String::is_empty) {
            continue;
        }
        kept.push(line);
        if kept.len() == lines {
            break;
        }
    }
    let joined = kept.join("\n");
    let joined = joined.trim();
    if joined.chars().count() <= most {
        return joined.to_string();
    }
    let mut out: String = joined.chars().take(most - 1).collect();
    out.push('…');
    out
}

fn clean(line: &str) -> String {
    let mut out = String::new();
    let mut last = ' ';
    let chars = line.chars().filter(|c| {
        !c.is_control()
            && !matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    });
    for c in chars {
        let doubled = c == last && matches!(c, '*' | '_' | '~' | '|' | '`');
        let mention = last == '<' && !c.is_whitespace() || last == '@' && !c.is_whitespace();
        if doubled || mention || (last == ']' && c == '(') {
            out.push('\u{200b}');
        }
        out.push(c);
        last = c;
    }
    let out = out.trim();
    if out.starts_with(['#', '>', '-', '*']) {
        format!("\u{200b}{out}")
    } else {
        out.to_string()
    }
}

/// The page's `<meta>` tags by name, each its first value that is not empty.
fn tags(page: &str) -> HashMap<&str, String> {
    let mut tags = HashMap::new();
    let mut rest = page;
    while let Some(at) = rest.find("<meta") {
        let (name, value, after) = attributes(&rest[at + "<meta".len()..]);
        rest = after;
        if !name.is_empty() && !value.trim().is_empty() {
            tags.entry(name).or_insert_with(|| unescape(value));
        }
    }
    tags
}

/// The name and content of a tag up to its end, and what follows it. A quoted `>` stays in its
/// value.
fn attributes(tag: &str) -> (&str, &str, &str) {
    let (mut key, mut content) = ("", "");
    let mut rest = tag;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if rest.is_empty() {
            return (key, content, rest);
        }
        if let Some(after) = rest.strip_prefix('>') {
            return (key, content, after);
        }
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '=' | '>'))
            .unwrap_or(rest.len());
        let name = &rest[..end];
        rest = rest[end..].trim_start();
        let Some(value) = rest.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let (value, after) = match value.chars().next() {
            Some(quote @ ('"' | '\'')) => {
                let value = &value[1..];
                value.split_once(quote).unwrap_or((value, ""))
            }
            _ => value.split_at(
                value
                    .find(|c: char| c.is_whitespace() || c == '>')
                    .unwrap_or(value.len()),
            ),
        };
        if name.eq_ignore_ascii_case("content") {
            content = value;
        } else if name.eq_ignore_ascii_case("name") || name.eq_ignore_ascii_case("property") {
            key = value;
        }
        rest = after;
    }
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let known = rest
            .bytes()
            .take(ENTITY)
            .position(|b| b == b';')
            .and_then(|end| Some((entity(&rest[1..end])?, end + 1)));
        let (letter, taken) = known.unwrap_or(('&', 1));
        out.push(letter);
        rest = &rest[taken..];
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        code => {
            let code = code.strip_prefix('#')?;
            let number = match code.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => code.parse().ok()?,
            };
            char::from_u32(number)?
        }
    })
}

/// The size of a PNG or JPEG from its first bytes.
pub(super) fn size_of(image: &[u8]) -> Option<Size> {
    let short = |at: usize| {
        let b = image.get(at..at.checked_add(2)?)?;
        Some(i64::from(b[0]) << 8 | i64::from(b[1]))
    };
    let (width, height) = if image.starts_with(b"\x89PNG") {
        (short(16)? << 16 | short(18)?, short(20)? << 16 | short(22)?)
    } else if image.starts_with(&[0xFF, 0xD8]) {
        let mut at = 2;
        loop {
            // Each segment is its marker, its length and that many bytes. The frame's, SOF0 to
            // SOF15 but for three others there, holds the size.
            let marker = short(at)?;
            if marker >> 8 != 0xFF {
                return None;
            }
            if matches!(marker, 0xFFC0..=0xFFCF) && !matches!(marker, 0xFFC4 | 0xFFC8 | 0xFFCC) {
                break (short(at + 7)?, short(at + 5)?);
            }
            at += 2 + usize::try_from(short(at + 2)?).ok()?;
        }
    } else {
        return None;
    };
    let fits = |side| (1..=WIDEST).contains(&side);
    (fits(width) && fits(height)).then_some((width, height))
}
