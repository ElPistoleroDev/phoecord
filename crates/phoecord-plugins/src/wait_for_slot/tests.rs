use super::*;
use crate::commands::Args;
use crate::testutil::{Rec, j};

const ME: u64 = 1;
/// The full channel (2 of 2), and one with room (1 of 3).
const FULL: u64 = 20;
const ROOMY: u64 = 21;

struct Setup {
    plugin: WaitForSlot,
    slots: Arc<Slots>,
    host: Rec,
}

fn rec(me: u64) -> Rec {
    Rec {
        self_id: Some(me),
        draws_modals: true,
        ..Rec::default()
    }
}

impl Setup {
    /// A server with a full channel, one with room, one without a limit, a stage and a text one.
    fn new() -> Setup {
        let mut s = Setup::empty();
        s.dispatch(
            "GUILD_CREATE",
            r#"{"id":"10","properties":{"name":"Home"},"channels":[
               {"id":"20","type":2,"name":"Lobby","user_limit":2},
               {"id":"21","type":2,"name":"Den","user_limit":3},
               {"id":"22","type":2,"name":"Hall","user_limit":0},
               {"id":"23","type":13,"name":"Stage","user_limit":1},
               {"id":"24","type":0,"name":"text"}],
               "voice_states":[{"user_id":"5","channel_id":"20"},{"user_id":"6","channel_id":"20"},
               {"user_id":"7","channel_id":"21"},{"user_id":"8","channel_id":"22"},
               {"user_id":"9","channel_id":"23"}]}"#,
        );
        s
    }

    fn empty() -> Setup {
        let slots = Arc::<Slots>::default();
        Setup {
            plugin: WaitForSlot::with_slots(slots.clone()),
            slots,
            host: rec(ME),
        }
    }

    fn dispatch(&mut self, name: &str, d: &str) {
        let event = Event::Dispatch {
            name,
            payload: &mut j(&format!(r#"{{"op":0,"t":"{name}","d":{d}}}"#)),
            extra: &mut Vec::new(),
        };
        assert!(self.plugin.wants(&EventKind::Dispatch { name }), "{name}");
        self.plugin.on_event(&mut self.host, event);
    }

    fn voice(&mut self, user: u64, channel: Option<u64>) {
        let channel = channel.map_or("null".into(), |c| format!("\"{c}\""));
        self.dispatch(
            "VOICE_STATE_UPDATE",
            &format!(r#"{{"guild_id":"10","user_id":"{user}","channel_id":{channel}}}"#),
        );
    }

    fn limit(&mut self, channel: u64, limit: i64) {
        self.dispatch(
            "CHANNEL_UPDATE",
            &format!(
                r#"{{"id":"{channel}","guild_id":"10","type":2,"name":"Lobby","user_limit":{limit}}}"#
            ),
        );
    }

    fn click(&mut self, entry: &str, channel_id: u64) {
        let event = UiEvent::ChannelMenuAction {
            entry,
            channel_id,
            guild_id: Some(10),
        };
        self.plugin.on_event(&mut self.host, Event::Ui(event));
    }

    fn press(&mut self, modal: &str, action: &str) {
        let event = UiEvent::ModalAction { modal, action };
        self.plugin.on_event(&mut self.host, Event::Ui(event));
    }

    fn send(&mut self, op: i64, d: &str) {
        let event = Event::Send {
            op,
            payload: &mut j(&format!(r#"{{"op":{op},"d":{d}}}"#)),
        };
        self.plugin.on_event(&mut self.host, event);
    }

    /// Lets the time of `channel`'s wait run out.
    fn time_up(&mut self, channel: u64) {
        {
            let mut st = self.slots.lock();
            let waits = &mut st.accounts.get_mut(&ME).unwrap().waits;
            let wait = waits.iter_mut().find(|w| w.channel == channel).unwrap();
            wait.until = Some(1);
        }
        let tag = timer(ME, channel);
        self.plugin.on_event(
            &mut self.host,
            Event::Dispatch {
                name: TIMER_EVENT,
                payload: &mut Rec::timer_frame(&tag),
                extra: &mut Vec::new(),
            },
        );
    }

    fn cards(&self) -> Vec<&Modal> {
        self.host.modals.iter().filter(|m| m.card).collect()
    }

    fn said(&self) -> &str {
        self.host.notes.last().map_or("", |(_, text)| text)
    }
}

#[test]
fn the_menu_offers_it_on_full_voice_channels_only() {
    let mut s = Setup::new();
    assert_eq!(s.slots.full(), [FULL]);
    assert!(s.slots.waited().is_empty());
    s.voice(7, Some(FULL));
    s.voice(8, Some(ROOMY));
    assert_eq!(s.slots.full(), [FULL], "three of two is full");
    s.limit(FULL, 4);
    assert!(s.slots.full().is_empty());
    s.limit(FULL, 3);
    assert_eq!(s.slots.full(), [FULL]);
    // One you are in is not waited for.
    s.voice(ME, Some(FULL));
    assert!(s.slots.full().is_empty());
    s.voice(ME, None);
    s.click(MENU_WAIT, FULL);
    assert!(s.slots.full().is_empty());
    assert_eq!(s.slots.waited(), [FULL]);
}

#[test]
fn someone_leaving_makes_a_card_with_a_join_button() {
    let mut s = Setup::new();
    s.click(MENU_WAIT, FULL);
    assert_eq!(s.said(), "Waiting for room in Lobby.");
    assert_eq!(s.host.scheduled, [(120 * 60_000, "wait:1:20".to_string())]);
    s.voice(7, None);
    assert!(s.cards().is_empty(), "another channel");
    s.voice(5, None);
    let cards = s.cards();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].title, "Room in Lobby");
    let text = ModalItem::Text("Home · 1 of 2 in the channel".into());
    assert_eq!(cards[0].body, [text]);
    assert!(cards[0].calls);
    assert!(s.host.sent.is_empty(), "never joins by itself");
    // Another one leaving is no news.
    s.voice(6, None);
    assert_eq!(s.cards().len(), 1);
    s.send(
        4,
        r#"{"channel_id":null,"self_mute":true,"self_deaf":false}"#,
    );
    s.press("room:20", "join");
    let (op, d) = &s.host.sent[0];
    assert_eq!(*op, VOICE_STATE_UPDATE);
    assert_eq!(d.id_at(&["guild_id"]), Some(10));
    assert_eq!(d.id_at(&["channel_id"]), Some(FULL));
    assert_eq!(d.get("self_mute"), Some(&Val::Bool(true)));
    assert_eq!(d.get("self_deaf"), Some(&Val::Bool(false)));
    // The server says you are in: the wait is over, without a word.
    let notes = s.host.notes.len();
    s.voice(ME, Some(FULL));
    assert!(s.slots.waited().is_empty());
    assert_eq!(s.host.cancelled, ["wait:1:20"]);
    assert_eq!(s.host.notes.len(), notes);
}

#[test]
fn a_place_taken_again_closes_the_card_and_the_wait_goes_on() {
    let mut s = Setup::new();
    s.click(MENU_WAIT, FULL);
    s.voice(5, Some(ROOMY));
    s.voice(5, Some(FULL));
    assert_eq!(s.host.closed_modals, ["room:20"]);
    // A click on the card that was still on screen.
    s.press("room:20", "join");
    assert!(s.host.sent.is_empty());
    assert_eq!(s.said(), "Lobby is full again. Still waiting.");
    // Soon after: a card, but no sound again.
    s.voice(6, None);
    let calls: Vec<bool> = s.cards().iter().map(|c| c.calls).collect();
    assert_eq!(calls, [true, false]);
    let mut st = s.slots.lock();
    let wait = &mut st.accounts.get_mut(&ME).unwrap().waits[0];
    assert!(wait.told);
    wait.called = Some(now_ms() - QUIET_MS);
    drop(st);
    s.voice(6, Some(FULL));
    s.voice(6, None);
    assert!(s.cards().last().unwrap().calls);
}

#[test]
fn people_over_the_limit_leave_no_room_until_it_is_below() {
    let mut s = Setup::new();
    // Two who may move members came into the full channel.
    s.voice(30, Some(FULL));
    s.voice(31, Some(FULL));
    s.click(MENU_WAIT, FULL);
    s.voice(30, None);
    s.voice(5, None);
    assert!(s.cards().is_empty(), "two of two");
    s.voice(6, None);
    assert_eq!(s.cards().len(), 1);
}

#[test]
fn the_limit_may_change() {
    let mut s = Setup::new();
    s.click(MENU_WAIT, FULL);
    s.limit(FULL, 3);
    assert_eq!(s.cards().len(), 1);
    s.limit(FULL, 1);
    assert_eq!(s.host.closed_modals, ["room:20"]);
    s.limit(FULL, 0);
    let text = ModalItem::Text("Home · no limit any more".into());
    assert_eq!(s.cards()[1].body, [text]);
}

#[test]
fn a_wait_ends_with_its_time_its_channel_or_its_server() {
    let mut s = Setup::new();
    s.click(MENU_WAIT, FULL);
    s.time_up(FULL);
    assert!(s.slots.waited().is_empty());
    assert!(s.said().contains("the time is up"));
    s.click(MENU_WAIT, FULL);
    s.dispatch("CHANNEL_DELETE", r#"{"id":"20","guild_id":"10"}"#);
    assert!(s.slots.waited().is_empty());
    assert!(s.said().contains("the channel is gone"));

    let mut s = Setup::new();
    s.click(MENU_WAIT, FULL);
    s.dispatch("GUILD_DELETE", r#"{"id":"10","unavailable":true}"#);
    assert_eq!(s.slots.waited(), [FULL], "an outage");
    s.dispatch("GUILD_DELETE", r#"{"id":"10"}"#);
    assert!(s.slots.waited().is_empty());
    // It became a stage.
    let mut s = Setup::new();
    s.click(MENU_WAIT, FULL);
    s.dispatch(
        "CHANNEL_UPDATE",
        r#"{"id":"20","guild_id":"10","type":13,"user_limit":2}"#,
    );
    assert!(s.slots.waited().is_empty());
}

#[test]
fn a_timer_before_the_time_ends_nothing() {
    let mut s = Setup::new();
    s.click(MENU_WAIT, FULL);
    s.host.scheduled.clear();
    let mut frame = Rec::timer_frame("wait:1:20");
    let event = Event::Dispatch {
        name: TIMER_EVENT,
        payload: &mut frame,
        extra: &mut Vec::new(),
    };
    s.plugin.on_event(&mut s.host, event);
    assert_eq!(s.slots.waited(), [FULL]);
}

#[test]
fn the_time_limit_is_the_settings() {
    for (minutes, timers) in [(5, vec![300_000]), (0, vec![]), (99_999, vec![86_400_000])] {
        let mut s = Setup::new();
        s.host.settings.insert(TIME_LIMIT.into(), Val::Int(minutes));
        s.click(MENU_WAIT, FULL);
        let set: Vec<u64> = s.host.scheduled.iter().map(|(ms, _)| *ms).collect();
        assert_eq!(set, timers, "{minutes}");
        assert_eq!(s.slots.waited(), [FULL]);
    }
}

#[test]
fn a_restarted_discord_forgets_and_a_reconnect_does_not() {
    let mut s = Setup::new();
    let identify = |id: &str| format!(r#"{{"properties":{{"client_launch_id":"{id}"}}}}"#);
    s.send(IDENTIFY, &identify("a"));
    s.click(MENU_WAIT, FULL);
    s.send(IDENTIFY, &identify("a"));
    s.dispatch("READY", r#"{"guilds":[]}"#);
    assert_eq!(s.slots.waited(), [FULL]);
    s.send(IDENTIFY, &identify("b"));
    assert!(s.slots.waited().is_empty());
    assert_eq!(s.host.cancelled, ["wait:1:20"]);
}

#[test]
fn stopping_from_the_menu_the_card_and_the_list() {
    let mut s = Setup::new();
    s.click(MENU_WAIT, FULL);
    s.click(MENU_STOP, FULL);
    assert_eq!(s.said(), "No longer waiting for room in Lobby.");
    assert_eq!(s.slots.full(), [FULL]);
    s.voice(5, None);
    assert!(s.cards().is_empty());
    s.voice(5, Some(FULL));

    s.click(MENU_WAIT, FULL);
    s.voice(5, None);
    s.press("room:20", "stop");
    assert!(s.slots.waited().is_empty());
    s.voice(5, Some(FULL));

    s.voice(8, Some(ROOMY));
    s.voice(9, Some(ROOMY));
    s.click(MENU_WAIT, FULL);
    s.click(MENU_WAIT, ROOMY);
    s.click(MENU_LIST, FULL);
    let shown = s.host.modals.last().unwrap();
    assert_eq!(shown.item_actions(), ["stop:20", "stop:21"]);
    assert!(!shown.card);
    let ModalItem::Entry { label, .. } = &shown.body[1] else {
        panic!("{shown:?}");
    };
    assert_eq!(label, "Lobby · Home · 2 of 2 in the channel · 120 min left");
    s.press(LIST, "stop:20");
    assert_eq!(s.slots.waited(), [ROOMY]);
    assert_eq!(s.host.modals.last().unwrap().item_actions(), ["stop:21"]);
    s.click(MENU_WAIT, FULL);
    s.press(LIST, "stop-all");
    assert!(s.slots.waited().is_empty());
}

#[test]
fn what_cannot_be_waited_for_says_why() {
    let mut s = Setup::new();
    for (channel, why) in [
        (ROOMY, "There is room in Den now."),
        (22, "There is room in Hall now."),
        (23, "Stages cannot"),
        (24, "not a voice channel"),
        (99, "not a voice channel"),
    ] {
        s.click(MENU_WAIT, channel);
        assert!(s.said().contains(why), "{channel}: {}", s.said());
    }
    s.voice(ME, Some(FULL));
    s.click(MENU_WAIT, FULL);
    assert!(s.said().contains("already"));
    assert!(s.slots.waited().is_empty());
    s.voice(ME, None);
    s.click(MENU_WAIT, FULL);
    s.click(MENU_WAIT, FULL);
    assert_eq!(s.said(), "Already waiting for room in Lobby.");
    assert_eq!(s.lines_of(ME), 1);
}

impl Setup {
    fn lines_of(&mut self, me: u64) -> usize {
        self.host.self_id = Some(me);
        self.plugin.lines(&self.host).len()
    }
}

#[test]
fn a_server_not_told_of_yet_says_so() {
    let mut s = Setup::empty();
    s.dispatch(
        "READY",
        r#"{"guilds":[{"id":"10","channels":[
           {"id":"20","type":2,"name":"Lobby","user_limit":2}]}]}"#,
    );
    assert_eq!(s.slots.full(), [FULL], "the click has something to say");
    s.click(MENU_WAIT, FULL);
    assert!(s.said().contains("does not know yet"));
    assert!(s.slots.waited().is_empty());
    s.dispatch(
        "READY_SUPPLEMENTAL",
        r#"{"guilds":[{"id":"10","voice_states":[{"user_id":"5","channel_id":"20"},
           {"user_id":"6","channel_id":"20"}]}]}"#,
    );
    s.click(MENU_WAIT, FULL);
    assert_eq!(s.slots.waited(), [FULL]);
    // Told in bulk, for a server that is not open.
    s.dispatch(
        "PASSIVE_UPDATE_V2",
        r#"{"guild_id":"10","removed_voice_states":["5"]}"#,
    );
    assert_eq!(s.cards().len(), 1);
}

