//! A stand-in L4 door of HTTP/3 on the loopback, as the door of Cloudflare
//! acts (PodUtils/podnet issue 140 and #804): stream 0 must hold an
//! extended CONNECT with `:protocol cf-connect-ip` first, and each flow
//! must take an IP literal as `:authority`; else the flow gets 403.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use pod_quic::noq;
use pod_warp::Identity;
use pod_warp::h3::{self, DataFrames, Frames};
use pod_warp::l4::{Form, connect_headers_form};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

/// A CONNECT to this address gets 403.
pub const REFUSED: &str = "192.0.2.66:443";
/// A CONNECT to this address gets one DATA frame of [`LARGE`] bytes.
pub const LARGE_AT: &str = "192.0.2.77:443";
/// The size of that frame: larger than the limit of a frame of the HTTP/3
/// client.
pub const LARGE: usize = (1 << 20) + 10;

/// The certificate of the door, made for each handshake.
#[derive(Debug)]
struct Shown(Identity);

impl ResolvesServerCert for Shown {
    fn resolve(&self, _hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        Some(Arc::new(self.0.certified(now)))
    }
}

/// The fields of a request, each a name and a value.
pub type Fields = Vec<(String, String)>;

/// What the stand-in door saw.
#[derive(Default)]
pub struct Seen {
    pub connections: AtomicUsize,
    /// The field section of each CONNECT of a flow that the door took.
    pub requests: Mutex<Vec<Vec<u8>>>,
    /// The id of the stream and the fields of each session request.
    pub sessions: Mutex<Vec<(u64, Fields)>>,
    /// Each flow refused for its form: no session first, or a name.
    pub refused: Mutex<Vec<String>>,
}

impl Seen {
    /// Whether a plain CONNECT to `authority` came.
    pub fn saw(&self, authority: &str) -> bool {
        let want = connect_headers_form(authority, Form::Plain);
        self.requests.lock().unwrap().contains(&want)
    }

    /// The number of CONNECTs of a flow to `authority`.
    pub fn count(&self, authority: &str) -> usize {
        let want = connect_headers_form(authority, Form::Plain);
        self.requests.lock().unwrap().iter().filter(|r| **r == want).count()
    }
}

/// The stand-in door: its address, its pinned key and what it saw.
pub struct Door {
    pub addr: SocketAddr,
    pub pin: Vec<u8>,
    pub seen: Arc<Seen>,
}

/// The behaviour of the door: `routes` carry a flow to a TCP server of the
/// loopback; another flow gets an echo of its DATA frames. With
/// `refuse_session`, each session request gets 400.
#[derive(Clone, Default)]
struct Plan {
    routes: Vec<(String, SocketAddr)>,
    refuse_session: bool,
}

/// A door that takes each correct session.
pub async fn start(routes: Vec<(String, SocketAddr)>) -> Door {
    start_with(Plan { routes, refuse_session: false }).await
}

/// A door that refuses each session with 400.
pub async fn refusing_sessions() -> Door {
    start_with(Plan { routes: Vec::new(), refuse_session: true }).await
}

