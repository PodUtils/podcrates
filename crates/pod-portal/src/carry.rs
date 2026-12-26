//! The life of one open WebSocket: the copy both ways, the pings, the end of
//! a dead client and the Close of a stop. It runs over any streams, so that
//! its tests need no socket and no real time.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_ws::close::code;
use pod_ws::frame::OPCODE_CLOSE;
use pod_ws::{Copying, RelaySession, Tally, bridge_with};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};

use crate::quiet::{self, Room};
use crate::stall::{self, Held, Up, Watched};

/// The most bytes of one read of a target, and so of one message: a bulk
/// copy is not cut in small pieces.
pub(crate) const CHUNK: usize = 256 * 1024;

/// The reason of the Close of a stop.
pub(crate) const STOPS: &str = "the server stops";

/// The reason of the Close for a target that takes no bytes.
const STALLS: &str = "the target takes no bytes";

/// The word of a connection whose target acknowledged no byte for
/// [`Times::stall`].
pub(crate) const STALLED: &str = "target_stalled";

/// The times of one connection.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Times {
    pub(crate) ping: Duration,
    /// The bound of a silent client. The session has no idle bound of its own.
    pub(crate) dead: Duration,
    pub(crate) stall: Duration,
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
/// until one of them ends, the client is silent for `dead`, the target takes no byte for `stall`, or `drain` passed after
/// `stopped`. `room` holds the bytes of a client that is read while its target
/// takes nothing.
pub(crate) async fn carry<S, I>(
    session: &RelaySession<S>,
    up: I,
    counts: &dyn Tally,
    times: Times,
    room: &Room,
    stopped: impl Future<Output = ()>,
) -> Ended
where
    S: AsyncRead + AsyncWrite + Send,
    I: Up,
{
    // Whether the first Close was the client's, and the arrival of its Close.
    let client_first = AtomicBool::new(false);
    let closed = Notify::new();
    let stopping = AtomicBool::new(false);
    let held = Held::default();
    let up = Watched::new(up, times.stall, &held);
    let how = Copying { chunk: CHUNK, linger: Some(times.linger) };
    let copied = bridge_with(session, up, how, counts, |_| {
        client_first.store(!session.close_sent(), Ordering::SeqCst);
        closed.notify_one();
    });
    let pinged = async {
        // The pings alone, with no count of the missed answers: while the
        // target takes no bytes, the client is not read, and the count says
        // nothing. `quiet` finds a dead client. The pings go on in that
        // time: a client that counts each byte as life can wait for a target
        // that stands still, and find a dead network.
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
    let stuck = async {
        held.stalled.notified().await;
        let _ = timeout(times.close, async {
            let _ = session.send_close(code::ERROR, STALLS).await;
            // The client was not read while the target took nothing. A
            // socket that closes with unread bytes is reset, and the client
            // could lose the Close.
            while session.read_frame().await.is_ok_and(|frame| frame.opcode != OPCODE_CLOSE) {}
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
        lost = pinged => {
            let failure = Failure::from(lost);
            Ended { why: word(&failure), failure: Some(failure) }
        }
        stalled = quiet::dead(session, &held, times.dead, room) => cut(session, times, stalled).await,
        () = stuck => {
            let failure = Failure::new(Stage::Connect, Class::Timeout, stall::words(times.stall));
            Ended { why: STALLED, failure: Some(failure) }
        }
        () = told => Ended { why: "stopped", failure: None },
    }
}

/// The word of a client that is dead, and the reason of its Close: a client that
/// stood still and goes on sees that its session was cut.
const DEAD: &str = "client_dead";

/// End the session of a dead client, with a Close that it can still read.
/// `stalled` is what [`quiet::dead`] gave.
pub(crate) async fn cut<S>(session: &RelaySession<S>, times: Times, stalled: bool) -> Ended
where
    S: AsyncRead + AsyncWrite,
{
    let _ = timeout(times.close, session.send_close(code::GOING_AWAY, DEAD)).await;
    let failure = Failure::new(Stage::WebSocket, Class::Timeout, quiet::words(times.dead, stalled));
    Ended { why: DEAD, failure: Some(failure) }
}

/// The word of a failure of the copy, by its stage and its class.
pub(crate) fn word(failure: &Failure) -> &'static str {
    match (failure.stage, failure.class) {
        (Stage::WebSocket, Class::Timeout) => DEAD,
        (Stage::WebSocket, Class::Protocol) => "client_broke_the_protocol",
        (Stage::WebSocket, Class::Policy) => "message_too_large",
        (Stage::WebSocket, _) => "client_lost",
        (_, Class::Timeout) => STALLED,
        _ => "target_lost",
    }
}

#[cfg(test)]
#[path = "carry_tests.rs"]
mod tests;
