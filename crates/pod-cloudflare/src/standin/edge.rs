//! The stand-in of the Cloudflare edge: TLS on TCP with no ALPN and the
//! edge as the HTTP/2 client (the HTTP/2 leg), and QUIC with the ALPN
//! `argotunnel` (the QUIC leg). Each leg has the control stream with the
//! `registerConnection` RPC and one stream for each visitor request.
//!
//! The code is written from the client of the crate (`src/edge_h2.rs`,
//! `src/cloudflare/rpc.rs`, `src/proxy.rs`) and the schema of cloudflared.
//! No code of another project is in it.

mod quic;
mod rpc;

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::cloudflare::http2::{CONTROL_STREAM_HEADER, decode_origin_response};
use crate::edge_h2::{body_reader, body_writer};
use bytes::Bytes;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use uuid::Uuid;

use super::api::Api;

pub use quic::{serve as serve_quic, server_config as quic_server_config};

/// What the edge answers to `registerConnection`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reply {
    /// Accept a tunnel that the stand-in API issued.
    Accept,
    /// Refuse with a cause and no retry.
    Refuse(String),
    /// Refuse with a cause, `shouldRetry` and the wait `after`
    /// (`retryAfter`), as the edge refuses a new tunnel that it does not
    /// know.
    RefuseRetry { cause: String, after: Duration },
}

/// One `registerConnection` that the edge got.
#[derive(Clone, Debug)]
pub struct Registration {
    pub conn_index: u8,
    pub account_tag: String,
    pub secret: Vec<u8>,
    pub tunnel_id: Uuid,
    pub features: Vec<String>,
    pub client_id: Vec<u8>,
    pub accepted: bool,
    /// The leg of the connection: `http2` or `quic`.
    pub leg: &'static str,
}

/// What a visitor got through a tunnel.
#[derive(Debug)]
pub struct Visit {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

type Sender = h2::client::SendRequest<Bytes>;

/// A registered connection of a tunnel: the way to its visitor streams.
#[derive(Clone)]
enum Leg {
    /// The HTTP/2 leg: the edge is the HTTP/2 client.
    H2(Sender),
    /// The QUIC leg: the edge opens a stream on the connection.
    Quic(noq::Connection),
}

impl Leg {
    fn name(&self) -> &'static str {
        match self {
            Leg::H2(_) => "http2",
            Leg::Quic(_) => "quic",
        }
    }
}

pub struct Edge {
    api: Arc<Api>,
    reply: Mutex<Reply>,
    /// The replies of the next registrations, in order, before `reply`.
    script: Mutex<VecDeque<Reply>>,
    /// The tunnels with a control stream, by hostname: (connection, leg).
    tunnels: Mutex<HashMap<String, Vec<(usize, Leg)>>>,
    pub registrations: Mutex<Vec<Registration>>,
    pub unregistrations: AtomicUsize,
    next_conn: AtomicUsize,
}

impl Edge {
    pub fn new(api: Arc<Api>) -> Arc<Edge> {
        Arc::new(Edge {
            api,
            reply: Mutex::new(Reply::Accept),
            script: Mutex::new(VecDeque::new()),
            tunnels: Mutex::new(HashMap::new()),
            registrations: Mutex::new(Vec::new()),
            unregistrations: AtomicUsize::new(0),
            next_conn: AtomicUsize::new(0),
        })
    }

    /// What the next registrations get.
    pub fn answer(&self, reply: Reply) {
        *self.reply.lock().unwrap() = reply;
    }

    /// The replies of the next registrations, one for each, in order. When
    /// the script ends, the registrations get the reply of [`Edge::answer`].
    pub fn script(&self, replies: impl IntoIterator<Item = Reply>) {
        self.script.lock().unwrap().extend(replies);
    }

