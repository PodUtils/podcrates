//! The operator's end of a session: the functions that callers use, and
//! [`Operator`], which also sets the chunk of the messages that this end
//! seals.

use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use pod_core::{Event, Events};
use pod_session::pipe::Pipe;
use tokio::io::{AsyncRead, AsyncWrite};

use super::{EVENT_NO_NET, PIPE};
use crate::legs;
use crate::net::Docs;
use crate::{Binding, Error, First, MAX_DATA, initiate_with};
use pod_identity::{Identity, PublicKey};

/// The operator's end of one session: `app` carries the session's bytes in
/// plain, and the stream returned goes to the layer, or to the relay's leg.
/// `check` judges the node's key before this end proves its own; its `Err`
/// refuses the node. The future ends with the session, with the node's key.
/// This end gives no document of the net.
pub fn operator<A, C>(
    app: A,
    identity: Arc<Identity>,
    check: C,
) -> (Pipe, impl Future<Output = Result<PublicKey, Error>> + Send)
where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    C: FnOnce(&PublicKey) -> Result<(), String> + Send + 'static,
{
    operator_to(app, identity, check, None)
}

/// [`operator`] to `route` of the node, when one is named: the word of a
/// route, or of an exit's target ([`crate::Ask::word`]).
pub fn operator_to<A, C>(
    app: A,
    identity: Arc<Identity>,
    check: C,
    route: Option<String>,
) -> (Pipe, impl Future<Output = Result<PublicKey, Error>> + Send)
where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    C: FnOnce(&PublicKey) -> Result<(), String> + Send + 'static,
{
    operator_granted(app, identity, check, route, None)
}

/// [`operator_to`] with `grant`, a grant used once, in this end's proof: it
/// goes only to a node whose key `check` let through.
pub fn operator_granted<A, C>(
    app: A,
    identity: Arc<Identity>,
    check: C,
    route: Option<String>,
    grant: Option<Vec<u8>>,
) -> (Pipe, impl Future<Output = Result<PublicKey, Error>> + Send)
where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    C: FnOnce(&PublicKey) -> Result<(), String> + Send + 'static,
{
    operator_told(app, identity, check, route, grant, None, |_| {})
}

/// What an operator hears, once, of a node that answered its offer of the
/// net's document with a plain proof: such a node lets the operator in by
/// its own door, so the session goes on, and this says so where else
/// nothing would.
pub const NO_NET: &str = "the node answered with no document of the net (it holds none, or it is of an older \
                          release); the session goes on without it";

/// [`operator_granted`], with `docs`, this end's documents of the net, and
/// `told`, which hears each fact of the channel that ends nothing: once the
/// node let this end in, [`NO_NET`], as an event of the kind
/// [`EVENT_NO_NET`]; then each wait of the carry that holds, as an event of
/// the kind [`EVENT_WAIT`](super::EVENT_WAIT).
pub fn operator_told<A, C, T>(
    app: A,
    identity: Arc<Identity>,
    check: C,
    route: Option<String>,
    grant: Option<Vec<u8>>,
    docs: Option<Arc<dyn Docs>>,
    told: T,
) -> (Pipe, impl Future<Output = Result<PublicKey, Error>> + Send)
where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    C: FnOnce(&PublicKey) -> Result<(), String> + Send + 'static,
    T: FnMut(Event) + Send + 'static,
{
    operator_bound(app, identity, check, route, move |_, _| std::future::ready(grant), docs, told)
}

/// [`operator_told`], whose grant `mint` makes once `check` let the node's
/// key through: it gets that key and the binding of the channel, and gives
/// the grant, or none. It runs within the node's wait for this end's proof
/// ([`crate::HANDSHAKE_LIMIT`]).
pub fn operator_bound<A, C, M, G, T>(
    app: A,
    identity: Arc<Identity>,
    check: C,
    route: Option<String>,
    mint: M,
    docs: Option<Arc<dyn Docs>>,
    told: T,
) -> (Pipe, impl Future<Output = Result<PublicKey, Error>> + Send)
where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    C: FnOnce(&PublicKey) -> Result<(), String> + Send + 'static,
    M: FnOnce(PublicKey, Binding) -> G + Send + 'static,
    G: Future<Output = Option<Vec<u8>>> + Send,
    T: FnMut(Event) + Send + 'static,
{
    Operator { identity, route, docs, chunk: MAX_DATA }.bound(app, check, mint, told)
}

/// The operator's end of one session with each of its settings:
/// [`operator_bound`] with a chunk. A builder, so that a new setting does
/// not change the functions above.
#[derive(Clone)]
pub struct Operator {
    pub identity: Arc<Identity>,
    /// The route of the node, or of an exit's target ([`crate::Ask::word`]).
    pub route: Option<String>,
    /// This end's documents of the net.
    pub docs: Option<Arc<dyn Docs>>,
    /// The most bytes of the application in one message that this end
    /// seals ([`crate::Channel::chunked`]): [`MAX_DATA`] by default, and
    /// `pod_session::SLOW_CHUNK` on a slow link.
    pub chunk: usize,
}

