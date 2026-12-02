//! A WebSocket session over plain TCP to the loopback, for tests only
//! (feature `plain-ws`): the tests of an embedder (podvm) and a
//! stand-in relay then need no CA. A token over plain TCP must not leave the
//! host, so a host that is not the loopback is refused before any
//! connection, each address that a name resolves to must be the loopback
//! too, and no proxy is used. The binary never enables the feature.

use std::time::Duration;

use tokio::net::TcpStream;

use pod_proxy::env::is_loopback;
use pod_proxy::{Cut, DialError, TypedCause, authority};

use crate::client::{ConnectError, WRITE_TIMEOUT, upgrade_carrying};
use crate::headers::Extra;
use crate::session::RelaySession;

/// Connect to `host:port` on the loopback over plain TCP, and upgrade at
/// `path` with `token` in the `X-Relay-Token` header, as [`crate::connect`]
/// does over TLS.
pub async fn connect_loopback(
    host: &str,
    port: u16,
    path: &str,
    token: &str,
    timeout: Duration,
    idle: Option<Duration>,
) -> Result<RelaySession<TcpStream>, ConnectError> {
    connect_loopback_carrying(host, port, path, token, &Extra::default(), timeout, idle).await
}

/// [`connect_loopback`] with the headers of the caller in `extra`, after
/// the token, as [`crate::connect`] writes them. The loopback is this host,
/// so they go as on TLS.
pub async fn connect_loopback_carrying(
    host: &str,
    port: u16,
    path: &str,
    token: &str,
    extra: &Extra,
    timeout: Duration,
    idle: Option<Duration>,
) -> Result<RelaySession<TcpStream>, ConnectError> {
    // Another host is refused by `loopback_tcp`, before any connection.
    if is_loopback(host) {
        // The rules of a path and a token are those of `connect`.
        crate::client::check_path(path, host).map_err(ConnectError::Config)?;
        if token.contains(['\r', '\n']) {
            return Err(ConnectError::Config("the relay token contains a line break".into()));
        }
    }
    let tcp = loopback_tcp(host, port, timeout).await?;
    let host_header = authority(host.trim_start_matches('[').trim_end_matches(']'), port);
    let (tcp, pending) = tokio::time::timeout(timeout, upgrade_carrying(tcp, &host_header, path, token, extra))
        .await
        .map_err(|_| ConnectError::Timeout { step: "the WebSocket upgrade", after: timeout })??;
    Ok(RelaySession::new(tcp, pending, idle, WRITE_TIMEOUT))
}

/// A TCP connection to `host:port` on the loopback, and nowhere else: a host
/// that is not the loopback is refused before any connection, and of the
/// addresses that a name resolves to, only a loopback one is used.
pub async fn loopback_tcp(host: &str, port: u16, timeout: Duration) -> Result<TcpStream, ConnectError> {
    if !is_loopback(host) {
        return Err(ConnectError::Config(format!(
            "plain ws:// goes only to the loopback, and {host:?} is not: a token over plain TCP \
             must not leave this host"
        )));
    }
    let name = host.trim_start_matches('[').trim_end_matches(']');
    let addrs = tokio::time::timeout(timeout, tokio::net::lookup_host((name, port)))
        .await
        .map_err(|_| ConnectError::Timeout { step: "resolving the loopback name", after: timeout })?
        .map_err(|e| {
            let detail = e.to_string();
            ConnectError::Dial(DialError::Resolve { host: name.to_string(), detail, cause: Some(TypedCause::new(e)) })
        })?;
    // A name such as `x.localhost` goes through the resolver: only a
    // loopback answer is used, so the token stays on this host.
    let Some(addr) = addrs.into_iter().find(|a| a.ip().is_loopback()) else {
        return Err(ConnectError::Config(format!("{name:?} resolved to no loopback address")));
    };
    tokio::time::timeout(timeout, TcpStream::connect(addr))
        .await
        .map_err(|_| ConnectError::Timeout { step: "the TCP connection", after: timeout })?
        .map_err(|e| {
            let (cut, kind) = (Some(Cut::of(e.kind())), Some(e.kind()));
            ConnectError::Dial(DialError::Connect { target: addr.to_string(), detail: e.to_string(), cut, kind })
        })
}
