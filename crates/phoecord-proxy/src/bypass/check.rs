//! Whether Discord answers on this network, part by part, with real data. Russian filters let a
//! connection begin and freeze it after some 16 KB; Turkish ones reset it at the server's name or
//! send it to a block page through DNS. So a check reads more than [`ENOUGH`] over a connection
//! with a checked certificate, and a failure is told apart: DNS lies, the connection is cut,
//! there is no internet, Discord is down.

use super::conn::{Out, connect_stamped};
use super::dns::{Doh, is_lie};
use super::ladder::Found;
use super::shape::Recipe;
use crate::egress::{connect_any, first_of};
use anyhow::{Context, Result, bail};
use futures_util::future::join_all;
use phoecord_bypass::Part;
use rustls::pki_types::ServerName;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// More than the 16 to 20 KB after which filters freeze a connection.
const ENOUGH: usize = 32 * 1024;
const PARTS: [Part; 3] = [Part::Login, Part::Chat, Part::Media];

const STATUS_PAGE: &str = "discordstatus.com";
/// Big companies' own "is there internet" addresses: Windows and Android ask them anyway.
const NEUTRAL: [(&str, u16, &str, &str); 2] = [
    (
        "www.msftconnecttest.com",
        80,
        "/connecttest.txt",
        "Microsoft Connect Test",
    ),
    ("www.gstatic.com", 443, "/generate_204", " 204 "),
];

/// How long a check waits.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// For a connection with its TLS handshake.
    pub open: Duration,
    /// Without a single new byte.
    pub silence: Duration,
    /// For one connection's check as a whole.
    pub whole: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            open: Duration::from_secs(4),
            silence: Duration::from_secs(4),
            whole: Duration::from_secs(9),
        }
    }
}

#[cfg(test)]
type Names = Box<dyn Fn(&str) -> Vec<SocketAddr> + Send + Sync>;

/// Where hosts are, for tests: what the system's DNS says and what is true.
#[cfg(test)]
pub(super) struct Fake {
    pub system: Names,
    pub real: Names,
    /// Every test server is on loopback, which Discord never is.
    pub lies: bool,
}

/// Opens the checks' connections.
pub struct Net {
    pub tls: Arc<rustls::ClientConfig>,
    pub doh: Arc<Doh>,
    pub limits: Limits,
    #[cfg(test)]
    pub(super) fake: Option<Fake>,
}

/// How the checks (and Discord's own connections) go out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct How {
    pub recipe: Option<&'static Recipe>,
    /// Discord's names over DNS-over-HTTPS.
    pub doh: bool,
    /// Flow runs, and some of its strategies need TCP timestamps.
    pub stamps: bool,
}

impl How {
    async fn dial(self, addresses: Vec<SocketAddr>, what: &str) -> Result<Out> {
        let tcp = match self.stamps {
            true => first_of(addresses, what, connect_stamped).await?,
            false => connect_any(addresses, what).await?,
        };
        let out = Out::from(tcp);
        Ok(match self.recipe {
            Some(recipe) => out.shaped(recipe),
            None => out,
        })
    }
}

/// Why a check failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    /// The name has no address.
    NoAddress,
    /// Somebody else answered.
    Certificate,
    /// Refused, reset, frozen.
    Cut,
}

/// How far a connection got before it failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Name,
    Connect,
    Hello,
    /// With this many bytes read.
    Data(usize),
}

/// How it ended there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Refused,
    Reset,
    Closed,
    Unreachable,
    Silence,
    Other,
}

