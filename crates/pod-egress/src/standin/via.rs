//! A forward proxy on the loopback, with one face for each listener
//! ([`Face`]): TLS with the caller's server configuration and the protocols
//! of its [`Plan`] by ALPN, then HTTP/1.1's CONNECT (RFC 9110, section
//! 9.3.6), its head read a byte at a time, or HTTP/2's (RFC 9113, section
//! 8.5) with h2's own server, which this crate did not write; HTTP/1.1's
//! CONNECT on plain TCP; SOCKS5 (RFC 1928) with the server face of
//! `pod-proxy`. With credentials in the plan, a CONNECT without their Basic
//! gets `407` with `Proxy-Authenticate: Basic`, and SOCKS5 asks for the user
//! and the password of RFC 1929. [`Mode::NamesOnly`] refuses an IP literal,
//! as a corporate proxy that allows names only does. With a map of names
//! ([`Plan::names`]), only the stand-in resolves a test name. With
//! [`Plan::mitm`], the stand-in ends the TLS of the client with a leaf of
//! its test CA and opens its own TLS to the origin ([`mitm`]).

mod face;
mod http2;
pub mod mitm;
#[cfg(test)]
mod tests;

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use base64::Engine as _;
use pod_core::Target;
use pod_proxy::serve::{REPLY_GENERAL_FAILURE, REPLY_HOST_UNREACHABLE, REPLY_NOT_ALLOWED};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};

pub use mitm::{Ca, Intercepted, Mitm};

use super::{Task, locked};

/// The version of a [`Connect`] that came by SOCKS5.
pub const SOCKS5: &str = "SOCKS5";

/// What the proxy does with a CONNECT that has the credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Carry the target.
    Carry,
    /// Refuse it with 403 (SOCKS5: the reply 2).
    Forbid,
    /// On HTTP/2, reset the stream, as a proxy that takes no CONNECT over
    /// HTTP/2 can; HTTP/1.1 and SOCKS5 carry it.
    ResetHttp2,
    /// Carry a name; refuse an IP literal with 403 (SOCKS5: the reply 2).
    NamesOnly,
}

/// The listener of a stand-in, and what it speaks.
#[derive(Debug, Clone)]
pub enum Face {
    /// TLS with this configuration (the ALPN of the plan replaces its own),
    /// then HTTP/1.1's or HTTP/2's CONNECT.
    Tls(Arc<rustls::ServerConfig>),
    /// HTTP/1.1's CONNECT on plain TCP.
    Plain,
    /// SOCKS5 on plain TCP, a name or an address in the request.
    Socks5,
}

/// What the proxy serves.
#[derive(Debug, Clone)]
pub struct Plan {
    /// The protocols that the TLS face takes by ALPN: `h2` gets HTTP/2,
    /// each other HTTP/1.1.
    pub alpn: Vec<Vec<u8>>,
    pub mode: Mode,
    /// The user and the password of the Basic (SOCKS5: of RFC 1929) that it
    /// asks for; `None`: it asks for none.
    pub credentials: Option<(String, String)>,
    /// The names that the stand-in resolves, each to its address (with its
    /// port: the port of the CONNECT is not used). Empty: each name is
    /// dialed as the CONNECT names it. Not empty: another name is refused
    /// with 502 (SOCKS5: the reply 4).
    pub names: Vec<(String, SocketAddr)>,
    /// With a CA: the stand-in ends the TLS of the client and opens its own
    /// to the origin.
    pub mitm: Option<Mitm>,
}

impl Plan {
    /// HTTP/1.1 and HTTP/2, [`Mode::Carry`], no credentials, no map of
    /// names, no MITM.
    pub fn new() -> Plan {
        let alpn = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        Plan { alpn, mode: Mode::Carry, credentials: None, names: Vec::new(), mitm: None }
    }

