//! A sealed hello over a stream that the caller opened (a relay session to
//! an IRC server, for example). Only one hello goes on a given stream, so
//! a hello that fails ends the stream: the caller opens a new one and calls
//! again, and the list that the failure kept (the server's retry configs,
//! or none after a refusal) decides that call.

use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use rustls::client::EchStatus;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::Instant;

use super::cache::{self, Cache, Lookup, Why};
use super::road::{Next, READ_WITHIN, SEALED_WAIT, after, strict_failure};
use super::{Mode, Outcome, Records, asks, config};
use crate::context::Context;
use crate::trust::Trust;

/// Where a sealed hello goes over a given stream, and how.
pub struct OverRoute<'a> {
    /// The name that TLS checks, and that ECH seals.
    pub server_name: &'a str,
    pub trust: &'a Trust,
    /// The read of the name's HTTPS record (the stream is not used for it).
    pub records: &'a dyn Records,
    /// The bound of the handshake.
    pub limit: Duration,
    /// The protocols offered by ALPN.
    pub alpn: &'a [&'a [u8]],
}

/// A TLS client over `stream` in the mode of the context's ECH, with the
/// list that its cache holds for the name or reads for it.
///
/// - Where ECH does not ask for the name, or where the name has no list
///   under `on`, the hello is plain, as [`Context::connect_over_alpn`]
///   makes it: no byte went before.
/// - Under `strict`, a name with no list is a [`crate::StrictRefused`], and
///   no byte goes on the stream.
/// - A sealed hello that fails ends the stream. A refusal that sent retry
///   configs keeps them for the next call, a refusal with none leaves the
///   name alone for 5 minutes, and the failure says so.
pub async fn open_over<S>(
    context: &Context,
    stream: S,
    route: &OverRoute<'_>,
) -> Result<tokio_rustls::client::TlsStream<S>, Failure>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    open_over_with(context, &context.ech.cache, context.ech.mode(), stream, route).await
}

/// [`open_over`] in `mode` with the lists of `cache`, as a test holds them.
pub async fn open_over_with<S>(
    context: &Context,
    cache: &Cache,
    mode: Mode,
    stream: S,
    route: &OverRoute<'_>,
) -> Result<tokio_rustls::client::TlsStream<S>, Failure>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let name = route.server_name;
    if !asks(mode, name, route.trust) {
        return plain(context, stream, route).await;
    }
    let (records, within) = (route.records, route.limit.min(READ_WITHIN));
    let read = move || records.ech_list(name, Instant::now() + within);
    let list = match cache.lookup(name, read).await {
        Lookup::List(list) => list,
        Lookup::None(Why::NotPublished) => return unsealed(context, mode, stream, route, Outcome::NotPublished).await,
        Lookup::None(Why::ReadFailed(why)) => {
            return unsealed(context, mode, stream, route, Outcome::ReadFailed(why)).await;
        }
        Lookup::None(Why::Cooled) => return unsealed(context, mode, stream, route, Outcome::Cooled).await,
    };
    let config = match config::sealed(context, route.trust, name, &list, route.alpn) {
        Ok(config) => config,
        Err(why) => {
            cache.refused(name);
            return unsealed(context, mode, stream, route, Outcome::Refused(why)).await;
        }
    };
    let server = crate::wrap::server_name(name)?;
    let wait = route.limit.min(SEALED_WAIT);
    let connector = tokio_rustls::TlsConnector::from(config);
    let why = match tokio::time::timeout(wait, connector.connect(server, stream)).await {
        Err(_) => {
            cache.refused(name);
            format!("no answer to the sealed hello within {} s", wait.as_secs())
        }
        Ok(Err(e)) => match after(&e, context.words()) {
            Next::Retry(configs) => {
                cache.remember(name, configs, cache::NO_TTL);
                "the server refused it and sent retry configs, which the next call uses".to_string()
            }
            Next::Refused(why) => {
                cache.refused(name);
                why
            }
        },
        Ok(Ok(tls)) if tls.get_ref().1.ech_status() == EchStatus::Accepted => {
            context.ech.note(name, Outcome::Sealed { retried: false });
            return Ok(tls);
        }
        Ok(Ok(_)) => {
            cache.refused(name);
            "the server did not confirm the sealed hello".to_string()
        }
    };
    context.ech.note(name, Outcome::Refused(why.clone()));
    Err(Failure::new(
        Stage::Tls,
        Class::Unavailable,
        format!("{name}: the sealed hello failed ({why}); the stream ended, so open a new one"),
    ))
}

/// What follows a name that goes unsealed with no byte sent: a plain hello
/// over the stream, but in `strict`.
async fn unsealed<S>(
    context: &Context,
    mode: Mode,
    stream: S,
    route: &OverRoute<'_>,
    outcome: Outcome,
) -> Result<tokio_rustls::client::TlsStream<S>, Failure>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    if mode == Mode::Strict {
        return Err(strict_failure(context, route.server_name, &outcome));
    }
    context.ech.note(route.server_name, outcome);
    plain(context, stream, route).await
}

async fn plain<S>(
    context: &Context,
    stream: S,
    route: &OverRoute<'_>,
) -> Result<tokio_rustls::client::TlsStream<S>, Failure>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    context.connect_over_alpn(stream, route.server_name, route.trust, route.alpn, route.limit).await
}
