//! The two ends of the channel as a session runs them. A node answers each
//! operator, checks its key, and only then reaches its target, so a refused
//! operator costs the target no connection and gets none of its bytes. An
//! operator checks the node's key before it proves its own. What the
//! operator asks ([`Ask`]) is a route, or of an exit node a target of its
//! own, which a node that is no exit refuses. An operator's grant used once
//! is the node's [`Redeem`]'s to judge, in the place of its admission. A
//! session let in gets the seed of its tokens of one leg in the verdict,
//! where the node's socket is to a role that registers them, and an
//! operator's end gives it to the legs of its session ([`legs`]). A node's
//! person, where the node has one, is asked after its door and after a
//! grant alike ([`person`]), and the node's event says by what each
//! operator came in. An open session asks again when the caller says that the
//! node's door changed ([`Door`]): the admission, or for a session of a
//! credential [`Node::vouched`]. A no ends it.
//! The binding of the channel ([`Binding`]) reaches the
//! node's check of a grant ([`binding`]) and the operator's maker of one
//! ([`operator_bound`]), so that a grant can be for one channel alone.
//!
//! A node's lines are events of its [`Node::events`], one kind for each
//! step: [`EVENT_HANDSHAKE`], [`EVENT_REFUSED`], [`EVENT_GRANT`],
//! [`EVENT_TARGET`], [`EVENT_IN`] and [`EVENT_ENDED`]; the operator's one
//! fact of the handshake is [`EVENT_NO_NET`]. At each end, a wait of the
//! carry that holds gives [`EVENT_WAIT`].

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use pod_core::{Event, Events};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::hold::{Holds, Stay};
use crate::legs::{self, Leases};
use crate::net::Docs;
use crate::person::{self, Pass};
pub use crate::redeem::{BEARER_REFUSED, Credential, GRANT_REFUSED, Issued, Redeem, Redemption, Vouch, Vouched};
use crate::{Ask, Binding, MAX_DATA, Refusal, respond_with};

pub(crate) mod door;
mod operator;
pub use door::Door;
use door::Seat;
pub use operator::{Begun, NO_NET, Operator, operator, operator_bound, operator_granted, operator_to, operator_told};
use pod_identity::{Identity, PublicKey};

tokio::task_local! {
    /// Set while a node opens the target of a session that a grant let in:
    /// the grant named the route, so the route's own check of the key is
    /// done.
    static GRANTED: bool;
    /// Set while a node opens the target of a session: the keys of that
    /// session.
    static OPENING: Opening;
    /// Set while a node's [`Redeem`] checks a grant: the binding of the
    /// grant's channel.
    static BINDING: Binding;
}

/// Whether the target that opens now is that of a session that a grant let
/// in, whose route the grant named.
pub fn granted() -> bool {
    GRANTED.try_with(|granted| *granted).unwrap_or(false)
}

/// The keys of the session whose target a node opens now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opening {
    /// The operator's key that the handshake proved. The client cannot
    /// choose it.
    pub peer: PublicKey,
    /// The node's own key.
    pub node: PublicKey,
}

/// The keys of the session whose target a node opens now: the operator's
/// that the handshake proved, and the node's own. `None` outside the open
/// of a target. Each road that opens a target goes through [`serve_asked`],
/// so each road sets it.
pub fn opening() -> Option<Opening> {
    OPENING.try_with(|opening| *opening).ok()
}

/// The binding of the channel whose grant the node's [`Redeem`] checks now;
/// `None` outside that call. A check of a grant that must name the binding
/// refuses the grant when it gets `None`.
pub fn binding() -> Option<Binding> {
    BINDING.try_with(Binding::clone).ok()
}

/// Each direction of the pipe between the channel and the stream under it.
pub(crate) const PIPE: usize = 256 * 1024;
/// The limit of a node's dial of its target, within the operator's wait for
/// the verdict.
pub const TARGET_WAIT: Duration = Duration::from_secs(20);

/// The event of a session that ended in the channel's handshake.
pub const EVENT_HANDSHAKE: &str = "e2e.handshake";
/// The event of an operator that the node refused: a no of its person that
/// stands, its admission, a grant or a bearer that failed, or its person.
pub const EVENT_REFUSED: &str = "e2e.refused";
/// The event of a grant or a bearer that let a key in, or of a grant that the
/// node set aside.
pub const EVENT_GRANT: &str = "e2e.grant";
/// The event of a target that refused the operator, or did not answer.
pub const EVENT_TARGET: &str = "e2e.target";
/// The event of an operator that came in, and by what.
pub const EVENT_IN: &str = "e2e.in";
/// The event of a session that ended with an error, after the handshake, or
/// that the node's door lets in no more ([`Door`]).
pub const EVENT_ENDED: &str = "e2e.ended";
/// The operator's event of a node that gave no document of the net.
pub const EVENT_NO_NET: &str = "e2e.no-net";
/// The event of a write of the carry that took no byte for
/// [`pod_session::pump::STALL_AFTER`]: to the application (a node's
/// target), or to the layer, with the bytes of its way. At a node, its text
/// starts with the session's operator key.
pub const EVENT_WAIT: &str = "e2e.wait";