async fn start_with(plan: Plan) -> Door {
    let server_id = Identity::generate().unwrap();
    let pin = server_id.spki_der().to_vec();
    let mut tls = rustls::ServerConfig::builder_with_provider(super::provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(Shown(server_id)));
    tls.alpn_protocols = vec![h3::ALPN.to_vec()];
    let crypto = noq::crypto::rustls::QuicServerConfig::try_from(Arc::new(tls)).unwrap();
    let config = pod_quic::endpoint::server_config(Arc::new(crypto)).unwrap();
    let server = pod_quic::endpoint::server(config, "127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = server.local_addr().unwrap();
    let seen = Arc::new(Seen::default());
    let kept = seen.clone();
    let plan = Arc::new(plan);
    tokio::spawn(async move {
        while let Some(incoming) = server.accept().await {
            let Ok(conn) = incoming.await else { continue };
            kept.connections.fetch_add(1, Ordering::SeqCst);
            let (seen, plan) = (kept.clone(), plan.clone());
            let session = Arc::new(AtomicBool::new(false));
            tokio::spawn(async move {
                while let Ok((send, recv)) = conn.accept_bi().await {
                    tokio::spawn(stream(send, recv, seen.clone(), plan.clone(), session.clone()));
                }
            });
        }
    });
    Door { addr, pin, seen }
}

/// The answer of `status` (a QPACK static index of `:status`).
fn status(index: u8) -> Vec<u8> {
    let section = if index < 63 { vec![0, 0, 0xc0 | index] } else { vec![0, 0, 0xff, index - 63] };
    h3::frame(h3::FRAME_HEADERS, &section)
}
const OK: u8 = 25;
const BAD: u8 = 67;
const FORBIDDEN: u8 = 68;

/// Whether `fields` are those of the session of `cloudflare-warp`.
fn a_session(fields: &[(String, String)]) -> bool {
    let get = |name: &str| fields.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
    get(":method") == Some("CONNECT")
        && get(":scheme") == Some("http")
        && get(":authority") == Some("cloudflareaccess.com")
        && get(":path") == Some("/")
        && get("pq-enabled") == Some("false")
        && get("cf-client-version").is_some_and(|v| !v.is_empty())
}

/// One request stream of the stand-in door.
async fn stream(
    mut send: noq::SendStream,
    mut recv: noq::RecvStream,
    seen: Arc<Seen>,
    plan: Arc<Plan>,
    session: Arc<AtomicBool>,
) {
    let mut frames = Frames::default();
    let payload = loop {
        if let Ok(Some((kind, payload))) = frames.next_frame()
            && kind == h3::FRAME_HEADERS
        {
            break payload;
        }
        match recv.read_chunk(65536).await {
            Ok(Some(chunk)) => frames.push(&chunk),
            _ => return,
        }
    };
    let fields = h3::wire::request_fields(&payload).unwrap_or_default();
    let get = |name: &str| fields.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone()).unwrap_or_default();
    if get(":protocol") == "cf-connect-ip" {
        seen.sessions.lock().unwrap().push((recv.id().index(), fields.clone()));
        if plan.refuse_session || !a_session(&fields) {
            let _ = send.write_all(&status(BAD)).await;
            let _ = send.finish();
            return;
        }
        session.store(true, Ordering::SeqCst);
        let _ = send.write_all(&status(OK)).await;
        // The session stays open until the client ends it.
        while let Ok(Some(_)) = recv.read_chunk(65536).await {}
        return;
    }
    let authority = get(":authority");
    let host = authority.rsplit_once(':').map_or(authority.as_str(), |(h, _)| h);
    let literal = host.trim_matches(|c| c == '[' || c == ']').parse::<std::net::IpAddr>().is_ok();
    if !session.load(Ordering::SeqCst) || !literal {
        let why = if literal { "no session" } else { "a name" };
        seen.refused.lock().unwrap().push(format!("{why}: {authority}"));
        let _ = send.write_all(&status(FORBIDDEN)).await;
        let _ = send.finish();
        return;
    }
    seen.requests.lock().unwrap().push(payload);
    if authority == REFUSED {
        let _ = send.write_all(&status(FORBIDDEN)).await;
        let _ = send.finish();
        return;
    }
    let _ = send.write_all(&status(OK)).await;
    if authority == LARGE_AT {
        let _ = send.write_all(&h3::frame(h3::FRAME_DATA, &vec![9u8; LARGE])).await;
        let _ = send.finish();
        return;
    }
    let rest = frames.into_rest();
    match plan.routes.iter().find(|(at, _)| *at == authority) {
        Some((_, to)) => carry(send, recv, rest, *to).await,
        None => echo(send, recv, rest).await,
    }
}

/// An echo of the DATA frames of the stream.
async fn echo(mut send: noq::SendStream, mut recv: noq::RecvStream, rest: Vec<u8>) {
    let mut data = DataFrames::default();
    let mut out = Vec::new();
    data.feed(&rest, &mut out);
    loop {
        if !out.is_empty() {
            let _ = send.write_all(&h3::frame(h3::FRAME_DATA, &out)).await;
            out.clear();
        }
        match recv.read_chunk(65536).await {
            Ok(Some(chunk)) => data.feed(&chunk, &mut out),
            _ => break,
        }
    }
    let _ = send.finish();
}

/// The flow carried to the TCP server `to`, each way.
async fn carry(mut send: noq::SendStream, mut recv: noq::RecvStream, rest: Vec<u8>, to: SocketAddr) {
    let Ok(tcp) = tokio::net::TcpStream::connect(to).await else {
        let _ = send.finish();
        return;
    };
    let (mut tcp_read, mut tcp_write) = tcp.into_split();
    let up = async move {
        let mut data = DataFrames::default();
        let mut out = Vec::new();
        data.feed(&rest, &mut out);
        loop {
            if !out.is_empty() && tcp_write.write_all(&out).await.is_err() {
                return;
            }
            out.clear();
            match recv.read_chunk(65536).await {
                Ok(Some(chunk)) => data.feed(&chunk, &mut out),
                _ => break,
            }
        }
        let _ = tcp_write.shutdown().await;
    };
    let down = async move {
        let mut buf = vec![0u8; 65536];
        while let Ok(n) = tcp_read.read(&mut buf).await {
            if n == 0 || send.write_all(&h3::frame(h3::FRAME_DATA, &buf[..n])).await.is_err() {
                break;
            }
        }
        let _ = send.finish();
    };
    tokio::join!(up, down);
}
