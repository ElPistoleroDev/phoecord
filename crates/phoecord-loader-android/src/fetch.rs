//! `Host::fetch` (5.4.2): HTTPS to the sites plugins name, from a thread of ours, apart from
//! Discord's own connections. The rules (which hosts, methods and headers, how long) are
//! `phoecord_transport::net_rules`, checked in `phoecord_android_bridge::Asks`; this only sends.
//!
//! The client is the desktop's, `ureq` with `rustls`. The certificates it trusts are built in
//! (Mozilla's list), so nothing of Android's is asked, and one the user has installed does not
//! count. `ring` does the cryptography, which needs no more than a C compiler to build.

use std::sync::Arc;

use phoecord_android_bridge::{Call, Fetch, Fetched};
use phoecord_transport::net_rules::MAX_BODY;
use ureq::config::AutoHeaderValue;
use ureq::http::Request;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// `rustls` marks this provider deprecated because it has no post-quantum key exchange; the proxy
/// uses it as well (`phoecord-proxy/src/ca.rs`).
#[allow(deprecated)]
fn crypto() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

fn agent(only_https: bool) -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(Arc::new(crypto()))
        .build();
    ureq::Agent::config_builder()
        .https_only(only_https)
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .user_agent(AutoHeaderValue::None)
        .accept(AutoHeaderValue::None)
        .accept_encoding("identity")
        .tls_config(tls)
        .build()
        .into()
}

fn run(agent: &ureq::Agent, call: Call) -> Result<Fetched, String> {
    let mut request = Request::builder().method(call.method).uri(&call.url);
    for (name, value) in &call.headers {
        request = request.header(name, value);
    }
    let bad = |e: ureq::http::Error| format!("bad request: {e}");
    let timeout = Some(call.timeout);
    let sent = match call.body {
        Some(body) => {
            let request = agent.configure_request(request.body(body).map_err(bad)?);
            agent.run(request.timeout_global(timeout).build())
        }
        None => {
            let request = agent.configure_request(request.body(()).map_err(bad)?);
            agent.run(request.timeout_global(timeout).build())
        }
    };
    let mut answer = sent.map_err(describe)?;
    let body = answer.body_mut().with_config().limit(MAX_BODY as u64);
    let body = body.read_to_vec().map_err(describe)?;
    let headers = answer.headers().iter();
    let headers = headers.filter_map(|(n, v)| Some((n.to_string(), v.to_str().ok()?.to_string())));
    Ok(Fetched {
        status: answer.status().as_u16(),
        headers: headers.collect(),
        body,
    })
}

/// An error for the plugin, without anything of the request's.
fn describe(e: ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(_) => "the request timed out".into(),
        ureq::Error::BodyExceedsLimit(_) => {
            format!("the response is larger than {MAX_BODY} bytes")
        }
        other => format!("the request failed: {other}"),
    }
}

/// The way to other sites, for [`Asks::with_fetch`](phoecord_android_bridge::Asks::with_fetch).
/// The client is made at the first call: most users never need it.
pub fn fetch() -> Fetch {
    let agent = std::sync::OnceLock::new();
    Box::new(move |call| run(agent.get_or_init(|| self::agent(true)), call))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    /// Answers one request with `answer`; gives what it was asked.
    fn server(answer: Vec<u8>) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/a?b=c", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = Vec::new();
            let mut byte = [0];
            while !asked.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                asked.push(byte[0]);
            }
            let _ = stream.write_all(&answer);
            String::from_utf8(asked).unwrap().to_ascii_lowercase()
        });
        (url, served)
    }

    fn call(url: String, timeout: Duration) -> Call {
        Call {
            method: "GET",
            url,
            headers: vec![("user-agent".into(), "PhoeCord/1".into())],
            body: None,
            timeout,
        }
    }

    const LONG: Duration = Duration::from_secs(15);

    #[test]
    fn it_sends_what_it_is_given_and_follows_no_redirect() {
        let to = "HTTP/1.1 302 Found\r\nLocation: https://a.com/\r\nSet-Cookie: a=b\r\n\
                  Content-Length: 2\r\n\r\nhi";
        let (url, served) = server(to.into());
        let got = run(&agent(false), call(url, LONG)).unwrap();
        assert_eq!((got.status, &*got.body), (302, &b"hi"[..]));
        assert!(
            got.headers
                .contains(&("location".into(), "https://a.com/".into()))
        );
        let asked = served.join().unwrap();
        assert!(asked.starts_with("get /a?b=c http/1.1\r\n"), "{asked}");
        let names: Vec<&str> = asked
            .lines()
            .skip(1)
            .filter_map(|l| l.split_once(':'))
            .map(|(n, _)| n)
            .collect();
        let known = ["host", "user-agent", "accept-encoding"];
        assert!(names.iter().all(|n| known.contains(n)), "{asked}");
        assert!(asked.contains("user-agent: phoecord/1"));
    }

    #[test]
    fn too_much_or_too_slow_is_an_error() {
        let size = MAX_BODY + 1;
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\n\r\n");
        let (url, _served) = server([head.into_bytes(), vec![b'x'; size]].concat());
        let error = run(&agent(false), call(url, LONG)).err().unwrap();
        assert!(error.contains("larger than"), "{error}");

        // It takes the connection and says nothing.
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", silent.local_addr().unwrap());
        let started = Instant::now();
        let error = run(&agent(false), call(url, Duration::from_millis(200)));
        assert_eq!(error.err().unwrap(), "the request timed out");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn plain_http_is_refused() {
        let error = fetch()(call("http://127.0.0.1:9/".into(), LONG));
        assert!(error.is_err());
    }

    /// With the real network, by hand: the built-in certificates and `ring` against DeArrow.
    #[test]
    #[ignore = "asks sponsor.ajay.app"]
    fn dearrow_answers() {
        let url = "https://sponsor.ajay.app/api/branding?videoID=dQw4w9WgXcQ";
        let got = fetch()(call(url.into(), LONG)).unwrap();
        assert!(got.status == 200 || got.status == 404, "{}", got.status);
    }
}