impl End {
    fn of(e: &std::io::Error) -> End {
        use std::io::ErrorKind as K;
        match e.kind() {
            K::ConnectionRefused => End::Refused,
            K::ConnectionReset | K::ConnectionAborted | K::BrokenPipe => End::Reset,
            K::UnexpectedEof => End::Closed,
            K::HostUnreachable | K::NetworkUnreachable => End::Unreachable,
            K::TimedOut => End::Silence,
            _ => End::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fail {
    why: Why,
    at: Stage,
    end: End,
}

impl Fail {
    fn cut(at: Stage, end: End) -> Fail {
        let why = Why::Cut;
        Fail { why, at, end }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum One {
    Works,
    /// Discord's own server answered that it is not well.
    Down,
    Fails(Fail),
}

/// The words of the report ([`super::report`]): which stage tells one kind of filter from another.
impl std::fmt::Display for One {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let fail = match self {
            One::Works => return f.write_str("works"),
            One::Down => return f.write_str("answers with a server error"),
            One::Fails(fail) => fail,
        };
        match (fail.why, fail.at) {
            (Why::NoAddress, _) => return f.write_str("has no address"),
            (Why::Certificate, _) => return f.write_str("is answered by somebody else"),
            (Why::Cut, Stage::Name) => f.write_str("fails at DNS")?,
            (Why::Cut, Stage::Connect) => f.write_str("fails at connecting")?,
            (Why::Cut, Stage::Hello) => f.write_str("fails at the TLS hello")?,
            (Why::Cut, Stage::Data(n)) => write!(f, "fails after {} KB", n / 1024)?,
        }
        f.write_str(match fail.end {
            End::Refused => " (refused)",
            End::Reset => " (reset)",
            End::Closed => " (closed)",
            End::Unreachable => " (unreachable)",
            End::Silence => " (silence)",
            End::Other => " (error)",
        })
    }
}

impl Net {
    pub fn new(tls: Arc<rustls::ClientConfig>, doh: Arc<Doh>) -> Net {
        Net {
            tls,
            doh,
            limits: Limits::default(),
            #[cfg(test)]
            fake: None,
        }
    }

    async fn system(&self, host: &str, port: u16) -> Vec<SocketAddr> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return (fake.system)(host);
        }
        match tokio::net::lookup_host((host, port)).await {
            Ok(found) => found.collect(),
            Err(_) => Vec::new(),
        }
    }

    async fn real(&self, host: &str, port: u16) -> Vec<SocketAddr> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return (fake.real)(host);
        }
        let found = self.doh.resolve(host).await.unwrap_or_default();
        found
            .into_iter()
            .map(|ip| SocketAddr::new(ip, port))
            .collect()
    }

    async fn addresses(&self, host: &str, port: u16, how: How) -> Vec<SocketAddr> {
        let mut addresses = Vec::new();
        if how.doh {
            addresses = self.real(host, port).await;
        }
        if addresses.is_empty() {
            addresses = self.system(host, port).await;
        }
        addresses
    }

    /// `at` is told how far it got, for a caller that stops waiting.
    async fn open(&self, host: &str, port: u16, how: How, at: &Mutex<Stage>) -> Result<Out, Fail> {
        let reach = |stage| *at.lock().unwrap_or_else(|e| e.into_inner()) = stage;
        let addresses = self.addresses(host, port, how).await;
        if addresses.is_empty() {
            return Err(Fail {
                why: Why::NoAddress,
                at: Stage::Name,
                end: End::Other,
            });
        }
        reach(Stage::Connect);
        let out = how.dial(addresses, host).await.map_err(|e| {
            let end = e.downcast_ref().map_or(End::Other, End::of);
            Fail::cut(Stage::Connect, end)
        })?;
        reach(Stage::Hello);
        out.set_nodelay(true).ok();
        Ok(out)
    }

    async fn open_tls(
        &self,
        host: &str,
        how: How,
    ) -> Result<tokio_rustls::client::TlsStream<Out>, Fail> {
        let at = Mutex::new(Stage::Name);
        let opening = async {
            let out = self.open(host, 443, how, &at).await?;
            let name = ServerName::try_from(host.to_string())
                .map_err(|_| Fail::cut(Stage::Hello, End::Other))?;
            tokio_rustls::TlsConnector::from(self.tls.clone())
                .connect(name, out)
                .await
                .map_err(|e| why(&e))
        };
        let opened = tokio::time::timeout(self.limits.open, opening).await;
        opened.unwrap_or_else(|_| {
            let at = *at.lock().unwrap_or_else(|e| e.into_inner());
            Err(Fail::cut(at, End::Silence))
        })
    }

    /// Sends `requests` and reads until `done` says so, or the server ends the connection
    /// properly. The status of the first answer and everything read; else how many bytes came
    /// and how it ended.
    async fn exchange(
        &self,
        io: &mut (impl AsyncRead + AsyncWrite + Unpin),
        requests: &str,
        done: impl Fn(&[u8]) -> bool,
    ) -> Result<(u16, Vec<u8>), (usize, End)> {
        let mut got = Vec::with_capacity(ENOUGH);
        let talk = async {
            let end = |e: std::io::Error| End::of(&e);
            io.write_all(requests.as_bytes()).await.map_err(end)?;
            io.flush().await.map_err(end)?;
            let mut buf = vec![0; 16 * 1024];
            while !done(&got) {
                let read = tokio::time::timeout(self.limits.silence, io.read(&mut buf));
                match read.await.map_err(|_| End::Silence)?.map_err(end)? {
                    // Without TLS's own end this is an error already.
                    0 => break,
                    n => got.extend_from_slice(&buf[..n]),
                }
            }
            Ok(())
        };
        let talked = tokio::time::timeout(self.limits.whole, talk).await;
        if let Err(end) = talked.unwrap_or(Err(End::Silence)) {
            return Err((got.len(), end));
        }
        let status = got
            .strip_prefix(b"HTTP/1.1 ")
            .and_then(|s| std::str::from_utf8(s.get(..3)?).ok()?.parse().ok());
        match status {
            Some(status) => Ok((status, got)),
            None => Err((got.len(), End::Other)),
        }
    }

