//! HTTP/2 at the TLS listener (RFC 9113, RFC 8441), for a client that chose
//! `h2` by ALPN: the SETTINGS offer extended CONNECT
//! (`SETTINGS_ENABLE_CONNECT_PROTOCOL`) and
//! [`STREAMS`](pod_relay_core::http2::STREAMS) streams at once, each with
//! its own window, so that a stream that a slow target holds full takes no
//! other stream's window. Each stream is one request of HTTP/1.1 to the
//! daemon's own router over a pipe in memory ([`stream`]), so that each road
//! keeps its own code, its token, its checks and its brake; what each
//! stream asks for is `pod_relay_core::http2`. A connection with no stream
//! for [`IDLE_MS`](pod_relay_core::http2::IDLE_MS) ends with a GOAWAY.

mod one;
mod stream;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bytes::Bytes;
use pod_core::Event;
use pod_relay_core::http2::{CONNECTION_WINDOW, IDLE_MS, STREAM_WINDOW, STREAMS};
use pod_relay_core::ssh::said::Of;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::conn::At;
use crate::{Daemon, HANDSHAKE, event};

/// How often a connection looks at its streams.
const TICK: Duration = Duration::from_secs(1);

/// What the loop of a connection met.
enum Next<T> {
    Stream(Option<T>),
    Tick,
}

/// A stream that the daemon serves, counted while it lasts.
struct Counted(Arc<AtomicUsize>);

impl Counted {
    fn of(open: &Arc<AtomicUsize>) -> Counted {
        open.fetch_add(1, Ordering::SeqCst);
        Counted(open.clone())
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Serve the connection of `tls`, whose TLS chose `h2`, until it ends.
pub(crate) async fn serve<S>(daemon: Arc<Daemon>, tls: S, at: At)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut builder = h2::server::Builder::new();
    builder
        .enable_connect_protocol()
        .max_concurrent_streams(STREAMS)
        .initial_window_size(STREAM_WINDOW)
        .initial_connection_window_size(CONNECTION_WINDOW);
    let handshake = builder.handshake::<_, Bytes>(tls);
    let Ok(Ok(mut connection)) = tokio::time::timeout(HANDSHAKE, handshake).await else { return };
    daemon.events.event(Event::info(event::H2, Of::client(at.from).line("h2")));
    let open = Arc::new(AtomicUsize::new(0));
    let idle = Duration::from_millis(IDLE_MS);
    let (mut quiet, mut closing) = (Duration::ZERO, false);
    loop {
        let next = tokio::select! {
            next = connection.accept() => Next::Stream(next),
            () = tokio::time::sleep(TICK), if !closing => Next::Tick,
        };
        let (request, respond) = match next {
            Next::Tick => {
                quiet = if open.load(Ordering::SeqCst) == 0 { quiet + TICK } else { Duration::ZERO };
                if quiet >= idle {
                    connection.graceful_shutdown();
                    closing = true;
                }
                continue;
            }
            Next::Stream(Some(Ok(accepted))) => accepted,
            // The connection ended or failed; its streams end with it.
            Next::Stream(_) => break,
        };
        let counted = Counted::of(&open);
        let (daemon, at) = (daemon.clone(), at.clone());
        tokio::spawn(async move {
            stream::serve(request, respond, daemon, at).await;
            drop(counted);
        });
    }
}
