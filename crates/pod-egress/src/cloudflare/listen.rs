//! The local listener of `cloudflared access tcp --hostname HOST --url
//! ADDR`: each TCP connection that a local port accepts goes to the tunnel
//! of one host on its own WebSocket session, as cloudflared opens one
//! session for each accepted connection. The command line is the
//! consumer's; this module binds no port and reads no variable.
//!
//! A refusal of Cloudflare Access, or a configuration that cannot be used,
//! is the same for each next connection, so it ends [`serve`]: the class of
//! its failure gives exit code 77 (`Refused`) or 78 (`Config`). Any other
//! failure (a network that does not answer, a timeout) closes the one
//! local connection, and the listener takes the next.

use std::sync::Arc;
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_tls::Trust;
use pod_ws::Way;
use pod_ws::client::ConnectError;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

use super::{Access, refused_by_access};
use crate::carry::{self, Carried};
use crate::end::AtEnd;

/// The bound of each step of the open of a session, as cloudflared's dial.
pub const OPEN_TIMEOUT: Duration = Duration::from_secs(15);
/// The bound of each read of a session: three Pings of the origin (each
/// 54 s) that did not come.
pub const IDLE: Duration = Duration::from_secs(3 * 54);
/// The name of the far end in the words of a carrier.
const PEER: &str = "the tunnel";
/// A key of the right form, for the check of a request before any dial.
const CHECK_KEY: &str = "AAAAAAAAAAAAAAAAAAAAAA==";

/// Where the sessions go.
#[derive(Clone)]
enum End {
    /// The edge of Cloudflare: TLS to `HOST:443` through the caller's way.
    Edge { way: Way, trust: Trust },
    /// A plain WebSocket on a port of the loopback, for the tests.
    #[cfg(feature = "plain-ws")]
    Loopback { port: u16, user_agent: String },
}

/// The tunnel of one host, and how each session to it opens.
#[derive(Clone)]
pub struct Tunnel {
    host: String,
    access: Arc<Access>,
    end: End,
    at: AtEnd,
    /// The bound of each step of the open of a session.
    pub timeout: Duration,
    /// The bound of each read of a session; `None`: no bound.
    pub idle: Option<Duration>,
}

impl std::fmt::Debug for Tunnel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tunnel").field("host", &self.host).field("access", &self.access).finish()
    }
}

impl Tunnel {
    /// The tunnel of `host` behind the edge, through `way`, with the
    /// credentials of `access`. `at` says what the end of a local client's
    /// bytes does: `AtEnd::Now` for SSH, as cloudflared ends both ways at
    /// the end of one; `AtEnd::AfterPeer` when the target can still answer.
    /// A host or a credential that cannot go in the request is a failure of
    /// the class `Config`, before any dial.
    pub fn new(host: &str, access: Access, way: Way, trust: Trust, at: AtEnd) -> Result<Tunnel, Failure> {
        check(host, &access, &way.user_agent)?;
        Ok(Tunnel::of(host, access, End::Edge { way, trust }, at))
    }

    /// The tunnel of `host` as a plain WebSocket on `port` of the loopback,
    /// for the tests (feature `plain-ws`).
    #[cfg(feature = "plain-ws")]
    pub fn loopback(host: &str, port: u16, access: Access, user_agent: &str, at: AtEnd) -> Result<Tunnel, Failure> {
        check(host, &access, user_agent)?;
        Ok(Tunnel::of(host, access, End::Loopback { port, user_agent: user_agent.to_string() }, at))
    }