    /// Wait until `hostname` has a control stream.
    pub async fn wait_registered(&self, hostname: &str, within: Duration) -> bool {
        let end = tokio::time::Instant::now() + within;
        while tokio::time::Instant::now() < end {
            if self.connected(hostname) > 0 {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        false
    }

    /// The number of control streams of `hostname`.
    /// True when the tunnel `hostname` has no connection within `within`:
    /// the edge sees the close of a connection a little after the client.
    pub async fn wait_closed(&self, hostname: &str, within: Duration) -> bool {
        let end = tokio::time::Instant::now() + within;
        while tokio::time::Instant::now() < end {
            if self.connected(hostname) == 0 {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        false
    }

    pub fn connected(&self, hostname: &str) -> usize {
        self.tunnels.lock().unwrap().get(hostname).map_or(0, Vec::len)
    }

    /// Send a visitor request down a stream of the tunnel `hostname`, on
    /// the leg of its first connection.
    pub async fn visit(
        &self,
        hostname: &str,
        method: &str,
        path: &str,
        headers: &[(String, String)],
        body: Vec<u8>,
    ) -> Result<Visit, String> {
        let leg = {
            let tunnels = self.tunnels.lock().unwrap();
            tunnels.get(hostname).and_then(|list| list.first()).map(|(_, leg)| leg.clone())
        }
        .ok_or_else(|| format!("no tunnel for {hostname}"))?;
        let mut request = http::Request::builder()
            .method(method)
            .uri(format!("https://{hostname}{path}"))
            .header("x-forwarded-proto", "https");
        for (name, value) in headers {
            request = request.header(name.as_str(), value.as_str());
        }
        let request = request.body(()).map_err(|e| e.to_string())?;
        match leg {
            Leg::H2(sender) => visit_h2(sender, request, body).await,
            Leg::Quic(conn) => quic::visit(&conn, request, body).await,
        }
    }
}

/// A visitor request on a new stream of the HTTP/2 connection of `sender`.
async fn visit_h2(sender: Sender, request: http::Request<()>, body: Vec<u8>) -> Result<Visit, String> {
    let mut sender = sender.ready().await.map_err(|e| e.to_string())?;
    let (response, mut stream) = sender.send_request(request, body.is_empty()).map_err(|e| e.to_string())?;
    if !body.is_empty() {
        stream.send_data(Bytes::from(body), true).map_err(|e| e.to_string())?;
    }
    let response = response.await.map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    let wire: Vec<(String, String)> = response
        .headers()
        .iter()
        .map(|(n, v)| (n.to_string(), String::from_utf8_lossy(v.as_bytes()).to_string()))
        .collect();
    let mut headers = decode_origin_response(&wire);
    if headers.is_empty() {
        headers = wire;
    }
    let mut incoming = response.into_body();
    let mut body = Vec::new();
    while let Some(chunk) = incoming.data().await {
        let chunk = chunk.map_err(|e| e.to_string())?;
        let _ = incoming.flow_control().release_capacity(chunk.len());
        body.extend_from_slice(&chunk);
    }
    Ok(Visit { status, headers, body })
}

/// Accept connections of the client on `listener`.
pub fn serve(edge: Arc<Edge>, listener: TcpListener, tls: Arc<rustls::ServerConfig>) {
    let acceptor = TlsAcceptor::from(tls);
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let edge = edge.clone();
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                if let Ok(tls) = acceptor.accept(tcp).await {
                    let _ = connection(edge, tls).await;
                }
            });
        }
    });
}

/// A listener and its address on `addr` of the loopback. A test can give
/// a port that is also free for UDP; the caller retries on an error.
pub async fn listen_at(addr: SocketAddr) -> std::io::Result<(TcpListener, SocketAddr)> {
    let listener = TcpListener::bind(addr).await?;
    let addr = listener.local_addr()?;
    Ok((listener, addr))
}

async fn connection<T>(edge: Arc<Edge>, io: T) -> Result<(), Box<dyn std::error::Error>>
where
    T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let (sender, driver) = h2::client::handshake(io).await?;
    let driver = tokio::spawn(driver);
    let request = http::Request::builder()
        .method("POST")
        .uri("https://h2.cftunnel.com/")
        .header(CONTROL_STREAM_HEADER, "control-stream")
        .body(())?;
    let (response, body) = sender.clone().ready().await?.send_request(request, false)?;
    let response = response.await?;
    let reader = body_reader(response.into_body());
    let writer = body_writer(body);
    let result = rpc::control(&edge, reader, writer, Leg::H2(sender)).await;
    driver.abort();
    result
}
