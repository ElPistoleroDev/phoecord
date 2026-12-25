//! CharacterCounter: a live count of the message being typed, "152/2000", in the chat input.
//!
//! Adapted from Vencord `src/plugins/characterCounter/index.tsx` (GPL-3.0-or-later, Copyright (c)
//! 2024 Vendicated and contributors; plugin by thororen and creations). Kept from the original:
//! the count is the text's `.length`, UTF-16 code units, which is what Discord's own limit counts;
//! the limit is 4000 with Nitro (`premiumType === 2`) and 2000 otherwise; nothing is shown for an
//! empty message; the colour goes muted, yellow, orange, red at 50, 75 and 90 percent of the
//! limit (the `colorEffects` setting, on by default; off draws one colour).
//!
//! Not kept: the count of the selected text in front ("12/152/2000"). The client's selection in
//! the composer is not readable yet.
//!
//! This plugin reads no traffic except your own account's tier (`READY`, `USER_UPDATE`) and keeps
//! it in [`shared_tiers`], one for each account signed in; the loader draws the counter ([`phoecord_loader::hooks::character_counter`])
//! from [`Counter`] over the composer's text, which it reads from the client. When FakeNitro is
//! on, the client is told the account has Nitro: the tier used is the real one FakeNitro
//! remembers ([`crate::fake_nitro_view`]), never the faked one.

use crate::fake_nitro_view;
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Val, Verdict};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

pub const PLUGIN_ID: &str = "character_counter";

/// The limit without Nitro.
pub const LIMIT_BASE: usize = 2000;
/// The limit with Nitro (`premium_type` 2).
pub const LIMIT_NITRO: usize = 4000;

/// `premium_type` of each account signed in: the account switcher keeps several, and the last to
/// connect is not the one on screen.
#[derive(Debug, Default)]
pub struct Tiers(Mutex<BTreeMap<u64, i64>>);

impl Tiers {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<u64, i64>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set(&self, account: u64, tier: i64) {
        self.lock().insert(account, tier);
    }

    /// The tier this plugin saw; `None` before the account's `READY`.
    pub fn get(&self, account: u64) -> Option<i64> {
        self.lock().get(&account).copied()
    }

    pub fn accounts(&self) -> BTreeSet<u64> {
        self.lock().keys().copied().collect()
    }
}

/// The tiers the built-in plugin and the loader share.
pub fn shared_tiers() -> Arc<Tiers> {
    static SHARED: OnceLock<Arc<Tiers>> = OnceLock::new();
    SHARED.get_or_init(Arc::default).clone()
}

/// The message length limit of an account: Vencord's `premiumType === 2 ? 4000 : 2000`.
pub fn limit_for(tier: Option<i64>) -> usize {
    if tier == Some(2) {
        LIMIT_NITRO
    } else {
        LIMIT_BASE
    }
}

/// The real tier of `account`: what FakeNitro remembered before it faked one, else what this
/// plugin saw.
pub fn real_tier(own: &Tiers, account: u64) -> Option<i64> {
    fake_nitro_view::shared_view()
        .real_premium(account)
        .or_else(|| own.get(account))
}

/// The length of `text` as Discord counts it: UTF-16 code units (JavaScript's `.length`).
pub fn count(text: &str) -> usize {
    text.encode_utf16().count()
}

/// How close the count is to the limit, as Vencord's `getCounterColor` bands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Under 50 percent (or the only colour with `colorEffects` off).
    Muted,
    /// 50 to under 75 percent.
    Yellow,
    /// 75 to under 90 percent.
    Orange,
    /// 90 percent and over, and past the limit.
    Red,
}

impl Tone {
    /// `colorEffects` off is Vencord's `--primary-330`, the quiet colour.
    pub fn of(count: usize, limit: usize, effects: bool) -> Tone {
        if !effects || limit == 0 {
            return Tone::Muted;
        }
        // Integer form of `count / limit * 100` against 50, 75 and 90.
        let scaled = count.saturating_mul(100);
        if scaled < limit * 50 {
            Tone::Muted
        } else if scaled < limit * 75 {
            Tone::Yellow
        } else if scaled < limit * 90 {
            Tone::Orange
        } else {
            Tone::Red
        }
    }
}

/// What the counter says: `None` for an empty message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counter {
    pub count: usize,
    pub limit: usize,
    pub tone: Tone,
}

impl Counter {
    pub fn of(text: &str, tier: Option<i64>, effects: bool) -> Option<Counter> {
        let count = count(text);
        if count == 0 {
            return None;
        }
        let limit = limit_for(tier);
        Some(Counter {
            count,
            limit,
            tone: Tone::of(count, limit, effects),
        })
    }

    /// The decimal digits of a number, most significant first.
    pub fn digits(n: usize) -> Vec<u8> {
        n.to_string().bytes().map(|b| b - b'0').collect()
    }
}

pub struct CharacterCounter {
    manifest: Manifest,
    tiers: Arc<Tiers>,
}

impl CharacterCounter {
    pub fn new() -> CharacterCounter {
        CharacterCounter::with_tiers(shared_tiers())
    }