    /// The value of `Proxy-Authorization` that the plan takes.
    pub fn basic(&self) -> Option<String> {
        let (user, password) = self.credentials.as_ref()?;
        let pair = format!("{user}:{password}");
        Some(format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(pair.as_bytes())))
    }
}

impl Default for Plan {
    fn default() -> Plan {
        Plan::new()
    }
}

/// Why the proxy refused a CONNECT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// No Basic of the plan: 407.
    Credentials,
    /// [`Mode::Forbid`]: 403, the reply 2.
    Forbidden,
    /// An IP literal in [`Mode::NamesOnly`]: 403, the reply 2.
    Literal,
    /// A name that the map of the plan does not hold: 502, the reply 4.
    UnknownName,
    /// The dial of the target failed: 502, the reply 4.
    Unreachable,
    /// The HTTP/2 stream was reset: [`Mode::ResetHttp2`], or a CONNECT that
    /// is not well formed.
    Reset,
}

impl Refusal {
    /// The HTTP status of the refusal.
    pub fn status(self) -> u16 {
        match self {
            Refusal::Credentials => 407,
            Refusal::Forbidden | Refusal::Literal => 403,
            Refusal::UnknownName | Refusal::Unreachable | Refusal::Reset => 502,
        }
    }

    /// The SOCKS5 reply of the refusal (RFC 1928, section 6).
    pub fn reply(self) -> u8 {
        match self {
            Refusal::Credentials | Refusal::Forbidden | Refusal::Literal => REPLY_NOT_ALLOWED,
            Refusal::UnknownName | Refusal::Unreachable => REPLY_HOST_UNREACHABLE,
            Refusal::Reset => REPLY_GENERAL_FAILURE,
        }
    }
}

/// One CONNECT as the proxy read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connect {
    /// `HTTP/1.1`, `HTTP/2` or [`SOCKS5`].
    pub version: &'static str,
    /// The authority that it names.
    pub target: String,
    /// Its `Proxy-Authorization`; none for SOCKS5.
    pub authorization: Option<String>,
    /// Why the proxy refused it; `None`: it carried it.
    pub refused: Option<Refusal>,
}

impl Connect {
    fn new(version: &'static str, target: String, authorization: Option<String>) -> Connect {
        Connect { version, target, authorization, refused: None }
    }
}

/// What the proxy saw: its connections, each CONNECT, and each TLS that
/// it ended with [`Plan::mitm`].
#[derive(Debug, Default)]
pub struct Seen {
    pub accepted: AtomicUsize,
    pub connects: std::sync::Mutex<Vec<Connect>>,
    pub intercepted: std::sync::Mutex<Vec<Intercepted>>,
}

impl Seen {
    /// The count of the connections that it took (on the TLS face, of the
    /// TLS handshakes that completed).
    pub fn accepted(&self) -> usize {
        self.accepted.load(Ordering::SeqCst)
    }

    /// Each CONNECT so far.
    pub fn connects(&self) -> Vec<Connect> {
        locked(&self.connects).clone()
    }

    /// Each TLS of a client that the stand-in ended so far.
    pub fn intercepted(&self) -> Vec<Intercepted> {
        locked(&self.intercepted).clone()
    }
}

/// A proxy that runs: its port, and what it saw.
pub type Stand = super::Stand<Seen>;

/// A proxy over TLS with `config` (its certificate; the ALPN of `plan`
/// replaces its own) on a free port of the loopback.
pub async fn start(config: Arc<rustls::ServerConfig>, plan: Plan) -> io::Result<Stand> {
    serve(Face::Tls(config), plan).await
}

