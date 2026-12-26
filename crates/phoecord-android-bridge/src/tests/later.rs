//! Requests and pages that wait for a plugin (`later.rs`): the test's thread is Discord's
//! `wasm-guest`, and a second one runs what is held.

use super::asks::Asked;
use super::plugins::call;
use super::*;
use crate::{ToJava, waits_here};
use phoecord_core::{Event, EventKind, Host, Verdict};
use phoecord_plugins as p;
use std::sync::mpsc::{Receiver, Sender, channel};

const JSON: [(&str, &str); 1] = [("Content-Type", "application/json")];
const PAGE: &str = "/channels/10/messages?limit=2";

/// These plugins and `/phoecord` with `commands`, signed in as [`ME`] in channel 10.
fn holding(
    mut plugins: Vec<Box<dyn Plugin>>,
    commands: Vec<Box<dyn p::commands::Subcommand>>,
) -> Test {
    let all = commands.into_iter();
    let commands = all.fold(Commands::new(Vec::new()), Commands::with);
    plugins.push(Box::new(commands));
    let mut test = Test::asking(plugins, Asks::new(|_, _| false));
    let config = (*test.bridge.engine.cfg()).clone();
    test.bridge.engine.shared.config_path = test.dir.join("config.toml");
    let shared = &test.bridge.engine.shared;
    let kept = shared.persist(|file| {
        *file = config;
        Ok(())
    });
    kept.unwrap();
    test.bridge.may_hold();
    let first = call(1, "GET", "/users/@me", &[], b"");
    assert_eq!(test.bridge.on_invoke(Some(GUEST), &first), Invoke::Pass);
    test.message(GUEST, SOCKET, &ready(ME, 10));
    test
}

fn hiding() -> Test {
    let (users, words) = p::history::filters();
    let mut test = holding(vec![Box::new(users), Box::new(words)], Vec::new());
    test.set("block_keywords", "blockedWords", Val::Str("bad".into()));
    test
}

fn page(messages: &[(u64, &str)]) -> Value {
    messages
        .iter()
        .map(|(id, text)| chat(10, *id, text))
        .collect()
}

fn ids(page: &Value) -> Vec<&str> {
    let page = page.as_array().unwrap().iter();
    page.map(|m| m["id"].as_str().unwrap()).collect()
}

/// Whether `event` answers request `id` of Rust's: the status and the body.
fn answers(event: &[u8], id: u32) -> Option<(u32, Vec<u8>)> {
    let frame = Frame::parse(event).filter(|_| wire::event(event) == Some(NAMES.http))?;
    let (mut found, mut status) = (None, None);
    wire::Reader(frame.args).record(|field, value| {
        match field {
            f if f == NAMES.id => found = value.number_u32(),
            f if f == NAMES.status => status = value.number_u32(),
            _ => value.skip()?,
        }
        Some(())
    })?;
    (found? == id).then_some((status?, frame.body.to_vec()))
}

impl Test {
    fn set(&mut self, plugin: &str, key: &str, value: Val) {
        self.bridge.set(plugin, key, &value).unwrap();
    }

    /// What is held runs on a thread of its own while `discord` plays Discord's.
    fn while_held(&self, discord: impl FnOnce(&Receiver<i64>)) {
        let (tx, rx) = channel();
        std::thread::scope(|scope| {
            let running = scope.spawn(move || {
                waits_here(Box::new(move |guest| tx.send(guest).is_ok()));
                assert!(self.bridge.next_asking().is_some());
                assert_eq!(self.bridge.run_held(), Some(GUEST));
                assert_eq!(self.bridge.run_held(), None);
            });
            discord(&rx);
            running.join().unwrap();
        });
    }

    /// `/phoecord <sub>` as Phoenix sends it: request `id`, which is held.
    fn command(&self, id: u32, sub: &str, options: &[(&str, &str)]) {
        assert_eq!(self.calls(id, sub, options), Invoke::Held);
    }

