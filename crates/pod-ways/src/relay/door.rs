//! The node's socket at one relay, as a door.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use pod_core::{BoxFuture, Event};
use pod_relay::Context;
use pod_relay::pair::Pair;
use pod_relay::reverse::framing::SessionId;
use pod_relay::reverse::node::Admit;
use pod_relay::reverse::{
    self, By, Exit, Handler, Layered, NodeConfig, Opening, PairEnd, Said, Settings, Step, Steps, Wire,
};
use pod_session::pipe::Pipe;
use pod_ws::Trust;
use tokio::sync::{mpsc, watch};

use super::{cause_of, cause_of_end, same_relay};
use crate::{Cause, Door, Facts, Miss, Open, Seen, Serving, Shared};

/// What a node joins its relay with.
#[derive(Clone)]
pub struct NodeWith {
    pub trust: Trust,
    /// The way out, the cache and the settings.
    pub ctx: Context,
    /// Bound on connecting.
    pub timeout: Duration,
    /// The node's settings. Its lines go to the sink of [`Settings::node`].
    pub settings: Settings,
    /// The label that the pair is stored under: a renewal writes its new end
    /// there, and a stop of the pair deletes it.
    pub label: Option<String>,
    /// TLS, except in the tests of an embedder.
    pub wire: Wire,
}

/// The pair of a node at one relay, as a door of [`crate::Stand`]. It connects
/// again by itself after each loss, and renews its pair in time. It ends with
/// [`Cause::Stopped`] when the relay says that the owner stopped the pair: in the
/// Close of its socket, at its next upgrade, or at a renewal.
pub struct RelayDoor {
    facts: Facts,
    with: NodeWith,
    /// The pair, with its end of now.
    pair: watch::Sender<Pair>,
    /// The relay can hold a socket of this door, which a new one replaces.
    held: AtomicBool,
    /// Another node of the pair took the name: this door never replaces a
    /// socket again, or two hosts with one pair throw each other out for ever.
    yields: AtomicBool,
}

/// The words of a door that another host took the name from.
const TAKEN: &str = "Another node of this pair took the name. This door does not take it back: it waits until the name \
                     is free. Give each host a pair of its own.";

impl RelayDoor {
    pub fn new(facts: Facts, pair: Pair, with: NodeWith) -> RelayDoor {
        let (held, yields) = (AtomicBool::new(false), AtomicBool::new(false));
        RelayDoor { facts, with, pair: watch::Sender::new(pair), held, yields }
    }

    /// Take `pair`, a new pair at the same relay: a door that stands takes it
    /// at once. For one that rests, call [`crate::Stand::renew`] then.
    pub fn renew(&self, pair: Pair) -> Result<(), String> {
        same_relay(&self.pair.borrow().relay, &pair.relay)?;
        self.held.store(false, Ordering::SeqCst);
        self.yields.store(false, Ordering::SeqCst);
        self.pair.send_replace(pair);
        Ok(())
    }

    /// The end of the pair, in milliseconds since the epoch.
    pub fn ends_ms(&self) -> i64 {
        self.pair.borrow().expires_ms
    }

    /// Run the node of `pair`, with its steps to a queue.
    fn run(&self, pair: Pair, shared: &Arc<Shared>) -> Running<'_> {
        let (tell, steps) = mpsc::unbounded_channel();
        let mut settings = self.with.settings.clone();
        settings.replace |= self.held.load(Ordering::SeqCst);
        settings.yields |= self.yields.load(Ordering::SeqCst);
        let given = std::mem::take(&mut settings.steps);
        settings.steps = Steps::new(move |step| {
            given.tell(step.clone());
            let _ = tell.send(step);
        });
        let handler = Arc::new(Sessions::of(shared));
        let node = Box::pin(async move {
            let lines = settings.node.clone();
            let say = move |line: String| lines.tell(Event::info("way.door", line));
            let mut config = NodeConfig {
                pair,
                label: self.with.label.clone(),
                trust: &self.with.trust,
                ctx: &self.with.ctx,
                timeout: self.with.timeout,
                settings,
                repair: None,
                wire: self.with.wire,
                say: Some(&say),
            };
            reverse::run(&mut config, handler, std::future::pending()).await
        });
        Running { node, steps, exit: None }
    }

    /// A step of the renewal, for the pair and the health of the door.
    fn renewed(&self, step: Step, seen: &Seen) {
        match step {
            Step::Renewed(ends_ms) => {
                // No news for the door that waits for a new pair.
                self.pair.send_if_modified(|pair| {
                    pair.expires_ms = ends_ms;
                    false
                });
                seen.renewal(Ok(()));
            }
            Step::NotRenewed(why) => seen.renewal(Err(why)),
            Step::Up | Step::Down { .. } => {}
        }
    }

    /// Why no client reaches the door, after a step down.
    fn down(&self, why: String, by: &By) -> Miss {
        match by {
            By::Pair(end) => Miss::Over(cause_of_end(*end), why),
            By::Replaced => {
                self.yields.store(true, Ordering::SeqCst);
                Miss::Over(Cause::Refused, TAKEN.into())
            }
            By::Held if self.yields.load(Ordering::SeqCst) => Miss::Over(Cause::Refused, TAKEN.into()),
            By::Held => Miss::Again(Cause::Refused, why),
            By::Connect(e) => Miss::Again(cause_of(e), why),
            By::Link => Miss::Again(Cause::Away, why),
        }
    }

    /// Why the node ended. A refusal by an HTTP status is no end of a pair,
    /// also after the time of its end: `end` is what a Close said.
    fn miss(&self, exit: Exit, end: Option<PairEnd>) -> Miss {
        let (cause, why) = match exit {
            Exit::Stopped => (Cause::Away, "The node stopped.".into()),
            Exit::NameInUse => {
                // The socket of another program now: never replaced.
                self.held.store(false, Ordering::SeqCst);
                (Cause::Refused, "Another node holds the name of the pair (409).".into())
            }
            Exit::PairStopped => return Miss::Over(Cause::Stopped, "The owner stopped the pair.".into()),
            Exit::PairExpired => (Cause::Refused, "The pair expired.".into()),
            Exit::Forbidden(why) => (Cause::Refused, why),
            Exit::Unusable(why) => (Cause::Config, why),
            Exit::NoReverseRoad(why) => (Cause::Away, why),
        };
        match end {
            Some(end) => Miss::Over(cause_of_end(end), why),
            None => Miss::Again(cause, why),
        }
    }
}

