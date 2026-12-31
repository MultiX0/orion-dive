//! Connections to the providers: a WebSocket with a task of its own, and a small GET.

use std::{io, net::{IpAddr, SocketAddr}, sync::{Arc, OnceLock, atomic::{AtomicBool, Ordering}}, time::Duration};

use futures_util::{SinkExt, StreamExt, future::BoxFuture};
use rustls::{ClientConfig, pki_types::ServerName};
use tokio::{io::{AsyncRead, AsyncWrite}, net::TcpStream, sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel}, task::JoinSet, time::{Instant, MissedTickBehavior, interval_at, sleep, timeout}};
use tokio_tungstenite::{WebSocketStream, client_async, tungstenite::{self, Message, client::IntoClientRequest, http::{HeaderMap, HeaderName, HeaderValue, Uri}}};

use crate::Trouble;

/// For the whole way to an open connection.
const OPEN: Duration = Duration::from_secs(10);
/// The other side is asked for a sign of life this often, and given up when none has come for both together.
const QUIET: Duration = Duration::from_secs(8);
const DEAD: Duration = Duration::from_secs(6);

/// Why something does not work, in the words of the contract.
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub what: Trouble,
    pub detail: String,
    /// The provider's wish when to try again.
    pub wait: Option<Duration>,
}

impl Fault {
    pub fn new(what: Trouble, detail: impl Into<String>) -> Self { Self { what, detail: detail.into(), wait: None } }

    /// Trying again without the user changing something is pointless.
    pub fn lasting(&self) -> bool { matches!(self.what, Trouble::NoKey | Trouble::KeyRefused | Trouble::NoCredit) }
}

/// Completes a request for which the provider has to be asked something first.
type Before = fn(String, Request) -> BoxFuture<'static, Result<Request, Fault>>;