    fn calls(&self, id: u32, sub: &str, options: &[(&str, &str)]) -> Invoke {
        let option =
            |(name, value): &(&str, &str)| json!({"type": 3, "name": name, "value": value});
        let options: Vec<_> = options.iter().map(option).collect();
        let body = json!({
            "type": 2, "channel_id": "10", "nonce": "77",
            "data": {"name": "phoecord", "options": [{"type": 1, "name": sub, "options": options}]},
        });
        let body = body.to_string();
        let frame = call(id, "POST", "/interactions", &JSON, body.as_bytes());
        self.bridge.on_invoke(Some(GUEST), &frame)
    }

    /// What the command says, once Rust has the answer 204 to request `id`.
    fn said(&self, id: u32) -> Option<String> {
        let ready = self.bridge.take_ready(GUEST);
        assert!(!ready.requests, "Discord never hears of a command of ours");
        let (last, events) = ready.events.split_last().unwrap();
        assert_eq!(answers(last, id), Some((204, Vec::new())));
        let events: Vec<Value> = events.iter().map(|e| body(e)).collect();
        assert_eq!(events[0]["t"], "INTERACTION_SUCCESS");
        let shown = events.iter().find(|e| e["t"] == "MESSAGE_CREATE");
        shown.map(|e| content(e).to_string())
    }

    /// The page `answered` arrives for request `id` and is held.
    fn holds_page(&self, id: u32, path: &str, answered: &Value) -> Vec<u8> {
        self.request(Some(GUEST), id, TOKEN, "GET", path);
        let record = answer(id, 200, answered.to_string().as_bytes());
        let batch = with_events(&[], std::slice::from_ref(&record)).unwrap();
        assert_eq!(self.bridge.on_dispatch(GUEST, &batch), Some(Vec::new()));
        record
    }

    /// Nothing is held or left over.
    fn is_done(&self) {
        assert_eq!(self.bridge.take_ready(GUEST), crate::Ready::default());
        assert!(!self.bridge.has_asks(GUEST));
        assert_eq!(
            (self.bridge.next_asking(), self.bridge.next_timer()),
            (None, None)
        );
    }
}

#[test]
fn better_search_gives_discords_answer_to_the_better_search() {
    let test = holding(
        vec![Box::new(p::better_search::BetterSearch::new())],
        Vec::new(),
    );
    let plain = call(
        2,
        "GET",
        "/channels/10/messages/search?content=cats",
        &[],
        b"",
    );
    assert_eq!(test.bridge.on_invoke(Some(GUEST), &plain), Invoke::Pass);
    let search = "/channels/10/messages/search?content=cats%20slop%3A3";
    let search = call(3, "GET", search, &[], b"");
    assert_eq!(test.bridge.on_invoke(Some(GUEST), &search), Invoke::Held);
    let found = json!({"total_results": 1, "messages": []});
    test.while_held(|turns| {
        let asked = test.asked(turns);
        assert_eq!(
            asked.url,
            "https://discord.com/api/v9/channels/10/messages/search?content=cats&slop=3"
        );
        assert!(test.bridge.take_ready(GUEST).events.is_empty(), "not yet");
        test.answers(&asked, 200, &found);
    });
    let ready = test.bridge.take_ready(GUEST);
    assert!(
        !ready.requests && ready.events.len() == 1,
        "the typed one never leaves"
    );
    let (status, body) = answers(&ready.events[0], 3).unwrap();
    assert_eq!(
        (status, serde_json::from_slice(&body).unwrap()),
        (200, found)
    );
    test.is_done();
}