    fn of(host: &str, access: Access, end: End, at: AtEnd) -> Tunnel {
        let access = Arc::new(access);
        Tunnel { host: host.to_string(), access, end, at, timeout: OPEN_TIMEOUT, idle: Some(IDLE) }
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    /// One session to the tunnel, as a byte stream.
    pub async fn open(&self) -> Result<Carried, Failure> {
        let (host, access) = (self.host.as_str(), self.access.as_ref());
        let carried = match &self.end {
            End::Edge { way, trust } => super::connect(host, access, way, trust, self.timeout, self.idle)
                .await
                .map(|s| carry::spawn_bytes(s, self.at, PEER)),
            #[cfg(feature = "plain-ws")]
            End::Loopback { port, user_agent } => {
                super::connect_loopback(host, *port, access, user_agent, self.timeout, self.idle)
                    .await
                    .map(|s| carry::spawn_bytes(s, self.at, PEER))
            }
        };
        carried.map_err(|e| failure(host, e))
    }

    /// Carry the bytes of `local` to one session of the tunnel, until both
    /// ends are done. A failure of the open is given back, and `local`
    /// closes.
    pub async fn carry<L>(&self, mut local: L) -> Result<(), Failure>
    where
        L: AsyncRead + AsyncWrite + Unpin,
    {
        let mut carried = self.open().await?;
        let copied = tokio::io::copy_bidirectional(&mut local, &mut carried.stream).await;
        carried.abort();
        tracing::debug!(host = %self.host, end = ?carried.status.get(), copied = ?copied.ok(), "an Access session ended");
        Ok(())
    }
}

/// The checks of a request, made before the first dial.
fn check(host: &str, access: &Access, user_agent: &str) -> Result<(), Failure> {
    access.check()?;
    super::request(host, access, CHECK_KEY, user_agent)
        .map(drop)
        .map_err(|why| Failure::new(Stage::WebSocket, Class::Config, format!("the tunnel of Cloudflare: {why}")))
}

/// The failure of an open to the tunnel of `host`. A refusal of Cloudflare
/// Access (401, 403, or a redirect to its login page) is `Refused`, exit
/// code 77; each other keeps the class of `pod-ws`.
pub fn failure(host: &str, e: ConnectError) -> Failure {
    let (stage, class) = e.stage_and_class();
    match &e {
        ConnectError::Refused { status, body, .. } if refused_by_access(*status, body) => {
            let text = format!(
                "Cloudflare Access refused the session to {host} (HTTP {status}): give a service token that its \
                 policy allows"
            );
            Failure::caused(Stage::WebSocket, Class::Refused, text, e)
        }
        ConnectError::Refused { status, .. } => {
            let text = format!("the edge refused the session to {host} (HTTP {status})");
            Failure::caused(stage, class, text, e)
        }
        _ => Failure::caused(stage, class, format!("the tunnel of {host}"), e),
    }
}

/// Whether a failure of one connection is the same for each next one.
fn is_final(class: Class) -> bool {
    matches!(class, Class::Refused | Class::Revoked | Class::Config)
}

/// Take each connection of `listener` to its own session of `tunnel`, until
/// a failure that each next connection would meet too: a refusal (class
/// `Refused`, exit code 77: of Cloudflare Access, of the caller's proxy, or a
/// certificate of the edge that the trust refuses), a revoked credential or
/// a configuration that cannot be used (`Config`, 78), or the end of the
/// listener. The return is that failure. A listener that other hosts can
/// reach is told in a warning, as each of them can use the tunnel with the
/// service token.
pub async fn serve(listener: TcpListener, tunnel: Tunnel) -> Failure {
    match listener.local_addr() {
        Ok(addr) if !addr.ip().is_loopback() => {
            tracing::warn!(%addr, host = %tunnel.host, "the Access listener takes connections from other hosts");
        }
        _ => {}
    }
    let tunnel = Arc::new(tunnel);
    let (stop_tx, mut stop) = mpsc::channel::<Failure>(1);
    loop {
        let accepted = tokio::select! {
            failure = stop.recv() => match failure {
                Some(failure) => return failure,
                None => continue,
            },
            accepted = listener.accept() => accepted,
        };
        let tcp = match accepted {
            Ok((tcp, _)) => tcp,
            Err(e) => return Failure::io(Stage::Host, "the Access listener could not accept a connection", e),
        };
        let (tunnel, stop_tx) = (tunnel.clone(), stop_tx.clone());
        tokio::spawn(async move {
            if let Err(failure) = tunnel.carry(tcp).await {
                tracing::warn!(error = %failure.chain(), "an Access session did not open");
                if is_final(failure.class) {
                    let _ = stop_tx.try_send(failure);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_of_access_is_exit_code_77_and_others_keep_their_class() {
        let forbidden = ConnectError::Refused { status: 403, body: String::new(), relay: false };
        let f = failure("h.test", forbidden);
        assert_eq!((f.class, f.class.exit_code()), (Class::Refused, 77));
        assert!(f.text().contains("Cloudflare Access") && f.text().contains("h.test"), "{}", f.text());

        let login = ConnectError::Refused { status: 302, body: super::super::LOGIN_PATH.into(), relay: false };
        assert_eq!(failure("h.test", login).class.exit_code(), 77);

        let moved = ConnectError::Refused { status: 302, body: "elsewhere".into(), relay: false };
        let f = failure("h.test", moved);
        assert_eq!(f.class, Class::Unavailable);
        assert!(!f.text().contains("Access"), "{}", f.text());

        let config = failure("h.test", ConnectError::Config("bad".into()));
        assert_eq!(config.class.exit_code(), 78);
        let late = failure("h.test", ConnectError::Timeout { step: "the WebSocket upgrade", after: OPEN_TIMEOUT });
        assert!(!is_final(late.class));
        assert!(is_final(Class::Refused) && is_final(Class::Config));
    }

    #[test]
    fn a_half_service_token_or_a_bad_host_is_exit_code_78_before_any_dial() {
        let half = Access { client_id: Some("id".to_string().into()), ..Access::default() };
        assert_eq!(check("h.test", &half, "t/0").expect_err("a half token").class.exit_code(), 78);
        let f = check("h.test/x", &Access::default(), "t/0").expect_err("a path");
        assert_eq!(f.class.exit_code(), 78);
        let bad = Access { token: Some("a\r\nb".to_string().into()), ..Access::default() };
        let f = check("h.test", &bad, "t/0").expect_err("a CR");
        assert_eq!(f.class.exit_code(), 78);
        assert!(!f.text().contains("a\r\nb"), "{}", f.text());
        check("h.test", &Access::default(), "t/0").expect("a name with no credential");
    }
}