/// An address below the provider's base, and what goes with it.
#[derive(Clone, Debug)]
pub struct Request {
    pub path: String,
    pub headers: Vec<(&'static str, String)>,
    pub before: Option<Before>,
}

impl Request { pub fn new(path: impl Into<String>, headers: Vec<(&'static str, String)>) -> Self { Self { path: path.into(), headers, before: None } } }

pub enum Incoming {
    Open,
    Message(Message),
    Closed(u16, String),
    Failed(Fault),
}

/// A WebSocket. Messages can be given to it before it is open, they are sent then. Dropping it closes it.
pub struct Wire {
    out: UnboundedSender<Message>,
    incoming: UnboundedReceiver<Incoming>,
}

impl Wire {
    pub fn open(base: &str, request: Request) -> Self {
        let (out, from_us) = unbounded_channel();
        let (to_us, incoming) = unbounded_channel();
        tokio::spawn(run(base.to_owned(), request, from_us, to_us));
        Self { out, incoming }
    }

    pub fn send(&self, message: Message) { let _ = self.out.send(message); }

    /// Cancel safe.
    pub async fn next(&mut self) -> Incoming { self.incoming.recv().await.unwrap_or(Incoming::Closed(1006, String::new())) }
}

async fn run(base: String, request: Request, mut out: UnboundedReceiver<Message>, into: UnboundedSender<Incoming>) {
    let open = async {
        let request = match request.before { Some(before) => before(base.clone(), request).await?, None => request };
        connect(&base, &request).await
    };
    let socket = match timeout(OPEN, open).await {
        Ok(Ok(socket)) => socket,
        Ok(Err(fault)) => { let _ = into.send(Incoming::Failed(fault)); return; }
        Err(_) => { let _ = into.send(Incoming::Failed(Fault::new(Trouble::Network, "no connection in time"))); return; }
    };
    if into.send(Incoming::Open).is_err() { return; }
    let (mut sink, mut stream) = socket.split();
    let alive = AtomicBool::new(true);
    let write = async {
        // Also while there is a lot to send: a provider has nothing to say about a noise or a held button.
        let mut ask = interval_at(Instant::now() + QUIET, QUIET);
        ask.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            let message = tokio::select! { message = out.recv() => message, _ = ask.tick() => Some(Message::Ping(Default::default())) };
            match message {
                Some(message) => if sink.send(message).await.is_err() { return std::future::pending().await; },
                None => { let _ = timeout(Duration::from_secs(1), sink.close()).await; return None; }
            }
        }
    };
    let read = async {
        loop {
            let last = match stream.next().await {
                Some(Ok(Message::Close(frame))) => frame.map_or(Incoming::Closed(1005, String::new()), |f| Incoming::Closed(f.code.into(), f.reason.to_string())),
                Some(Ok(message)) => {
                    alive.store(true, Ordering::Relaxed);
                    if !matches!(message, Message::Ping(_) | Message::Pong(_)) && into.send(Incoming::Message(message)).is_err() { return None; }
                    continue;
                }
                Some(Err(e)) => Incoming::Failed(Fault::new(Trouble::Network, e.to_string())),
                None => Incoming::Closed(1006, String::new()),
            };
            return Some(last);
        }
    };
    // A network that went away does not say so.
    let watch = async {
        while alive.swap(false, Ordering::Relaxed) { sleep(QUIET + DEAD).await; }
        Some(Incoming::Failed(Fault::new(Trouble::Network, "the provider does not answer any more")))
    };
    let last = tokio::select! { last = write => last, last = read => last, last = watch => last };
    if let Some(last) = last { let _ = into.send(last); }
}

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

async fn connect(base: &str, request: &Request) -> Result<WebSocketStream<Box<dyn Stream>>, Fault> {
    let address = address(base, &request.path)?;
    let bad = |e: &dyn std::fmt::Display| Fault::new(Trouble::Other, format!("{base} is not a usable address: {e}"));
    let uri: Uri = address.replacen("http", "ws", 1).parse().map_err(|e| bad(&e))?;
    let secure = uri.scheme_str() != Some("ws");
    let host = uri.host().unwrap_or_default().trim_matches(['[', ']']).to_owned();
    let port = uri.port_u16().unwrap_or(if secure { 443 } else { 80 });
    let mut hello = uri.into_client_request().map_err(|e| bad(&e))?;
    hello.headers_mut().extend(headers(request)?);
    let tcp = reach(&host, port).await.map_err(|e| Fault::new(Trouble::Network, format!("{host} cannot be reached: {e}")))?;
    let _ = tcp.set_nodelay(true);
    let stream: Box<dyn Stream> = if secure {
        let name = ServerName::try_from(host.clone()).map_err(|e| bad(&e))?;
        Box::new(tokio_rustls::TlsConnector::from(tls()?).connect(name, tcp).await.map_err(|e| Fault::new(Trouble::Network, format!("no secure connection to {host}: {e}")))?)
    } else { Box::new(tcp) };
    client_async(hello, stream).await.map(|(socket, _)| socket).map_err(|e| match e {
        tungstenite::Error::Http(answer) => {
            let wait = answer.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse().ok()).map(Duration::from_secs);
            refused(answer.status().as_u16(), &String::from_utf8_lossy(answer.body().as_deref().unwrap_or_default()), wait)
        }
        e => Fault::new(Trouble::Network, e.to_string()),
    })
}

/// The first address that answers. A second one starts a quarter of a second later, so that a broken IPv6 costs no more than that.
async fn reach(host: &str, port: u16) -> io::Result<TcpStream> {
    let found: Vec<SocketAddr> = tokio::net::lookup_host((host, port)).await?.collect();
    let (first, second): (Vec<SocketAddr>, Vec<SocketAddr>) = found.iter().copied().partition(|a| a.is_ipv6() == found[0].is_ipv6());
    let mut tries = JoinSet::new();
    for i in 0..first.len().max(second.len()) {
        for address in [first.get(i), second.get(i)].into_iter().flatten().copied() {
            let start = Duration::from_millis(250) * tries.len() as u32;
            tries.spawn(async move { sleep(start).await; TcpStream::connect(address).await });
        }
    }
    let mut last = io::Error::from(io::ErrorKind::NotFound);
    while let Some(done) = tries.join_next().await {
        match done { Ok(Ok(stream)) => return Ok(stream), Ok(Err(e)) => last = e, Err(_) => {} }
    }
    Err(last)
}

/// The program uses rustls with aws-lc-rs everywhere. It is named here, so that no other part has to install it first.
fn tls() -> Result<Arc<ClientConfig>, Fault> {
    static SHARED: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    if let Some(config) = SHARED.get() { return Ok(config.clone()); }
    let config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider())).with_safe_default_protocol_versions();
    #[cfg(not(target_os = "android"))]
    let config = config.and_then(rustls_platform_verifier::BuilderVerifierExt::with_platform_verifier);
    // Android checks certificates in Java only. The list of Mozilla comes with the program there.
    #[cfg(target_os = "android")]
    let config = config.map(|c| c.with_root_certificates(rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() }));
    let config = config.map_err(|e| Fault::new(Trouble::Other, format!("no secure connections possible: {e}")))?.with_no_client_auth();
    Ok(SHARED.get_or_init(|| Arc::new(config)).clone())
}

