//! StaffTags: a small tag beside the names of a server's staff, in messages and in the member list
//! (Equicord: MoreUserTags).
//!
//! The tags and which permissions earn them are adapted from Equicord
//! `src/equicordplugins/moreUserTags` (GPL-3.0-or-later, Copyright (c) 2025 Vendicated and
//! contributors; authors Cyn, TheSun, RyanCaoDev, LordElias, AutumnVN, Hen, meowabyte).
//!
//! The plugin feeds the names model ([`crate::names`]) from the gateway and keeps its settings for
//! the loader, which draws [`mark`] after the author's name in a message's header
//! (`hooks::header_nodes`, `hooks::row_ui`) and after a member's name in the member list
//! (`hooks::member_nodes`). Traffic is never changed.
//!
//! A tag comes from the server's owner and the permissions of the member's own roles; what
//! `@everyone` may do and what a channel allows on top is no staff rank. Until the owner, the
//! member's roles and what each of them permits are all known, there is no tag ([`rank`]).
//!
//! Settings: `inMessages`, `inMemberList`, `roleColor` (all on; off, a tag is grey), `showForBots`
//! (off), and for each tag its switch and its own text (`owner` and `ownerText`, …; an empty text
//! is the usual one).
//!
//! Not ported: the tags of webhooks (a message's header does not say which it is) and the separate
//! tags for voice and chat moderators: who may time members out is a moderator here.

use crate::header_marks::Mark;
use crate::names::{Names, shared_names};
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Verdict};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

pub const PLUGIN_ID: &str = "staff_tags";

/// Discord's muted text: a tag's colour with no role colour.
pub const GREY: u32 = 0x949BA4;

/// The longest text of a tag in bytes, so that " [text]" fits the 23 bytes of a client text node.
pub const TEXT_MAX: usize = 20;

/// How often the settings are read again while the gateway talks.
const READ_EVERY: Duration = Duration::from_secs(1);

const ADMINISTRATOR: u64 = 1 << 3;
/// Manage Channels, Manage Server, Manage Roles.
const MANAGER: u64 = 1 << 4 | 1 << 5 | 1 << 28;
/// Kick, Ban, Manage Messages, Timeout Members.
const MODERATOR: u64 = 1 << 1 | 1 << 2 | 1 << 13 | 1 << 40;

/// What a member of the staff is, the highest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rank {
    Owner,
    Admin,
    Manager,
    Moderator,
}

impl Rank {
    pub const ALL: [Rank; 4] = [Rank::Owner, Rank::Admin, Rank::Manager, Rank::Moderator];

    /// Its switch's key in the settings.
    pub fn key(self) -> &'static str {
        match self {
            Rank::Owner => "owner",
            Rank::Admin => "admin",
            Rank::Manager => "manager",
            Rank::Moderator => "moderator",
        }
    }

    /// The key of its text in the settings.
    pub fn text_key(self) -> &'static str {
        match self {
            Rank::Owner => "ownerText",
            Rank::Admin => "adminText",
            Rank::Manager => "managerText",
            Rank::Moderator => "moderatorText",
        }
    }

    /// The key of its usual text in the bundles.
    fn label(self) -> &'static str {
        match self {
            Rank::Owner => "staff-tag-owner",
            Rank::Admin => "staff-tag-admin",
            Rank::Manager => "staff-tag-manager",
            Rank::Moderator => "staff-tag-moderator",
        }
    }

    /// The rank `permissions` give.
    fn of(permissions: u64) -> Option<Rank> {
        [
            (ADMINISTRATOR, Rank::Admin),
            (MANAGER, Rank::Manager),
            (MODERATOR, Rank::Moderator),
        ]
        .into_iter()
        .find(|(mask, _)| permissions & mask != 0)
        .map(|(_, rank)| rank)
    }
}

/// What is not known yet, so that no tag can be right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unknown {
    /// Who owns the server.
    Owner,
    /// The member's roles, or what one of them permits.
    Roles,
}

/// `user`'s rank on server `guild`; `Ok(None)` for a member who is no staff.
pub fn rank(names: &Names, guild: u64, user: u64) -> Result<Option<Rank>, Unknown> {
    match names.owner(guild) {
        None => Err(Unknown::Owner),
        Some(owner) if owner == user => Ok(Some(Rank::Owner)),
        Some(_) => names
            .permissions(guild, user)
            .map(Rank::of)
            .ok_or(Unknown::Roles),
    }
}

/// Where a tag is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Message,
    MemberList,
}

/// The settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub in_messages: bool,
    pub in_member_list: bool,
    /// The member's role colour, else grey.
    pub role_color: bool,
    pub bots: bool,
    /// Each rank's text, in [`Rank::ALL`]'s order; `None` where its tag is off.
    pub texts: [Option<String>; 4],
}

impl Default for Options {
    fn default() -> Self {
        Options {
            in_messages: true,
            in_member_list: true,
            role_color: true,
            bots: false,
            texts: ["Owner", "Admin", "Manager", "Moderator"].map(|text| Some(text.into())),
        }
    }
}

