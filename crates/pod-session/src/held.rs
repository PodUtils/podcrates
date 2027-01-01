//! The held link: one session of the layer to a server that is not a relay
//! of podssh, held for as long as the process runs. The server speaks the
//! layer of `docs/wire.md` (wire version 1) over one WebSocket.
//!
//! - Each end pings an idle link each [`PING_EVERY`] (`PING`, `PONG` of the
//!   layer), and a link with nothing heard for [`DEAD_AFTER`] is lost.
//! - After a loss, each new dial waits a random time up to
//!   [`Held::jitter`], so that many nodes that lost one server do not come
//!   back in step; a failed dial waits the backoff of `pod-core`, which
//!   has its own random factor.
//! - The session resumes by its offsets and its replay buffer (the
//!   sequence numbers and the replay window of the layer): no byte is lost
//!   or repeated across links, and so no frame of [`frames`].
//! - The headers of each upgrade come from files or from a command
//!   ([`upgrade`]), read again for each dial ([`ws`]). The way out (a
//!   CONNECT proxy, a private CA) is the caller's `pod_ws::Way`.
//! - A local socket carries frames ([`frames`]); the socket, its mode and
//!   its check of the peer's user are the caller's (`pod-link`'s unix
//!   carrier binds with the mode 0600 and takes the same user only).
//!
//! The command (`podssh link`) stays in podssh: it maps [`HeldEnd`] to an
//! exit code with [`HeldEnd::exit_code`] (69 for a link lost past the
//! wait, 77 for a refusal of the upgrade, 78 for a credential that cannot
//! be used).
//!
//! A server that forgets its sessions when it restarts ends the session
//! (`GiveUp::UnknownSession`, exit 69); the frames in flight are then the
//! application's to send again on a new session.

pub mod frames;
pub mod upgrade;
pub mod ws;

use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::Settings;
use crate::client::{self, Outcome};
use crate::early::Early;
use crate::pump::{End, Ended, GiveUp};
use crate::resume::{self, Next, Note};
use crate::secret::{Entropy, OsEntropy};

/// A `PING` goes out on an idle link after this long.
pub const PING_EVERY: Duration = Duration::from_secs(25);
/// A link with nothing heard for three pings is lost.
pub const DEAD_AFTER: Duration = Duration::from_secs(75);
/// The longest random wait before a dial after a loss.
pub const JITTER: Duration = Duration::from_secs(1);

/// What a held link keeps and waits for.
#[derive(Debug, Clone, Copy)]
pub struct Held {
    /// The settings of the layer: [`Held::settings`] by default.
    pub settings: Settings,
    /// The longest random wait before each dial after a loss.
    pub jitter: Duration,
    /// How long the first link may take, its failed dials and their
    /// backoff included.
    pub first_wait: Duration,
}

impl Default for Held {
    fn default() -> Self {
        Held { settings: Held::settings(), jitter: JITTER, first_wait: resume::RESUME_DEADLINE }
    }
}

impl Held {
    /// The settings of the layer for a held link: the heartbeat of
    /// [`PING_EVERY`] and [`DEAD_AFTER`], and a far end that must speak the
    /// layer.
    pub fn settings() -> Settings {
        Settings { ping_every: PING_EVERY, dead_after: DEAD_AFTER, require_layer: true, ..Settings::default() }
    }
}

/// How a held link ended.
#[derive(Debug)]
pub enum HeldEnd {
    /// The session ended at either side, with a `CLOSE`.
    Ended(Outcome),
    /// No link, or no new link, carried the session: why.
    Failed(Failure),
}

impl HeldEnd {
    /// The exit code of a command: 0 for an end of the session, else the
    /// code of the failure's class.
    pub fn exit_code(&self) -> u8 {
        match self {
            HeldEnd::Ended(_) => 0,
            HeldEnd::Failed(failure) => failure.class.exit_code(),
        }
    }
}

/// Whether a failed dial ends the held link: a refusal or a credential
/// that cannot be used. Each other failure is worth another dial.
fn stops(class: Class) -> bool {
    matches!(
        class,
        Class::Refused
            | Class::Revoked
            | Class::Config
            | Class::Usage
            | Class::Policy
            | Class::Permission
            | Class::Unsupported
    )
}

/// A random wait in `[0, most]`. With no random bytes, half of `most`.
pub fn jitter(most: Duration, entropy: &mut dyn Entropy) -> Duration {
    let mut bytes = [0u8; 8];
    if entropy.fill(&mut bytes).is_err() {
        return most / 2;
    }
    let most_us = most.as_micros().min(u128::from(u64::MAX)) as u64;
    Duration::from_micros(u64::from_le_bytes(bytes) % most_us.saturating_add(1))
}

/// The first link: dials with the backoff until one works, a dial that
/// [`stops`] fails, or `wait` passes.
async fn first_link<L, D, F, N>(dial: &D, wait: Duration, note: &mut N) -> Result<L, Failure>
where
    D: Fn() -> F,
    F: Future<Output = Result<L, Failure>>,
    N: FnMut(Note),
{
    let deadline = tokio::time::Instant::now() + wait;
    let mut attempt = 0u32;
    loop {
        attempt += 1;
        let failure = match tokio::time::timeout_at(deadline, dial()).await {
            Ok(Ok(link)) => return Ok(link),
            Ok(Err(failure)) if stops(failure.class) => return Err(failure),
            Ok(Err(failure)) => failure,
            Err(_) => return Err(past(wait, "the dial did not end")),
        };
        let pause = pod_core::backoff::backoff(attempt);
        if tokio::time::Instant::now() + pause >= deadline {
            return Err(past(wait, &failure.chain()));
        }
        note(Note::Retry { why: failure.chain(), wait: pause });
        tokio::time::sleep(pause).await;
    }
}

