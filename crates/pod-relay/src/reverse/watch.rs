//! How a node finds that the link to its relay is dead. The node pings the
//! relay, and each frame of the relay is life. A link on which nothing came
//! for the permitted intervals is lost, also before the first Pong: a node
//! whose link died in its first seconds has no other sign of it, as its
//! socket has no idle bound, and its operators would wait for ever.
//!
//! A relay can answer no Ping at all, and an idle link to it looks dead. So
//! while no Pong of the relay was ever seen, each link that ends this way
//! makes the wait on the next one [`GROWS`] times longer: such a relay costs
//! an idle node a few new links in an hour, and not one each 40 s. The first
//! Pong ends that for as long as the node runs.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use pod_ws::SessionError;
use pod_ws::session::RelaySession;
use tokio::io::{AsyncRead, AsyncWrite};

/// How much longer the wait gets with each link that ended with no Pong.
const GROWS: u32 = 4;
/// How often the wait grows at most: 1024 times 30 s is more than 8 h.
const GROWS_MOST: u32 = 5;

/// The line of a relay that answered no Ping.
pub(super) const ANSWERS_NOTHING: &str = "the relay answered no ping of this node: until it answers one, the node \
                                          waits longer before it takes a silent link for a dead one";

/// What a node knows of the Pongs of one relay, across its links.
#[derive(Debug, Default)]
pub(super) struct Answers {
    /// A Pong of the relay came.
    seen: AtomicBool,
    /// The links that ended silent while none had come.
    silent: AtomicU32,
    said: AtomicBool,
}

impl Answers {
    /// Ping the relay on `session` each `every`, until nothing came from it
    /// for the permitted intervals in a row, or a Ping could not go out: why
    /// the link is lost. `RelaySession::read_frame` must run meanwhile.
    pub async fn lost<S>(&self, session: &RelaySession<S>, every: Duration, allowed: u32) -> SessionError
    where
        S: AsyncRead + AsyncWrite,
    {
        let mut heard = session.frames_received();
        let (mut sent, mut missed) = (0u64, 0u32);
        loop {
            tokio::time::sleep(every).await;
            if session.pongs_received() > 0 {
                self.seen.store(true, Ordering::SeqCst);
            }
            let now = session.frames_received();
            if now > heard {
                heard = now;
                missed = 0;
            } else if sent > 0 {
                missed = missed.saturating_add(1);
            }
            if missed >= self.permitted(allowed) {
                if !self.seen.load(Ordering::SeqCst) {
                    self.silent.fetch_add(1, Ordering::SeqCst);
                }
                let quiet = every.as_secs().saturating_mul(missed.into());
                return SessionError::Dead(format!(
                    "nothing from the relay for {quiet} s, pings unanswered: the connection is dead"
                ));
            }
            sent += 1;
            if let Err(e) = session.send_ping(&sent.to_be_bytes()).await {
                return e.context("sending a ping to the relay failed");
            }
        }
    }

    /// The silent intervals that end a link now, `allowed` at a relay that
    /// answers.
    fn permitted(&self, allowed: u32) -> u32 {
        if self.seen.load(Ordering::SeqCst) {
            return allowed;
        }
        let times = self.silent.load(Ordering::SeqCst).min(GROWS_MOST);
        allowed.saturating_mul(GROWS.pow(times))
    }

    /// The line of a relay that answers nothing, once, after a link that
    /// ended so.
    pub fn line(&self) -> Option<&'static str> {
        let silent = self.silent.load(Ordering::SeqCst) > 0 && !self.seen.load(Ordering::SeqCst);
        (silent && !self.said.swap(true, Ordering::SeqCst)).then_some(ANSWERS_NOTHING)
    }
}