#[test]
fn friend_invites_shows_what_discord_said() {
    let plugin = p::friend_invites::FriendInvites::new();
    let commands = plugin.commands();
    let test = holding(vec![Box::new(plugin)], commands);
    test.command(5, "view-friend-invites", &[]);
    test.while_held(|turns| {
        let asked = test.asked(turns);
        assert_eq!((&*asked.method, &*asked.body), ("GET", &b""[..]));
        assert!(asked.url.ends_with("/users/@me/invites"));
        test.answers(
            &asked,
            200,
            &json!([{"code": "abc", "expires_at": null, "max_uses": 5, "uses": 1}]),
        );
    });
    let said = test.said(5).unwrap();
    assert!(
        said.contains("discord.gg/abc") && said.contains("1/5"),
        "{said}"
    );
    test.is_done();
}

#[test]
fn custom_commands_sends_a_tag_and_keeps_its_answers_in_order() {
    let plugin = p::custom_commands::CustomCommands::new();
    let commands = plugin.commands();
    let test = holding(vec![Box::new(plugin)], commands);
    test.command(
        5,
        "tags",
        &[
            ("action", "create"),
            ("name", "hi"),
            ("message", "hello {{who}}"),
        ],
    );
    test.while_held(|_| ());
    assert!(test.said(5).unwrap().contains("hi"));
    test.command(6, "tag", &[("name", "hi"), ("args", "who=you")]);
    test.while_held(|turns: &Receiver<i64>| {
        let asked = test.asked(turns);
        assert!(asked.url.ends_with("/channels/10/messages"));
        let body: Value = serde_json::from_slice(&asked.body).unwrap();
        assert_eq!(body, json!({"content": "hello you"}));
        test.answers(&asked, 200, &json!({}));
    });
    assert_eq!(test.said(6), None, "the message itself is the answer");
    test.is_done();
}

#[test]
fn spotify_share_commands_sends_what_another_device_plays() {
    let plugin = p::spotify_share_commands::SpotifyShareCommands::new();
    let commands = plugin.commands();
    let test = holding(vec![Box::new(plugin)], commands);
    let playing = json!([{"activities": [
        {"type": 2, "name": "Spotify", "sync_id": "abc", "metadata": {"album_id": "x"}}
    ]}]);
    test.gateway(event("SESSIONS_REPLACE", 2, playing));
    test.command(5, "track", &[("message", "listen:")]);
    test.while_held(|turns| {
        let asked: Asked = test.asked(turns);
        let body: Value = serde_json::from_slice(&asked.body).unwrap();
        assert_eq!(
            body["content"],
            "listen: https://open.spotify.com/track/abc"
        );
        test.answers(&asked, 403, &json!({"message": "no"}));
    });
    assert!(test.said(5).unwrap().contains("HTTP 403"));
}

#[test]
fn a_page_is_filled_up_before_the_client_sees_it() {
    let test = hiding();
    // A word on a page that is not full, and a full page without one, need nobody.
    let few = test.records(
        GUEST,
        &[{
            test.request(Some(GUEST), 2, TOKEN, "GET", PAGE);
            answer(2, 200, page(&[(20, "bad")]).to_string().as_bytes())
        }],
    );
    assert_eq!(body(&few[0]), json!([]));

    let old = "/channels/10/messages?limit=2&before=30";
    let record = test.holds_page(3, old, &page(&[(20, "bad"), (19, "a")]));
    test.while_held(|turns| {
        let asked = test.asked(turns);
        assert!(
            asked
                .url
                .ends_with("/channels/10/messages?limit=100&before=19")
        );
        test.answers(&asked, 200, &page(&[(18, "bad"), (17, "b"), (16, "c")]));
    });
    let ready = test.bridge.take_ready(GUEST);
    assert_eq!((ready.events.len(), ready.requests), (1, false));
    assert_eq!(ids(&body(&ready.events[0])), ["19", "17"]);
    // Java's header and arguments stay.
    let head = wire::HEADER + Frame::parse(&record).unwrap().args.len();
    assert_eq!(ready.events[0][..head], record[..head]);
    test.is_done();
}

