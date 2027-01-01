//! A connection that a client opens ahead of its login: its token, its
//! `Origin` and its target are checked at the upgrade, and its target is dialed
//! at its first data. Until then it holds no slot of the open connections and
//! nothing of the target.
//!
//! The client asks with [`ASKED`] in the query of the upgrade, and the server
//! says with [`HEADER`] in its 101 that it waits. A server that does not wait
//! gives no such header and dials at once.

use std::time::Duration;

use pod_core::http1::Request;
use pod_core::{Class, Failure};
use pod_ws::close::code;
use pod_ws::frame::OPCODE_CLOSE;
use pod_ws::{First, RelaySession};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::{sleep, timeout};

use crate::carry::{Ended, STOPS, Times, cut, word};
use crate::code::Code;
use crate::quiet::{self, Room};
use crate::stall::Held;

/// The option of the query, as the relays have it.
const ASKED: &str = "dial=lazy";

/// The header of the 101 of a server that waits.
pub(crate) const HEADER: (&str, &str) = ("X-Podportal-Dial", "lazy");

/// The most bytes of one read of a client that waits: it sends pongs.
pub(crate) const READ: usize = 1024;

/// The reason of the Close for a connection that waited for its longest time.
pub(crate) const OVER: &str = "ahead_over";

/// Whether the request asks for a dial at the first data.
pub(crate) fn asked(head: &Request) -> bool {
    head.target.split_once('?').is_some_and(|(_, query)| query.split('&').any(|part| part == ASKED))
}

/// Until the first data of the client, which stays in the session. `Err`: the
/// connection ended before it. Data that is here wins over a stop and over the
/// end of `life`.
pub(crate) async fn wait<S>(
    session: &RelaySession<S>,
    times: Times,
    life: Duration,
    room: &Room,
    stopped: impl Future<Output = ()>,
) -> Result<(), Ended>
where
    S: AsyncRead + AsyncWrite,
{
    // No write to a target waits.
    let held = Held::default();
    tokio::select! {
        biased;
        first = session.first_data() => match first {
            Ok(First::Data) => Ok(()),
            Ok(First::Closed) => {
                let _ = session.send_close(code::NORMAL, "").await;
                Err(Ended { why: "client_closed", failure: None })
            }
            Err(lost) => Err(failed(lost.into())),
        },
        lost = session.watch_liveness(times.ping, u32::MAX) => Err(failed(lost.into())),
        stalled = quiet::dead(session, &held, times.dead, room) => Err(cut(session, times, stalled).await),
        () = stopped => {
            leave(session, times.close, code::GOING_AWAY, STOPS).await;
            Err(Ended { why: "stopped", failure: None })
        }
        () = sleep(life) => {
            leave(session, times.close, code::GOING_AWAY, OVER).await;
            Err(Ended { why: OVER, failure: None })
        }
    }
}

/// End a session whose target was not reached: the Close has the word of
/// `why`. A full server and a process that changed are worth a second try.
pub(crate) async fn refuse<S>(session: &RelaySession<S>, limit: Duration, why: Code)
where
    S: AsyncRead + AsyncWrite,
{
    let code = if why.class() == Class::TempFail { code::TRY_LATER } else { code::ERROR };
    leave(session, limit, code, why.name()).await;
}

fn failed(failure: Failure) -> Ended {
    Ended { why: word(&failure), failure: Some(failure) }
}

/// Send the Close, and read until the answer comes or `limit` passed: a socket
/// that closes with unread bytes is reset, and the client could lose the Close.
async fn leave<S>(session: &RelaySession<S>, limit: Duration, code: u16, reason: &str)
where
    S: AsyncRead + AsyncWrite,
{
    let _ = timeout(limit, async {
        let _ = session.send_close(code, reason).await;
        while session.read_frame().await.is_ok_and(|frame| frame.opcode != OPCODE_CLOSE) {}
    })
    .await;
}

#[cfg(test)]
#[path = "ahead_tests.rs"]
mod tests;