/// A proxy with `face` on a free port of the loopback.
pub async fn serve(face: Face, plan: Plan) -> io::Result<Stand> {
    let acceptor = match &face {
        Face::Tls(config) => {
            let mut config = (**config).clone();
            config.alpn_protocols = plan.alpn.clone();
            Some(tokio_rustls::TlsAcceptor::from(Arc::new(config)))
        }
        Face::Plain | Face::Socks5 => None,
    };
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let seen: Arc<Seen> = Arc::default();
    let (kept, plan) = (seen.clone(), Arc::new(plan));
    let task = tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (acceptor, seen, plan, face) = (acceptor.clone(), kept.clone(), plan.clone(), face.clone());
            tokio::spawn(async move {
                match (face, acceptor) {
                    (Face::Tls(_), Some(acceptor)) => {
                        let Ok(tls) = acceptor.accept(tcp).await else { return };
                        seen.accepted.fetch_add(1, Ordering::SeqCst);
                        if tls.get_ref().1.alpn_protocol() == Some(b"h2".as_slice()) {
                            http2::serve(tls, plan, seen).await;
                        } else {
                            face::serve_h1(tls, &plan, &seen).await;
                        }
                    }
                    (Face::Socks5, _) => {
                        seen.accepted.fetch_add(1, Ordering::SeqCst);
                        face::serve_socks5(tcp, &plan, &seen).await;
                    }
                    _ => {
                        seen.accepted.fetch_add(1, Ordering::SeqCst);
                        face::serve_h1(tcp, &plan, &seen).await;
                    }
                }
            });
        }
    });
    Ok(Stand { port, seen, task: Task::of(task) })
}

/// The answer to a CONNECT: the target's stream, or a refusal. `Seen`
/// records the CONNECT with its answer.
async fn decide(mut connect: Connect, plan: &Plan, seen: &Seen) -> Result<TcpStream, Refusal> {
    let answer = match refusal(&connect, plan) {
        Some(refused) => Err(refused),
        None => dial(&connect.target, plan).await,
    };
    connect.refused = answer.as_ref().err().copied();
    locked(&seen.connects).push(connect);
    answer
}

/// The target of an authority (`HOST:PORT`, `[V6]:PORT`).
fn target_of(authority: &str) -> Option<Target> {
    match pod_proxy::host::split_host_port(authority) {
        Ok((host, Some(port))) => Some(Target::new(&host, port)),
        _ => None,
    }
}

/// The refusal of the rules of the plan, before a dial.
fn refusal(connect: &Connect, plan: &Plan) -> Option<Refusal> {
    // SOCKS5 checks its user and password in its own exchange.
    if connect.version != SOCKS5
        && let Some(basic) = plan.basic()
        && connect.authorization.as_deref() != Some(basic.as_str())
    {
        return Some(Refusal::Credentials);
    }
    match plan.mode {
        Mode::Forbid => Some(Refusal::Forbidden),
        Mode::NamesOnly if matches!(target_of(&connect.target), Some(Target::Addr(_))) => Some(Refusal::Literal),
        _ => None,
    }
}

/// The dial of `authority`: a name of the map at its address, else as it
/// is named.
async fn dial(authority: &str, plan: &Plan) -> Result<TcpStream, Refusal> {
    let Some(target) = target_of(authority) else { return Err(Refusal::Unreachable) };
    let dialed = match &target {
        Target::Addr(address) => TcpStream::connect(*address).await,
        Target::Name { host, port } if plan.names.is_empty() => TcpStream::connect((host.as_str(), *port)).await,
        Target::Name { host, .. } => {
            let mapped = plan.names.iter().find(|(name, _)| name.eq_ignore_ascii_case(host));
            let Some((_, address)) = mapped else { return Err(Refusal::UnknownName) };
            TcpStream::connect(*address).await
        }
    };
    dialed.map_err(|_| Refusal::Unreachable)
}

/// The bytes of a tunnel that the proxy accepted: carried as they are, or
/// through the two TLS sessions of [`Plan::mitm`].
async fn tunnel<S>(mut client: S, mut origin: TcpStream, authority: &str, plan: &Plan, seen: &Seen)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    match &plan.mitm {
        None => {
            let _ = tokio::io::copy_bidirectional(&mut client, &mut origin).await;
        }
        Some(mitm) => mitm::intercept(client, origin, authority, mitm, seen).await,
    }
}