#[test]
fn filter_history_fills_its_pages_too() {
    let (users, words) = p::history::filters();
    let mut test = holding(vec![Box::new(users), Box::new(words)], Vec::new());
    test.set("no_blocked_messages", "filter_history", Val::Bool(true));
    let blocked = json!({"id": "7", "type": 2, "user": {"id": "7"}});
    test.gateway(event("RELATIONSHIP_ADD", 2, blocked));
    let mut answered = page(&[(20, "from 7"), (19, "from 8")]);
    answered[1]["author"]["id"] = json!("8");
    test.holds_page(3, PAGE, &answered);
    test.while_held(|turns| {
        let asked = test.asked(turns);
        test.answers(&asked, 200, &json!([]));
    });
    let ready = test.bridge.take_ready(GUEST);
    assert_eq!(ids(&body(&ready.events[0])), ["19"]);
}

#[test]
fn the_rest_of_a_batch_goes_on_in_its_order() {
    let test = hiding();
    test.request(Some(GUEST), 2, TOKEN, "GET", PAGE);
    let page = page(&[(20, "bad"), (19, "a")]).to_string();
    let theirs = [
        ws(SOCKET, &event("TYPING_START", 2, json!({}))),
        answer(9, 200, b"{}"),
    ];
    // The same number once more, whatever Java may mean by it, stays behind the first.
    let again = answer(2, 200, b"more");
    let records = [
        theirs[0].clone(),
        answer(2, 200, page.as_bytes()),
        again.clone(),
        theirs[1].clone(),
    ];
    assert_eq!(test.records(GUEST, &records), theirs);
    test.while_held(|turns| {
        let asked = test.asked(turns);
        test.answers(&asked, 500, &json!({}));
    });
    let ready = test.bridge.take_ready(GUEST).events;
    assert_eq!(ready.len(), 2);
    assert_eq!(ids(&body(&ready[0])), ["19"]);
    assert_eq!(ready[1], again);
}

#[test]
fn what_happens_in_the_channel_meanwhile_is_not_undone() {
    let test = hiding();
    test.holds_page(2, PAGE, &page(&[(20, "bad"), (19, "a")]));
    test.while_held(|turns| {
        let asked = test.asked(turns);
        test.gateway(event("MESSAGE_CREATE", 2, chat(10, 21, "new")));
        test.gateway(event("MESSAGE_CREATE", 3, chat(10, 22, "bad")));
        test.gateway(event("MESSAGE_CREATE", 4, chat(11, 23, "elsewhere")));
        test.gateway(event("MESSAGE_DELETE", 5, deletion(10, 19)));
        test.answers(&asked, 200, &page(&[(18, "b"), (17, "c")]));
    });
    let events = test.bridge.take_ready(GUEST).events;
    assert_eq!(events.len(), 2);
    // The new one takes the place of the oldest; the hidden one stays hidden.
    assert_eq!(ids(&body(&events[0])), ["21", "19"]);
    let deleted = body(&events[1]);
    assert_eq!(
        (&deleted["t"], &deleted["d"]["id"]),
        (&json!("MESSAGE_DELETE"), &json!("19"))
    );
    assert_eq!(
        deleted["s"],
        json!(null),
        "it is no message of the gateway's"
    );
}

#[test]
fn a_new_message_does_not_go_on_an_older_page() {
    let test = hiding();
    test.holds_page(
        2,
        "/channels/10/messages?limit=2&before=21",
        &page(&[(20, "bad"), (19, "a")]),
    );
    test.while_held(|turns| {
        let asked = test.asked(turns);
        test.gateway(event("MESSAGE_CREATE", 2, chat(10, 21, "new")));
        test.answers(&asked, 200, &page(&[(18, "b"), (17, "c")]));
    });
    let events = test.bridge.take_ready(GUEST).events;
    assert_eq!(events.len(), 1);
    assert_eq!(ids(&body(&events[0])), ["19", "18"]);
}

