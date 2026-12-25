//! The answers here are made up in the shape each mirror had on 2026-12-25.

use super::*;
use crate::fix_embeds::FixEmbeds;
use crate::hide_media::HideMedia;
use crate::testutil::{Rec, j};
use phoecord_core::plugin::TIMER_EVENT;
use phoecord_core::{Event, Plugin, Verdict};
use phoecord_plugin_runtime::{Chain, Outcome};

const X: &str = "https://x.com/someone/status/1001?s=20";
const X_PAGE: &str = "https://fixupx.com/someone/status/1001";
const X_VIDEO: &str = r##"<!DOCTYPE html><html><head><meta property="theme-color" content="#6363ff"/>
<meta property="og:video" content="https://video.twimg.com/ext_tw_video/1/pu/vid/a.mp4?tag=14"/>
<meta property="og:video:height" content="1080"/><meta property="og:video:width" content="1920"/>
<meta property="og:image" content="https://pbs.twimg.com/ext_tw_video_thumb/1/pu/img/a.jpg"/>
<meta property="twitter:card" content="player"/><meta property="og:title" content="Some One (@someone)"/>
<meta property="og:description" content="It&#39;s a &quot;test&quot;"/>
<meta property="og:site_name" content="FixupX"/></head></html>"##;
const X_PHOTO: &str = r#"<meta property="og:image" content="https://pbs.twimg.com/media/Abc.jpg?name=orig"/>
<meta property="og:image:width" content="1920"/><meta property="og:image:height" content="1080"/>
<meta property="twitter:card" content="summary_large_image"/><meta property="og:title" content="t"/>"#;
const X_TEXT: &str = r#"<meta property="og:title" content="t"/><meta property="og:description" content="words"/>
<meta property="twitter:card" content="summary"/>
<meta property="og:image" content="https://pbs.twimg.com/profile_images/1/a_200x200.jpg"/>"#;
const IG: &str = "https://www.instagram.com/p/AbC-d_1/?igsh=secret";
const IG_PAGE: &str = "https://kirkstagram.com/p/AbC-d_1/";
const IG_PHOTO: &str = r#"<meta name="twitter:card" content="summary_large_image"/>
<meta property="og:title" content="@someone"/><meta property="og:description" content=""/>
<meta property="og:image" content="/images/AbC-d_1/1"/>"#;
const TT: &str = "https://www.tiktok.com/@some.one/video/2002";
const TT_PAGE: &str = "https://tnktok.com/@some.one/video/2002";
const TT_VIDEO: &str = r#"<meta property="og:title" content="Some &amp; One (@some.one)"/>
<meta property="og:video" content="https://tnktok.com/generate/video/2002.mp4"/>
<meta property="og:video:width" content="576"/><meta property="og:video:height" content="1024"/>"#;

fn open_seven() -> Option<u64> {
    Some(7)
}

fn plugin() -> FixEmbeds {
    let mut p = FixEmbeds::new();
    p.received.grace = Duration::ZERO;
    p
}

fn host() -> Rec {
    Rec {
        self_id: Some(1),
        ..Rec::default()
    }
    .with("fixReceived", Val::Bool(true))
}

fn page(h: &mut Rec, url: &str, status: u16, text: &str) {
    let mut r = HostResponse::new(status);
    r.text = Some(text.into());
    r.bytes = Some(text.as_bytes().to_vec());
    h.fetch_answers.insert(format!("GET {url}"), r);
}

fn message(id: u64, content: &str, embeds: &str) -> String {
    format!(
        r#"{{"id":"{id}","channel_id":"7","author":{{"id":"2"}},"content":{},"embeds":{embeds}}}"#,
        serde_json::to_string(content).unwrap()
    )
}