#[test]
fn each_account_has_its_own_waits_and_there_are_so_many() {
    let mut s = Setup::new();
    s.click(MENU_WAIT, FULL);
    assert_eq!(s.lines_of(2), 0);
    assert_eq!(s.lines_of(ME), 1);
    let channels: Vec<String> = (100..130)
        .map(|id| format!(r#"{{"id":"{id}","type":2,"name":"c","user_limit":1}}"#))
        .collect();
    let states: Vec<String> = (100..130)
        .map(|id| format!(r#"{{"user_id":"{}","channel_id":"{id}"}}"#, id + 1000))
        .collect();
    s.dispatch(
        "GUILD_CREATE",
        &format!(
            r#"{{"id":"11","channels":[{}],"voice_states":[{}]}}"#,
            channels.join(","),
            states.join(",")
        ),
    );
    for id in 100..130 {
        s.click(MENU_WAIT, id);
    }
    assert_eq!(s.lines_of(ME), MOST);
    assert!(s.said().contains("at most 25"));
}

#[test]
fn without_windows_the_words_come_as_a_notification() {
    let mut s = Setup::new();
    s.host.draws_modals = false;
    s.click(MENU_WAIT, FULL);
    s.voice(5, None);
    assert_eq!(s.host.notes.last().unwrap().0, "Room in Lobby");
    s.click(MENU_LIST, FULL);
    assert!(s.said().starts_with("Lobby"));
}

#[test]
fn the_command_waits_lists_and_stops() {
    let mut s = Setup::new();
    let cmd = s.plugin.command();
    let mut say = |options: &str| {
        let mut body = j(&format!(
            r#"{{"type":2,"channel_id":"5","data":{{"name":"phoecord","options":[
               {{"type":1,"name":"waitslot","options":[{options}]}}]}}}}"#
        ));
        let event = Event::RestRequest {
            method: "POST",
            route: "/interactions",
            body: Some(&mut body),
        };
        s.plugin.on_event(&mut s.host, event);
        cmd.run(&mut s.host, &Args { options: vec![] })
    };
    assert!(say("").starts_with("You are not waiting for any"));
    let act = |action: &str| {
        format!(r#"{{"name":"action","value":"{action}"}},{{"name":"channel","value":"<#20>"}}"#)
    };
    assert!(say(&act("stop")).contains("not waiting"));
    assert_eq!(say(&act("wait")), "Waiting for room in Lobby.");
    assert!(say("").starts_with("Lobby · Home"));
    assert_eq!(say(&act("stop")), "No longer waiting for room in Lobby.");
    assert!(say(&act("jump")).contains("wait, stop or list"));
    assert!(say(r#"{"name":"action","value":"wait"}"#).contains("mention"));
}