#[test]
fn after_the_time_limit_it_goes_on_unchanged_and_only_once() {
    let short = Duration::from_millis(300);
    let test = hiding();
    test.bridge.hold_for(crate::asks::MARGIN + short);
    // Nobody runs it.
    let record = test.holds_page(2, PAGE, &page(&[(20, "bad"), (19, "a")]));
    let limit = test.bridge.next_timer().unwrap();
    assert!(
        test.bridge.fire_timers(Instant::now()).is_empty(),
        "not yet"
    );
    assert_eq!(test.bridge.fire_timers(limit), [GUEST]);
    assert_eq!(test.bridge.take_ready(GUEST).events, [record]);
    assert_eq!((test.bridge.take_late(), test.bridge.take_late()), (1, 0));
    test.is_done();

    // Its plugin waits for Discord when the time is up: what it says later counts no more.
    let record = test.holds_page(3, PAGE, &page(&[(20, "bad"), (19, "a")]));
    test.while_held(|turns| {
        let asked = test.asked(turns);
        let limit = test.bridge.next_timer().unwrap();
        assert_eq!(test.bridge.fire_timers(limit), [GUEST]);
        assert_eq!(test.bridge.take_ready(GUEST).events, [record]);
        test.answers(&asked, 200, &page(&[(18, "b")]));
    });
    test.is_done();
}

#[test]
fn a_request_goes_to_java_unchanged_when_its_time_is_up() {
    let test = holding(
        vec![Box::new(p::better_search::BetterSearch::new())],
        Vec::new(),
    );
    let path = "/channels/10/messages/search?content=slop%3A3";
    let search = call(3, "GET", path, &[], b"");
    assert_eq!(test.bridge.on_invoke(Some(GUEST), &search), Invoke::Held);
    let limit = test.bridge.next_timer().unwrap();
    assert_eq!(test.bridge.fire_timers(limit), [GUEST]);
    let ready = test.bridge.take_ready(GUEST);
    assert!(ready.requests && ready.events.is_empty());
    let sent = ToJava {
        id: 3,
        frame: search.clone(),
        rusts: true,
    };
    assert_eq!(test.bridge.take_ask(GUEST), Some(sent));
    test.is_done();
    // Java refuses it: Rust hears of a failed connection, once.
    test.bridge.ask_failed(GUEST, 3, true);
    assert_eq!(test.bridge.fire_timers(Instant::now()), [GUEST]);
    let failed = test.bridge.take_ready(GUEST).events;
    assert_eq!(failed.len(), 1);
    assert_eq!(answers(&failed[0], 3), Some((0, Vec::new())));
    test.is_done();
}

#[test]
fn a_plugin_that_does_not_get_its_answer_still_says_so_in_time() {
    let plugin = p::friend_invites::FriendInvites::new();
    let commands = plugin.commands();
    let test = holding(vec![Box::new(plugin)], commands);
    test.bridge
        .hold_for(crate::asks::MARGIN + Duration::from_millis(200));
    test.command(5, "view-friend-invites", &[]);
    test.while_held(|turns| drop(test.asked(turns)));
    assert!(test.said(5).unwrap().contains("timed out"));
}

#[test]
fn a_guest_that_goes_away_takes_what_is_held_with_it() {
    let test = hiding();
    test.holds_page(2, PAGE, &page(&[(20, "bad"), (19, "a")]));
    test.while_held(|turns| {
        test.asked(turns);
        test.bridge.closed(GUEST);
    });
    test.is_done();
    // Rust uses the number of a request for a new one: the old one is over.
    let test = hiding();
    test.holds_page(2, PAGE, &page(&[(20, "bad"), (19, "a")]));
    test.request(Some(GUEST), 2, TOKEN, "GET", "/users/@me");
    test.is_done();
}