/// The verdict on the event, and the message as it goes on.
fn dispatch(p: &FixEmbeds, h: &mut Rec, name: &str, d: &str) -> (Verdict, Val) {
    let mut payload = j(&format!(r#"{{"op":0,"t":"{name}","d":{d}}}"#));
    let event = Event::Dispatch {
        name,
        payload: &mut payload,
        extra: &mut Vec::new(),
    };
    let verdict = p.on_event(h, event);
    let d = payload.get("d").unwrap().clone();
    p.received.late.saw(name, &d);
    (verdict, d)
}

fn tick(p: &FixEmbeds, h: &mut Rec) {
    p.on_event(
        h,
        Event::Dispatch {
            name: TIMER_EVENT,
            payload: &mut Rec::timer_frame("late:1"),
            extra: &mut Vec::new(),
        },
    );
}

/// The embeds of the one update the client got for a message with `content`.
fn shown(url: &str, answer: &str, content: &str) -> Vec<Val> {
    let (p, mut h) = (plugin(), host());
    page(&mut h, url, 200, answer);
    let (verdict, _) = dispatch(&p, &mut h, "MESSAGE_CREATE", &message(5, content, "[]"));
    assert_eq!(verdict, Verdict::Pass, "the message does not wait");
    assert!(h.fetch_calls.is_empty());
    tick(&p, &mut h);
    embeds(&h)
}

fn embeds(h: &Rec) -> Vec<Val> {
    match h.dispatched.last() {
        Some(frame) => {
            assert_eq!(frame.str_at(&["t"]), Some("MESSAGE_UPDATE"));
            assert!(frame.at(&["d", "content"]).is_none());
            frame.at(&["d", "embeds"]).unwrap().as_list().to_vec()
        }
        None => Vec::new(),
    }
}

#[test]
fn x_video_becomes_an_embed_with_the_link_as_it_was_sent() {
    let got = shown(X_PAGE, X_VIDEO, &format!("look {X}"));
    assert_eq!(
        got,
        [j(
            r#"{"type":"rich","url":"https://x.com/someone/status/1001?s=20",
            "title":"Some One (@\u200bsomeone)","description":"It's a \"test\"","color":6513663,
            "provider":{"name":"FixupX"},
            "video":{"url":"https://video.twimg.com/ext_tw_video/1/pu/vid/a.mp4?tag=14",
                "proxy_url":"https://video.twimg.com/ext_tw_video/1/pu/vid/a.mp4?tag=14","width":1920,"height":1080},
            "thumbnail":{"url":"https://pbs.twimg.com/ext_tw_video_thumb/1/pu/img/a.jpg",
                "proxy_url":"https://pbs.twimg.com/ext_tw_video_thumb/1/pu/img/a.jpg","width":1920,"height":1080}}"#
        )]
    );
}

#[test]
fn x_photo_loads_through_the_mirrors_photo_address() {
    let got = shown(X_PAGE, X_PHOTO, X);
    assert_eq!(
        got[0].str_at(&["image", "proxy_url"]),
        Some("https://d.fixupx.com/someone/status/1001")
    );
    assert!(got[0].get("video").is_none());
}

#[test]
fn a_post_without_media_is_a_text_card_and_never_in_place_of_discords() {
    let got = shown(X_PAGE, X_TEXT, X);
    assert_eq!(got[0].str_at(&["description"]), Some("words"));
    assert!(got[0].get("image").is_none() && got[0].get("thumbnail").is_none());

    let (p, mut h) = (plugin(), host());
    page(&mut h, X_PAGE, 200, X_TEXT);
    let own = r#"[{"type":"rich","url":"https://twitter.com/someone/status/1001","title":"own"}]"#;
    dispatch(&p, &mut h, "MESSAGE_CREATE", &message(5, X, own));
    tick(&p, &mut h);
    assert_eq!(h.fetch_calls.len(), 1);
    assert!(h.dispatched.is_empty());
}

#[test]
fn instagram_and_tiktok_ask_the_mirror_that_answers() {
    let (p, mut h) = (plugin(), host());
    page(&mut h, IG_PAGE, 200, IG_PHOTO);
    let mut picture = HostResponse::new(206);
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend([0, 0, 2, 0, 0, 0, 1, 0]);
    picture.bytes = Some(png);
    h.fetch_answers.insert(
        "GET https://kirkstagram.com/images/AbC-d_1/1".into(),
        picture,
    );
    dispatch(&p, &mut h, "MESSAGE_CREATE", &message(5, IG, "[]"));
    tick(&p, &mut h);
    assert_eq!(
        embeds(&h)[0].get("image"),
        Some(&j(r#"{"url":"https://kirkstagram.com/images/AbC-d_1/1",
            "proxy_url":"https://kirkstagram.com/images/AbC-d_1/1","width":512,"height":256}"#))
    );
    assert!(h.fetch_calls.iter().all(|c| !c.0.contains("secret")));

    let got = shown(TT_PAGE, TT_VIDEO, TT);
    assert_eq!(
        got[0].str_at(&["title"]),
        Some("Some & One (@\u{200b}some.one)")
    );
    assert_eq!(
        got[0].at(&["video", "height"]).and_then(Val::as_i64),
        Some(1024)
    );
}

#[test]
fn a_tiktok_share_link_follows_the_mirror_only_to_itself() {
    let short = "https://vm.tiktok.com/ZMabc/";
    for (to, asked) in [(TT_PAGE, 2), ("https://evil.example/x", 1)] {
        let (p, mut h) = (plugin(), host());
        let mut r = HostResponse::new(302);
        r.headers = vec![("location".into(), to.into())];
        h.fetch_answers
            .insert("GET https://vm.tnktok.com/ZMabc".into(), r);
        page(&mut h, TT_PAGE, 200, TT_VIDEO);
        dispatch(&p, &mut h, "MESSAGE_CREATE", &message(5, short, "[]"));
        tick(&p, &mut h);
        assert_eq!(h.fetch_calls.len(), asked);
        assert_eq!(embeds(&h).len(), asked - 1);
    }
    // Discord's own embed names the real post.
    let own = format!(r#"[{{"url":"{TT}","thumbnail":{{"url":"https://x.example/a"}}}}]"#);
    let (p, mut h) = (plugin(), host());
    dispatch(&p, &mut h, "MESSAGE_CREATE", &message(5, short, &own));
    assert!(h.scheduled.is_empty());
}

#[test]
fn hostile_text_and_media_are_defused() {
    let bad = format!(
        "<meta property=\"og:title\" content=\"@everyone &lt;@123&gt; [a](https://evil.example)\n# b\u{202e}\"/>\
         <meta property=\"og:description\" content=\"# big&#10;&gt; q&#10;||s|| ```c``` **b**&#10;&#10;&#10;&#10;{}\"/>\
         <meta property=\"theme-color\" content=\"#+12345\"/>\
         <meta property=\"og:video\" content=\"https://evil.example/a.mp4\"/>\
         <meta property=\"og:video:width\" content=\"999999999\"/>\
         <meta property=\"og:image\" content=\"https://pbs.twimg.com@evil.example/a.jpg\"/>",
        "x\n".repeat(5000)
    );
    let got = shown(X_PAGE, &bad, X);
    let e = &got[0];
    for key in ["video", "image", "thumbnail"] {
        assert!(e.get(key).is_none(), "{key}");
    }
    assert_eq!(e.get("color").and_then(Val::as_i64), None);
    let title = e.str_at(&["title"]).unwrap();
    let text = e.str_at(&["description"]).unwrap();
    for trick in ["@everyone", "<@", "](", "\u{202e}", "\n"] {
        assert!(!title.contains(trick), "{trick:?} in {title:?}");
    }
    for trick in ["||", "``", "**", "\n#", "\n>", "\n\n\n"] {
        assert!(!text.contains(trick), "{trick:?} in {text:?}");
    }
    assert!(!text.starts_with('#'));
    assert!(text.lines().count() <= 25 && text.chars().count() <= 1000);
    for url in [
        "http://video.twimg.com/a",
        "https://video.twimg.com:8443/a",
        "https://evil-video.twimg.com/a",
        "//evil.example/a",
        "https://video.twimg.com\\@evil.example/a",
        "javascript:alert(1)",
    ] {
        let post = Post::of(X, &Options::read(&host())).unwrap();
        assert_eq!(post.media(url), None, "{url}");
    }
}

#[test]
fn a_huge_answer_is_cut() {
    let huge = format!(
        r#"<meta property="og:description" content="{}"/><p>{}<meta property="og:video" content="https://video.twimg.com/a.mp4"/>"#,
        "é".repeat(20_000),
        "é".repeat(PAGE)
    );
    let got = shown(X_PAGE, &huge, X);
    let text = got[0].str_at(&["description"]).unwrap();
    assert_eq!(text.chars().count(), 1000);
    assert!(text.ends_with('…'));
    assert!(
        got[0].get("video").is_none(),
        "past the end of what is read"
    );
    // Broken tags end.
    for broken in [
        "<meta",
        "<meta content=\"",
        "<meta name=a content",
        "&#x;<meta a='",
    ] {
        assert!(shown(X_PAGE, broken, X).is_empty());
    }
}

#[test]
fn nothing_found_is_remembered_and_a_failing_mirror_is_left_alone() {
    for status in [404, 500, 429] {
        let (p, mut h) = (plugin(), host());
        page(&mut h, X_PAGE, status, X_VIDEO);
        dispatch(&p, &mut h, "MESSAGE_CREATE", &message(5, X, "[]"));
        tick(&p, &mut h);
        assert!(h.dispatched.is_empty() && p.received.late.is_empty());
        dispatch(&p, &mut h, "MESSAGE_CREATE", &message(6, X, "[]"));
        tick(&p, &mut h);
        assert_eq!(h.fetch_calls.len(), 1, "{status}");
        // Another post: only a failing mirror is not asked.
        let other = "https://x.com/someone/status/1002";
        dispatch(&p, &mut h, "MESSAGE_CREATE", &message(7, other, "[]"));
        tick(&p, &mut h);
        assert_eq!(h.fetch_calls.len(), if status == 404 { 2 } else { 1 });
    }
}

#[test]
fn links_that_must_not_be_asked_about() {
    let (p, mut h) = (plugin(), host());
    let mut quiet = |d: String| {
        dispatch(&p, &mut h, "MESSAGE_CREATE", &d);
        assert!(h.scheduled.is_empty(), "{d}");
    };
    for text in [
        format!("||{X}||"),
        format!("|| a {X} b ||"),
        format!("<{X}>"),
        format!("`{X}`"),
        format!("```\n{X}\n```"),
        "https://x.com/someone".into(),
        "https://x.com:a@evil.example/someone/status/1".into(),
        "https://x.com.evil.example/someone/status/1".into(),
        "https://fixupx.com/someone/status/1".into(),
        "https://x.com/some%2f..%2fone/status/1".into(),
        "https://instagram.com/someone".into(),
        "https://tiktok.com/ZMabc".into(),
        "no links".into(),
    ] {
        quiet(message(5, &text, "[]"));
    }
    quiet(message(5, X, "[]").replace(r#""embeds""#, r#""flags":4,"embeds""#));
    quiet(message(5, X, "[]").replace(r#""author":{"id":"2"}"#, r#""author":{"id":"1"}"#));
    let own = r#"[{"url":"https://twitter.com/someone/status/1001","image":{"url":"https://x"}}]"#;
    quiet(message(5, X, own));
}

#[test]
fn off_asks_nothing_and_ends_what_waits() {
    let p = plugin();
    let mut h = Rec {
        self_id: Some(1),
        ..Rec::default()
    };
    dispatch(&p, &mut h, "MESSAGE_CREATE", &message(5, X, "[]"));
    assert!(h.scheduled.is_empty(), "off by default");

    let mut h = host();
    page(&mut h, X_PAGE, 200, X_VIDEO);
    dispatch(&p, &mut h, "MESSAGE_CREATE", &message(5, X, "[]"));
    h.settings.insert("fixReceived".into(), Val::Bool(false));
    tick(&p, &mut h);
    assert!(h.fetch_calls.is_empty() && h.dispatched.is_empty());
    assert!(p.received.late.is_empty());
}

#[test]
fn a_site_switched_off_or_on_an_own_host_is_not_asked() {
    for (key, value) in [
        ("twitter", Val::Bool(false)),
        ("customTwitterDomain", Val::Str("my.mirror".into())),
    ] {
        let (p, mut h) = (plugin(), host().with(key, value));
        dispatch(&p, &mut h, "MESSAGE_CREATE", &message(5, X, "[]"));
        assert!(h.scheduled.is_empty(), "{key}");
    }
    for (preset, asked) in [
        ("fxtwitter.com", "fxtwitter.com"),
        ("vxtwitter.com", "fixupx.com"),
        ("custom", "fixupx.com"),
    ] {
        let h = host().with("twitterDomain", Val::Str(preset.into()));
        let post = Post::of(X, &Options::read(&h)).unwrap();
        assert_eq!(post.host(), asked, "{preset}");
    }
}

#[test]
fn a_message_of_another_channel_waits_until_it_is_opened() {
    let mut p = plugin();
    p.received.shown = open_seven;
    let mut h = host();
    page(&mut h, X_PAGE, 200, X_VIDEO);
    let elsewhere = message(5, X, "[]").replace(r#""channel_id":"7""#, r#""channel_id":"8""#);
    dispatch(&p, &mut h, "MESSAGE_CREATE", &elsewhere);
    tick(&p, &mut h);
    assert!(h.fetch_calls.is_empty() && h.dispatched.is_empty());
    assert_eq!(h.scheduled.last().unwrap().0, LOOK_MS);
    p.received.shown = || Some(8);
    tick(&p, &mut h);
    assert_eq!(embeds(&h).len(), 1);
    assert!(p.received.late.is_empty());
}

#[test]
fn a_new_message_first_waits_for_discords_own_embed() {
    let mut p = plugin();
    p.received.grace = Duration::from_secs(60);
    let mut h = host();
    dispatch(&p, &mut h, "MESSAGE_CREATE", &message(5, X, "[]"));
    // Another message's timer comes first.
    tick(&p, &mut h);
    assert!(h.fetch_calls.is_empty());
    p.received.grace = Duration::ZERO;
    let own = r#"[{"url":"https://x.com/someone/status/1001","video":{"url":"https://v"}}]"#;
    dispatch(&p, &mut h, "MESSAGE_UPDATE", &message(5, X, own));
    p.received.state.lock().not_before.insert(5, Instant::now());
    tick(&p, &mut h);
    assert!(h.fetch_calls.is_empty() && p.received.late.is_empty());
}

#[test]
fn one_post_a_round_and_a_known_one_at_once() {
    let (p, mut h) = (plugin(), host());
    for id in 1001..1006 {
        page(
            &mut h,
            &format!("https://fixupx.com/someone/status/{id}"),
            200,
            X_VIDEO,
        );
        let link = format!("https://x.com/someone/status/{id}");
        dispatch(&p, &mut h, "MESSAGE_CREATE", &message(id, &link, "[]"));
    }
    for round in 1..=5 {
        tick(&p, &mut h);
        assert_eq!((h.fetch_calls.len(), h.dispatched.len()), (round, round));
    }
    assert!(p.received.late.is_empty());
    let (verdict, d) = dispatch(&p, &mut h, "MESSAGE_CREATE", &message(9, X, "[]"));
    assert_eq!(verdict, Verdict::Changed);
    assert_eq!(d.get("embeds").unwrap().as_list().len(), 1);
    // An edit that takes the link out takes no preview along.
    let (verdict, _) = dispatch(&p, &mut h, "MESSAGE_UPDATE", &message(9, "gone", "[]"));
    assert_eq!(verdict, Verdict::Pass);
    assert_eq!(h.fetch_calls.len(), 5);
}

#[test]
fn history_asks_for_the_newest_page_only() {
    let chain = Chain::new(vec![Box::new(plugin())]);
    let route = "/channels/7/messages";
    for (query, waits) in [("limit=50", true), ("before=9&limit=50", false)] {
        let mut h = host();
        h.query = Some(query.into());
        let mut body = j(&format!("[{}]", message(5, X, "[]")));
        let out = chain.rest_response(&mut h, "GET", route, 200, &mut body);
        assert_eq!(out, Outcome::Untouched);
        assert_eq!(!h.scheduled.is_empty(), waits, "{query}");
    }
}

#[test]
fn media_hidden_with_hide_media_stays_hidden() {
    let hidden: Arc<HiddenStore> = Arc::default();
    let hide = HideMedia::with_store(hidden.clone());
    let mut p = FixEmbeds::with_hidden(hidden);
    p.received.grace = Duration::ZERO;
    let mut h = host();
    h.plugins.insert("hide_media".into(), true);
    h.kv.insert("hidden".into(), j(r#"["5"]"#));
    page(&mut h, X_PAGE, 200, X_VIDEO);
    // The first message of all: HideMedia reads its ids after this plugin saw it.
    dispatch(&p, &mut h, "MESSAGE_CREATE", &message(5, X, "[]"));
    let event = Event::Dispatch {
        name: "MESSAGE_CREATE",
        payload: &mut j(&message(5, X, "[]")),
        extra: &mut Vec::new(),
    };
    hide.on_event(&mut h, event);
    tick(&p, &mut h);
    assert!(h.fetch_calls.is_empty() && h.dispatched.is_empty());
}

#[test]
fn jpeg_and_png_sizes() {
    let jpeg = [
        0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 11, 8, 1, 0, 2, 0, 3,
    ];
    assert_eq!(size_of(&jpeg), Some((512, 256)));
    for bad in [&jpeg[..12], b"GIF89a", b"\xFF\xD8", b"\x89PNG", b""] {
        assert_eq!(size_of(bad), None);
    }
}