/// The event of a session that ended with an error.
pub(crate) fn ended(text: String) -> Event {
    Event::warn(EVENT_ENDED, text)
}

/// `events` for the channel of the session of `peer`: a node has many, so
/// each line names its session.
pub(crate) fn of_session(events: &Arc<dyn Events>, peer: PublicKey) -> Arc<dyn Events> {
    let events = events.clone();
    Arc::new(move |mut event: Event| {
        event.text = format!("the session of {peer}: {}", event.text);
        events.event(event);
    })
}

/// Who can reach a node, for what it asked: `Err` is why not, for the
/// node's event; the operator learns only that it is not let in. It is asked
/// as a session opens, and again for each open session at each change of the
/// node's [`Door`] and as a handover gives the session to the next binary. It
/// runs on the runtime, once for each session, so it must be quick; and an
/// error is a no, so it keeps its last good list while a new one cannot be
/// read. [`Node::vouched`] is under the same rules.
pub type Admit = dyn Fn(&PublicKey, &Ask) -> Result<(), String> + Send + Sync;

/// The refusal of an exit's target by a node that is no exit.
pub const NO_EXIT: &str = "this node is no exit: it lends no egress";

/// A node's end: its key, who can come in, the changes of its door, where its
/// events go, its door for grants, its tokens of one leg, its person, its
/// documents of the net and the holds of its channels.
#[derive(Clone)]
pub struct Node {
    pub identity: Arc<Identity>,
    pub admit: Arc<Admit>,
    /// The word that the answers of the admission changed: each open session
    /// then asks it again. All nodes of a process share one, as a node with
    /// a door of its own is never asked; with no call of [`Door::changed`],
    /// nothing is asked.
    pub door: Arc<Door>,
    /// Where the node's lines go, as events of the kinds `e2e.*`.
    pub events: Arc<dyn Events>,
    /// The check of a credential (a grant or a bearer) used once; with none,
    /// a credential is set aside and the admission decides.
    pub redeem: Option<Arc<Redeem>>,
    /// Whether a session of a credential comes in and stays, asked once after
    /// [`Node::redeem`] took the credential, at each change of [`Node::door`]
    /// and after a handover, for each issuer, the node's own key too. With
    /// none, `redeem` alone lets a session in, a credential of the node's own
    /// key stays, and each other one stays while the admission lets its issuer
    /// in for the ask.
    pub vouched: Option<Arc<Vouched>>,
    /// The tokens of one leg of each session let in, which the node's
    /// socket to its role registers; each clone shares them.
    pub leases: Arc<Leases>,
    /// The node's person, asked of each key that the door or a grant let
    /// through; with none, they decide alone.
    pub gate: Option<Arc<person::Gate>>,
    /// The node's documents of the net, read for each session; with none,
    /// the node answers each offer with a plain proof.
    pub docs: Option<Arc<dyn Docs>>,
    /// The holds of the node's channels, which a handover asks; each clone,
    /// and each road of the node, shares them.
    pub holds: Arc<Holds>,
    /// The most bytes of the application in one message that the node
    /// seals ([`crate::Channel::chunked`]): [`MAX_DATA`] by default, and
    /// `pod_session::SLOW_CHUNK` on a slow link. A handover keeps it: the
    /// next binary's node applies its own ([`crate::hold::resume`]).
    pub chunk: usize,
}

impl Node {
    /// A node that lets in each operator whose key proves itself: the relay's
    /// connect token decided who reaches it. Its door is its own: use
    /// [`Node::new`] for an admission that can change.
    pub fn open_to_all(identity: Arc<Identity>, events: Arc<dyn Events>) -> Node {
        Node::new(identity, Arc::new(|_: &PublicKey, _: &Ask| Ok(())), Door::new(), events)
    }

