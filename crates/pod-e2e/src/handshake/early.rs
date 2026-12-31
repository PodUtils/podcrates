//! The first flights of the operator, with nothing in them that waits.

use std::future::Future;
use std::sync::Arc;

use pod_identity::Identity;
use snow::HandshakeState;
use tokio::io::{AsyncRead, AsyncWrite};

use super::{Offered, PROOF_LEN, Talk, builder, noise, not_noise, output, proof, proof_of, whole, within};
use crate::binding::Binding;
use crate::channel::{Channel, Start};
use crate::frame::{framed, read_frame, read_magic};
use crate::net::{self, Docs};
use crate::{Error, MAGIC};

/// The operator's first message, made before there is a stream to the node:
/// the layer under the channel can then carry it with its own opening
/// (`pod_session::client::start_early`). It is a fresh key for one session. A
/// start that failed can give the same bytes to the next one, as only one
/// answer to them is read.
pub struct First {
    state: HandshakeState,
    bytes: Vec<u8>,
    proof: [u8; PROOF_LEN],
    docs: Option<Arc<dyn Docs>>,
}

impl First {
    /// The first message of `me`, with the offer of the net's document where
    /// `docs` hold one.
    pub fn new(me: &Identity, docs: Option<Arc<dyn Docs>>) -> Result<First, Error> {
        // Only an end that holds a document offers: the offer goes in clear.
        let docs = docs.filter(|docs| docs.held().is_some());
        let mut state = builder(me)?.build_initiator().map_err(noise)?;
        let offer = if docs.is_some() { net::OFFER } else { &[][..] };
        let mut out = output(offer);
        let n = state.write_message(offer, &mut out).map_err(noise)?;
        let bytes = [&MAGIC[..], &framed(&out[..n])?].concat();
        Ok(First { state, bytes, proof: proof(me), docs })
    }

    /// The bytes that go to the node before each other one: the magic and the
    /// first message.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The node's answer on `transport`, once [`First::bytes`] went there:
    /// its message, which proves its key. The wait for it starts here.
    pub async fn answered<T: AsyncRead + AsyncWrite + Unpin>(self, mut transport: T) -> Result<Offered<T>, Error> {
        let First { mut state, proof, docs, .. } = self;
        let mut message = Vec::new();
        within("the node's answer to the channel's handshake", async {
            read_magic(&mut transport).await?;
            whole(read_frame(&mut transport, &mut message).await?)
        })
        .await?;
        let mut payload = vec![0u8; message.len()];
        let k = state.read_message(&message, &mut payload).map_err(not_noise("the node's message"))?;
        let read = proof_of(&payload[..k], state.get_remote_static(), docs.is_some())?;
        // Such a node lets the operator in by its own door; the caller says it
        // once.
        let unanswered = docs.is_some() && read.net.is_none();
        let net = match (docs, read.net) {
            (Some(docs), Some((peer, _))) => Some(Talk { docs, peer }),
            _ => None,
        };
        // The hash after the node's message, which the node has too.
        let binding = Binding::of_hash(state.get_handshake_hash());
        Ok(Offered { transport, state, peer: read.key, proof, net, unanswered, binding })
    }
}

impl<T: AsyncRead + AsyncWrite + Unpin> Offered<T> {
    /// [`Offered::accept_granted`], which sends the first bytes of `app` with
    /// the proof and does not wait for the verdict with them:
    /// [`MAX_EARLY`](crate::MAX_EARLY) bytes at most, in messages of `chunk`
    /// bytes at most. The node reads them once it let this end in, and drops
    /// them when it refuses. [`Channel::carry_held`] goes on with `app` from
    /// the [`Start`].
    pub async fn accept_early<A: AsyncRead + Unpin>(
        self,
        route: Option<&str>,
        grant: Option<&[u8]>,
        app: &mut A,
        chunk: usize,
    ) -> Result<(Channel<T>, Start), Error> {
        let mut channel = self.prove(route, grant).await?.chunked(chunk);
        let start = verdict_within(channel.verdict_beside(app)).await?;
        Ok((channel, start))
    }
}

/// The wait for the node's verdict, which a node's person can answer first
/// ([`crate::person`]): longer than a step's.
pub(super) async fn verdict_within<R>(step_future: impl Future<Output = Result<R, Error>>) -> Result<R, Error> {
    tokio::time::timeout(crate::VERDICT_LIMIT, step_future).await.map_err(|_| Error::Timeout(crate::VERDICT_STEP))?
}