fn past(wait: Duration, why: &str) -> Failure {
    Failure::new(
        Stage::Session,
        Class::Unavailable,
        format!("no link to the server within {} s: {why}", wait.as_secs()),
    )
}

/// Hold the session between `app` and the server until it ends. `dial`
/// gives each new link ([`ws::WsDial::link`] for a WebSocket); `note` hears
/// of each retry, loss and resume.
pub async fn run<L, D, F, A, N>(held: &Held, dial: D, app: A, mut note: N) -> HeldEnd
where
    L: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    D: Fn() -> F,
    F: Future<Output = Result<L, Failure>>,
    A: AsyncRead + AsyncWrite + Unpin + Send,
    N: FnMut(Note),
{
    // One start: the bytes that go with it go once.
    let mut app = Early::new(app);
    let first = match app.beside(first_link(&dial, held.first_wait, &mut note)).await {
        Ok(link) => link,
        Err(failure) => return HeldEnd::Failed(failure),
    };
    let client = match client::start_early(first, held.settings, &mut OsEntropy, app.first(&held.settings)).await {
        Ok(client) => client,
        Err(e) => return HeldEnd::Failed(e.into()),
    };
    app.went(app.first(&held.settings).len());
    // The dial that ended the resumes, for its class.
    let stopped: Arc<Mutex<Option<Failure>>> = Arc::default();
    let connect = |_: &Ended| {
        let pause = jitter(held.jitter, &mut OsEntropy);
        let next = dial();
        let stopped = stopped.clone();
        async move {
            tokio::time::sleep(pause).await;
            match next.await {
                Ok(link) => Next::Link(link),
                Err(failure) if stops(failure.class) => {
                    let why = failure.chain();
                    *stopped.lock().unwrap_or_else(|e| e.into_inner()) = Some(failure);
                    Next::Stop(why)
                }
                Err(failure) => Next::Retry(failure.chain()),
            }
        }
    };
    // On the heap: the layer's future is large in a debug build.
    let outcome = Box::pin(resume::run(client, app, connect, &mut note, &mut OsEntropy)).await;
    let refused = stopped.lock().unwrap_or_else(|e| e.into_inner()).take();
    ended(outcome, refused)
}

/// The end of a held link from the outcome of its session.
fn ended(outcome: Outcome, refused: Option<Failure>) -> HeldEnd {
    let failure = match outcome {
        Outcome::Layer(Ended { end: End::GaveUp(gave_up), .. }) => match (gave_up.cause, refused) {
            (GiveUp::ByteLimit { .. }, _) => Failure::new(Stage::Session, Class::Policy, gave_up.reason),
            (GiveUp::Stopped, Some(failure)) => failure,
            (GiveUp::Refused | GiveUp::Stopped, _) => Failure::new(Stage::Session, Class::Refused, gave_up.reason),
            (GiveUp::UnknownSession | GiveUp::WindowEnded, _) => {
                Failure::new(Stage::Session, Class::Unavailable, gave_up.reason)
            }
        },
        Outcome::Layer(Ended { end: End::Broken(e), .. }) => e.into(),
        Outcome::Layer(Ended { end: end @ End::Lost(_), .. }) => {
            Failure::new(Stage::Session, Class::Unavailable, end.loss())
        }
        outcome => return HeldEnd::Ended(outcome),
    };
    HeldEnd::Failed(failure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pump::GaveUp;

    fn gave_up(cause: GiveUp) -> Outcome {
        let end = End::GaveUp(GaveUp { cause, reason: "words".into() });
        Outcome::Layer(Ended { end, received: 0, sent: 0 })
    }

    #[test]
    fn a_lost_link_is_69_a_refusal_77_and_a_bad_credential_78() {
        assert_eq!(ended(gave_up(GiveUp::WindowEnded), None).exit_code(), 69);
        assert_eq!(ended(gave_up(GiveUp::UnknownSession), None).exit_code(), 69);
        assert_eq!(ended(gave_up(GiveUp::Refused), None).exit_code(), 77);
        let refused = Failure::new(Stage::WebSocket, Class::Refused, "403");
        assert_eq!(ended(gave_up(GiveUp::Stopped), Some(refused)).exit_code(), 77);
        let bad = Failure::new(Stage::WebSocket, Class::Config, "the file of the header");
        assert_eq!(ended(gave_up(GiveUp::Stopped), Some(bad)).exit_code(), 78);
        let closed = Outcome::Layer(Ended { end: End::LocalEnd, received: 0, sent: 0 });
        assert_eq!(ended(closed, None).exit_code(), 0);
    }

    #[test]
    fn a_jitter_stays_in_its_band_and_no_random_bytes_give_half() {
        for _ in 0..100 {
            assert!(jitter(Duration::from_millis(50), &mut OsEntropy) <= Duration::from_millis(50));
        }
        struct Empty;
        impl Entropy for Empty {
            fn fill(&mut self, _: &mut [u8]) -> Result<(), crate::NoRandom> {
                Err(crate::NoRandom)
            }
        }
        assert_eq!(jitter(Duration::from_secs(2), &mut Empty), Duration::from_secs(1));
    }
}
