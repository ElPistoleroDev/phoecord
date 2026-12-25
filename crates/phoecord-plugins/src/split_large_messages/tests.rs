use super::*;
use crate::testutil::{Rec, j};

const CH: u64 = 77;
const ROUTE: &str = "/channels/77/messages";
const POST: &str = "POST /channels/77/messages";
const GET: &str = "GET /channels/77";

fn answer(status: u16, body: &str) -> HostResponse {
    let mut r = HostResponse::new(status);
    r.body = Some(j(body));
    r
}

fn host() -> Rec {
    let mut h = Rec {
        self_id: Some(5),
        ..Rec::default()
    };
    h.rest_answers
        .insert(POST.into(), answer(200, r#"{"id":"1"}"#));
    h.rest_answers
        .insert(GET.into(), answer(200, r#"{"rate_limit_per_user":0}"#));
    h
}

/// Three parts at the limit without Nitro.
fn long() -> String {
    ["a", "b", "c"].map(|c| c.repeat(1900)).join("\n\n")
}

fn body(content: &str, more: &str) -> Val {
    let mut b = j(&format!(r#"{{"nonce":"900"{more}}}"#));
    b.set("content", Val::Str(content.into()));
    b
}

fn send(p: &SplitLargeMessages, h: &mut Rec, body: &mut Val) -> Verdict {
    p.on_event(
        h,
        Event::RestRequest {
            method: "POST",
            route: ROUTE,
            body: Some(body),
        },
    )
}

fn answered(p: &SplitLargeMessages, h: &mut Rec, status: u16, body: &str) {
    p.on_event(
        h,
        Event::RestResponse {
            method: "POST",
            route: ROUTE,
            status,
            body: &mut j(body),
        },
    );
}

fn tick(p: &SplitLargeMessages, h: &mut Rec) {
    let tag = h.scheduled.last().expect("a timer").1.clone();
    let mut d = j(&format!(
        r#"{{"op":0,"t":"PHOECORD_TIMER","d":{{"tag":"{tag}"}}}}"#
    ));
    p.on_event(
        h,
        Event::Dispatch {
            name: TIMER_EVENT,
            payload: &mut d,
            extra: &mut Vec::new(),
        },
    );
}

fn posts(h: &Rec) -> Vec<&Val> {
    h.rest_calls
        .iter()
        .filter(|(call, _)| call == POST)
        .filter_map(|(_, b)| b.as_ref())
        .collect()
}

fn text(v: &Val) -> &str {
    v.str_at(&["content"]).unwrap()
}

#[test]
fn only_sent_messages_match() {
    assert_eq!(sent_to("POST", ROUTE), Some(CH));
    assert_eq!(sent_to("PATCH", "/channels/77/messages/1"), None);
    assert_eq!(sent_to("GET", ROUTE), None);
    assert_eq!(sent_to("POST", "/channels/77/threads"), None);
}

#[test]
fn a_message_within_the_limit_is_left_alone_and_nitro_has_a_higher_one() {
    let (p, mut h) = (SplitLargeMessages::new(), host());
    let mut b = body(&"x".repeat(2000), "");
    assert_eq!(send(&p, &mut h, &mut b), Verdict::Pass);
    let mut ready = j(r#"{"d":{"user":{"id":"5","premium_type":2}}}"#);
    p.on_event(
        &mut h,
        Event::Dispatch {
            name: "READY",
            payload: &mut ready,
            extra: &mut Vec::new(),
        },
    );
    let mut b = body(&"x".repeat(4000), "");
    assert_eq!(send(&p, &mut h, &mut b), Verdict::Pass);
    assert!(h.rest_calls.is_empty());
    let mut b = body(&"x".repeat(4001), "");
    assert_eq!(send(&p, &mut h, &mut b), Verdict::Changed);
    assert_eq!(text(&b).len(), 4000);
}

#[test]
fn the_parts_follow_one_after_another_each_after_the_answer_before() {
    let (p, mut h) = (SplitLargeMessages::new(), host());
    h.settings.insert(SETTING_DELAY.into(), Val::Int(300));
    let mut b = body(
        &long(),
        r#","flags":4096,"message_reference":{"message_id":"3"},"attachments":[{"id":"0"}],"sticker_ids":["4"]"#,
    );
    assert_eq!(send(&p, &mut h, &mut b), Verdict::Changed);
    // The first part keeps all the message had.
    assert_eq!(text(&b), "a".repeat(1900));
    assert_eq!(b.str_at(&["nonce"]), Some("900"));
    assert!(b.get("message_reference").is_some() && b.get("attachments").is_some());
    assert!(posts(&h).is_empty() && h.scheduled.is_empty(), "waits");
    // Another message's answer, and another account's.
    answered(&p, &mut h, 200, r#"{"id":"1","nonce":"901"}"#);
    h.self_id = Some(6);
    answered(&p, &mut h, 200, r#"{"id":"1","nonce":"900"}"#);
    h.self_id = Some(5);
    assert!(h.scheduled.is_empty());
    answered(&p, &mut h, 200, r#"{"id":"1","nonce":900}"#);
    assert_eq!(h.scheduled[0].0, 300);
    tick(&p, &mut h);
    assert_eq!(posts(&h).len(), 1);
    tick(&p, &mut h);
    assert_eq!(h.scheduled.len(), 2, "nothing after the last part");
    let sent = posts(&h);
    assert_eq!(sent.len(), 2);
    assert_eq!(text(sent[0]), "b".repeat(1900));
    assert_eq!(text(sent[1]), "c".repeat(1900));
    let nonces: HashSet<_> = sent.iter().map(|b| b.str_at(&["nonce"]).unwrap()).collect();
    assert_eq!(nonces.len(), 2);
    for b in &sent {
        assert_eq!(b.get("flags").and_then(Val::as_i64), Some(4096));
        for gone in ["message_reference", "attachments", "sticker_ids"] {
            assert!(b.get(gone).is_none(), "{gone}");
        }
    }
    assert!(h.notes.is_empty());
    // A late timer does nothing.
    tick(&p, &mut h);
    assert_eq!(posts(&h).len(), 2);
}

#[test]
fn a_refused_first_part_sends_nothing_after_it() {
    let (p, mut h) = (SplitLargeMessages::new(), host());
    send(&p, &mut h, &mut body(&long(), ""));
    answered(&p, &mut h, 403, r#"{"code":50013,"nonce":"900"}"#);
    assert!(h.scheduled.is_empty());
    // The client tries it again with the same nonce: the new parts replace the old ones.
    send(&p, &mut h, &mut body(&long(), ""));
    answered(&p, &mut h, 200, r#"{"nonce":"900"}"#);
    answered(&p, &mut h, 200, r#"{"nonce":"900"}"#);
    assert_eq!(h.scheduled.len(), 1);
}

#[test]
fn a_rate_limit_waits_as_long_as_it_says_and_sends_the_same_message() {
    let (p, mut h) = (SplitLargeMessages::new(), host());
    send(&p, &mut h, &mut body(&long(), ""));
    answered(&p, &mut h, 200, r#"{"nonce":"900"}"#);
    h.rest_queue
        .insert(POST.into(), [answer(429, r#"{"retry_after":1.5}"#)].into());
    tick(&p, &mut h);
    assert_eq!(h.scheduled.last().unwrap().0, 1750);
    // The host's own limit.
    h.rest_refused = Some("rate limited: at most 5 per 5 s per plugin, retry in 2.0s".into());
    tick(&p, &mut h);
    assert_eq!(h.scheduled.last().unwrap().0, 2050);
    h.rest_refused = None;
    tick(&p, &mut h);
    let sent = posts(&h);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1], "the nonce too");
    assert!(h.notes.is_empty());
}

#[test]
fn an_error_stops_and_shows_what_was_not_sent() {
    for bad in [
        answer(403, r#"{"code":50013}"#),
        answer(429, r#"{"code":20016,"retry_after":3}"#),
        answer(429, r#"{"retry_after":4000}"#),
    ] {
        let (p, mut h) = (SplitLargeMessages::new(), host());
        send(&p, &mut h, &mut body(&long(), ""));
        answered(&p, &mut h, 200, r#"{"nonce":"900"}"#);
        h.rest_answers.insert(POST.into(), bad);
        tick(&p, &mut h);
        assert_eq!(h.scheduled.len(), 1, "no more tries");
        assert_eq!(h.notes.len(), 1);
        assert!(h.notes[0].1.contains('2') && h.notes[0].1.contains('3'));
        let shown = h.dispatched[0].str_at(&["d", "content"]).unwrap();
        assert!(shown.contains(&"b".repeat(1900)) && shown.contains(&"c".repeat(1900)));
        assert!(!h.logs.join("").contains("bbb"), "the text is not logged");
    }
}

#[test]
fn slow_mode_and_too_many_parts_are_refused_whole() {
    let (p, mut h) = (SplitLargeMessages::new(), host());
    h.rest_answers.insert(
        GET.into(),
        answer(200, r#"{"rate_limit_per_user":5,"guild_id":"8"}"#),
    );
    let mut b = body(&long(), "");
    let v = send(&p, &mut h, &mut b);
    assert!(matches!(v, Verdict::Reply { status: 400, .. }), "{v:?}");
    assert_eq!(text(&b), long(), "the text stays");
    assert_eq!(h.notes.len(), 1);
    let (p, mut h) = (SplitLargeMessages::new(), host());
    h.settings.insert(SETTING_MAX.into(), Val::Int(2));
    let v = send(&p, &mut h, &mut body(&long(), ""));
    assert!(matches!(v, Verdict::Reply { status: 400, .. }), "{v:?}");
    assert!(h.notes[0].1.contains('2'));
    assert!(h.rest_calls.is_empty(), "not even asked about slow mode");
}

#[test]
fn nobody_is_pinged_by_a_later_part_again() {
    let (p, mut h) = (SplitLargeMessages::new(), host());
    let pad = |c: &str| c.repeat(1900);
    let content = format!(
        "<@1> {}\n\n<@!1> <@2> <@&3> @everyone {}\n\n<@2> <@&3> @here {}",
        pad("a"),
        pad("b"),
        pad("c")
    );
    let mut b = body(&content, "");
    send(&p, &mut h, &mut b);
    assert!(
        b.get("allowed_mentions").is_none(),
        "the first is as it was"
    );
    answered(&p, &mut h, 200, r#"{"nonce":"900"}"#);
    tick(&p, &mut h);
    tick(&p, &mut h);
    let pings: Vec<_> = posts(&h)
        .iter()
        .map(|b| b.get("allowed_mentions").cloned().unwrap())
        .collect();
    assert_eq!(
        pings,
        [
            j(r#"{"parse":["everyone"],"users":["2"],"roles":["3"]}"#),
            j(r#"{"parse":[],"users":[],"roles":[]}"#)
        ]
    );
    // What the message was not to ping, no part does.
    let quiet = j(r#"{"parse":["roles"],"users":["2"]}"#);
    let m = Mentions::of("<@1> <@2> <@&3> @here").only(Some(&quiet));
    assert_eq!(
        m.allowed(),
        j(r#"{"parse":[],"users":["2"],"roles":["3"]}"#)
    );
}

#[test]
fn settings_stay_within_their_bounds() {
    assert_eq!(max_parts(None), 5);
    assert_eq!(max_parts(Some(0)), 1);
    assert_eq!(max_parts(Some(99)), 10);
    let mut h = host();
    assert_eq!(delay(&h), 500);
    h.settings.insert(SETTING_DELAY.into(), Val::Int(-4));
    assert_eq!(delay(&h), 0);
    h.settings.insert(SETTING_DELAY.into(), Val::Float(90000.0));
    assert_eq!(delay(&h), 10_000);
}

/// The real order of the plugins: the text is cut after the others changed it.
#[test]
fn it_cuts_what_the_other_plugins_made_of_the_text() {
    use phoecord_plugin_runtime::{Chain, Outcome};
    let chain = Chain::new(crate::builtin());
    chain.set_enabled([PLUGIN_ID, "spoiler_mode", "clear_urls"].map(String::from));
    let mut h = crate::testutil::Cfg::default().with("always", Val::Bool(true));
    h.plugins.insert(PLUGIN_ID.into(), true);
    let mut b = body(
        &format!("https://example.com/?utm_source=x {}", "word ".repeat(500)),
        "",
    );
    let out = chain.rest_request(&mut h, "POST", ROUTE, Some(&mut b));
    assert_eq!(out, Outcome::Changed);
    assert!(
        text(&b).starts_with("||https://example.com/ word"),
        "{}",
        text(&b)
    );
    assert!(text(&b).ends_with("word||") && count(text(&b)) <= 2000);
}
