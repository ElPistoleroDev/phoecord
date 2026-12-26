//! `fixReceived`: previews for the links other people send, on this client only.
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! A message with a post's link whose own embed is missing, or shows neither a video nor a
//! picture, goes on to the client at once and waits in [`Late`]. A timer asks the mirror, one post
//! a round, and the client gets a local `MESSAGE_UPDATE` with the embeds; Discord is told nothing.
//! What a mirror said is remembered, so an edit or the next page of history has it at once.
//!
//! The mirror sees the user's address and the link, so it is asked as little as can be:
//! - only for the channel on screen where the loader knows it ([`shown_channel_with`]); a message
//!   of another channel waits until that one is opened, ten minutes at most. Elsewhere: for new
//!   messages and the newest page of history;
//! - not for spoilers, code, `<links>`, messages with suppressed embeds, the user's own messages,
//!   messages other plugins dropped, or those HideMedia hides;
//! - after [`GRACE`], when Discord's own embed usually is there.

use super::mirror::{PAGE, Preview, Size, size_of};
use super::post::{self, Post, links};
use super::{Options, PLUGIN_ID};
use crate::bounded::Bounded;
use crate::hide_media::HiddenStore;
use crate::late::{self, Late};
use crate::state::Shared;
use phoecord_core::plugin::HostResponse;
use phoecord_core::{Host, Val};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// Posts of one message that get a preview.
const PER_MESSAGE: usize = 3;
/// Messages of one page of history that wait for a preview, the newest.
const PER_PAGE: usize = 20;
/// Answers remembered, and for how long: a media address expires.
const REMEMBERED: usize = 300;
const FRESH: Duration = Duration::from_secs(30 * 60);
/// How long a new message waits for Discord's own embed.
const GRACE: Duration = Duration::from_millis(1500);
/// How long a page of history has until the client knows its messages.
const LOADED: Duration = Duration::from_millis(500);
/// Between two posts, and between two looks at which channel is on screen.
const NEXT_MS: u64 = 1000;
const LOOK_MS: u64 = 1500;
/// How long a mirror that failed is left alone, unless it says itself.
const PAUSE: Duration = Duration::from_secs(5 * 60);
const LONGEST_PAUSE: u64 = 60 * 60;
/// Pages followed on the mirror itself.
const HOPS: usize = 2;
/// How much of a picture is loaded for its size.
const PICTURE: usize = 128 * 1024;
/// The mirrors send a browser on to the site and give this the page with the tags.
const AGENT: &str = "Mozilla/5.0 (compatible; EmbedPreview/1.0)";
/// Discord's `SUPPRESS_EMBEDS` message flag.
const SUPPRESS_EMBEDS: i64 = 1 << 2;

static SHOWN: OnceLock<fn() -> Option<u64>> = OnceLock::new();

/// `shown` tells the channel on screen, `None` while it does not know.
pub fn shown_channel_with(shown: fn() -> Option<u64>) {
    let _ = SHOWN.set(shown);
}

fn shown_channel() -> Option<u64> {
    SHOWN.get().and_then(|shown| shown())
}

struct Answer {
    /// `None`: nothing to show.
    preview: Option<Preview>,
    at: Instant,
}

struct State {
    answers: Bounded<String, Answer>,
    /// Mirrors that failed, and until when they are left alone.
    paused: HashMap<String, Instant>,
    /// Messages not to be looked at before.
    not_before: Bounded<u64, Instant>,
}

impl State {
    fn known(&self, post: &Post) -> Option<&Answer> {
        self.answers
            .get(&post.page)
            .filter(|a| a.at.elapsed() < FRESH)
    }

    fn paused(&self, host: &str) -> bool {
        self.paused.get(host).is_some_and(|t| Instant::now() < *t)
    }

    /// Whether the mirror is still to be asked about `post`.
    fn asks(&self, post: &Post) -> bool {
        self.known(post).is_none() && !self.paused(post.host())
    }
}

/// One link that has no preview of its own.
struct Bare {
    link: String,
    post: Post,
    /// Its own embed, which shows no media.
    embed: Option<usize>,
}

fn has_media(embed: &Val) -> bool {
    ["video", "image", "thumbnail"]
        .iter()
        .any(|key| matches!(embed.get(key), Some(Val::Map(m)) if !m.is_empty()))
}