#[test]
fn only_so_many_are_held() {
    let test = hiding();
    let full = page(&[(20, "bad"), (19, "a")]);
    for id in 2..18 {
        test.holds_page(id, PAGE, &full);
    }
    let passes = |id| {
        test.request(Some(GUEST), id, TOKEN, "GET", PAGE);
        let records = [answer(id, 200, full.to_string().as_bytes())];
        // The plugin runs at once and is refused: a short page, as without all this.
        assert_eq!(ids(&body(&test.records(GUEST, &records)[0])), ["19"]);
    };
    passes(18);
    test.bridge.unhold(GUEST, 1);
    let limit = test.bridge.next_timer().unwrap();
    test.bridge.fire_timers(limit);
    assert_eq!(
        test.bridge.take_ready(GUEST).events.len(),
        1,
        "the first is left"
    );
    test.is_done();
}

#[test]
fn without_a_thread_that_waits_nothing_is_held() {
    let test = Test::with(vec![Box::new(p::better_search::BetterSearch::new())]);
    let path = "/channels/10/messages/search?content=slop%3A3";
    let search = call(3, "GET", path, &[], b"");
    assert_eq!(test.bridge.on_invoke(Some(GUEST), &search), Invoke::Pass);
}

#[test]
fn blockword_changes_what_is_hidden_at_once() {
    let (users, words) = p::history::filters();
    let command = words.command();
    let test = holding(vec![Box::new(users), Box::new(words)], vec![command]);
    let arrives = |s| {
        let new = test.gateway(event("MESSAGE_CREATE", s, chat(10, 20, "a cat!")));
        new[0]["t"] == "MESSAGE_CREATE"
    };
    assert!(arrives(2));
    // It asks nobody, so it is not held.
    let done = test.calls(5, "blockword", &[("action", "add"), ("word", "cat")]);
    assert!(matches!(done, Invoke::Answer { .. }), "{done:?}");
    assert!(!arrives(3));
}

#[test]
fn original_images_come_from_the_cdn_once_the_option_is_on() {
    let plugin = p::fix_images_quality::FixImagesQuality::new();
    let mut test = holding(vec![Box::new(plugin)], Vec::new());
    let mut message = chat(10, 20, "look");
    message["attachments"] = json!([{
        "id": "1", "content_type": "image/png",
        "url": "https://cdn.discordapp.com/attachments/1/2/a.png?ex=1",
        "proxy_url": "https://media.discordapp.net/attachments/1/2/a.png?ex=1",
    }]);
    let shown = event("MESSAGE_CREATE", 2, message);
    let url = |test: &Test| {
        let new = test.gateway(shown.clone());
        let url = &new[0]["d"]["attachments"][0]["proxy_url"];
        url.as_str().unwrap().split('/').nth(2).unwrap().to_string()
    };
    assert_eq!(url(&test), "media.discordapp.net");
    test.set(
        "fix_images_quality",
        "originalImagesInChat",
        Val::Bool(true),
    );
    assert_eq!(url(&test), "cdn.discordapp.com");
}

#[test]
fn better_search_changes_a_search_by_tabs_at_once() {
    let better = vec![Box::new(p::better_search::BetterSearch::new()) as Box<dyn Plugin>];
    let test = holding(better, Vec::new());
    let search = |id, content: &str| {
        let body = json!({"tabs": {"messages": {"content": content, "limit": 25}}});
        let path = "/guilds/1/messages/search/tabs";
        call(id, "POST", path, &JSON, body.to_string().as_bytes())
    };
    let sent = test
        .bridge
        .on_invoke(Some(GUEST), &search(2, "slop:3 hello"));
    let Invoke::Replace(new) = sent else {
        panic!("{sent:?}");
    };
    let new = Frame::parse(&new).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(new.body).unwrap(),
        json!({"tabs": {"messages": {"content": "hello", "limit": 25, "slop": 3}}})
    );
    let plain = test.bridge.on_invoke(Some(GUEST), &search(3, "hello"));
    assert_eq!(plain, Invoke::Pass);
    let form =
        "POST /guilds/?/messages/search/tabs, body {tabs {messages {content text, limit number}}}";
    let told = ["changed by a plugin", "goes as it is"];
    let told = told.map(|what| format!("a message search: {form}: {what}"));
    assert_eq!(test.bridge.take_forms(), told);
    test.is_done();
}

