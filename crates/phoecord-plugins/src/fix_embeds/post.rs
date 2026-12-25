//! Which posts a message links to, and where their previews and media may come from.
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! A link becomes a [`Post`]: a site, the post's own id, and the address of its page on a mirror,
//! built anew from checked parts. Nothing else of the link (its query, a name and password, a
//! port) ever reaches the mirror.

use super::Options;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Site {
    Twitter,
    Instagram,
    Tiktok,
}

/// The mirrors that give any program a page with the preview in it, one of the presets each. The
/// others answer Discord's own crawler only, sent it elsewhere or are closed (2026-12-25).
const TWITTER: &[&str] = &["fixupx.com", "fxtwitter.com"];
const INSTAGRAM: &[&str] = &["kirkstagram.com"];
const TIKTOK: &[&str] = &["tnktok.com"];

/// Every host the plugin asks: the mirrors' pages, and the pictures whose size a page left out.
pub(super) const FETCH: &[&str] = &[
    "fixupx.com",
    "fxtwitter.com",
    "mosaic.fxtwitter.com",
    "pbs.twimg.com",
    "kirkstagram.com",
    "*.cdninstagram.com",
    "tnktok.com",
    "vm.tnktok.com",
    "vt.tnktok.com",
];

/// The mirror to ask for `site`: the chosen one (`None`: the site is switched off) when it answers
/// programs, else the one that does. A host of the user's own is not in the plugin's list and is
/// never swapped for another: `None`.
fn mirror(chosen: Option<&str>, presets: &[&str], known: &[&'static str]) -> Option<&'static str> {
    let chosen = chosen?;
    let same = |m: &&&str| m.eq_ignore_ascii_case(chosen);
    if let Some(found) = known.iter().find(same) {
        return Some(found);
    }
    presets.iter().any(|m| same(&m)).then(|| known[0])
}

/// One linked post.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Post {
    pub site: Site,
    /// The post's id or short code.
    pub key: String,
    /// Its page on the mirror.
    pub page: String,
    /// A TikTok share link: `key` is not the id its own embed names.
    short: bool,
}

impl Post {
    pub fn of(link: &str, o: &Options) -> Option<Post> {
        let (host, path) = parts(link)?;
        let host = host.to_ascii_lowercase();
        let path = path.split('?').next().unwrap_or_default();
        let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let bare = ["www.", "mobile.", "m."]
            .iter()
            .find_map(|p| host.strip_prefix(p))
            .unwrap_or(&host);
        match bare {
            "x.com" | "twitter.com" => {
                let on = mirror(o.twitter.as_deref(), super::TWITTER_MIRRORS, TWITTER)?;
                let [user, "status" | "statuses", id, ..] = segments[..] else {
                    return None;
                };
                (name(user) && number(id)).then(|| Post {
                    site: Site::Twitter,
                    key: id.into(),
                    page: format!("https://{on}/{user}/status/{id}"),
                    short: false,
                })
            }
            "instagram.com" => {
                let on = mirror(o.instagram.as_deref(), super::INSTAGRAM_MIRRORS, INSTAGRAM)?;
                let (kind, code) = match segments[..] {
                    [kind, code] | [_, kind, code] => (kind, code),
                    _ => return None,
                };
                let kind = match kind {
                    "p" | "tv" => kind,
                    "reel" | "reels" => "reel",
                    _ => return None,
                };
                name(code).then(|| Post {
                    site: Site::Instagram,
                    key: code.into(),
                    page: format!("https://{on}/{kind}/{code}/"),
                    short: false,
                })
            }
            "tiktok.com" | "vm.tiktok.com" | "vt.tiktok.com" => {
                let on = mirror(o.tiktok.as_deref(), super::TIKTOK_MIRRORS, TIKTOK)?;
                let sub = &bare[..bare.len() - "tiktok.com".len()];
                let (key, path, short) = match segments[..] {
                    [user, kind @ ("video" | "photo"), id]
                        if user.strip_prefix('@').is_some_and(name) && number(id) =>
                    {
                        (id, format!("{on}/{user}/{kind}/{id}"), false)
                    }
                    ["t", code] if name(code) => (code, format!("{on}/t/{code}"), true),
                    [code] if name(code) && !sub.is_empty() => {
                        (code, format!("{sub}{on}/{code}"), true)
                    }
                    _ => return None,
                };
                Some(Post {
                    site: Site::Tiktok,
                    key: key.into(),
                    page: format!("https://{path}"),
                    short,
                })
            }
            _ => None,
        }
    }

    /// Whether both are the same post.
    pub fn same(&self, other: &Post) -> bool {
        self.site == other.site && self.key == other.key
    }

    /// Whether an embed that leads to `other` may be this link's: a share link's own embed names
    /// the post's real id, which the link does not tell.
    pub fn may_be(&self, other: &Post) -> bool {
        self.same(other) || (self.site == other.site && self.short && !other.short)
    }

    /// The mirror's host.
    pub fn host(&self) -> &str {
        host(&self.page).unwrap_or_default()
    }

    /// `url` from the mirror's page, when it is one the client may load for this post: on the
    /// mirror itself or on the site's own media hosts.
    pub fn media(&self, url: &str) -> Option<String> {
        let url = if url.starts_with('/') && !url.starts_with("//") {
            format!("https://{}{url}", self.host())
        } else {
            url.to_string()
        };
        if url.len() > 2048 || !url.starts_with("https://") {
            return None;
        }
        let from = host(&url)?.to_ascii_lowercase();
        let known: &[&str] = match self.site {
            Site::Twitter => &["video.twimg.com", "pbs.twimg.com", "mosaic.fxtwitter.com"],
            Site::Instagram => &[".cdninstagram.com", ".fbcdn.net"],
            Site::Tiktok => &[
                "tnktok.com",
                ".tiktokcdn.com",
                ".tiktokcdn-us.com",
                ".tiktokcdn-eu.com",
            ],
        };
        let of_site = known.iter().any(|k| {
            if k.starts_with('.') {
                from.ends_with(k)
            } else {
                from == *k
            }
        });
        (from == self.host() || of_site).then_some(url)
    }

    /// The page a mirror sent us on to, when it is one of this mirror's own.
    pub fn moved(&self, location: &str) -> Option<String> {
        let to = if location.starts_with('/') && !location.starts_with("//") {
            format!("https://{}{location}", self.host())
        } else {
            location.to_string()
        };
        let known: &[&str] = match self.site {
            Site::Twitter => TWITTER,
            Site::Instagram => INSTAGRAM,
            Site::Tiktok => &["tnktok.com", "vm.tnktok.com", "vt.tnktok.com"],
        };
        let at = host(&to)?;
        (to.starts_with("https://") && to.len() <= 2048 && known.contains(&at)).then_some(to)
    }
}

/// A web link's host, and its path and query. `None` for a link with anything else before its
/// path, like a port or the name and password in `https://x.com:a@example.com`, or with what some
/// parsers read as another host.
fn parts(link: &str) -> Option<(&str, &str)> {
    let (scheme, after) = link.split_once("://")?;
    if !(scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        || after.contains(|c: char| c == '\\' || c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let after = after.split('#').next().unwrap_or_default();
    let (host, rest) = after.split_at(after.find(['/', '?']).unwrap_or(after.len()));
    plain_host(host).then_some((host, rest))
}

pub(super) fn host(url: &str) -> Option<&str> {
    Some(parts(url)?.0)
}

fn plain_host(host: &str) -> bool {
    host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn name(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && !matches!(text, "." | "..")
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn number(text: &str) -> bool {
    (1..=20).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

fn escaped(before: &str) -> bool {
    (before.len() - before.trim_end_matches('\\').len()) % 2 == 1
}

fn run_of(text: &str, mark: char) -> usize {
    text.len() - text.trim_start_matches(mark).len()
}

/// The spoilers and the code in `text`. Marks that are never closed are ordinary text.
fn hidden(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(next) = text[at..].find(['`', '|']) {
        let start = at + next;
        let mark = if text[start..].starts_with('`') {
            '`'
        } else {
            '|'
        };
        let run = run_of(&text[start..], mark);
        if escaped(&text[..start]) || (mark == '|' && run == 1) {
            at = start + 1;
            continue;
        }
        let length = if mark == '|' { 2 } else { run.min(3) };
        let inside = start + length;
        let end = if mark == '|' {
            text[inside..]
                .match_indices("||")
                .find(|(at, _)| !escaped(&text[..inside + at]))
                .map(|(at, _)| inside + at + 2)
        } else if length == 3 {
            text[inside..].find("```").map(|at| inside + at + 3)
        } else {
            closing(text, inside, length)
        };
        if let Some(end) = end {
            found.push(start..end);
        }
        at = end.unwrap_or(start + run);
    }
    found
}

/// Where inline code opened by `length` backticks ends: after a run of just as many.
fn closing(text: &str, mut from: usize, length: usize) -> Option<usize> {
    loop {
        from += text[from..].find('`')?;
        let count = run_of(&text[from..], '`');
        from += count;
        if count == length {
            return Some(from);
        }
    }
}

/// The links of `text` Discord would give an embed: not in spoilers, code or `<>`.
pub(super) fn links(text: &str) -> Vec<&str> {
    let lower = text.to_ascii_lowercase();
    if !lower.contains("http") {
        return Vec::new();
    }
    let hidden = hidden(text);
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(next) = lower[at..].find("http") {
        let start = at + next;
        let rest = &text[start..];
        let end = rest
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '<' | '>' | '(' | ')' | '|' | '`' | '"')
            })
            .unwrap_or(rest.len());
        at = start + end.max("http".len());
        if !text[..start].ends_with(|c: char| c == '<' || c.is_ascii_alphanumeric())
            && !hidden.iter().any(|part| part.contains(&start))
        {
            found.push(
                rest[..end].trim_end_matches(['.', ',', '!', '?', ';', ':', ']', '\'', '*', '~']),
            );
        }
    }
    found
}