    /// Reads [`ENOUGH`] from `host` by asking for `path` `times` times on one connection.
    async fn bulk(&self, host: &str, path: &str, times: usize, how: How) -> One {
        let mut tls = match self.open_tls(host, how).await {
            Ok(tls) => tls,
            Err(why) => return One::Fails(why),
        };
        let mut requests = get(host, path, "").repeat(times - 1);
        requests.push_str(&get(host, path, "Connection: close\r\n"));
        verdict(
            self.exchange(&mut tls, &requests, |got| got.len() >= ENOUGH)
                .await,
        )
    }

    /// Opens the gateway's websocket and waits for its first event.
    async fn hello(&self, host: &str, how: How) -> One {
        let mut tls = match self.open_tls(host, how).await {
            Ok(tls) => tls,
            Err(why) => return One::Fails(why),
        };
        let upgrade = get(
            host,
            "/?v=10&encoding=json",
            "Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Key: cGhvZWNvcmQtYnlwYXNzIQ==\r\n",
        );
        let heartbeat = b"heartbeat_interval";
        let greeted = |got: &[u8]| {
            // Any other answer than "switching protocols" is an answer too.
            (got.len() > 12 && !got.starts_with(b"HTTP/1.1 101"))
                || got.windows(heartbeat.len()).any(|w| w == heartbeat)
        };
        verdict(self.exchange(&mut tls, &upgrade, greeted).await)
    }

    async fn part(&self, part: Part, how: How) -> One {
        match part {
            // The page is some 67 KB.
            Part::Login => self.bulk(host(part), "/login", 1, how).await,
            Part::Chat => {
                // The first event is small, so the same host's bigger traffic is tried beside it.
                let (bulk, hello) = tokio::join!(
                    self.bulk(host(part), "/cdn-cgi/trace", 48, how),
                    self.hello(host(part), how)
                );
                match (bulk, hello) {
                    (One::Fails(why), _) | (_, One::Fails(why)) => One::Fails(why),
                    (One::Down, _) | (_, One::Down) => One::Down,
                    _ => One::Works,
                }
            }
            // 3 KB each.
            _ => self.bulk(host(part), "/embed/avatars/0.png", 14, how).await,
        }
    }

    #[cfg(test)]
    pub async fn check(&self, how: How) -> Found {
        self.look(how).await.0
    }

    /// Checks every part of Discord. Also says in words what each did, for the report.
    pub async fn look(&self, how: How) -> (Found, String) {
        let seen = join_all(PARTS.map(|part| self.part(part, how))).await;
        let mut said = PARTS
            .iter()
            .zip(&seen)
            .map(|(part, one)| format!("{} {one}", part_name(*part)))
            .collect::<Vec<_>>()
            .join(", ");
        if seen.iter().all(|one| *one == One::Works) {
            let found = Found::Parts {
                works: PARTS.into_iter().map(|p| (p, true)).collect(),
                dns_lies: false,
            };
            return (found, said);
        }
        // Discord's own servers answered: whatever is wrong, a filter it is not.
        if seen.iter().all(|one| *one == One::Down) {
            return (Found::Offline, said);
        }
        let failed: Vec<_> = PARTS
            .into_iter()
            .zip(&seen)
            .filter_map(|(part, one)| match one {
                One::Fails(fail) => Some((part, fail.why)),
                _ => None,
            })
            .collect();
        if failed.len() == PARTS.len() {
            if !self.internet().await {
                said += "; nothing else answers either: no internet";
                return (Found::Offline, said);
            }
            if self.discord_is_down().await {
                said += "; Discord's status page says it is down";
                return (Found::Offline, said);
            }
            said += "; the internet works";
        }
        let mut lies = false;
        if !how.doh {
            let asked = failed
                .iter()
                .map(|(part, why)| self.dns_lies(host(*part), *why));
            let asked = join_all(asked).await;
            lies = asked.iter().any(|(lies, _)| *lies);
            said += match lies {
                true => "; the system's DNS lies",
                false => "; the system's DNS is right",
            };
            if asked.iter().any(|(_, answered)| !answered) {
                said += ", DNS-over-HTTPS does not answer";
            }
        }
        let found = Found::Parts {
            works: PARTS
                .into_iter()
                .map(|p| (p, failed.iter().all(|(f, _)| *f != p)))
                .collect(),
            dns_lies: lies,
        };
        (found, said)
    }