/// The links of `message` that get a preview.
fn bare_links(message: &Val, o: &Options) -> Vec<Bare> {
    let flags = message.get("flags").and_then(Val::as_i64).unwrap_or(0);
    let Some(content) = message.str_at(&["content"]) else {
        return Vec::new();
    };
    if flags & SUPPRESS_EMBEDS != 0 {
        return Vec::new();
    }
    let embeds: Vec<(Option<Post>, bool)> = message
        .get("embeds")
        .map(Val::as_list)
        .unwrap_or_default()
        .iter()
        .map(|e| {
            let to = e.str_at(&["url"]).and_then(|url| Post::of(url, o));
            (to, has_media(e))
        })
        .collect();
    let mut found: Vec<Bare> = Vec::new();
    for link in links(content) {
        if found.len() == PER_MESSAGE {
            break;
        }
        let Some(post) = Post::of(link, o) else {
            continue;
        };
        if found.iter().any(|known| known.post.same(&post)) {
            continue;
        }
        let own = |(to, _): &&(Option<Post>, bool)| to.as_ref().is_some_and(|to| post.may_be(to));
        if embeds.iter().filter(own).any(|(_, media)| *media) {
            continue;
        }
        let embed = embeds.iter().position(|e| own(&e));
        found.push(Bare {
            link: link.to_string(),
            post,
            embed,
        });
    }
    found
}

pub(super) struct Received {
    state: Shared<State>,
    late: Arc<Late>,
    hidden: Arc<HiddenStore>,
    shown: fn() -> Option<u64>,
    grace: Duration,
}

impl Received {
    pub fn new(hidden: Arc<HiddenStore>) -> Received {
        Received {
            state: Shared::new(State {
                answers: Bounded::new(REMEMBERED),
                paused: HashMap::new(),
                not_before: Bounded::new(REMEMBERED),
            }),
            late: late::shared(),
            hidden,
            shown: shown_channel,
            grace: GRACE,
        }
    }

    pub fn on(host: &dyn Host) -> bool {
        host.setting("fixReceived").and_then(|v| v.as_bool()) == Some(true)
    }

    fn links(&self, host: &dyn Host, message: &Val, o: &Options) -> Vec<Bare> {
        let author = message.id_at(&["author", "id"]);
        if author.is_none_or(|id| host.self_ids().contains(&id))
            || message
                .id_at(&["id"])
                .is_none_or(|id| self.hidden.hides(host, id))
        {
            return Vec::new();
        }
        bare_links(message, o)
    }

    /// Puts the previews that are known into `message`: whether it changed, and whether a mirror
    /// is still to be asked.
    fn put(&self, host: &dyn Host, message: &mut Val, o: &Options) -> (bool, bool) {
        let bare = self.links(host, message, o);
        if bare.is_empty() {
            return (false, false);
        }
        let state = self.state.lock();
        let (mut changed, mut asks) = (false, false);
        for Bare { link, post, embed } in bare {
            asks |= state.asks(&post);
            let Some(preview) = state.known(&post).and_then(|a| a.preview.as_ref()) else {
                continue;
            };
            // A text for a text is no gain.
            if embed.is_some() && !preview.has_media() {
                continue;
            }
            let new = preview.embed(&link, &post);
            if message.get("embeds").is_none_or(|e| e.as_list().is_empty()) {
                message.set("embeds", Val::List(Vec::new()));
            }
            if let Some(embeds) = message.get_mut("embeds").and_then(Val::as_list_mut) {
                match embed.and_then(|at| embeds.get_mut(at)) {
                    Some(own) => *own = new,
                    None => embeds.push(new),
                }
                changed = true;
            }
        }
        (changed, asks)
    }

    fn wait(&self, host: &mut dyn Host, message: &Val, grace: Duration) {
        let Some(id) = message.id_at(&["id"]) else {
            return;
        };
        self.state
            .lock()
            .not_before
            .insert(id, Instant::now() + grace);
        let ms = u64::try_from(grace.as_millis()).unwrap_or(NEXT_MS);
        self.late.wait(host, PLUGIN_ID, message, ms);
    }

    /// A `MESSAGE_CREATE` or `MESSAGE_UPDATE` on its way to the client; whether it changed.
    pub fn message(&self, host: &mut dyn Host, message: &mut Val) -> bool {
        if !Received::on(host) {
            return false;
        }
        let (changed, asks) = self.put(host, message, &Options::read(host));
        if asks {
            self.wait(host, message, self.grace);
        }
        changed
    }

    /// A list of messages; whether it changed. With `open` it is a page of a channel, and mirrors
    /// may be asked about it.
    pub fn history(&self, host: &mut dyn Host, body: &mut Val, open: bool) -> bool {
        if !Received::on(host) {
            return false;
        }
        let o = Options::read(host);
        let query = host.request_query().unwrap_or_default();
        let newest = !phoecord_core::route::query_pairs(&query)
            .iter()
            .any(|(key, _)| matches!(key.as_str(), "before" | "after" | "around"));
        let mut changed = false;
        let mut waiting = 0;
        for message in body.as_list_mut().into_iter().flatten() {
            let (put, asks) = self.put(host, message, &o);
            changed |= put;
            if asks && open && newest && waiting < PER_PAGE {
                waiting += 1;
                self.wait(host, message, self.grace.min(LOADED));
            }
        }
        changed
    }

    pub fn is_due(&self, host: &dyn Host, name: &str, payload: &Val) -> bool {
        self.late.is_due(host, PLUGIN_ID, name, payload)
    }