    pub fn with_tiers(tiers: Arc<Tiers>) -> CharacterCounter {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "CharacterCounter",
            env!("CARGO_PKG_VERSION"),
            "Adds a character counter to the chat input",
        );
        m.layers = vec![phoecord_core::Layer::Ui];
        m.authors = vec!["thororen".into(), "creations".into()];
        m.vencord = Some("CharacterCounter".into());
        CharacterCounter { manifest: m, tiers }
    }
}

impl Default for CharacterCounter {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for CharacterCounter {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        matches!(
            event,
            EventKind::Dispatch {
                name: "READY" | "USER_UPDATE"
            }
        )
    }

    fn wants_gateway(&self) -> bool {
        true
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        if let Event::Dispatch { name, payload, .. } = event {
            let d = crate::state::dispatch_data(payload);
            let user: Option<&Val> = match name {
                "READY" => d.get("user"),
                "USER_UPDATE" => Some(d),
                _ => None,
            };
            if let Some(user) = user
                && let Some(id) = user.id_at(&["id"])
                && (name == "READY" || host.self_ids().contains(&id))
            {
                let tier = user.get("premium_type").and_then(Val::as_i64);
                self.tiers.set(id, tier.unwrap_or(0));
            }
        }
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Rec, j};

    #[test]
    fn count_is_utf16_code_units_like_javascript() {
        assert_eq!(count(""), 0);
        assert_eq!(count("hello"), 5);
        // One code point outside the BMP is two units.
        assert_eq!(count("a😀"), 3);
        // Combining marks and accents count one unit each.
        assert_eq!(count("e\u{301}"), 2);
        assert_eq!(count("привет"), 6);
        // A ZWJ family emoji: 3 emoji of 2 units plus 2 joiners.
        assert_eq!(count("👨\u{200d}👩\u{200d}👧"), 8);
    }

    #[test]
    fn the_limit_is_4000_only_for_nitro() {
        assert_eq!(limit_for(Some(2)), 4000);
        for t in [None, Some(0), Some(1), Some(3)] {
            assert_eq!(limit_for(t), 2000);
        }
    }

    #[test]
    fn colours_change_at_half_three_quarters_and_nine_tenths() {
        let at = |n| Tone::of(n, 2000, true);
        assert_eq!(at(0), Tone::Muted);
        assert_eq!(at(999), Tone::Muted);
        assert_eq!(at(1000), Tone::Yellow);
        assert_eq!(at(1499), Tone::Yellow);
        assert_eq!(at(1500), Tone::Orange);
        assert_eq!(at(1799), Tone::Orange);
        assert_eq!(at(1800), Tone::Red);
        assert_eq!(at(2500), Tone::Red);
        assert_eq!(Tone::of(1999, 2000, false), Tone::Muted);
    }

    #[test]
    fn an_empty_message_has_no_counter() {
        assert_eq!(Counter::of("", None, true), None);
        let c = Counter::of("abc", Some(2), true).unwrap();
        assert_eq!((c.count, c.limit, c.tone), (3, 4000, Tone::Muted));
        assert_eq!(Counter::digits(152), [1, 5, 2]);
        assert_eq!(Counter::digits(0), [0]);
    }

    fn feed(p: &CharacterCounter, h: &mut Rec, name: &str, d: &str) {
        let mut payload = j(&format!(r#"{{"op":0,"t":"{name}","d":{d}}}"#));
        assert!(p.wants(&EventKind::Dispatch { name }));
        p.on_event(
            h,
            Event::Dispatch {
                name,
                payload: &mut payload,
                extra: &mut Vec::new(),
            },
        );
    }

    #[test]
    fn the_plugin_learns_the_tier_of_your_own_account_only() {
        let tiers = Arc::new(Tiers::default());
        let p = CharacterCounter::with_tiers(tiers.clone());
        let mut h = Rec {
            self_id: Some(7),
            ..Rec::default()
        };
        assert_eq!(tiers.get(7), None);
        feed(
            &p,
            &mut h,
            "READY",
            r#"{"user":{"id":"7","premium_type":2}}"#,
        );
        assert_eq!(tiers.get(7), Some(2));
        feed(&p, &mut h, "USER_UPDATE", r#"{"id":"8","premium_type":0}"#);
        assert_eq!(tiers.get(7), Some(2));
        feed(&p, &mut h, "USER_UPDATE", r#"{"id":"7","premium_type":0}"#);
        assert_eq!(tiers.get(7), Some(0));
        assert_eq!(tiers.get(8), None);
    }

    #[test]
    fn a_second_account_does_not_change_the_limit_of_the_first() {
        let tiers = Arc::new(Tiers::default());
        let p = CharacterCounter::with_tiers(tiers.clone());
        let mut h = Rec {
            self_id: Some(7),
            ..Rec::default()
        };
        let nitro = r#"{"user":{"id":"7","premium_type":2}}"#;
        feed(&p, &mut h, "READY", nitro);
        h.self_id = Some(9);
        feed(&p, &mut h, "READY", r#"{"user":{"id":"9"}}"#);
        assert_eq!(limit_for(tiers.get(7)), LIMIT_NITRO);
        assert_eq!(limit_for(tiers.get(9)), LIMIT_BASE);
        assert_eq!(tiers.accounts(), [7, 9].into());
    }
}