/// A node that runs, and its steps.
struct Running<'a> {
    node: BoxFuture<'a, Exit>,
    steps: mpsc::UnboundedReceiver<Step>,
    exit: Option<Exit>,
}

impl Running<'_> {
    /// The next step, or the end of the node after its last step.
    async fn next(&mut self) -> Result<Step, Exit> {
        if self.exit.is_none() {
            tokio::select! {
                biased;
                Some(step) = self.steps.recv() => return Ok(step),
                exit = &mut self.node => self.exit = Some(exit),
            }
        }
        match (self.steps.try_recv(), &mut self.exit) {
            (Ok(step), _) => Ok(step),
            (Err(_), exit) => Err(exit.take().unwrap_or(Exit::Stopped)),
        }
    }
}

impl Door for RelayDoor {
    fn facts(&self) -> &Facts {
        &self.facts
    }

    fn listen(&self, shared: Arc<Shared>, seen: Seen) -> BoxFuture<'_, Result<Serving<'_>, Miss>> {
        Box::pin(async move {
            let mut fresh = self.pair.subscribe();
            let pair = {
                let pair = fresh.borrow_and_update();
                pair.with_expiry(pair.expires_ms)
            };
            let mut node = self.run(pair, &shared);
            loop {
                match node.next().await {
                    Ok(Step::Up) => break,
                    // The stand waits, and says why.
                    Ok(Step::Down { why, by }) => return Err(self.down(why, &by)),
                    Ok(step) => self.renewed(step, &seen),
                    Err(exit) => return Err(self.miss(exit, None)),
                }
            }
            self.held.store(true, Ordering::SeqCst);
            let service = async move {
                // What the last Close said of the pair.
                let mut ended = None;
                loop {
                    let step = tokio::select! {
                        step = node.next() => step,
                        Ok(()) = fresh.changed() => {
                            return Miss::Again(Cause::Away, "The door takes its new pair.".into());
                        }
                    };
                    match step {
                        Ok(Step::Up) => {
                            ended = None;
                            seen.up();
                        }
                        Ok(Step::Down { why, by }) => {
                            let miss = self.down(why, &by);
                            match by {
                                By::Replaced => return miss,
                                By::Pair(end) => ended = Some(end),
                                _ => {}
                            }
                            seen.down(miss.cause(), miss.to_string());
                        }
                        Ok(step) => self.renewed(step, &seen),
                        Err(exit) => return self.miss(exit, ended),
                    }
                }
            };
            Ok(Box::pin(service) as Serving<'_>)
        })
    }
}

/// The sessions of the relay on the keeper of all doors.
struct Sessions(Layered<Target>);

impl Sessions {
    fn of(shared: &Shared) -> Sessions {
        // A window that the caller set stays.
        let given = shared.settings;
        let settings = if given.window.is_none() { given.on_the_pair() } else { given };
        Sessions(Layered::with_keeper(Target(shared.open.clone()), settings, shared.budget, shared.keeper.clone()))
    }
}

impl Handler for Sessions {
    type Stream = Pipe;

    fn open(&self, id: SessionId) -> Opening<Pipe> {
        self.0.open(id)
    }
    fn queue_bytes(&self) -> usize {
        self.0.queue_bytes()
    }
    // `liveness` stays here: a session keeps the features of its first link on
    // each road, so an offer of one relay must not take its heartbeat.
    fn window(&self, published: Option<usize>) {
        self.0.window(published);
    }
    fn limits_said(&self, said: Said) {
        self.0.limits_said(said);
    }
    fn backpressure(&self) {
        self.0.backpressure();
    }
}

/// The application of a new session.
struct Target(Open);

impl Handler for Target {
    type Stream = Pipe;

    fn open(&self, _id: SessionId) -> Opening<Pipe> {
        (self.0)(Box::new(|| true))
    }
    fn open_admitted(&self, _id: SessionId, admit: Admit) -> Opening<Pipe> {
        (self.0)(admit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pod_session::keep::Keeper;
    use tokio::io::AsyncReadExt;

    /// A session keeps the features of its first link on each road, so the
    /// liveness offer of one relay takes no heartbeat from it.
    #[tokio::test]
    async fn an_offer_of_a_relay_leaves_the_heartbeat_of_a_session() {
        let settings = pod_session::Settings::default();
        let open: Open = Arc::new(|_| Box::pin(async { Err("no target".to_string()) }));
        let keeper = Arc::new(Keeper::new(settings.resume_deadline));
        let sessions = Sessions::of(&Shared { keeper, open, settings, budget: 0 });
        sessions.liveness(Some(Duration::from_secs(300)));
        let mut link = sessions.open(SessionId::parse(&[b'a'; 32]).expect("an id")).await.expect("a link");
        let mut greeting = vec![0; 4096];
        let n = link.read(&mut greeting).await.expect("the greeting");
        assert!(greeting[..n].windows(12).any(|name| name == b"heartbeat.v1"));
    }
}
