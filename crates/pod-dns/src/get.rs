//! One GET to a resolver through a way: the dial of the way to the
//! resolver's address or name, TLS verified for the same with the trust of
//! the settings (HTTP/2 alone where the resolver serves no HTTP/1.1), then
//! one request. A failure of the dial or of the handshake keeps its cut, so
//! that a doctor counts a resolver that the egress reset as it counts a
//! relay host, by the kind of the error, never by the system's words; one
//! after the handshake has none.
//!
//! The hello is plain: the read of a name's list for Encrypted Client Hello
//! goes through here, so that it never waits on a read of its own.

use std::time::Duration;

use pod_core::{Class, Target};
use pod_proxy::http::{self, Response};
use pod_proxy::{Cut, DialError, Missed, authority};
use tokio::time::Instant;

use crate::MAX_ANSWER;
use crate::doh::Doh;
use crate::kept::Conn;
use crate::way::Way;

/// GET `target` of `resolver` at `host`, its address or its name: the dial
/// within `connect`, then the rest; the whole within `limit` when one is
/// given, else the caller bounds it.
pub(crate) async fn get(
    way: &Way<'_>,
    resolver: &Doh,
    host: &str,
    target: &str,
    accept: &str,
    connect: Duration,
    limit: Option<Duration>,
) -> Result<Response, Missed> {
    let ask = get_now(way, resolver, host, target, accept, connect);
    match limit {
        None => ask.await,
        Some(limit) => tokio::time::timeout(limit, ask).await.unwrap_or_else(|_| {
            Err(Missed { why: format!("no answer within {} s", limit.as_secs()), cut: Some(Cut::TimedOut) })
        }),
    }
}

async fn get_now(
    way: &Way<'_>,
    resolver: &Doh,
    host: &str,
    target: &str,
    accept: &str,
    connect: Duration,
) -> Result<Response, Missed> {
    if let Some(kept) = way.kept
        && let Some(conn) = kept.take(host, resolver.port)
    {
        match send(way, conn, resolver, host, target, accept).await {
            (Ok(response), back) => {
                if let Some(conn) = back {
                    kept.put(host, resolver.port, conn);
                }
                return Ok(response);
            }
            // The server may have closed it: one reconnect.
            (Err(missed), _) => tracing::debug!(%host, why = %missed, "a kept connection failed; a new one follows"),
        }
    }
    let conn = open(way, resolver, host, connect, false).await?;
    let (answer, back) = send(way, conn, resolver, host, target, accept).await;
    if let (Some(kept), Some(conn)) = (way.kept, back) {
        kept.put(host, resolver.port, conn);
    }
    answer
}

/// The words of a failed dial of a resolver: the words of its [`DialError`]
/// when that is its cause, with no lead ("opening the connection"). The
/// reason sits inside a failure of the dial of the target, which says that
/// lead itself (PodUtils/podnet#994).
fn dial_words(failure: &pod_core::Failure) -> String {
    match std::error::Error::source(failure).and_then(|e| e.downcast_ref::<DialError>()) {
        Some(dial) => pod_core::failure::chain_of(dial),
        None => failure.chain(),
    }
}

/// A new connection to `host`: the dial within `connect`, then TLS (HTTP/2
/// alone where the resolver serves no HTTP/1.1). With `pick`, the hello
/// offers `h2` and `http/1.1`, and the connection speaks what the server
/// chose; else HTTP/1.1.
pub(crate) async fn open(
    way: &Way<'_>,
    resolver: &Doh,
    host: &str,
    connect: Duration,
    pick: bool,
) -> Result<Conn, Missed> {
    let config = way.context.config_for(&way.settings.trust).map_err(|e| Missed::words(e.to_string()))?;
    let server = rustls_pki_types::ServerName::try_from(host.to_string()).map_err(|e| Missed::words(e.to_string()))?;
    let to = Target::new(host, resolver.port);
    let dialed = tokio::time::timeout(connect, way.dial.dial(&to, Instant::now() + connect)).await;
    let io = match dialed {
        Err(_) => {
            let why = format!("no connection within {} s", connect.as_secs());
            return Err(Missed { why, cut: Some(Cut::TimedOut) });
        }
        Ok(Err(failure)) if failure.class == Class::Timeout => {
            let why = format!("no connection within {} s", connect.as_secs());
            return Err(Missed { why, cut: Some(Cut::TimedOut) });
        }
        Ok(Err(failure)) => return Err(Missed { why: dial_words(&failure), cut: Cut::of_failure(&failure) }),
        Ok(Ok(connected)) => connected.io,
    };
    let words = way.context.words();
    if resolver.http2 {
        return crate::h2::open(&config, io, host, words).await.map(Conn::Two);
    }
    let config = if pick { crate::h2::config_h2_or_1(&config) } else { config };
    let tls = tokio_rustls::TlsConnector::from(config).connect(server, io).await.map_err(|e| Missed::tls(&e, words))?;
    if pick && tls.get_ref().1.alpn_protocol() == Some(b"h2") {
        return crate::h2::handshake(tls).await.map(Conn::Two);
    }
    Ok(Conn::One(Box::new(tls)))
}

/// The `Host` header of a request to `resolver` at `host`: the port only
/// when it is not 443, an IPv6 address in brackets.
pub(crate) fn host_header(resolver: &Doh, host: &str) -> String {
    match resolver.port {
        443 if host.contains(':') => format!("[{host}]"),
        443 => host.to_string(),
        port => authority(host, port),
    }
}

/// One GET on `conn`, and the connection when it can carry the next one. A
/// way with no [`crate::Kept`] asks the server to close it.
async fn send(
    way: &Way<'_>,
    conn: Conn,
    resolver: &Doh,
    host: &str,
    target: &str,
    accept: &str,
) -> (Result<Response, Missed>, Option<Conn>) {
    match conn {
        Conn::Two(mut conn) => match crate::h2::request(&mut conn, host, target, accept, MAX_ANSWER).await {
            Ok(response) => (Ok(response), way.kept.map(|_| Conn::Two(conn))),
            Err(why) => (Err(Missed::words(why)), None),
        },
        Conn::One(tls) => {
            let mut tls = tls;
            let host_header = host_header(resolver, host);
            let headers = [("Accept", accept)];
            let user_agent = &way.settings.user_agent;
            if way.kept.is_none() {
                let answer =
                    http::exchange(&mut tls, user_agent, "GET", &host_header, target, &headers, b"", MAX_ANSWER).await;
                return (answer.map_err(|e| Missed::words(e.to_string())), None);
            }
            match http::exchange_keep(*tls, user_agent, "GET", &host_header, target, &headers, b"", MAX_ANSWER).await {
                Ok((response, back)) => (Ok(response), back.map(|tls| Conn::One(Box::new(tls)))),
                Err(e) => (Err(Missed::words(e.to_string())), None),
            }
        }
    }
}