    /// The timer: asks about one post, and gives the client what is known.
    pub fn look_up(&self, host: &mut dyn Host) {
        let on = Received::on(host);
        let o = Options::read(host);
        let shown = (self.shown)();
        let here = |message: &Val| shown.is_none() || message.id_at(&["channel_id"]) == shown;
        let ready = |state: &State, id: u64| {
            let from = state.not_before.get(&id);
            from.is_none_or(|t| Instant::now() >= *t)
        };
        // The newest first: it is the one most likely still in view.
        let waiting = self.late.of(host, PLUGIN_ID);
        if on {
            let next = waiting.iter().rev().find_map(|(id, message)| {
                if !here(message) || !ready(&self.state.lock(), *id) {
                    return None;
                }
                let bare = self.links(host, message, &o);
                let state = self.state.lock();
                bare.into_iter()
                    .map(|b| b.post)
                    .find(|post| state.asks(post))
            });
            if let Some(post) = next {
                self.ask(host, &post);
            }
        }
        // It may have been switched off while the mirror answered.
        let on = on && Received::on(host);
        let mut again: Option<u64> = None;
        for (id, _) in waiting {
            self.late.settle(PLUGIN_ID, id, |message| {
                if !on {
                    return false;
                }
                if !here(message) {
                    again = Some(again.unwrap_or(LOOK_MS));
                    return true;
                }
                if !ready(&self.state.lock(), id) {
                    again = Some(NEXT_MS);
                    return true;
                }
                let (changed, asks) = self.put(host, message, &o);
                if changed {
                    host.emit_dispatch(late::update(message, &["embeds"]));
                }
                if asks {
                    again = Some(NEXT_MS);
                }
                asks
            });
        }
        if let Some(ms) = again {
            self.late.come_back(host, PLUGIN_ID, ms);
        }
    }

    /// Asks the mirror about `post` and remembers what it said. Holds no lock meanwhile.
    fn ask(&self, host: &mut dyn Host, post: &Post) {
        let preview = match load(host, post) {
            Ok(preview) => preview,
            Err(pause) => {
                host.log(&format!(
                    "{} gives no preview now, asked again in {} s",
                    post.host(),
                    pause.as_secs()
                ));
                let until = Instant::now() + pause;
                self.state.lock().paused.insert(post.host().into(), until);
                return;
            }
        };
        let answer = Answer {
            preview,
            at: Instant::now(),
        };
        self.state.lock().answers.put(post.page.clone(), answer);
    }
}

fn get(host: &mut dyn Host, url: &str, most: usize) -> Result<HostResponse, String> {
    let range = format!("bytes=0-{}", most - 1);
    host.fetch_with(
        "GET",
        url,
        &[("User-Agent", AGENT), ("Range", &range)],
        None,
    )
}

/// What the mirror offers for `post` (`None`: nothing), or how long to leave it alone.
fn load(host: &mut dyn Host, post: &Post) -> Result<Option<Preview>, Duration> {
    let header = |r: &HostResponse, name: &str| {
        let found = r.headers.iter().find(|(key, _)| key == name);
        found.map(|(_, value)| value.clone())
    };
    let mut url = post.page.clone();
    for _ in 0..=HOPS {
        let r = get(host, &url, PAGE).map_err(|_| PAUSE)?;
        match r.status {
            200 | 206 => {
                let page = r.text.as_deref().unwrap_or_default();
                let Some(mut preview) = Preview::read(page, post) else {
                    return Ok(None);
                };
                if let Some(url) = preview.unsized_picture().map(str::to_string)
                    && let Some(picture) = &mut preview.picture
                {
                    picture.size = picture_size(host, &url);
                }
                return Ok(Some(preview));
            }
            301 | 302 | 303 | 307 | 308 => {
                match header(&r, "location").and_then(|to| post.moved(&to)) {
                    Some(to) if to != url => url = to,
                    _ => return Ok(None),
                }
            }
            429 | 500.. => {
                let asked = header(&r, "retry-after").and_then(|s| s.trim().parse::<u64>().ok());
                return Err(
                    asked.map_or(PAUSE, |s| Duration::from_secs(s.clamp(30, LONGEST_PAUSE)))
                );
            }
            _ => return Ok(None),
        }
    }
    Ok(None)
}

/// The size of the picture at `url`, from its start. Only on a host of the plugin's own list.
fn picture_size(host: &mut dyn Host, url: &str) -> Option<Size> {
    let from = post::host(url)?;
    let listed = |entry: &&str| phoecord_core::plugin::fetch_host_matches(entry, from);
    if !post::FETCH.iter().any(listed) {
        return None;
    }
    let r = get(host, url, PICTURE).ok()?;
    matches!(r.status, 200 | 206)
        .then(|| size_of(r.bytes.as_deref()?))
        .flatten()
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