    /// A node that lets in the operators of `admit`, and asks it again for each
    /// open session at each change of `door`, the one of the process. It reads
    /// no credential, asks no person, has no documents of the net and seals
    /// messages of [`MAX_DATA`]. Its tokens and its holds are its own.
    pub fn new(identity: Arc<Identity>, admit: Arc<Admit>, door: Arc<Door>, events: Arc<dyn Events>) -> Node {
        Node {
            identity,
            admit,
            door,
            events,
            redeem: None,
            vouched: None,
            leases: Arc::default(),
            gate: None,
            docs: None,
            holds: Arc::default(),
            chunk: MAX_DATA,
        }
    }

    fn say(&self, kind: &'static str, text: String) {
        let event = match kind {
            EVENT_GRANT | EVENT_IN => Event::info(kind, text),
            _ => Event::warn(kind, text),
        };
        self.events.event(event);
    }
}

/// Serve one session's channel on `link`, the stream that the layer or the
/// relay carries: the handshake, the operator's key against the node's
/// admission, then the target from `open`, and the bytes between the two. A
/// node served so has no routes and is no exit: an operator that names a
/// route, or an exit's target, is refused.
pub async fn serve_node<L, A, O, F>(link: L, node: &Node, open: O)
where
    L: AsyncRead + AsyncWrite + Unpin,
    // A handover takes the target to the next binary.
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    O: FnOnce() -> F,
    F: Future<Output = Result<A, String>>,
{
    serve_routed(link, node, |_, route: Option<String>| async move {
        match route {
            Some(route) => Err(Refusal::Other(format!("this node has no routes, so none named {route}"))),
            None => open().await.map_err(Refusal::NoTarget),
        }
    })
    .await
}

/// [`serve_node`] for a node with routes: once the operator's key is let
/// in, `open` gets it and the route that it named, and gives the target of
/// that route, or the refusal: a route that the key must not use is the
/// node's refusal, not its target's. Such a node is no exit.
pub async fn serve_routed<L, A, O, F>(link: L, node: &Node, open: O)
where
    L: AsyncRead + AsyncWrite + Unpin,
    // A handover takes the target to the next binary.
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    O: FnOnce(PublicKey, Option<String>) -> F,
    F: Future<Output = Result<A, Refusal>>,
{
    serve_asked(link, node, move |key, ask: Ask| async move {
        match ask {
            Ask::Exit { .. } => Err(Refusal::Other(NO_EXIT.into())),
            Ask::Route(route) => open(key, Some(route)).await,
            Ask::Target => open(key, None).await,
        }
    })
    .await
}

