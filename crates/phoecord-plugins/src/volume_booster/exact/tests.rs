use super::*;
use crate::commands::Args;
use crate::testutil::{Rec, j};
use crate::volume_booster::VolumeBooster;
use phoecord_core::{Event, Plugin};

const ME: u64 = 1;
const BOB: u64 = 7;
const EVE: u64 = 8;

/// Settings at version 9: the theme, a muted person with the slider at `bob` (and a field nobody
/// knows) and a stream at 60.
fn settings(bob: f32) -> Vec<u8> {
    let bob = kept(bob);
    let mut versions = Vec::new();
    proto::put_varint(&mut versions, 3 << 3);
    proto::put_varint(&mut versions, 9);
    let mut setting = vec![0x08, 0x01, 0x15];
    setting.extend_from_slice(&bob.to_le_bytes());
    setting.push(0x19);
    setting.extend_from_slice(&5u64.to_le_bytes());
    setting.extend_from_slice(&[0xB8, 0x3E, 0x01]);
    let mut audio = Vec::new();
    proto::put_message(&mut audio, 1, &entry_of(BOB, &setting).unwrap());
    let stream = changed(&[], kept(60.0), 5).unwrap();
    proto::put_message(&mut audio, 2, &entry_of(EVE, &stream).unwrap());
    let mut out = Vec::new();
    proto::put_message(&mut out, VERSIONS, &versions);
    proto::put_message(&mut out, 13, b"\x08\x01");
    proto::put_message(&mut out, AUDIO, &audio);
    out
}