impl Options {
    fn read(host: &dyn Host) -> Options {
        let flag = |key: &str, default: bool| {
            host.setting(key)
                .and_then(|v| v.as_bool())
                .unwrap_or(default)
        };
        let text = |rank: Rank| {
            let own = host.setting(rank.text_key());
            let own = own.as_ref().and_then(|v| v.as_str()).map(fit);
            own.filter(|text| !text.is_empty())
                .unwrap_or_else(|| fit(&host.t(rank.label(), &[])))
        };
        Options {
            in_messages: flag("inMessages", true),
            in_member_list: flag("inMemberList", true),
            role_color: flag("roleColor", true),
            bots: flag("showForBots", false),
            texts: Rank::ALL.map(|rank| flag(rank.key(), true).then(|| text(rank))),
        }
    }
}

/// `text` on one line and no longer than [`TEXT_MAX`], cut between characters.
fn fit(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut end = line.len().min(TEXT_MAX);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    line[..end].trim_end().to_string()
}

/// The tag of `user`'s name at `place` on server `guild` (`None`: a DM), if they get one.
pub fn mark(
    names: &Names,
    options: &Options,
    place: Place,
    guild: Option<u64>,
    user: u64,
) -> Option<Mark> {
    let shown = match place {
        Place::Message => options.in_messages,
        Place::MemberList => options.in_member_list,
    };
    let guild = guild.filter(|_| shown)?;
    let rank = rank(names, guild, user).ok()??;
    // Someone never seen may be a bot.
    if !options.bots && names.is_bot(user) != Some(false) {
        return None;
    }
    let text = options.texts[rank as usize].as_ref()?;
    let color = options
        .role_color
        .then(|| names.role_color(guild, user))
        .flatten()
        .unwrap_or(GREY);
    Some(Mark {
        text: format!("[{text}]"),
        color,
    })
}

/// What the plugin last read, for the loader.
#[derive(Default)]
pub struct Shared {
    read: Mutex<Option<(Instant, Arc<Options>)>>,
}

impl Shared {
    /// The settings the plugin last read; the defaults before it ran.
    pub fn options(&self) -> Arc<Options> {
        self.read
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|(_, options)| options.clone())
            .unwrap_or_default()
    }

    /// Reads the settings of `host` when the last time was [`READ_EVERY`] before `now`.
    fn refresh(&self, host: &dyn Host, now: Instant) {
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        if read
            .as_ref()
            .is_none_or(|(at, _)| now.saturating_duration_since(*at) >= READ_EVERY)
        {
            *read = Some((now, Arc::new(Options::read(host))));
        }
    }
}

/// The settings of the built-in plugin, which the loader reads.
pub fn shared_options() -> Arc<Shared> {
    static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();
    SHARED.get_or_init(Arc::default).clone()
}

pub struct StaffTags {
    manifest: Manifest,
    names: Arc<Names>,
    shared: Arc<Shared>,
}

impl StaffTags {
    pub fn new() -> StaffTags {
        StaffTags::with(shared_names(), shared_options())
    }

    /// The plugin, feeding `names` and keeping its settings in `shared`.
    pub fn with(names: Arc<Names>, shared: Arc<Shared>) -> StaffTags {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "StaffTags",
            env!("CARGO_PKG_VERSION"),
            "Tags beside the names of a server's owner, admins, managers and moderators",
        );
        m.layers = vec![phoecord_core::Layer::Ui];
        m.authors = vec!["Cyn".into(), "TheSun".into(), "LordElias".into()];
        m.vencord = Some("MoreUserTags".into());
        StaffTags {
            manifest: m,
            names,
            shared,
        }
    }
}

impl Default for StaffTags {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for StaffTags {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        match event {
            EventKind::Dispatch { name } => crate::state::is_one_of(name, crate::names::EVENTS),
            // A history's authors, and an owner the gateway never told.
            EventKind::RestResponse { method, route } => Names::reads_rest(method, route),
            _ => false,
        }
    }

    /// The roles come from the gateway: without this the loader never decodes it.
    fn wants_gateway(&self) -> bool {
        true
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        match event {
            Event::Dispatch { name, payload, .. } => {
                self.names.observe(name, payload);
                self.shared.refresh(host, Instant::now());
            }
            Event::RestResponse {
                method,
                route,
                status: 200..=299,
                body,
            } => self.names.observe_rest(method, route, body),
            _ => {}
        }
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Rec, j};
    use phoecord_core::Val;