/// [`serve_routed`] for each ask, an exit's target too: `open` gets the
/// operator's key, once the admission let it in for what it asked, and the
/// ask, and gives the target or the refusal. The session asks the admission
/// again at each change of [`Node::door`]: a no while the target opens
/// refuses the operator, and a later one ends the session and closes its
/// target.
pub async fn serve_asked<L, A, O, F>(link: L, node: &Node, open: O)
where
    L: AsyncRead + AsyncWrite + Unpin,
    // A handover takes the target to the next binary.
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    O: FnOnce(PublicKey, Ask) -> F,
    F: Future<Output = Result<A, Refusal>>,
{
    let asked = match respond_with(link, &node.identity, node.docs.clone()).await {
        Ok(asked) => asked,
        Err(e) => {
            node.say(EVENT_HANDSHAKE, format!("a session ended in the channel's handshake: {e}"));
            return;
        }
    };
    let peer = asked.peer();
    let ask = asked.ask().clone();
    let to = ask.to_string();
    // A no of the node's person stands before the door, so that it spends
    // no grant.
    if let Some(why) = node.gate.as_ref().and_then(|gate| gate.standing(&peer)) {
        node.say(EVENT_REFUSED, format!("refused the operator key {peer}{to}: {why}"));
        asked.refuse(Refusal::NotAllowed).await;
        return;
    }
    let mut seat = Seat::new(node, peer, Stay::Admitted { ask: ask.clone() });
    // A grant decides alone: a key that the admission lets in, but that
    // brings a grant that fails, is refused, as it asked by the grant.
    let verdict = match (asked.grant(), &node.redeem) {
        (Some(grant), Some(redeem)) => {
            // The check gets the binding of this channel ([`binding`]).
            let Redemption { credential, result } =
                BINDING.sync_scope(asked.binding().clone(), || redeem(&peer, &ask, grant));
            match result {
                Ok(Issued { by, serial, line }) => {
                    seat.stay = Stay::Credential { issuer: by, serial, ask: ask.clone() };
                    // With no function of the caller, the check judged the
                    // issuer already, by the issuers of its own.
                    match node.vouched.as_ref().map_or(Ok(()), |_| seat.ask()) {
                        Ok(()) => Ok((Some(credential), Some(format!("the operator key {peer} came with {line}")))),
                        Err(why) => Err((
                            format!("refused {} of the operator key {peer}: {}", credential.words(), seat.words(&why)),
                            Refusal::Other(credential.refused().into()),
                        )),
                    }
                }
                Err(why) => Err((
                    format!("refused {} of the operator key {peer}: {why}", credential.words()),
                    Refusal::Other(credential.refused().into()),
                )),
            }
        }
        (grant, _) => {
            let aside = grant.map(|_| format!("set aside the grant of the operator key {peer}: this end reads none"));

            match seat.ask() {
                Ok(()) => Ok((None, aside)),
                Err(why) => Err((format!("refused the operator key {peer}: {why}"), Refusal::NotAllowed)),
            }
        }
    };
    let credential = match verdict {
        Ok((credential, line)) => {
            if let Some(line) = line {
                node.say(EVENT_GRANT, line);
            }
            credential
        }
        Err((line, refusal)) => {
            node.say(EVENT_REFUSED, line);
            asked.refuse(refusal).await;
            return;
        }
    };
    // The node's person, after the door or the grant, whichever let the key
    // through: neither passes it, and it lets in nothing that they refused.
    // Its pass holds the key's cover while the session lives.
    let by_grant = credential.is_some();
    let (_pass, by) = match Box::pin(person_of(node, peer, &ask, credential)).await {
        Ok(passed) => passed,
        Err(line) => {
            node.say(EVENT_REFUSED, line);
            asked.refuse(Refusal::NotAllowed).await;
            return;
        }
    };
    let opening = Opening { peer, node: node.identity.public() };
    // The call of `open` is inside the scopes too: a closure that reads
    // them before its first await sees them.
    let opened = OPENING.scope(opening, GRANTED.scope(by_grant, async move { open(peer, ask).await }));
    let opened = tokio::select! {
        // The door first: a change since the admission, as while the node's
        // person was asked, opens no target.
        biased;
        why = seat.lost() => {
            let line = format!("refused the operator key {peer}{to}: the door changed before its target opened: {why}");
            node.say(EVENT_REFUSED, line);
            let refusal = credential.map_or(Refusal::NotAllowed, |by| Refusal::Other(by.refused().into()));
            asked.refuse(refusal).await;
            return;
        }
        opened = tokio::time::timeout(TARGET_WAIT, opened) => opened,
    };
    let target = match opened {
        Ok(Ok(target)) => target,
        Ok(Err(refusal)) => {
            node.say(EVENT_TARGET, format!("the operator key {peer} came in{to}; refused: {refusal}"));
            asked.refuse(refusal).await;
            return;
        }
        Err(_) => {
            let why = format!("it did not answer within {} s", TARGET_WAIT.as_secs());
            node.say(
                EVENT_TARGET,
                format!("the operator key {peer} came in{to}; the target could not be reached: {why}"),
            );
            asked.refuse(Refusal::NoTarget(why)).await;
            return;
        }
    };
    node.say(EVENT_IN, format!("the operator key {peer} came in{to}, by {by}"));
    // The seed of the session's tokens of one leg, registered at the role
    // first; they go with the session, as the lease does.
    let lease = node.leases.issue();
    let channel = match asked.admit_with(lease.as_ref().map(legs::Lease::seed)).await {
        Ok(channel) => channel,
        Err(e) => {
            node.events.event(ended(format!("the session of {peer} ended before it began: {e}")));
            return;
        }
    };
    // A handover holds the carry between two messages, and takes the
    // channel and its target to the next binary.
    let hold = crate::hold::current();
    let channel = channel.with_events(of_session(&node.events, peer)).at_node().chunked(node.chunk);
    let session = crate::hold::Session { peer, lease, seat, events: node.events.clone() };
    session.carry(channel, target, hold.as_deref(), crate::Start::default()).await;
}

/// The gate of the node's person: by what the session came in, for the
/// node's event, and the pass that holds the key's cover while the session
/// lives; `Err` is the text of the refusal. With no gate, the door or the
/// credential (a grant or a bearer) let it in alone.
async fn person_of(
    node: &Node,
    peer: PublicKey,
    ask: &Ask,
    credential: Option<Credential>,
) -> Result<(Option<Pass>, String), String> {
    let door = credential.map_or("the door", Credential::words);
    let Some(gate) = &node.gate else { return Ok((None, door.to_string())) };
    match gate.cross(peer, ask, credential.is_some()).await {
        Ok((pass, by)) => Ok((Some(pass), format!("{door} and {by}"))),
        Err(why) => Err(format!("refused the operator key {peer}{ask}, which {door} let through: {why}")),
    }
}
