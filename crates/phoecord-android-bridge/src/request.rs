//! `Networking.request`: the engine sees it as it sees the desktop's requests
//! (`phoecord-loader/src/hooks/http.rs`), and its answer, the event `@http`.

use crate::asks::Seen;
use crate::dispatch::Edit;
use crate::form::Form;
use crate::guests::Asked;
use crate::later::Later;
use crate::wire::{self, Frame, HEADER, Reader};
use crate::{Bridge, Invoke, Names, search};
use phoecord_core::{
    Val,
    route::{is_preload, is_preloaded, route_of, split_query},
};
use phoecord_transport::{
    Effects, Engine, RequestOutcome,
    account::token_user_id,
    net_rules::{is_api_host, multipart_payload_json},
};

/// What the arguments of a request say, as far as we need it. No `Debug`: the URL and the account
/// are private.
struct Request<'a> {
    id: u32,
    method: &'a str,
    url: &'a str,
    /// Of the token in the `authorization` header.
    account: Option<u64>,
    content_type: Option<&'a str>,
    content_length: Option<&'a str>,
    headers: Vec<(&'a str, &'a str)>,
    /// The other fields, as they stand.
    others: Vec<(u16, &'a [u8])>,
}

impl<'a> Request<'a> {
    fn read(names: &Names, args: &'a [u8]) -> Option<Request<'a>> {
        let (mut id, mut method, mut url, mut headers) = (None, None, None, None);
        let mut others = Vec::new();
        Reader(args).record(|field, value| {
            if field == names.id {
                id = Some(value.number_u32()?);
            } else if field == names.method {
                method = Some(value.str()?);
            } else if field == names.url {
                url = Some(value.str()?);
            } else if field == names.headers {
                headers = Some(value.clone());
                value.skip()?;
            } else {
                others.push((field, value.raw()?));
            }
            Some(())
        })?;
        let mut list = Vec::new();
        headers?.list(|header| {
            list.push(header.pair()?);
            Some(())
        })?;
        let header = |name: &str| {
            let found = list.iter().find(|(n, _)| n.eq_ignore_ascii_case(name));
            found.map(|(_, value)| *value)
        };
        Some(Request {
            id: id?,
            method: method?,
            url: url?,
            account: header("authorization").and_then(token_user_id),
            content_type: header("content-type"),
            content_length: header("content-length"),
            headers: list,
            others,
        })
    }
}

/// `frame` with another body. A `content-length` among the request's headers says the new length.
fn with_body(
    frame: &[u8],
    call: &Frame<'_>,
    request: &Request<'_>,
    body: &[u8],
) -> Option<Vec<u8>> {
    let mut head = frame[..HEADER + call.args.len()].to_vec();
    if let Some(old) = request.content_length {
        let new = body.len().to_string();
        // The text lies in the frame, behind its own length.
        let at = (old.as_ptr() as usize).checked_sub(frame.as_ptr() as usize)?;
        let args = i32::try_from(call.args.len() + new.len() - old.len()).ok()?;
        head.splice(at.checked_sub(4)?..at + old.len(), {
            let mut text = (new.len() as u32).to_le_bytes().to_vec();
            text.extend_from_slice(new.as_bytes());
            text
        });
        head[HEADER - 4..HEADER].copy_from_slice(&args.to_le_bytes());
    }
    head.extend_from_slice(body);
    Some(head)
}

/// `https://discord.com/api/v9/x?y#z` → `discord.com` and `/api/v9/x?y`; `None` for any other
/// host.
fn api_url(url: &str) -> Option<(String, &str)> {
    let rest = url.strip_prefix("https://")?;
    let rest = rest.split('#').next()?;
    let (authority, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let host = authority.strip_suffix(":443").unwrap_or(authority);
    let host = host.to_ascii_lowercase();
    is_api_host(&host).then_some((host, path))
}

/// Longer routes and queries are not remembered: Discord has none.
const MAX_REMEMBERED: usize = 8 * 1024;

fn encode(v: &Val) -> Option<Vec<u8>> {
    serde_json::to_vec(v).ok()
}

/// `None`: pass it.
pub fn on_invoke(bridge: &Bridge, guest: Option<i64>, frame: &[u8]) -> Option<Invoke> {
    let (names, engine) = (&bridge.names, &bridge.engine);
    // Drawing operations and all other calls end here.
    if wire::called(frame)? != (names.networking, names.request) {
        return None;
    }
    let call = Frame::parse(frame)?;
    let request = Request::read(names, call.args)?;
    let remember = |account, asked| {
        if let Some(guest) = guest {
            bridge.guests.request(guest, request.id, account, asked);
        }
    };
    if let Some(guest) = guest {
        bridge.later.given_up(guest, request.id);
    }
    if let Some(guest) = guest
        && bridge.asks.is_taken(guest, request.id)
    {
        let event = failed(names, request.id)?;
        return Some(Invoke::Answer { event });
    }
    let Some((host, url)) = api_url(request.url) else {
        // The token of another host is no account of ours.
        remember(None, None);
        return None;
    };
    if let Some(guest) = guest {
        let is_json = |kind: &str| kind.to_ascii_lowercase().starts_with("application/json");
        bridge.asks.observe(&Seen {
            guest,
            host: &host,
            path: url,
            headers: &request.headers,
            others: &request.others,
            frame,
            json: if call.body.is_empty() {
                Some(false)
            } else {
                request.content_type.is_some_and(is_json).then_some(true)
            },
        });
    }
    let (path, query) = split_query(url);
    let route = route_of(path);
    let tell = |what: &str| {
        let kind = if search::is_search(&route) {
            "a message search"
        } else if is_preload(request.method, &route) {
            "preloaded messages"
        } else {
            return;
        };
        let form = search::form(request.method, &route, query, call.body);
        bridge.forms.saw(format!("{kind}: {form}: {what}"));
    };
    let mut content = Content::read(engine, &request, &call, &route);
    if let Some(guest) = guest {
        let body = &mut content.body;
        if bridge.later.has_room(guest)
            && engine.request_waits(request.account, request.method, &route, query, body)
        {
            tell("held for a plugin");
            bridge.later.hold_request(guest, request.id, frame);
            return Some(Invoke::Held);
        }
    }
    let went = run(bridge, frame, &call, &request, &route, query, content);
    tell(match went.invoke {
        Invoke::Replace(_) => "changed by a plugin",
        Invoke::Answer { .. } => "answered by a plugin",
        _ => "goes as it is",
    });
    remember(went.account, went.asked);
    bridge.keep(guest, went.effects);
    if went.command && matches!(went.invoke, Invoke::Answer { .. }) {
        // It may have been `/phoecord toggle`.
        bridge.follow_config();
    }
    Some(went.invoke)
}

/// The body of a request as plugins see it.
struct Content {
    /// Neither JSON nor a form around it: plugins see none, and it is left alone.
    body: Option<Val>,
    /// Of a message with files plugins read and change `payload_json`.
    form: Option<Form>,
    /// A slash command may come as a form: plugins read it, and it is never edited.
    command: bool,
    /// Whether a changed `body` can take the place of the old one.
    readable: bool,
}

impl Content {
    fn read(engine: &Engine, request: &Request<'_>, call: &Frame<'_>, route: &str) -> Content {
        let mut body = None;
        let wanted = engine.wants_request(request.method, route);
        if !call.body.is_empty() && wanted {
            body = serde_json::from_slice(call.body).ok().map(Val::from_json);
        }
        let readable = body.is_some() || call.body.is_empty();
        let command = request.method == "POST" && route == "/interactions";
        let mut form = None;
        if !readable && let Some(content_type) = request.content_type {
            if command {
                body = multipart_payload_json(content_type, call.body);
            } else if wanted {
                form = Form::read(content_type, call.body);
                body = form.as_ref().map(|form| form.payload.clone());
            }
        }
        Content {
            body,
            form,
            command,
            readable,
        }
    }
}

/// What plugins made of a request.
pub struct Went {
    pub account: Option<u64>,
    /// Its answer is wanted.
    pub asked: Option<Asked>,
    pub effects: Effects,
    pub invoke: Invoke,
    /// It is a slash command.
    pub command: bool,
}

/// Runs the plugins on a request.
fn run(
    bridge: &Bridge,
    frame: &[u8],
    call: &Frame<'_>,
    request: &Request<'_>,
    route: &str,
    query: Option<&str>,
    content: Content,
) -> Went {
    let engine = &bridge.engine;
    let Content {
        mut body,
        form,
        command,
        readable,
    } = content;
    let (outcome, effects) =
        engine.on_request_as(request.account, request.method, route, query, &mut body);
    let wanted = matches!(outcome, RequestOutcome::Forward { .. })
        && route.len() + query.map_or(0, str::len) <= MAX_REMEMBERED
        && (engine.wants_response(request.method, route) || is_preload(request.method, route));
    let asked = wanted.then(|| Asked {
        account: request.account,
        method: request.method.to_string(),
        route: route.to_string(),
        query: query.map(str::to_string),
    });
    let invoke = match outcome {
        RequestOutcome::Forward { changed: true } if readable || form.is_some() => {
            let changed = || {
                let mut new = encode(&body?)?;
                if let Some(form) = form {
                    new = form.with(call.body, &new);
                }
                with_body(frame, call, request, &new)
            };
            changed().map(Invoke::Replace)
        }
        RequestOutcome::Forward { .. } => None,
        RequestOutcome::Reply { status, body } => {
            let body = body.as_ref().map_or(Some(Vec::new()), encode);
            let event = body.and_then(|body| answer(&bridge.names, request.id, status, &body));
            event.map(|event| Invoke::Answer { event })
        }
    };
    Went {
        account: request.account,
        asked,
        effects,
        invoke: invoke.unwrap_or(Invoke::Pass),
        command,
    }
}

/// Runs the plugins on a request that was held, on the thread that may wait.
pub fn run_held(bridge: &Bridge, frame: &[u8]) -> Option<Went> {
    let call = Frame::parse(frame)?;
    let request = Request::read(&bridge.names, call.args)?;
    let (_, url) = api_url(request.url)?;
    let (path, query) = split_query(url);
    let route = route_of(path);
    let content = Content::read(&bridge.engine, &request, &call, &route);
    Some(run(bridge, frame, &call, &request, &route, query, content))
}

/// Request `id` as one that failed: Rust may try again, with another number.
pub fn failed(names: &Names, id: u32) -> Option<Vec<u8>> {
    answer(names, id, 0, &[])
}

/// The event Java makes of an answer without the headers the request asked for: no `headers`,
/// `error` or other field, only these two.
fn answer(names: &Names, id: u32, status: u16, body: &[u8]) -> Option<Vec<u8>> {
    let args = wire::number_record(&[(names.id, id.into()), (names.status, status.into())]);
    Frame {
        kind: wire::EVENT,
        module: 0,
        method: names.http,
        call_id: 0,
        args: &args,
        body,
    }
    .encode()
}

/// An `@http` event, and `record` with all of its bytes. `None`: pass it.
pub fn on_answer(bridge: &Bridge, guest: i64, record: &[u8], frame: &Frame<'_>) -> Option<Edit> {
    let names = &bridge.names;
    let held = || Edit {
        held: true,
        ..Edit::default()
    };
    let (mut id, mut status) = (None, None);
    let read = Reader(frame.args).record(|field, value| {
        if field == names.id {
            id = Some(value.number_u32()?);
        } else if field == names.status {
            status = Some(value.number_u32()?);
        } else {
            value.skip()?;
        }
        Some(())
    });
    if bridge.later.follows(guest, id?, record) {
        return Some(held());
    }
    read?;
    let asked = bridge.guests.answered(guest, id?)?;
    // A request that failed has status 0.
    let status = u16::try_from(status?).ok()?;
    if !(200..300).contains(&status) {
        return None;
    }
    let tell = |known: bool, what: &str| {
        if is_preload(&asked.method, &asked.route) {
            let form = || {
                let form = search::list_form(frame.body);
                format!("preloaded messages, the answer: {form}: {what}")
            };
            bridge.forms.saw_once(&format!("{known} {what}"), form);
        }
    };
    if !bridge.engine.wants_response(&asked.method, &asked.route) {
        tell(true, "no plugin wants it");
        return None;
    }
    let mut body: Val = serde_json::from_slice(frame.body).ok()?;
    if bridge.later.has_room(guest)
        && Later::is_page(record)
        && bridge.engine.response_waits(
            asked.account,
            &asked.method,
            &asked.route,
            asked.query.as_deref(),
            status,
            &mut body,
        )
    {
        bridge.later.hold_page(guest, id?, record, asked, status);
        return Some(held());
    }
    let known = is_preloaded(&body);
    let (changed, effects) = run_answer(bridge, &asked, status, &mut body);
    let what = if changed {
        "changed by a plugin"
    } else {
        "goes as it is"
    };
    tell(known, what);
    bridge.lose_frames(effects.frames.len());
    let locals = effects.locals.into_iter();
    Some(Edit {
        body: changed.then(|| encode(&body)).flatten(),
        after: locals
            .filter_map(|local| bridge.event_for(guest, effects.account, local))
            .collect(),
        ..Edit::default()
    })
}

/// Runs the plugins on an answer; whether they changed it.
pub fn run_answer(bridge: &Bridge, asked: &Asked, status: u16, body: &mut Val) -> (bool, Effects) {
    bridge.engine.on_response_as(
        asked.account,
        &asked.method,
        &asked.route,
        asked.query.as_deref(),
        status,
        body,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::with_events;
    use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Verdict};
    use phoecord_plugin_runtime::Chain;
    use phoecord_transport::{Engine, config::Config, host::Shared};

    const NAMES: Names = Names {
        networking: 43,
        request: 168,
        http: 321,
        ws: 378,
        id: 417,
        method: 421,
        url: 422,
        headers: 423,
        status: 430,
        event: 443,
    };
    /// A field this crate does not read; `redirects` on 361205.
    const REDIRECTS: u16 = 425;

    /// Adds a field to the body of `/channels/…/messages`, and answers `/answer` with JSON.
    struct Rewrite(Manifest);

    impl Plugin for Rewrite {
        fn manifest(&self) -> &Manifest {
            &self.0
        }
        fn wants(&self, event: &EventKind) -> bool {
            matches!(event, EventKind::RestRequest { route, .. }
                if route.ends_with("/messages") || *route == "/answer")
        }
        fn on_event(&self, _: &mut dyn Host, event: Event<'_>) -> Verdict {
            match event {
                Event::RestRequest {
                    route: "/answer", ..
                } => Verdict::Reply {
                    status: 200,
                    body: Some(Val::from_json(serde_json::json!({"ok": true}))),
                },
                Event::RestRequest {
                    body: Some(body), ..
                } => {
                    *body = Val::from_json(serde_json::json!({"content": "changed"}));
                    Verdict::Changed
                }
                _ => Verdict::Pass,
            }
        }
    }

    fn bridge() -> Bridge {
        let dir = std::env::temp_dir().join(format!("phoecord-test-bridge-{}", std::process::id()));
        let chain = Chain::new(vec![
            Box::new(phoecord_plugins::no_track::NoTrack::new()),
            Box::new(Rewrite(Manifest::new("rewrite", "rewrite", "0", ""))),
        ]);
        let mut cfg = Config::default();
        cfg.set_enabled("no_track", true).unwrap();
        cfg.set_enabled("rewrite", true).unwrap();
        Bridge::new(NAMES, Engine::new(chain, Shared::new(dir), cfg))
    }

    fn string(s: &str) -> Vec<u8> {
        [&[6][..], &(s.len() as u32).to_le_bytes(), s.as_bytes()].concat()
    }

    fn list(items: &[Vec<u8>]) -> Vec<u8> {
        [
            &[7][..],
            &(items.len() as u32).to_le_bytes(),
            &items.concat(),
        ]
        .concat()
    }

    fn record(fields: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut out = vec![8];
        out.extend_from_slice(&(fields.len() as u32).to_le_bytes());
        for (field, value) in fields {
            out.extend_from_slice(&field.to_le_bytes());
            out.extend_from_slice(value);
        }
        out
    }

    fn arguments(method: &str, url: &str) -> Vec<u8> {
        record(&[
            (NAMES.id, vec![3, 9, 0, 0, 0]),
            (NAMES.method, string(method)),
            (NAMES.url, string(url)),
            (
                NAMES.headers,
                list(&[list(&[string("Content-Type"), string("application/json")])]),
            ),
            (REDIRECTS, vec![0]),
        ])
    }

    fn frame(module: u16, method: u16, args: &[u8], body: &[u8]) -> Vec<u8> {
        Frame {
            kind: wire::CALL,
            module,
            method,
            call_id: 77,
            args,
            body,
        }
        .encode()
        .unwrap()
    }

    fn request(method: &str, url: &str, body: &[u8]) -> Vec<u8> {
        frame(43, 168, &arguments(method, url), body)
    }

    const SCIENCE: &str = "https://discord.com/api/v9/science";
    const MESSAGES: &str = "https://discord.com/api/v9/channels/1/messages";

    #[test]
    fn no_track_answers_analytics_with_the_event_java_would_make() {
        let bridge = bridge();
        let mut expected = vec![3, 0, 0, 0, 65, 1, 0, 0, 0, 0, 0, 0, 19, 0, 0, 0];
        expected.extend([8, 2, 0, 0, 0]);
        expected.extend([161, 1, 3, 9, 0, 0, 0]);
        expected.extend([174, 1, 3, 204, 0, 0, 0]);
        // The body may be compressed: it is not JSON to us, and answered all the same.
        for body in [&br#"{"events":[]}"#[..], b"\x1f\x8b\x08", b""] {
            let answer = bridge.on_invoke(None, &request("POST", SCIENCE, body));
            let Invoke::Answer { event } = answer else {
                panic!("{answer:?}");
            };
            assert_eq!(event, expected);
            let batch = with_events(&[], std::slice::from_ref(&event)).unwrap();
            assert_eq!(
                batch[..16],
                [4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
            );
            assert_eq!(batch[16..20], (event.len() as u32).to_le_bytes());
            assert_eq!(batch[20..], event);
        }
        for url in [
            "https://DISCORD.com:443/api/v9/metrics/v2?a=b",
            "https://canary.discord.com/api/v10/track#x",
        ] {
            let answer = bridge.on_invoke(None, &request("POST", url, b""));
            assert!(matches!(answer, Invoke::Answer { .. }), "{url}");
        }
    }

    #[test]
    fn a_plugin_that_is_off_answers_nothing() {
        let bridge = bridge();
        let mut cfg = Config::default();
        cfg.set_enabled("no_track", false).unwrap();
        bridge.engine().apply(cfg);
        assert_eq!(
            bridge.on_invoke(None, &request("POST", SCIENCE, b"{}")),
            Invoke::Pass
        );
    }

    #[test]
    fn everything_else_passes() {
        let bridge = bridge();
        let args = arguments("POST", SCIENCE);
        for (what, frame) in [
            (
                "an API request",
                request("GET", "https://discord.com/api/v9/users/@me", b""),
            ),
            ("another method", request("GET", SCIENCE, b"")),
            (
                "another host",
                request("POST", "https://example.com/api/v9/science", b"{}"),
            ),
            (
                "a host that only starts like ours",
                request(
                    "POST",
                    "https://discord.com.example.com/api/v9/science",
                    b"{}",
                ),
            ),
            (
                "our host as a user name",
                request("POST", "https://discord.com:443@example.com/science", b"{}"),
            ),
            (
                "plain http",
                request("POST", "http://discord.com/api/v9/science", b"{}"),
            ),
            ("another module", frame(63, 168, &args, b"{}")),
            ("another call", frame(43, 169, &args, b"{}")),
            ("no arguments", frame(43, 168, &[], b"")),
            ("drawing operations", vec![0; 64]),
            ("nothing", Vec::new()),
        ] {
            assert_eq!(bridge.on_invoke(None, &frame), Invoke::Pass, "{what}");
        }
        let mut reply = request("POST", SCIENCE, b"{}");
        reply[0] = 2;
        assert_eq!(bridge.on_invoke(None, &reply), Invoke::Pass);
    }

    #[test]
    fn a_changed_body_leaves_every_other_byte() {
        let bridge = bridge();
        let mut original = request("POST", MESSAGES, br#"{"content":"a"}"#);
        // Bytes nobody has explained yet stay as well.
        original[1] = 5;
        original[6] = 6;
        let head = original.len() - br#"{"content":"a"}"#.len();
        let expected = [&original[..head], br#"{"content":"changed"}"#].concat();
        assert_eq!(bridge.on_invoke(None, &original), Invoke::Replace(expected));
        // An upload is not JSON: no plugin gets to change it.
        assert_eq!(
            bridge.on_invoke(None, &request("POST", MESSAGES, b"--boundary\r\n")),
            Invoke::Pass
        );
    }

    #[test]
    fn an_answer_of_a_plugin_carries_its_body() {
        let answer = bridge().on_invoke(
            None,
            &request("GET", "https://discord.com/api/v9/answer", b""),
        );
        let Invoke::Answer { event } = answer else {
            panic!("{answer:?}");
        };
        let event = Frame::parse(&event).unwrap();
        assert_eq!((event.kind, event.module, event.method), (3, 0, 321));
        assert_eq!(event.args, wire::number_record(&[(417, 9), (430, 200)]));
        assert_eq!(event.body, br#"{"ok":true}"#);
    }

    #[test]
    fn a_cut_or_damaged_frame_never_panics() {
        let bridge = bridge();
        let whole = request("POST", SCIENCE, b"");
        for cut in 0..whole.len() {
            assert_eq!(bridge.on_invoke(None, &whole[..cut]), Invoke::Pass, "{cut}");
        }
        for at in 0..whole.len() {
            for value in [0, 9, 0x7f, 0xff] {
                let mut damaged = whole.clone();
                damaged[at] = value;
                let _ = bridge.on_invoke(None, &damaged);
            }
        }
        // A value we do not know, in a field we do not read.
        let mut fields = arguments("POST", SCIENCE);
        *fields.last_mut().unwrap() = 9;
        assert_eq!(
            bridge.on_invoke(None, &frame(43, 168, &fields, b"")),
            Invoke::Pass
        );
    }

    #[test]
    fn the_id_may_be_any_unsigned_number_and_the_account_is_the_tokens() {
        let token = "MTIzNDU2Nzg5MDEyMzQ1Njc4.x.y";
        let args = record(&[
            (
                NAMES.headers,
                list(&[list(&[string("AUTHORIZATION"), string(token)])]),
            ),
            (NAMES.url, string(SCIENCE)),
            (NAMES.id, vec![4, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]),
            (NAMES.method, string("POST")),
        ]);
        let read = Request::read(&NAMES, &args).unwrap();
        assert_eq!(
            (read.id, read.account),
            (u32::MAX, Some(123456789012345678))
        );
        let Invoke::Answer { event } = bridge().on_invoke(None, &frame(43, 168, &args, b"")) else {
            panic!("not answered");
        };
        // As Java writes a number over 31 bits.
        assert_eq!(
            event[21..32],
            [161, 1, 4, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]
        );
        let not_a_pair = record(&[
            (NAMES.id, vec![3, 1, 0, 0, 0]),
            (NAMES.method, string("POST")),
            (NAMES.url, string(SCIENCE)),
            (NAMES.headers, list(&[list(&[string("a")])])),
        ]);
        assert!(Request::read(&NAMES, &not_a_pair).is_none());
    }
}
