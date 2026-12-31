//! The look at an open stream: whether the server still lives, while this end
//! listens, and whether the target has the first bytes.
//!
//! The server pings also while a target takes no byte (`--ping`, 20 s), so its
//! silence is a dead network, however long a write waits. This end pings too:
//! an entry in front can end a connection that is quiet.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use pod_ws::wake::{Reading, TICK, Wake};
use tokio::sync::watch;
use tokio::time::{Instant, sleep, timeout};

use crate::Error;
use crate::target::Session;

/// A server that was silent for this time gets a ping.
pub(crate) const PING: Duration = Duration::from_secs(20);

/// The time between two looks: many streams of one process must cost nothing.
const LOOK: Duration = Duration::from_secs(5);

/// The payload of a ping behind the first message. The server answers it when
/// it wrote that message to the connection of the target, and not before.
const REACHED: &[u8] = b"reached";

/// The time for the last bytes of a caller that is gone, while none moves.
const LEFT: Duration = Duration::from_secs(5);

/// The state of one session of a stream, which its copy writes and its look
/// reads.
#[derive(Default)]
pub(crate) struct Look {
    /// Since when this end waits for a message. While the caller takes no
    /// bytes, nobody listens, and the silence is of this end.
    listens: Mutex<Option<Instant>>,
    /// The first message went.
    behind: AtomicBool,
    reached: AtomicBool,
    /// The messages that went.
    pub(crate) went: AtomicU64,
}

impl Look {
    pub(crate) fn listens(&self, listens: bool) {
        *self.listens.lock().unwrap_or_else(PoisonError::into_inner) = listens.then(Instant::now);
    }

    fn since(&self) -> Option<Instant> {
        *self.listens.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The first message went: ask whether it arrived.
    pub(crate) async fn first_went(&self, session: &Session) -> Result<(), pod_ws::SessionError> {
        self.behind.store(true, Ordering::SeqCst);
        session.send_ping(REACHED).await
    }

    /// Whether the target has the first message. The session keeps the last
    /// pongs alone, so each look reads them.
    pub(crate) fn reached(&self, session: &Session) -> bool {
        if session.take_pongs().iter().any(|(payload, _)| payload == REACHED) {
            self.reached.store(true, Ordering::SeqCst);
        }
        self.reached.load(Ordering::SeqCst)
    }

    /// A ping that waits for no room. It goes later where there is none.
    async fn ping(&self, session: &Session) {
        // It can take the place of the ping behind the first message.
        let payload = if self.behind.load(Ordering::SeqCst) { REACHED } else { b"" };
        let _ = timeout(Duration::ZERO, session.send_ping(payload)).await;
    }

    /// Until the server was silent for `idle` while this end listened.
    pub(crate) async fn silent(&self, session: &Session, idle: Option<Duration>) -> Error {
        let look = idle.map_or(LOOK, |idle| LOOK.min(idle / 4));
        let (mut from, mut asked) = (Instant::now(), Instant::now());
        loop {
            // The next tick of the clocks is due after a look, not after a TICK.
            let (now, more) = (Reading::now(), look.saturating_sub(TICK));
            let mut wake = Wake::new(Reading { at: now.at + more, wall: now.wall + more, ..now });
            sleep(look).await;
            self.reached(session);
            let now = Instant::now();
            // The host slept: the server gets its whole time again.
            let slept = wake.tick(Reading::now()).is_some();
            if slept {
                from = now;
            }
            let heard = session.last_heard().max(from);
            if slept || now - heard.max(asked) >= PING {
                asked = now;
                self.ping(session).await;
            }
            let quiet = self.since().map(|since| now - heard.max(since));
            if let (Some(quiet), Some(idle)) = (quiet, idle)
                && quiet >= idle
            {
                return Error::lost(format!("the server was silent for {} s", quiet.as_secs()));
            }
        }
    }

    /// Until the caller dropped its stream and no message went for [`LEFT`]: a
    /// target that takes no bytes must not hold a connection that nobody needs.
    pub(crate) async fn left(&self, gone: &mut watch::Receiver<()>) {
        // Nothing is ever sent: the wait ends with the sender.
        while gone.changed().await.is_ok() {}
        loop {
            let went = self.went.load(Ordering::SeqCst);
            sleep(LEFT).await;
            if self.went.load(Ordering::SeqCst) == went {
                return;
            }
        }
    }
}
#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
