//! MediaPlaybackSpeed: more playback speeds for videos and voice messages (Vencord:
//! MediaPlaybackSpeed).
//!
//! After Vencord `src/plugins/mediaPlaybackSpeed/index.tsx` (GPL-3.0-or-later, Copyright (c) 2023
//! Vendicated and contributors; author D3SOX). Vencord puts a speed menu of its own on the
//! client's `<video>` and `<audio>` elements.
//!
//! Phoenix has a player of its own that takes any speed and keeps the pitch, and speed controls of
//! its own: a slider on videos (0.5 to 2) and a button on voice messages (0.75 to 2). This plugin
//! widens those instead of drawing others, so the shown speed is always the real one:
//!
//! - the loader changes the speeds of both controls to 0.25 to 3 (`hooks::tweaks`, located by
//!   `phoecord_sigs::locate::playback_speed`), read at start;
//! - on builds where the video slider is still behind Discord's experiment [`EXPERIMENT`] (Stable
//!   2.0.102170; Canary 2.0.102213 has it for everyone), the experiment's assignment in `READY`
//!   and `GET /experiments` becomes the variant with the slider, the same rewrite the Experiments
//!   page makes ([`crate::experiment_data`]). The Experiments plugin runs after this one, so a
//!   variant the user picked there still wins.
//!
//! `[plugins.media_playback_speed]`, off by default; `videos` and `voiceMessages`, both on.

use crate::experiment_data::{self as data, Overrides, Seen};
use crate::state::dispatch_data_mut;
use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Val, Verdict};
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

const PLUGIN_ID: &str = "media_playback_speed";
/// Discord's experiment for the speed slider of videos.
pub const EXPERIMENT: &str = "2026-10-video-player-playback-speed";
/// Its variant with the slider.
const WITH_SLIDER: i64 = 1;

fn overrides() -> Overrides {
    Overrides::from([(data::murmur3(EXPERIMENT.as_bytes()), WITH_SLIDER)])
}

fn is_experiments_route(method: &str, route: &str) -> bool {
    method == "GET" && route.trim_matches('/').split('?').next() == Some("experiments")
}

/// What `READY` said, for `GET /experiments` later.
#[derive(Default)]
struct Known {
    seen: HashMap<u32, Seen>,
    guilds: Vec<Val>,
}

pub struct MediaPlaybackSpeed {
    manifest: Manifest,
    known: Mutex<Known>,
}

impl MediaPlaybackSpeed {
    pub fn new() -> MediaPlaybackSpeed {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "MediaPlaybackSpeed",
            env!("CARGO_PKG_VERSION"),
            "Play videos and voice messages from 0.25x to 3x (Phoenix, restart needed)",
        );
        m.layers = vec![phoecord_core::Layer::Ui];
        m.authors = vec!["D3SOX".into()];
        m.vencord = Some("MediaPlaybackSpeed".into());
        MediaPlaybackSpeed {
            manifest: m,
            known: Mutex::default(),
        }
    }
}

impl Default for MediaPlaybackSpeed {
    fn default() -> Self {
        Self::new()
    }
}

fn verdict(host: &mut dyn Host, changed: bool, place: &str) -> Verdict {
    if !changed {
        return Verdict::Pass;
    }
    host.log(&format!(
        "{PLUGIN_ID}: the video speed slider ({EXPERIMENT}) turned on in {place}"
    ));
    Verdict::Changed
}

impl Plugin for MediaPlaybackSpeed {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn wants(&self, event: &EventKind) -> bool {
        match event {
            EventKind::Dispatch { name } => *name == "READY",
            EventKind::RestResponse { method, route } => is_experiments_route(method, route),
            _ => false,
        }
    }

    fn wants_gateway(&self) -> bool {
        true
    }

    fn on_event(&self, host: &mut dyn Host, event: Event<'_>) -> Verdict {
        if host.setting("videos").and_then(|v| v.as_bool()) == Some(false) {
            return Verdict::Pass;
        }
        match event {
            Event::Dispatch {
                name: "READY",
                payload,
                ..
            } => {
                let d = dispatch_data_mut(payload);
                let seen = data::learn(d);
                let changed = data::apply_ready(d, &overrides(), &seen, host.self_id());
                *self.known.lock().unwrap_or_else(PoisonError::into_inner) = Known {
                    seen,
                    guilds: data::guilds_of(d),
                };
                verdict(host, changed, "READY")
            }
            Event::RestResponse {
                method,
                route,
                status: 200,
                body,
            } if is_experiments_route(method, route) => {
                let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
                let changed = data::apply_rest(body, &overrides(), &known.seen, &known.guilds);
                drop(known);
                verdict(host, changed, "GET /experiments")
            }
            _ => Verdict::Pass,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Rec, j};

    fn hash() -> i64 {
        i64::from(data::murmur3(EXPERIMENT.as_bytes()))
    }

    fn ready(h: &mut Rec, payload: &mut Val) -> Verdict {
        MediaPlaybackSpeed::new().on_event(
            h,
            Event::Dispatch {
                name: "READY",
                payload,
                extra: &mut Vec::new(),
            },
        )
    }

    fn bucket(list: &Val, hash: i64) -> Option<i64> {
        list.as_list()
            .iter()
            .map(Val::as_list)
            .find(|e| e[0].as_i64() == Some(hash))
            .and_then(|e| e[2].as_i64())
    }

    #[test]
    fn the_slider_is_on_in_ready_and_the_rest_answer() {
        let p = MediaPlaybackSpeed::new();
        assert_eq!(p.manifest().vencord.as_deref(), Some("MediaPlaybackSpeed"));
        assert!(p.wants(&EventKind::Dispatch { name: "READY" }));
        assert!(!p.wants(&EventKind::Dispatch {
            name: "MESSAGE_CREATE"
        }));
        let mut h = Rec::default();
        let hash = hash();
        let mut payload = j(&format!(
            r#"{{"op":0,"t":"READY","d":{{"user":{{"id":"5"}},"experiments":[[{hash},0,0,-1,0],[7,0,2,-1,0]]}}}}"#
        ));
        assert_eq!(ready(&mut h, &mut payload), Verdict::Changed);
        let list = payload.at(&["d", "experiments"]).unwrap();
        assert_eq!(bucket(list, hash), Some(1));
        assert_eq!(bucket(list, 7), Some(2), "the other experiment stays");

        let route = "/experiments?with_guild_experiments=true";
        assert!(p.wants(&EventKind::RestResponse {
            method: "GET",
            route
        }));
        let mut body = j(&format!(r#"{{"assignments":[[{hash},0,0,-1,0]]}}"#));
        let v = p.on_event(
            &mut h,
            Event::RestResponse {
                method: "GET",
                route,
                status: 200,
                body: &mut body,
            },
        );
        assert_eq!(v, Verdict::Changed);
        assert_eq!(bucket(body.get("assignments").unwrap(), hash), Some(1));
        assert_eq!(h.logs.len(), 2);
    }

    #[test]
    fn with_videos_off_nothing_changes() {
        let mut h = Rec::default();
        h.settings.insert("videos".into(), Val::Bool(false));
        let mut payload = j(&format!(
            r#"{{"op":0,"t":"READY","d":{{"user":{{"id":"5"}},"experiments":[[{},0,0,-1,0]]}}}}"#,
            hash()
        ));
        let before = payload.clone();
        assert_eq!(ready(&mut h, &mut payload), Verdict::Pass);
        assert_eq!(payload, before);
    }
}