fn body(settings: &[u8]) -> String {
    format!(r#"{{"settings":"{}"}}"#, base64::encode(settings))
}

fn volumes(settings: &[u8]) -> Vec<(String, f32, u64)> {
    let mut out = Vec::new();
    proto::rewrite_volumes(settings, &mut |kind, id, volume, at| {
        out.push((format!("{kind}:{id}"), volume, at));
        None
    })
    .unwrap();
    out
}

/// Where the slider is by `settings`, to a tenth.
fn volume(settings: &[u8], key: &str) -> Option<f32> {
    let all = volumes(settings);
    let kept = all.iter().find(|(k, ..)| k == key).map(|(_, v, _)| *v)?;
    Some((slider(kept) * 10.0).round() / 10.0)
}

struct Setup {
    plugin: VolumeBooster,
    levels: Arc<Levels>,
    host: Rec,
}

impl Setup {
    fn new() -> Setup {
        let levels = Arc::<Levels>::default();
        let host = Rec {
            self_id: Some(ME),
            draws_modals: true,
            ..Rec::default()
        };
        let mut s = Setup {
            plugin: VolumeBooster::with_levels(levels.clone()),
            levels,
            host: host
                .answer("GET", ROUTE, 200, &body(&settings(80.0)))
                .answer("PATCH", ROUTE, 200, &body(&settings(80.0))),
        };
        let proto = base64::encode(&settings(80.0));
        s.dispatch(
            "READY",
            &format!(
                r#"{{"user_settings_proto":"{proto}","users":[{{"id":"7","username":"bob"}}]}}"#
            ),
        );
        s
    }

    fn dispatch(&mut self, name: &str, d: &str) {
        let event = Event::Dispatch {
            name,
            payload: &mut j(&format!(r#"{{"op":0,"t":"{name}","d":{d}}}"#)),
            extra: &mut Vec::new(),
        };
        self.plugin.on_event(&mut self.host, event);
    }

    fn voice(&mut self, user: u64, channel: &str, stream: bool) {
        self.dispatch(
            "VOICE_STATE_UPDATE",
            &format!(
                r#"{{"guild_id":"10","user_id":"{user}","channel_id":{channel},"self_stream":{stream}}}"#
            ),
        );
    }

    fn ui(&mut self, event: UiEvent<'_>) {
        self.plugin.on_event(&mut self.host, Event::Ui(event));
    }

    fn press(&mut self, typed: Option<&str>, action: &str) {
        if let Some(value) = typed {
            self.ui(UiEvent::ModalField {
                modal: WINDOW,
                field: FIELD,
                value,
            });
        }
        self.ui(UiEvent::ModalAction {
            modal: WINDOW,
            action,
        });
    }

    /// The settings of the last upload.
    fn sent(&self) -> Option<Vec<u8>> {
        let (_, body) = self
            .host
            .rest_calls
            .iter()
            .rfind(|(call, _)| call.starts_with("PATCH"))?;
        settings_of(body.as_ref())
    }

    fn told(&self) -> Vec<u8> {
        let event = self.host.dispatched.last().expect("told the client");
        assert_eq!(event.str_at(&["t"]), Some("USER_SETTINGS_PROTO_UPDATE"));
        base64::decode(event.str_at(&["d", "settings", "proto"]).unwrap()).unwrap()
    }
}

#[test]
fn a_number_is_read_as_people_type_it() {
    for (text, percent) in [
        ("137", Some(137.0)),
        (" 137 % ", Some(137.0)),
        ("0", Some(0.0)),
        ("62,5", Some(62.5)),
        ("33.333", Some(33.3)),
        ("", None),
        ("%", None),
        (".", None),
        ("-5", None),
        ("1e9", None),
        ("inf", None),
        ("loud", None),
        ("1.2.3", None),
    ] {
        assert_eq!(parse(text), percent, "{text:?}");
    }
}

/// Values of Discord's own two functions.
#[test]
fn the_percent_is_the_sliders() {
    for (percent, volume) in [
        (0.0, 0.0),
        (50.0, 14.359),
        (80.0, 53.538),
        (100.0, 100.0),
        (150.0, 141.254),
        (200.0, 199.526),
    ] {
        assert!((kept(percent) - volume).abs() < 0.01, "{percent}");
        assert!((slider(kept(percent)) - percent).abs() < 0.01, "{percent}");
    }
    assert!(kept(200.0) <= SYNCED_MAX);
}

#[test]
fn the_limit_is_the_loaders_ceiling_and_200_where_nothing_is_raised() {
    assert_eq!(limit_of(None, true), 300.0);
    assert_eq!(limit_of(Some(5.0), true), 433.0);
    assert_eq!(limit_of(Some(1.0), true), 200.0);
    assert_eq!(limit_of(Some(-3.0), true), 200.0);
    assert_eq!(limit_of(Some(99.0), true), 533.0);
    assert_eq!(limit_of(Some(f32::NAN), true), 300.0);
    assert_eq!(limit_of(Some(5.0), false), 200.0);
}

#[test]
fn only_the_volume_and_its_time_change() {
    let before = settings(80.0);
    let audio = message(&before, AUDIO).unwrap();
    let after = with_volume(&audio, Sound::User, BOB, 137.0, 77).unwrap();
    let mut whole = Vec::new();
    proto::put_message(&mut whole, AUDIO, &after);
    assert_eq!(
        volumes(&whole),
        [
            ("user:7".into(), 137.0, 77),
            ("stream:8".into(), kept(60.0), 5)
        ]
    );
    // Muted and the unknown field are there still.
    let entry = message(&after, 1).unwrap();
    let setting = message(&entry, 2).unwrap();
    assert!(setting.starts_with(&[0x08, 0x01, 0xB8, 0x3E, 0x01]));
    // Someone new, and their stream, which is a volume of its own.
    let after = with_volume(&audio, Sound::Stream, BOB, 0.0, 77).unwrap();
    let mut whole = Vec::new();
    proto::put_message(&mut whole, AUDIO, &after);
    assert_eq!(volume(&whole, "stream:7"), Some(0.0));
    assert_eq!(volume(&whole, "user:7"), Some(80.0));
    assert_eq!(with_volume(&[0x0B], Sound::User, BOB, 1.0, 1), None);
}

#[test]
fn a_typed_volume_goes_to_the_account_and_to_the_client() {
    let mut s = Setup::new();
    s.voice(BOB, "\"20\"", false);
    assert_eq!(s.levels.shown(BOB).unwrap().user, 80);
    s.ui(UiEvent::UserMenuAction {
        entry: MENU_USER,
        user_id: BOB,
        guild_id: None,
        channel_id: None,
    });
    assert_eq!(s.host.modals.len(), 1);
    assert_eq!(s.host.modals[0].title, "Volume of bob");
    s.press(Some("137%"), "typed:user:7");
    let call = s.host.rest_calls.last().unwrap();
    let version = call.1.as_ref().unwrap().get("required_data_version");
    assert_eq!(version, Some(&Val::Int(9)));
    let sent = s.sent().unwrap();
    // Nothing but the volumes is sent.
    assert!(
        proto::fields(&sent)
            .unwrap()
            .iter()
            .all(|f| f.number == AUDIO)
    );
    assert_eq!(volume(&sent, "user:7"), Some(137.0));
    let told = s.told();
    assert_eq!(volume(&told, "user:7"), Some(137.0));
    assert_eq!(volume(&told, "stream:8"), Some(60.0));
    assert_eq!(data_version(&told), Some(9));
    assert_eq!(s.levels.shown(BOB).unwrap().user, 137);
    assert_eq!(s.host.modals.len(), 2, "the window says it is done");
    assert!(s.host.kv.is_empty(), "nothing boosted");
}

#[test]
fn the_buttons_set_their_own_number_whatever_is_typed() {
    let mut s = Setup::new();
    for (action, percent) in [
        ("50:user:7", 50.0),
        ("200:user:7", 200.0),
        ("100.0:user:7", 100.0),
    ] {
        s.press(Some("999"), action);
        assert_eq!(volume(&s.sent().unwrap(), "user:7"), Some(percent));
    }
    s.press(None, "150:stream:8");
    assert_eq!(volume(&s.sent().unwrap(), "stream:8"), Some(150.0));
    assert_eq!(volume(&s.sent().unwrap(), "user:8"), None);
}

#[test]
fn a_bad_number_sends_nothing() {
    let mut s = Setup::new();
    for typed in [None, Some("loud"), Some("2001")] {
        s.press(typed, "typed:user:7");
        let alert = s.host.modals.last().unwrap().body.first().cloned();
        assert!(matches!(alert, Some(ModalItem::Alert(_))), "{typed:?}");
    }
    s.press(Some("50"), "typed:nobody:7");
    s.press(Some("50"), "close");
    assert!(s.host.rest_calls.is_empty());
}

/// Above 200 % only this computer knows: the account is sent 200, the client is told the rest.
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn above_200_the_account_is_sent_200() {
    let mut s = Setup::new();
    s.press(Some("250"), "typed:user:7");
    let sent = volumes(&s.sent().unwrap());
    assert_eq!(sent[0].1, SYNCED_MAX);
    assert_eq!(volume(&s.told(), "user:7"), Some(250.0));
    assert_eq!(s.levels.shown(BOB).unwrap().user, 250);
    // The gateway's own word for it (200) is read as 250 too, and 80 ends the boost.
    assert_eq!(Boosted::load(&s.host).get("user:7"), Some(kept(250.0)));
    s.press(Some("80"), "typed:user:7");
    assert_eq!(volume(&s.told(), "user:7"), Some(80.0));
    assert_eq!(Boosted::load(&s.host).get("user:7"), None);
}

#[test]
fn a_refusal_leaves_everything_as_it_was() {
    let mut s = Setup::new();
    s.host = std::mem::take(&mut s.host).answer("PATCH", ROUTE, 500, "{}");
    s.press(Some("120"), "typed:user:7");
    assert!(s.host.dispatched.is_empty());
    assert_eq!(s.levels.shown(BOB).unwrap().user, 80);
    assert_eq!(s.levels.newer(ME, "user:7", 0), None);
}

#[test]
fn settings_that_change_meanwhile_are_read_again() {
    let mut s = Setup::new();
    s.host = std::mem::take(&mut s.host).answer_once(
        "PATCH",
        ROUTE,
        200,
        &format!(
            r#"{{"settings":"{}","out_of_date":true}}"#,
            base64::encode(&settings(10.0))
        ),
    );
    s.press(Some("120"), "typed:user:7");
    assert_eq!(s.host.rest_calls.len(), 4);
    assert_eq!(volume(&s.told(), "user:7"), Some(120.0));
    let stale = body(&settings(1.0)).replace('}', r#","out_of_date":true}"#);
    s.host = std::mem::take(&mut s.host).answer("PATCH", ROUTE, 200, &stale);
    s.press(Some("130"), "typed:user:7");
    assert_eq!(s.host.dispatched.len(), 1, "given up");
}

#[test]
fn an_older_move_of_the_slider_does_not_undo_it() {
    let mut s = Setup::new();
    s.press(Some("137"), "typed:user:7");
    let mut upload = |at: u64| {
        let audio = message(&settings(80.0), AUDIO).unwrap();
        let audio = with_volume(&audio, Sound::User, BOB, kept(20.0), at).unwrap();
        let mut bytes = Vec::new();
        proto::put_message(&mut bytes, AUDIO, &audio);
        let mut body = j(&super::tests::body(&bytes));
        let event = Event::RestRequest {
            method: "PATCH",
            route: ROUTE,
            body: Some(&mut body),
        };
        s.plugin.on_event(&mut s.host, event);
        let sent = settings_of(Some(&body)).unwrap();
        (volume(&sent, "user:7"), s.levels.shown(BOB).unwrap().user)
    };
    assert_eq!(upload(1000), (Some(137.0), 137));
    // A later one is the user's word.
    assert_eq!(upload(now_ms() + 1000), (Some(20.0), 20));
}

#[test]
fn the_menu_knows_who_is_in_voice_and_streams() {
    let mut s = Setup::new();
    let shown = |s: &Setup, user| s.levels.shown(user);
    let out = shown(&s, BOB).unwrap();
    assert!(!out.in_voice && !out.streaming);
    s.voice(BOB, "\"20\"", false);
    assert!(shown(&s, BOB).unwrap().in_voice && !shown(&s, BOB).unwrap().streaming);
    s.voice(BOB, "\"20\"", true);
    let on = shown(&s, BOB).unwrap();
    assert!(on.streaming);
    assert_eq!((on.user, on.stream), (80, 100));
    assert_eq!(shown(&s, EVE).unwrap().stream, 60);
    s.voice(BOB, "null", false);
    assert!(!shown(&s, BOB).unwrap().streaming);
    assert_eq!(shown(&s, ME), None, "not for yourself");
    s.dispatch(
        "GUILD_CREATE",
        r#"{"id":"10","voice_states":[{"user_id":"7","channel_id":"20","self_stream":true}]}"#,
    );
    assert!(shown(&s, BOB).unwrap().streaming);
    // Switched off: no entries, and a click of an old menu does nothing.
    s.host.settings.insert(SETTING.into(), Val::Bool(false));
    s.voice(BOB, "\"20\"", true);
    assert_eq!(shown(&s, BOB), None);
}

#[test]
fn the_volumes_are_those_of_the_account_in_the_call() {
    let mut s = Setup::new();
    s.voice(ME, "\"20\"", false);
    s.voice(BOB, "\"20\"", false);
    s.host.self_id = Some(2);
    let proto = base64::encode(&settings(33.0));
    s.dispatch("READY", &format!(r#"{{"user_settings_proto":"{proto}"}}"#));
    s.voice(BOB, "\"20\"", false);
    assert_eq!(s.levels.shown(BOB).unwrap().user, 80);
    s.voice(2, "\"20\"", false);
    s.host.self_id = Some(ME);
    s.voice(ME, "null", false);
    assert_eq!(s.levels.shown(BOB).unwrap().user, 33);
}

#[test]
fn an_update_without_volumes_keeps_them_and_a_full_one_replaces_them() {
    let mut s = Setup::new();
    let mut theme = Vec::new();
    proto::put_message(&mut theme, 13, b"\x08\x02");
    let theme = base64::encode(&theme);
    s.dispatch(
        "USER_SETTINGS_PROTO_UPDATE",
        &format!(r#"{{"settings":{{"type":1,"proto":"{theme}"}},"partial":true}}"#),
    );
    assert_eq!(s.levels.shown(BOB).unwrap().user, 80);
    s.dispatch("READY", &format!(r#"{{"user_settings_proto":"{theme}"}}"#));
    assert_eq!(s.levels.shown(BOB).unwrap().user, 100);
}

#[test]
fn the_command_shows_and_sets() {
    let mut s = Setup::new();
    let cmd = s.plugin.command();
    let mut say = |options: &str| {
        let mut body = j(&format!(
            r#"{{"type":2,"channel_id":"5","data":{{"name":"phoecord","options":[
               {{"type":1,"name":"volume","options":[{options}]}}]}}}}"#
        ));
        let event = Event::RestRequest {
            method: "POST",
            route: "/interactions",
            body: Some(&mut body),
        };
        s.plugin.on_event(&mut s.host, event);
        cmd.run(&mut s.host, &Args { options: vec![] })
    };
    let user = r#"{"name":"user","value":"<@7>"}"#;
    assert_eq!(say(user), "The volume is 80%.");
    let set = format!(r#"{user},{{"name":"percent","value":"125"}}"#);
    assert_eq!(say(&set), "The volume is now 125%.");
    assert_eq!(say(user), "The volume is 125%.");
    let of = |of: &str| format!(r#"{user},{{"name":"of","value":"{of}"}}"#);
    assert_eq!(say(&of("stream")), "The stream volume is 100%.");
    assert!(say(&of("music")).contains("voice or stream"));
    assert!(say(r#"{"name":"user","value":"bob"}"#).contains("mention"));
    assert!(say(r#"{"name":"user","value":"1"}"#).contains("you"));
}