/// The answer as JSON.
pub async fn get(base: &str, request: &Request) -> Result<serde_json::Value, Fault> {
    let lost = |e: reqwest::Error| Fault::new(Trouble::Network, e.without_url().to_string());
    let client = reqwest::Client::builder().tls_backend_preconfigured(ClientConfig::clone(&*tls()?)).redirect(reqwest::redirect::Policy::none()).timeout(OPEN).build().map_err(lost)?;
    let answer = client.get(address(base, &request.path)?).headers(headers(request)?).send().await.map_err(lost)?;
    let (status, body) = (answer.status(), answer.bytes().await.map_err(lost)?);
    if !status.is_success() { return Err(refused(status.as_u16(), &String::from_utf8_lossy(&body), None)); }
    serde_json::from_slice(&body).map_err(|e| Fault::new(Trouble::Other, format!("an answer that makes no sense: {e}")))
}

fn address(base: &str, path: &str) -> Result<String, Fault> {
    let base = base.trim_end_matches('/');
    let base = base.strip_prefix("ws").map_or_else(|| base.to_owned(), |rest| format!("http{rest}"));
    let address = format!("{base}{path}");
    // Everybody on the way could read the key.
    let open = address.parse::<Uri>().is_ok_and(|u| u.scheme_str() == Some("http") && !u.host().is_some_and(here));
    if open { Err(Fault::new(Trouble::Other, format!("{base} is another computer and needs TLS"))) } else { Ok(address) }
}

/// This computer.
fn here(host: &str) -> bool { host.eq_ignore_ascii_case("localhost") || host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok_and(|a| a.is_loopback()) }

fn headers(request: &Request) -> Result<HeaderMap, Fault> {
    request.headers.iter().map(|(name, value)| {
        // A key with a line break or the like in it.
        let mut value = HeaderValue::from_str(value.trim()).map_err(|_| Fault::new(Trouble::KeyRefused, "the key has characters that no key has"))?;
        value.set_sensitive(true);
        Ok((HeaderName::from_static(name), value))
    }).collect()
}

