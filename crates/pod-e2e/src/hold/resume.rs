//! A session's channel carried on in the binary that took the node's place:
//! from the keys and the nonces that the binary before it handed over,
//! between a new pipe to the layer and the target's connection that moved
//! with it. The bytes cut short each way go first: those of the operator to
//! the channel's reading, those of the channel's messages to the layer. The
//! channel holds again for a later handover, as each does. The admission is
//! asked again as the session comes, since a change of the door between the
//! two binaries reached neither, and at each change after.

use pod_session::pipe::Pipe;
use tokio::io::{AsyncRead, AsyncWrite};

use super::{ChannelState, Session, again, scoped};
use crate::channel::Start;
use crate::ends::Node;
use crate::ends::door::{self, Seat};
use pod_identity::PublicKey;
use pod_session::SessionId;

/// Each direction of the pipe between the layer and a channel, as the
/// node's handlers make it.
const PIPE: usize = 256 * 1024;

/// The words of a session that the door lets in no more. The operator can
/// hear them, so they do not say why: the node's event does.
const SHUT: &str = "the node lets its key in no more";

/// The channel of the layer's session `id`, from `bytes` (its
/// [`ChannelState`]), carried on above `target` with `node`'s events, its
/// documents of the net, its holds, its tokens of one leg and its chunk: the layer's
/// end of its pipe, which the session's slot holds as its target. Bytes
/// that this binary does not read are refused with why, and nothing starts.
/// So is a session whose key, or whose credential's issuer, `node`'s
/// admission lets in no more: its target closes, and an event says why. Make
/// the admission ready before the call.
pub fn resume<T>(id: SessionId, bytes: &[u8], target: T, node: &Node) -> Result<Pipe, String>
where
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut state = ChannelState::decode(bytes).map_err(|e| e.to_string())?;
    // First, so that a session that ends here withdraws its tokens.
    let lease = state.lease.take().map(|(seed, low)| node.leases.restore(seed, low));
    let (ours, theirs) = pod_session::pipe::pair(PIPE);
    let mut channel = again(theirs, &state)?;
    let peer = PublicKey(state.peer);
    if state.net {
        // The documents of this binary: the one before held the same file.
        if let Some(docs) = node.docs.clone() {
            channel.set_net(docs, peer);
        }
    }
    // The chunk is the node's setting, not the channel's state: the next
    // binary applies its own.
    let channel = channel.with_events(crate::ends::of_session(&node.events, peer)).at_node().chunked(node.chunk);
    let ChannelState { out_ended, in_ended, unread, to_layer, stay, .. } = state;
    let seat = Seat::new(node, peer, stay);
    if let Err(why) = seat.ask() {
        node.events.event(door::shut(peer, &seat.words(&why)));
        return Err(SHUT.to_string());
    }
    let start = Start { out_ended, in_ended, unread, to_layer };
    let session = Session { peer, lease, seat, events: node.events.clone() };
    let hold = node.holds.register(id);
    let inner = hold.clone();
    tokio::spawn(scoped(node.holds.clone(), id, hold, async move {
        session.carry(channel, target, Some(&*inner), start).await;
    }));
    Ok(ours)
}
