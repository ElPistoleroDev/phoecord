//! The network plugins that Android switches on and off (`phoecord-loader-android`'s
//! `engine.rs`), each through the bridge and with the settings it has there: its defaults.

use super::*;
use phoecord_plugins as p;

/// A bridge with this plugin and `/phoecord`, which is never off, signed in as [`ME`].
fn on(plugin: impl Plugin + 'static) -> Test {
    let test = Test::with(vec![Box::new(plugin), Box::new(Commands::new(Vec::new()))]);
    test.bridge.on_dispatch(GUEST, &batch(&ready(ME, 10)));
    test
}

fn batch(message: &Value) -> Vec<u8> {
    with_events(&[], &[ws(SOCKET, message)]).unwrap()
}

pub fn call(id: u32, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    with_token(TOKEN, id, method, path, headers, body)
}

fn with_token(
    token: &str,
    id: u32,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Vec<u8> {
    let token = [("Authorization", token)];
    let headers = token.iter().chain(headers);
    let headers: Vec<_> = headers
        .map(|(name, value)| list(&[string(name), string(value)]))
        .collect();
    let args = record(&[
        (NAMES.id, number(id)),
        (NAMES.method, string(method)),
        (
            NAMES.url,
            string(&format!("https://discord.com/api/v9{path}")),
        ),
        (NAMES.headers, list(&headers)),
    ]);
    let call = Frame {
        kind: wire::CALL,
        module: NAMES.networking,
        method: NAMES.request,
        call_id: 1,
        args: &args,
        body,
    };
    call.encode().unwrap()
}

impl Test {
    /// A JSON request; the body Java gets, `None` for the one it came with.
    fn sends(&self, method: &str, path: &str, body: &Value) -> Option<Value> {
        let body = body.to_string();
        let json = [("Content-Type", "application/json")];
        let frame = call(1, method, path, &json, body.as_bytes());
        match self.bridge.on_invoke(Some(GUEST), &frame) {
            Invoke::Pass => None,
            Invoke::Replace(new) => {
                let head = frame.len() - body.len();
                assert_eq!(new[..head], frame[..head]);
                Some(serde_json::from_slice(&new[head..]).unwrap())
            }
            answer => panic!("{answer:?}"),
        }
    }

    /// What becomes of the text of a message, sent and edited.
    fn text(&self, text: &str) -> String {
        let body = json!({"content": text, "nonce": "1", "tts": false});
        let of = |method, path| {
            let Some(mut new) = self.sends(method, path, &body) else {
                return text.to_string();
            };
            let text = new["content"].take().as_str().unwrap().to_string();
            assert_eq!(new, json!({"content": null, "nonce": "1", "tts": false}));
            text
        };
        let sent = of("POST", "/channels/10/messages");
        assert_eq!(of("PATCH", "/channels/10/messages/5"), sent);
        sent
    }

    /// Discord's answer to a request, as Rust gets it.
    pub fn answered(&self, path: &str, answered: &Value) -> Value {
        self.request(Some(GUEST), 1, TOKEN, "GET", path);
        let records = [answer(1, 200, answered.to_string().as_bytes())];
        body(&self.records(GUEST, &records)[0])
    }

    /// What becomes of a message that arrives, is edited, or is on a loaded page: the same.
    fn shown(&self, message: &Value) -> Value {
        let new = self.gateway(event("MESSAGE_CREATE", 2, message.clone()));
        assert_eq!((new.len(), &new[0]["s"]), (1, &json!(2)));
        let edited = self.gateway(event("MESSAGE_UPDATE", 3, message.clone()));
        assert_eq!(edited[0]["d"], new[0]["d"]);
        assert_eq!(
            self.answered(HISTORY, &json!([message]))[0],
            new[0]["d"],
            "history"
        );
        new[0]["d"].clone()
    }
}

#[test]
fn the_text_you_send_is_changed() {
    let clear = on(p::clear_urls::ClearUrls::new());
    assert_eq!(
        clear.text("https://a.com/?utm_source=x&b=1"),
        "https://a.com/?b=1"
    );
    let links = on(p::normalize_message_links::NormalizeMessageLinks::new());
    assert_eq!(
        links.text("https://canary.discord.com/channels/1/2/3"),
        "https://discord.com/channels/1/2/3"
    );
    let unindent = on(p::unindent::Unindent::new());
    assert_eq!(unindent.text("```\n  a\n    b\n```"), "```\na\n  b\n```");
    let ansi = on(p::ansi_colors::AnsiColors::new());
    assert_eq!(
        ansi.text("```ansi\n[0;31mred\n```"),
        "```ansi\n\u{1b}[0;31mred\n```"
    );
    let uppercase = on(p::write_uppercase::WriteUppercase::new());
    assert_eq!(uppercase.text("hello. you"), "Hello. You");
    let embeds = on(p::fix_embeds::FixEmbeds::new());
    assert_eq!(
        embeds.text("https://x.com/a/status/1"),
        "https://fixupx.com/a/status/1"
    );
    let times = on(p::send_timestamps::SendTimestamps::new());
    let text = times.text("at `12:30`");
    assert!(
        text.starts_with("at <t:") && text.ends_with(":t>"),
        "{text}"
    );
    // Nothing to change: the request goes to Java as it is.
    for test in [clear, links, unindent, ansi, uppercase, embeds, times] {
        assert_eq!(test.text("Hello"), "Hello");
    }
}

#[test]
fn a_message_with_files_is_changed_and_its_files_are_not() {
    let test = on(p::clear_urls::ClearUrls::new());
    let file = b"\x89PNG\r\n\x00\xff\r\n--C";
    let form = |payload: &str| {
        let head = format!(
            "--B\r\nContent-Disposition: form-data; name=\"payload_json\"\r\n\r\n{payload}\r\n--B\r\nContent-Disposition: form-data; name=\"files[0]\"; filename=\"a.png\"\r\n\r\n"
        );
        [head.as_bytes(), file, b"\r\n--B--\r\n"].concat()
    };
    let old = form(r#"{"content":"https://a.com/?fbclid=1"}"#);
    let new = form(r#"{"content":"https://a.com/"}"#);
    // The length may be said, too, and then has to stay true.
    let headers = |length: &str| {
        let kind = ("content-type", "multipart/form-data; boundary=B");
        let frame = |body: &[u8]| {
            let headers = [("Content-Length", length), kind];
            call(1, "POST", "/channels/10/messages", &headers, body)
        };
        [frame(&old), frame(&new)]
    };
    let [sent, _] = headers(&old.len().to_string());
    let [_, expected] = headers(&new.len().to_string());
    let changed = test.bridge.on_invoke(Some(GUEST), &sent);
    assert_eq!(changed, Invoke::Replace(expected));

    // A form that is cut, or of another kind, goes on as it came.
    let path = "/channels/10/messages";
    for (kind, body) in [
        ("multipart/form-data; boundary=B", &old[..old.len() - 6]),
        ("multipart/form-data; boundary=C", &old[..]),
        ("application/octet-stream", &old[..]),
    ] {
        let frame = call(1, "POST", path, &[("Content-Type", kind)], body);
        assert_eq!(test.bridge.on_invoke(Some(GUEST), &frame), Invoke::Pass);
    }
}

#[test]
fn a_changed_length_of_the_body_is_said() {
    let test = on(p::write_uppercase::WriteUppercase::new());
    let ansi = on(p::ansi_colors::AnsiColors::new());
    let path = "/channels/10/messages";
    // The number gets longer with the body.
    let old = json!({"content": "```ansi\n[0m\n```", "pad": "x".repeat(55)}).to_string();
    let new = json!({"content": "```ansi\n\u{1b}[0m\n```", "pad": "x".repeat(55)}).to_string();
    assert_eq!((old.len(), new.len()), (95, 101));
    let sent = |length: &str, body: &str| {
        call(
            1,
            "POST",
            path,
            &[("content-length", length)],
            body.as_bytes(),
        )
    };
    let changed = ansi.bridge.on_invoke(Some(GUEST), &sent("95", &old));
    assert_eq!(changed, Invoke::Replace(sent("101", &new)));
    let same = test
        .bridge
        .on_invoke(Some(GUEST), &sent("15", r#"{"content":"a"}"#));
    assert_eq!(same, Invoke::Replace(sent("15", r#"{"content":"A"}"#)));
}

#[test]
fn uploaded_files_get_another_name_in_both_requests() {
    let test = on(p::anonymise_file_names::AnonymiseFileNames::new());
    let asked = json!({"files": [{"id": "7", "filename": "me at home.png", "file_size": 5}]});
    let new = test.sends("POST", "/channels/10/attachments", &asked);
    let name = new.unwrap()["files"][0]["filename"].clone();
    let text = name.as_str().unwrap();
    assert!(text.len() == 11 && text.ends_with(".png"), "{text}");
    let sent = json!({"content": "", "attachments": [
        {"id": "7", "filename": "me at home.png", "uploaded_filename": "x/me_at_home.png"},
    ]});
    let new = test.sends("POST", "/channels/10/messages", &sent).unwrap();
    assert_eq!(new["attachments"][0]["filename"], name);
}

#[test]
fn a_reply_does_not_ping() {
    let test = on(p::no_reply_mention::NoReplyMention::new());
    let mentions = json!({"parse": ["users"], "replied_user": true});
    let mut body = json!({"content": "a", "allowed_mentions": mentions});
    assert_eq!(test.sends("POST", "/channels/10/messages", &body), None);
    body["message_reference"] = json!({"message_id": "5", "channel_id": "10"});
    let new = test.sends("POST", "/channels/10/messages", &body).unwrap();
    body["allowed_mentions"]["replied_user"] = json!(false);
    assert_eq!(new, body);
}

#[test]
fn typing_is_answered_here_as_discord_answers_it() {
    let test = on(p::silent_typing::SilentTyping::new());
    // With a body and without one: which of them Android sends is not known.
    for (id, body) in [(7, &b""[..]), (8, b"{}")] {
        let frame = call(id, "POST", "/channels/10/typing", &[], body);
        let args = record(&[(NAMES.id, number(id)), (NAMES.status, number(204))]);
        let event = host_event(NAMES.http, &args, b"");
        let answered = test.bridge.on_invoke(Some(GUEST), &frame);
        assert_eq!(answered, Invoke::Answer { event });
    }
    assert!(test.bridge.take_events(GUEST).is_empty());
    let sent = json!({"content": "hi"});
    assert_eq!(test.sends("POST", "/channels/10/messages", &sent), None);
}

#[test]
fn a_silent_message_has_its_flag_with_files_too() {
    let plugin = p::silent_message_toggle::SilentMessageToggle::new();
    let silent = plugin.command();
    let test = on(plugin);
    let arm = || {
        let args = p::commands::Args { options: vec![] };
        silent.run(&mut phoecord_plugin_runtime::NullHost::default(), &args);
    };
    let path = "/channels/10/messages";
    let plain = json!({"content": "hi", "flags": 4});
    arm();
    let edit = json!({"content": "hi"});
    assert_eq!(test.sends("PATCH", "/channels/10/messages/5", &edit), None);
    let new = test.sends("POST", path, &plain).unwrap();
    assert_eq!(new, json!({"content": "hi", "flags": 4 | 1 << 12}));
    assert_eq!(test.sends("POST", path, &plain), None, "only one");

    arm();
    let form = b"--B\r\nContent-Disposition: form-data; name=\"payload_json\"\r\n\r\n{\"content\":\"hi\"}\r\n--B--\r\n";
    let kind = [("Content-Type", "multipart/form-data; boundary=B")];
    let frame = call(1, "POST", path, &kind, form);
    let Invoke::Replace(new) = test.bridge.on_invoke(Some(GUEST), &frame) else {
        panic!("sent as it was");
    };
    let new = String::from_utf8_lossy(&new).into_owned();
    assert!(new.contains(r#"{"content":"hi","flags":4096}"#), "{new}");
}

#[test]
fn a_picked_sticker_waits_for_the_next_message() {
    let test = on(p::sticker_paste::StickerPaste::new());
    let pick = json!({"content": "", "sticker_ids": ["55"], "nonce": "77"}).to_string();
    let frame = call(1, "POST", "/channels/10/messages", &[], pick.as_bytes());
    let Invoke::Answer { event } = test.bridge.on_invoke(Some(GUEST), &frame) else {
        panic!("the pick was sent");
    };
    let notice = body(&event);
    assert!(
        notice["content"]
            .as_str()
            .unwrap()
            .starts_with("Sticker held")
    );
    let of = |events: Vec<Vec<u8>>| -> Vec<(Value, Value)> {
        let of = |event: &Vec<u8>| {
            let mut event = body(event);
            (event["t"].take(), event["d"]["id"].take())
        };
        events.iter().map(of).collect()
    };
    let expected = [
        (json!("MESSAGE_DELETE"), json!("77")),
        (json!("MESSAGE_CREATE"), notice["id"].clone()),
    ];
    assert_eq!(of(test.bridge.take_events(GUEST)), expected);

    let sent = json!({"content": "hi"});
    let new = test.sends("POST", "/channels/10/messages", &sent);
    assert_eq!(new, Some(json!({"content": "hi", "sticker_ids": ["55"]})));
    let expected = [(json!("MESSAGE_DELETE"), notice["id"].clone())];
    assert_eq!(of(test.bridge.take_events(GUEST)), expected);
    assert_eq!(test.sends("POST", "/channels/10/messages", &sent), None);
}

#[test]
fn messages_are_shown_in_another_way() {
    let message = |field: &str, value: Value| {
        let mut message = chat(10, 100, "text");
        message[field] = value;
        message
    };
    let spam = on(p::i_love_spam::ILoveSpam::new());
    let author = |flags: i64| json!({"id": "7", "public_flags": flags});
    let shown = spam.shown(&message("author", author((1 << 20) | 64)));
    assert_eq!(shown, message("author", author(64)));

    let gap = on(p::fix_codeblock_gap::FixCodeblockGap::new());
    let shown = gap.shown(&message("content", json!("```\na\n```\nb")));
    assert_eq!(shown, message("content", json!("```\na\n```b")));

    let link = on(p::image_link::ImageLink::new());
    let picture = "https://a.com/b.png";
    let with = |url: &str| {
        let mut message = message("content", json!(picture));
        message["embeds"] = json!([{"type": "image", "url": url}]);
        message
    };
    assert_eq!(link.shown(&with(picture)), with("https://a.com/b.png#"));

    let gif = on(p::better_gif_alt_text::BetterGifAltText::new());
    let url = "https://cdn.discordapp.com/attachments/1/2/happy-cat.gif";
    let mut file = json!({"id": "1", "content_type": "image/gif", "url": url});
    let shown = gif.shown(&message("attachments", json!([file])));
    file["description"] = json!("GIF - happy cat");
    assert_eq!(shown, message("attachments", json!([file])));

    // Nothing of theirs in it: Rust gets what Java sent.
    for test in [spam, gap, link, gif] {
        test.passes(event("MESSAGE_CREATE", 9, chat(10, 101, "text")));
    }
}

#[test]
fn a_blocked_user_is_not_heard() {
    let test = Test::with(vec![Box::new(
        p::no_blocked_messages::NoBlockedMessages::new(),
    )]);
    let mut ready = ready(ME, 10);
    ready["d"]["relationships"] = json!([{"id": "7", "type": 2}]);
    test.passes(ready);
    let new = test.gateway(event("MESSAGE_CREATE", 2, chat(10, 100, "a")));
    assert_eq!(new[0]["t"], "PHOECORD_DROPPED");
    // Loaded history stays whole, by its default.
    let page = json!([chat(10, 100, "a")]);
    assert_eq!(test.answered(HISTORY, &page), page);
    test.passes(event(
        "RELATIONSHIP_REMOVE",
        3,
        json!({"id": "7", "type": 2}),
    ));
    test.passes(event("MESSAGE_CREATE", 4, chat(10, 101, "b")));
}

#[test]
fn a_direct_message_pings_once_until_it_is_read() {
    let test = on(p::one_ping_per_dm::OnePingPerDm::new());
    let message = |id| {
        let mut message = chat(10, id, "a");
        message["channel_type"] = json!(1);
        event("MESSAGE_CREATE", 2, message)
    };
    test.passes(message(100));
    let quiet = test.gateway(message(101));
    assert_eq!(quiet[0]["d"]["flags"], 1 << 12);
    let sent = test.sends("POST", "/channels/10/messages/101/ack", &json!({}));
    assert_eq!(sent, None);
    let back: Vec<Value> = test
        .bridge
        .take_events(GUEST)
        .iter()
        .map(|e| body(e))
        .collect();
    let d = json!({"id": "101", "channel_id": "10", "flags": 0});
    let expected = json!({"t": "MESSAGE_UPDATE", "s": null, "op": 0, "d": d});
    assert_eq!(back, [expected]);
    test.passes(message(102));
}

#[test]
fn the_colours_of_a_profile_are_put_in_and_taken_out() {
    let fake = on(p::fake_profile_themes::FakeProfileThemes::new());
    let bio = p::fake_profile_themes::encode(0x112233, 0x445566);
    let profile = |colors: Value| json!({"user_profile": {"bio": bio, "theme_colors": colors}});
    let colors = json!([0x112233, 0x445566]);
    let new = fake.answered("/users/7/profile?x=1", &profile(Value::Null));
    assert_eq!(new["user_profile"]["theme_colors"], colors);
    assert_eq!(new["premium_type"], 2);

    let none = on(p::no_profile_themes::NoProfileThemes::new());
    let new = none.answered("/users/7/profile", &profile(colors.clone()));
    assert_eq!(new, profile(Value::Null));
    let mine = profile(colors);
    assert_eq!(none.answered("/users/900/profile", &mine), mine);
}

/// A bridge with a plugin that asks Discord from its timers, signed in as `account`: each test
/// has its own, as the plugins share the store of the messages that wait. The client has sent
/// something with a body.
fn asking(plugin: impl Plugin + 'static, account: u64, token: &str) -> Test {
    let test = Test::asking(vec![Box::new(plugin)], Asks::new(|_, _| true));
    test.passes(ready(account, 10));
    let headers = [
        ("Content-Type", "application/json"),
        ("User-Agent", "agent"),
        ("X-Discord-Locale", "tr"),
    ];
    let sent = with_token(token, 1, "POST", "/channels/10/typing", &headers, b"{}");
    assert_eq!(test.bridge.on_invoke(Some(GUEST), &sent), Invoke::Pass);
    test
}

/// The one message that waits for the client.
fn late_update(test: &Test) -> Value {
    let events = test.bridge.take_events(GUEST);
    assert_eq!(events.len(), 1);
    let update = body(&events[0]);
    assert_eq!(update["t"], "MESSAGE_UPDATE");
    update["d"].clone()
}

/// A loaded page of history; it goes on as it came.
fn loads(test: &Test, token: &str, page: &Value) {
    test.request(Some(GUEST), 2, token, "GET", HISTORY);
    let batch = with_events(&[], &[answer(2, 200, page.to_string().as_bytes())]).unwrap();
    assert_eq!(test.bridge.on_dispatch(GUEST, &batch), None);
}

#[test]
fn a_new_server_gets_its_settings_once() {
    let plugin = p::new_guild_settings::NewGuildSettings::new();
    let test = asking(plugin, 910, "OTEw.x.y");
    let joined = json!({"id": "55", "owner_id": "7", "properties": {"owner_id": "7"}});
    test.passes(event("GUILD_CREATE", 2, joined.clone()));
    test.while_asking(|turns| {
        let asked = test.asked(turns);
        assert_eq!(asked.method, "PATCH");
        let url = "https://discord.com/api/v9/users/@me/guilds/55/settings";
        assert_eq!(asked.url, url);
        assert_eq!(asked.header("authorization"), Some("OTEw.x.y"));
        assert_eq!(asked.header("user-agent"), Some("agent"));
        assert_eq!(asked.header("x-discord-locale"), Some("tr"));
        assert_eq!(asked.header("content-type"), Some("application/json"));
        let body: Value = serde_json::from_slice(&asked.body).unwrap();
        assert_eq!(body["muted"], true);
        test.answers(&asked, 200, &json!({}));
    });
    test.passes(event("GUILD_CREATE", 3, joined));
    assert_eq!(test.bridge.next_asking(), None);
}

#[test]
fn a_reply_gets_the_message_it_answers() {
    let test = asking(p::valid_reply::ValidReply::new(), 911, "OTEx.x.y");
    let reply = |id: u64, to: &str| {
        let mut reply = chat(10, id, "yes");
        reply["type"] = json!(19);
        reply["message_reference"] = json!({"channel_id": "10", "message_id": to});
        reply
    };
    let answered = |to: &str| {
        test.while_asking(|turns| {
            let asked = test.asked(turns);
            let route = format!("/channels/10/messages?limit=1&around={to}");
            assert!(asked.url.ends_with(&route), "{}", asked.url);
            // Discord's thread goes on meanwhile, and the same plugin with it.
            test.passes(event("MESSAGE_CREATE", 3, chat(10, 999, "a")));
            test.answers(&asked, 200, &json!([{"id": to, "content": "first"}]));
        });
        late_update(&test)
    };
    test.passes(event("MESSAGE_CREATE", 2, reply(9110, "50")));
    let update = answered("50");
    assert_eq!(update["id"], "9110");
    assert_eq!(update["referenced_message"]["content"], "first");

    loads(&test, "OTEx.x.y", &json!([reply(9111, "51")]));
    let update = answered("51");
    assert_eq!(update["id"], "9111");
    assert_eq!(update["referenced_message"]["id"], "51");
    assert!(update.get("content").is_none(), "nothing else is touched");
}

#[test]
fn a_mentioned_user_gets_a_name() {
    let test = asking(p::valid_user::ValidUser::new(), 912, "OTEy.x.y");
    let mention = |id: u64, user: &str| {
        let mut message = chat(10, id, &format!("<@{user}>"));
        message["mentions"] = json!([]);
        message
    };
    let answered = |user: &str| {
        test.while_asking(|turns| {
            let asked = test.asked(turns);
            assert!(asked.url.contains(&format!("/users/{user}/profile?")));
            test.passes(event("MESSAGE_CREATE", 3, chat(10, 999, "a")));
            let user = json!({"id": user, "username": "ann"});
            test.answers(&asked, 200, &json!({"user": user}));
        });
        late_update(&test)
    };
    test.passes(event("MESSAGE_CREATE", 2, mention(9120, "61")));
    let update = answered("61");
    assert_eq!(update["mentions"][0]["username"], "ann");

    loads(&test, "OTEy.x.y", &json!([mention(9121, "62")]));
    let update = answered("62");
    assert_eq!(update["id"], "9121");
    assert_eq!(update["mentions"][0]["id"], "62");
}

/// `/phoecord gifname` saves where GifNames looks, and answers with a sentence.
#[test]
fn gif_names_finds_what_its_command_saved() {
    let names = p::gif_names::GifNames::new();
    let commands = Commands::new(Vec::new()).with(names.command());
    let test = Test::with(vec![Box::new(names), Box::new(commands)]);
    test.bridge.on_dispatch(GUEST, &batch(&ready(ME, 10)));
    let value = |name: &str, value: &str| json!({"type": 3, "name": name, "value": value});
    let options = json!([
        value("action", "save"),
        value("name", "cat"),
        value("url", "https://a.com/cat"),
    ]);
    let run = json!({"type": 2, "channel_id": "10", "data": {
        "name": "phoecord", "options": [{"type": 1, "name": "gifname", "options": options}],
    }});
    let frame = call(1, "POST", "/interactions", &[], run.to_string().as_bytes());
    let answered = test.bridge.on_invoke(Some(GUEST), &frame);
    assert!(matches!(answered, Invoke::Answer { .. }));
    let shown = body(test.bridge.take_events(GUEST).last().unwrap());
    assert_eq!(shown["d"]["content"], "Saved :cat:.");
    assert_eq!(test.text(":cat:"), "https://a.com/cat");
}