#[test]
fn a_hidden_message_is_not_the_last_one_of_a_private_channel() {
    let test = hiding();
    let route = "/channels/preload-messages";
    let ask = |id| {
        let body = json!({"channel_ids": ["10", "11"]}).to_string();
        let frame = call(id, "POST", route, &JSON, body.as_bytes());
        assert_eq!(test.bridge.on_invoke(Some(GUEST), &frame), Invoke::Pass);
    };
    ask(2);
    let list = json!([chat(10, 700, "bad"), chat(11, 701, "good")]).to_string();
    let new = test.records(GUEST, &[answer(2, 200, list.as_bytes())]);
    assert_eq!(ids(&body(&new[0])), ["701"]);
    // In another form it goes on byte for byte.
    ask(3);
    let other = answer(
        3,
        200,
        json!({"10": chat(10, 700, "bad")}).to_string().as_bytes(),
    );
    assert_eq!(test.records(GUEST, std::slice::from_ref(&other)), [other]);
    let told = test.bridge.take_forms();
    let request = "preloaded messages: POST /channels/preload-messages, body {channel_ids [text]}: \
                   goes as it is";
    assert_eq!((told.len(), &*told[0]), (3, request));
    assert!(told[1].ends_with("known: changed by a plugin"), "{told:?}");
    assert!(told[2].ends_with("not known: goes as it is"), "{told:?}");
    assert!(!told.concat().contains("bad"));
    test.is_done();
}

/// Asks Discord inside a search, but not before it is told to.
struct Slow {
    manifest: phoecord_core::Manifest,
    steps: std::sync::Mutex<Steps>,
}

/// It says that it runs, waits, and says what `rest` said.
struct Steps {
    runs: Sender<()>,
    go: Receiver<()>,
    says: Sender<Result<u16, String>>,
}

impl Plugin for Slow {
    fn manifest(&self) -> &phoecord_core::Manifest {
        &self.manifest
    }
    fn wants(&self, event: &EventKind) -> bool {
        matches!(event, EventKind::RestRequest { route, .. } if route.ends_with("/search"))
    }
    fn waits(&self, _: &mut dyn Host, _: &Event<'_>) -> bool {
        true
    }
    fn on_event(&self, host: &mut dyn Host, _: Event<'_>) -> Verdict {
        let steps = self.steps.lock().unwrap();
        steps.runs.send(()).unwrap();
        steps.go.recv().unwrap();
        let answer = host.rest("GET", "/users/@me", None).map(|a| a.status);
        steps.says.send(answer).unwrap();
        Verdict::Pass
    }
}

#[test]
fn what_is_held_for_a_gone_guest_does_not_ask_by_another() {
    let (runs, running) = channel();
    let (tell, go) = channel();
    let (says, said) = channel();
    let slow = Slow {
        manifest: phoecord_core::Manifest::new("slow", "slow", "0", ""),
        steps: std::sync::Mutex::new(Steps { runs, go, says }),
    };
    let test = holding(vec![Box::new(slow)], Vec::new());
    let search = call(2, "GET", "/channels/10/messages/search", &[], b"");
    assert_eq!(test.bridge.on_invoke(Some(GUEST), &search), Invoke::Held);
    let next = GUEST + 1;
    test.while_held(|turns| {
        running.recv().unwrap();
        test.bridge.closed(GUEST);
        // Another window, signed in to the same account.
        test.request(Some(next), 1, TOKEN, "GET", "/users/@me");
        tell.send(()).unwrap();
        let answer = said.recv_timeout(Duration::from_secs(20)).unwrap();
        assert!(answer.unwrap_err().contains("closed the window"));
        assert!(turns.try_recv().is_err() && !test.bridge.has_asks(next));
    });
    test.is_done();
}