impl Operator {
    /// An operator's end with no route, no documents of the net and the
    /// default chunk.
    pub fn new(identity: Arc<Identity>) -> Operator {
        Operator { identity, route: None, docs: None, chunk: MAX_DATA }
    }

    /// This end, whose messages carry `chunk` bytes of the application at
    /// most.
    pub fn chunked(mut self, chunk: usize) -> Operator {
        self.chunk = chunk;
        self
    }

    /// The session of this end, as [`operator_bound`] gives it.
    pub fn bound<A, C, M, G, T>(
        self,
        app: A,
        check: C,
        mint: M,
        told: T,
    ) -> (Pipe, impl Future<Output = Result<PublicKey, Error>> + Send)
    where
        A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
        C: FnOnce(&PublicKey) -> Result<(), String> + Send + 'static,
        M: FnOnce(PublicKey, Binding) -> G + Send + 'static,
        G: Future<Output = Option<Vec<u8>>> + Send,
        T: FnMut(Event) + Send + 'static,
    {
        self.run(None, app, check, mint, told)
    }

    /// This end with its first message made, for a caller that sends it with
    /// the opening of the layer under the channel.
    pub fn begin(self) -> Result<Begun, Error> {
        let first = First::new(&self.identity, self.docs.clone())?;
        Ok(Begun { operator: self, first })
    }

    /// The session, which sends its first message itself where `first` is
    /// none.
    fn run<A, C, M, G, T>(
        self,
        first: Option<First>,
        app: A,
        check: C,
        mint: M,
        told: T,
    ) -> (Pipe, impl Future<Output = Result<PublicKey, Error>> + Send)
    where
        A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
        C: FnOnce(&PublicKey) -> Result<(), String> + Send + 'static,
        M: FnOnce(PublicKey, Binding) -> G + Send + 'static,
        G: Future<Output = Option<Vec<u8>>> + Send,
        T: FnMut(Event) + Send + 'static,
    {
        let Operator { identity, route, docs, chunk } = self;
        let (ours, theirs) = pod_session::pipe::pair(PIPE);
        // Both ways of the carry share `told`, which can change its own state.
        let told = Mutex::new(told);
        let events: Arc<dyn Events> =
            Arc::new(move |event: Event| (told.lock().unwrap_or_else(PoisonError::into_inner))(event));
        let session = async move {
            let offered = match first {
                Some(first) => first.answered(theirs).await?,
                None => initiate_with(theirs, &identity, docs).await?,
            };
            let node = offered.peer();
            if let Err(why) = check(&node) {
                offered.reject().await;
                return Err(Error::NodeKey(why));
            }
            let unanswered = offered.net_unanswered();
            let grant = mint(node, offered.binding().clone()).await;
            // The first bytes of the application go with the proof.
            let mut app = app;
            let (channel, start) = offered.accept_early(route.as_deref(), grant.as_deref(), &mut app, chunk).await?;
            if unanswered {
                events.event(Event::info(EVENT_NO_NET, NO_NET));
            }
            // The node's seed of the session's tokens of one leg, for the
            // legs that resume it.
            if let (Some(seed), Some(taker)) = (channel.leg_seed(), legs::current()) {
                taker.give(seed);
            }
            channel.with_events(events).carry_held(app, None, start).await?;
            Ok(node)
        };
        (ours, session)
    }
}

/// An operator's end whose first message is made and not sent
/// ([`Operator::begin`]). In this order:
///
/// 1. Give [`Begun::first`] to the start of the layer
///    (`pod_session::client::start_early`), again for each new try.
/// 2. Once the layer started, carry the stream of [`Begun::bound`] in it, and
///    run the future beside it.
///
/// The bytes of [`Begun::first`] do not come out of that stream. The wait for
/// the node's answer starts with the future, so a long dial costs it nothing.
pub struct Begun {
    operator: Operator,
    first: First,
}

impl Begun {
    /// The bytes that go to the node before each other one.
    pub fn first(&self) -> &[u8] {
        self.first.bytes()
    }

    /// The session of this end, as [`Operator::bound`] gives it.
    pub fn bound<A, C, M, G, T>(
        self,
        app: A,
        check: C,
        mint: M,
        told: T,
    ) -> (Pipe, impl Future<Output = Result<PublicKey, Error>> + Send)
    where
        A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
        C: FnOnce(&PublicKey) -> Result<(), String> + Send + 'static,
        M: FnOnce(PublicKey, Binding) -> G + Send + 'static,
        G: Future<Output = Option<Vec<u8>>> + Send,
        T: FnMut(Event) + Send + 'static,
    {
        self.operator.run(Some(self.first), app, check, mint, told)
    }
}