    /// Server 10 of user 1, with one member per kind.
    fn names() -> Names {
        let names = Names::default();
        names.observe(
            "GUILD_CREATE",
            &j(r#"{"id":"10","owner_id":"1","roles":[
                {"id":"10","permissions":"8192"},
                {"id":"11","permissions":"8","color":255,"position":3},
                {"id":"12","permissions":"268435456","position":2},
                {"id":"13","permissions":"1099511627776","position":1},
                {"id":"14","permissions":"1024","color":65280,"position":4}],
               "members":[
                {"user":{"id":"1","username":"owner"},"roles":[]},
                {"user":{"id":"2","username":"admin"},"roles":["11","13"]},
                {"user":{"id":"3","username":"manager"},"roles":["13","12"]},
                {"user":{"id":"4","username":"mod"},"roles":["13","14"]},
                {"user":{"id":"5","username":"member"},"roles":["14"]},
                {"user":{"id":"6","username":"bot","bot":true},"roles":["11"]},
                {"user":{"id":"7","username":"half"},"roles":["13","99"]}]}"#),
        );
        names
    }

    fn text(names: &Names, options: &Options, user: u64) -> Option<String> {
        mark(names, options, Place::Message, Some(10), user).map(|m| m.text)
    }

    #[test]
    fn the_highest_rank_gives_the_tag() {
        let (names, options) = (names(), Options::default());
        let of = |user| text(&names, &options, user);
        assert_eq!(of(1).as_deref(), Some("[Owner]"));
        assert_eq!(of(2).as_deref(), Some("[Admin]"));
        assert_eq!(of(3).as_deref(), Some("[Manager]"));
        assert_eq!(of(4).as_deref(), Some("[Moderator]"));
        assert_eq!(of(5), None, "@everyone's permissions make no staff");
        assert_eq!(mark(&names, &options, Place::Message, None, 1), None);
    }

    #[test]
    fn what_is_not_known_gives_no_tag() {
        let (names, options) = (names(), Options::default());
        assert_eq!(rank(&names, 10, 7), Err(Unknown::Roles));
        assert_eq!(rank(&names, 10, 8), Err(Unknown::Roles));
        assert_eq!(rank(&names, 11, 1), Err(Unknown::Owner));
        assert_eq!(text(&names, &options, 7), None);
        // An admin may be the owner until the owner is known.
        names.observe(
            "GUILD_CREATE",
            &j(r#"{"id":"20","roles":[{"id":"21","permissions":"8"}],
               "members":[{"user":{"id":"2","username":"admin"},"roles":["21"]}]}"#),
        );
        assert_eq!(mark(&names, &options, Place::Message, Some(20), 2), None);
        names.set_owner(20, 1);
        assert!(mark(&names, &options, Place::Message, Some(20), 2).is_some());
    }

    #[test]
    fn bots_places_and_single_tags_follow_the_settings() {
        let names = names();
        let mut options = Options::default();
        assert_eq!(text(&names, &options, 6), None);
        options.bots = true;
        assert_eq!(text(&names, &options, 6).as_deref(), Some("[Admin]"));
        // With their own tag off nobody gets a lower one.
        options.texts[Rank::Owner as usize] = None;
        options.texts[Rank::Admin as usize] = None;
        assert_eq!(text(&names, &options, 1), None);
        assert_eq!(text(&names, &options, 2), None);
        assert!(text(&names, &options, 3).is_some());
        options.in_messages = false;
        assert_eq!(text(&names, &options, 3), None);
        assert!(mark(&names, &options, Place::MemberList, Some(10), 3).is_some());
        options.in_member_list = false;
        assert_eq!(mark(&names, &options, Place::MemberList, Some(10), 3), None);
    }

    #[test]
    fn the_colour_is_the_members_or_grey() {
        let names = names();
        let mut options = Options::default();
        let color = |options: &Options, user| {
            mark(&names, options, Place::MemberList, Some(10), user).map(|m| m.color)
        };
        assert_eq!(color(&options, 4), Some(0x00FF00));
        assert_eq!(color(&options, 3), Some(GREY), "no coloured role");
        options.role_color = false;
        assert_eq!(color(&options, 4), Some(GREY));
    }

    #[test]
    fn the_texts_are_the_users_or_the_languages_and_fit() {
        let mut host = Rec::default();
        assert_eq!(Options::read(&host), Options::default());
        for lang in ["en", "ru", "pl", "es", "tr"] {
            host.lang = lang;
            for rank in Rank::ALL {
                let usual = host.t(rank.label(), &[]);
                assert_eq!(fit(&usual), usual, "{lang}: {usual} is cut");
            }
        }
        host.lang = "en";
        host.settings
            .insert("ownerText".into(), Val::Str(" The\nboss ".into()));
        host.settings
            .insert("adminText".into(), Val::Str("Администраторы".into()));
        host.settings.insert("manager".into(), Val::Bool(false));
        let read = Options::read(&host);
        assert_eq!(read.texts[0].as_deref(), Some("The boss"));
        assert_eq!(read.texts[1].as_deref(), Some("Администра"));
        assert_eq!(read.texts[2], None);
        assert_eq!(read.texts[3].as_deref(), Some("Moderator"));
    }

    #[test]
    fn the_settings_are_read_again_after_a_while() {
        let shared = Shared::default();
        let mut host = Rec::default();
        let now = Instant::now();
        shared.refresh(&host, now);
        host.settings.insert("inMessages".into(), Val::Bool(false));
        shared.refresh(&host, now);
        assert!(shared.options().in_messages);
        shared.refresh(&host, now + READ_EVERY);
        assert!(!shared.options().in_messages);
    }
}
