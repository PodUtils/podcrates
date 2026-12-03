//! A handler that offers a TCP service: each session of the relay is one
//! connection to TARGET.

use std::sync::Arc;
use std::time::Duration;

use pod_core::Dial as _;
use pod_proxy::{Dialer, Stream};

use super::framing::SessionId;
use super::node::{Handler, Opening};
use super::sshd;

/// Each session dials `host:port`, with the caller's `pod_proxy::Dialer`,
/// which keeps a loopback target off any proxy.
#[derive(Clone)]
pub struct TcpHandler {
    pub host: String,
    pub port: u16,
    /// Bound on each dial, under the node's limit for opening a session.
    pub timeout: Duration,
    /// A roost (podssh T-166): TARGET is a standard sshd, whose version line comes
    /// first on each connection, or the session is refused.
    pub sshd: bool,
    /// The dial of each connection.
    pub dialer: Arc<Dialer>,
}

impl Handler for TcpHandler {
    type Stream = Stream;

    fn open(&self, _id: SessionId) -> Opening<Stream> {
        let (host, port, timeout, sshd) = (self.host.clone(), self.port, self.timeout, self.sshd);
        let dialer = self.dialer.clone();
        Box::pin(async move { dial_target(&dialer, &host, port, timeout, sshd).await })
    }
}

/// One connection to `host:port` through `dialer`, or to the Unix socket of
/// a host `unix:PATH` ([`super::unix_target`]); with `sshd`, a roost's,
/// which must then send an SSH version line first (podssh T-166). The line
/// stays in the stream for the session's SSH client. The stream is of each
/// kind that the dialer opens: TCP, or the TLS of an `https://` proxy, or a
/// proxy on a Unix socket or at a command (T-1434).
pub async fn dial_target(
    dialer: &Dialer,
    host: &str,
    port: u16,
    timeout: Duration,
    sshd: bool,
) -> Result<Stream, String> {
    let unix = super::unix_target::unix_path(host);
    let stream = match unix {
        Some(path) => Stream::Tcp(super::unix_target::connect(path, timeout).await?),
        None => dialer.stream(host, port, timeout).await.map_err(|e| e.to_string())?.0,
    };
    if sshd {
        let at = match unix {
            Some(path) => format!("the Unix socket {path}"),
            None => pod_proxy::host::authority(host, port),
        };
        // The check peeks, so that sshd's line stays for the session: a
        // stream that is not plain TCP offers no peek (T-1930).
        let Some(tcp) = stream.tcp() else {
            return Err(format!(
                "{at} is reached through a proxy that gives no plain TCP connection ({}), and the check of an SSH \
                 server needs one",
                dialer.label()
            ));
        };
        sshd::check(tcp, sshd::BANNER_LIMIT).await.map_err(|why| format!("{at} is not an SSH server: it {why}"))?;
    }
    Ok(stream)
}