    /// Whether the system's DNS is why `host` failed, and whether DNS-over-HTTPS answered.
    async fn dns_lies(&self, host: &str, why: Why) -> (bool, bool) {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return (fake.lies, true);
        }
        let (system, real) = tokio::join!(self.system(host, 443), async {
            tokio::time::timeout(self.limits.whole, self.real(host, 443))
                .await
                .unwrap_or_default()
        });
        let ips = |a: &[SocketAddr]| a.iter().map(SocketAddr::ip).collect::<Vec<_>>();
        let (system, real) = (ips(&system), ips(&real));
        // An IPv6 answer is not compared; somebody else's certificate behind it says enough.
        let foreign = why == Why::Certificate && system.iter().any(IpAddr::is_ipv6);
        let answered = !real.is_empty();
        (is_lie(&system, &real) || (foreign && answered), answered)
    }

    /// Whether anything outside Discord answers, and it is not a hotspot's sign-in page.
    async fn internet(&self) -> bool {
        let one = |(host, port, path, wanted): (&'static str, u16, &'static str, &'static str)| async move {
            let asked = async {
                let request = get(host, path, "Connection: close\r\n");
                let has = |got: &[u8]| String::from_utf8_lossy(got).contains(wanted);
                let got = if port == 443 {
                    let mut io = self.open_tls(host, How::default()).await.ok()?;
                    self.exchange(&mut io, &request, has).await
                } else {
                    let mut io = self
                        .open(host, port, How::default(), &Mutex::new(Stage::Name))
                        .await
                        .ok()?;
                    self.exchange(&mut io, &request, has).await
                };
                got.ok().map(|(_, got)| has(&got))
            };
            tokio::time::timeout(self.limits.whole, asked).await == Ok(Some(true))
        };
        join_all(NEUTRAL.map(one)).await.contains(&true)
    }

    /// What Discord's status page (another company's servers) says; `false` when it is silent.
    async fn discord_is_down(&self) -> bool {
        let Ok(mut io) = self.open_tls(STATUS_PAGE, How::default()).await else {
            return false;
        };
        let request = get(STATUS_PAGE, "/api/v2/status.json", "Connection: close\r\n");
        match self.exchange(&mut io, &request, |_| false).await {
            Ok((200, got)) => String::from_utf8_lossy(&got).contains(r#""indicator":"critical""#),
            _ => false,
        }
    }
}

/// A part's name in the report, as in the status.
pub(super) fn part_name(part: Part) -> &'static str {
    match part {
        Part::Login => "login",
        Part::Chat => "chat",
        Part::Media => "media",
        Part::Voice => "voice",
    }
}

fn host(part: Part) -> &'static str {
    match part {
        Part::Login => "discord.com",
        Part::Chat => "gateway.discord.gg",
        Part::Media | Part::Voice => "cdn.discordapp.com",
    }
}

fn get(host: &str, path: &str, more: &str) -> String {
    format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Mozilla/5.0\r\nAccept: */*\r\n{more}\r\n"
    )
}

fn verdict(answer: Result<(u16, Vec<u8>), (usize, End)>) -> One {
    match answer {
        Ok((500..=599, _)) => One::Down,
        Ok(_) => One::Works,
        Err((read, end)) => One::Fails(Fail::cut(Stage::Data(read), end)),
    }
}

/// A certificate that is not the host's, or a connection cut in the handshake.
fn why(e: &std::io::Error) -> Fail {
    let why = match e.get_ref().and_then(|e| e.downcast_ref::<rustls::Error>()) {
        Some(rustls::Error::InvalidCertificate(_)) => Why::Certificate,
        _ => Why::Cut,
    };
    Fail {
        why,
        at: Stage::Hello,
        end: End::of(e),
    }
}

/// [`crate::egress::connect`] for one of Discord's hosts, while the bypass is on.
pub(super) async fn connect(doh: &Doh, host: &str, port: u16, how: How) -> Result<Out> {
    let mut addresses: Vec<SocketAddr> = Vec::new();
    if how.doh {
        match doh.resolve(host).await {
            Ok(found) => addresses.extend(found.iter().map(|ip| SocketAddr::new(*ip, port))),
            Err(e) => tracing::debug!("bypass: {host} over DNS-over-HTTPS: {e:#}"),
        }
    }
    if addresses.is_empty() {
        addresses = tokio::net::lookup_host((host, port))
            .await
            .with_context(|| format!("resolving {host}"))?
            .collect();
    }
    if addresses.is_empty() {
        bail!("{host} has no addresses");
    }
    how.dial(addresses, &format!("{host}:{port}")).await
}