/// A refusal in the words of the contract. The providers do not agree on the number for an empty account.
pub fn refused(status: u16, body: &str, wait: Option<Duration>) -> Fault {
    let empty = ["insufficient_quota", "quota_exceeded", "insufficient_credit", "insufficient credit", "insufficient balance", "INSUFFICIENT_CREDITS"].iter().any(|w| body.contains(w));
    let what = match status {
        _ if empty => Trouble::NoCredit,
        401 | 403 => Trouble::KeyRefused,
        402 => Trouble::NoCredit,
        408 | 429 | 500..=599 => Trouble::Busy,
        _ => Trouble::Other,
    };
    let body: String = body.chars().filter(|c| !c.is_control()).take(200).collect();
    Fault { what, detail: format!("{status} {body}").trim().to_owned(), wait }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_address_that_does_not_answer_is_trouble_with_the_network() {
        let mut wire = Wire::open("http://127.0.0.1:9", Request::new("/x", vec![]));
        assert!(matches!(wire.next().await, Incoming::Failed(Fault { what: Trouble::Network, .. })));
        assert_eq!(get("http://127.0.0.1:9", &Request::new("/x", vec![])).await.unwrap_err().what, Trouble::Network);
        let mut wire = Wire::open("not an address", Request::new("/x", vec![]));
        assert!(matches!(wire.next().await, Incoming::Failed(Fault { what: Trouble::Other, .. })));
    }

    #[tokio::test]
    async fn a_provider_that_only_listens_for_a_while_is_not_given_up() {
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut wire = Wire::open(&format!("http://{}", server.local_addr().unwrap()), Request::new("/", vec![]));
        let mut there = tokio_tungstenite::accept_async(server.accept().await.unwrap().0).await.unwrap();
        tokio::spawn(async move { while let Some(Ok(_)) = there.next().await {} });
        assert!(matches!(wire.next().await, Incoming::Open));
        for _ in 0..160 {
            wire.send(Message::Binary(vec![0; 320].into()));
            assert!(timeout(Duration::from_millis(100), wire.next()).await.is_err());
        }
    }

    #[tokio::test]
    async fn a_key_travels_openly_only_inside_this_computer() {
        for base in ["http://example.org", "ws://192.0.2.1:9", "http://127.0.0.1.example.org", "http://localhost@192.0.2.1"] {
            let what = |f: Fault| (f.what, f.detail.contains("TLS"));
            assert_eq!(what(get(base, &Request::new("/", vec![])).await.unwrap_err()), (Trouble::Other, true), "{base}");
            assert_eq!(what(connect(base, &Request::new("/", vec![])).await.err().unwrap()), (Trouble::Other, true), "{base}");
        }
        for base in ["http://localhost:9", "http://[::1]:9", "http://127.0.0.1:9"] { assert_eq!(get(base, &Request::new("/", vec![])).await.unwrap_err().what, Trouble::Network, "{base}"); }
    }

    #[tokio::test]
    async fn a_key_does_not_follow_to_another_address() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (first, other) = (tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(), tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap());
        let (base, to) = (format!("http://{}", first.local_addr().unwrap()), other.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut s, _) = first.accept().await.unwrap();
            let _ = s.read(&mut [0; 4096]).await;
            let _ = s.write_all(format!("HTTP/1.1 302 X\r\nlocation: http://{to}/\r\ncontent-length: 0\r\n\r\n").as_bytes()).await;
        });
        let request = Request::new("/", vec![("xi-api-key", "secret".into())]);
        tokio::select! { _ = other.accept() => panic!("it follows"), answer = get(&base, &request) => assert_eq!(answer.unwrap_err().what, Trouble::Other) }
    }

    #[test]
    fn refusals_get_the_right_name() {
        for (status, body, what) in [(401, "", Trouble::KeyRefused), (402, "", Trouble::NoCredit), (429, "slow down", Trouble::Busy), (503, "", Trouble::Busy), (400, "", Trouble::Other),
            (429, r#"{"error":{"code":"insufficient_quota"}}"#, Trouble::NoCredit), (401, r#"{"detail":{"status":"quota_exceeded"}}"#, Trouble::NoCredit)] {
            assert_eq!(refused(status, body, None).what, what, "{status} {body}");
        }
        assert!(headers(&Request::new("", vec![("authorization", "Bearer a\nb".into())])).is_err());
        assert_eq!(address("wss://a.b/c/", "/d").unwrap(), "https://a.b/c/d");
    }
}
