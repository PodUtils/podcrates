//! The life of one open WebSocket: the copy both ways, the pings, the end of
//! a dead client and the Close of a stop. It runs over any streams, so that
//! its tests need no socket and no real time.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_ws::close::code;
use pod_ws::{Copying, RelaySession, Tally, bridge_with};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};

/// The most bytes of one read of a target, and so of one message: a bulk
/// copy is not cut in small pieces.
pub(crate) const CHUNK: usize = 256 * 1024;

/// The reason of the Close of a stop.
const STOPS: &str = "the server stops";

/// The times of one connection.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Times {
    pub(crate) ping: Duration,
    pub(crate) linger: Duration,
    pub(crate) drain: Duration,
    pub(crate) close: Duration,
}

/// How a connection ended: one word, and the failure where there is one.
#[derive(Debug)]
pub(crate) struct Ended {
    pub(crate) why: &'static str,
    pub(crate) failure: Option<Failure>,
}

/// Copy between the session of a client and the stream `up` of its target
/// until one of them ends, the client is silent for the idle bound of the
/// session, or `drain` passed after `stopped`.
pub(crate) async fn carry<S, I>(
    session: &RelaySession<S>,
    up: I,
    counts: &dyn Tally,
    times: Times,
    stopped: impl Future<Output = ()>,
) -> Ended
where
    S: AsyncRead + AsyncWrite + Send,
    I: AsyncRead + AsyncWrite + Send,
{
    // Whether the first Close was the client's, and the arrival of its Close.
    let client_first = AtomicBool::new(false);
    let closed = Notify::new();
    let stopping = AtomicBool::new(false);
    let how = Copying { chunk: CHUNK, linger: Some(times.linger) };
    let copied = bridge_with(session, up, how, counts, |_| {
        client_first.store(!session.close_sent(), Ordering::SeqCst);
        closed.notify_one();
    });
    let pinged = async {
        // The pings alone, with no count of the missed answers: while the
        // target takes no bytes, the client is not read, and its silence says
        // nothing. A read that waits past the idle bound finds a dead client.
        let lost = session.watch_liveness(times.ping, u32::MAX).await;
        // The bytes that came before the loss still go to the target.
        sleep(times.linger).await;
        lost
    };
    let told = async {
        stopped.await;
        sleep(times.drain).await;
        stopping.store(true, Ordering::SeqCst);
        let _ = timeout(times.close, async {
            let _ = session.send_close(code::GOING_AWAY, STOPS).await;
            closed.notified().await;
        })
        .await;
    };
    tokio::select! {
        copied = copied => match copied {
            _ if stopping.load(Ordering::SeqCst) => Ended { why: "stopped", failure: None },
            Ok(()) if client_first.load(Ordering::SeqCst) => Ended { why: "client_closed", failure: None },
            Ok(()) => Ended { why: "target_closed", failure: None },
            // The client closed, and left before the last bytes of the target.
            Err(_) if client_first.load(Ordering::SeqCst) => Ended { why: "client_closed", failure: None },
            Err(failure) => Ended { why: word(&failure), failure: Some(failure) },
        },
        lost = pinged => Ended { why: "client_lost", failure: Some(Failure::from(lost)) },
        () = told => Ended { why: "stopped", failure: None },
    }
}

/// The word of a failure of the copy, by its stage and its class.
fn word(failure: &Failure) -> &'static str {
    match (failure.stage, failure.class) {
        (Stage::WebSocket, Class::Timeout) => "client_dead",
        (Stage::WebSocket, Class::Protocol) => "client_broke_the_protocol",
        (Stage::WebSocket, Class::Policy) => "message_too_large",
        (Stage::WebSocket, _) => "client_lost",
        _ => "target_lost",
    }
}

#[cfg(test)]
#[path = "carry_tests.rs"]
mod tests;
