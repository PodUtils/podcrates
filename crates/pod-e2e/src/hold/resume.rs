//! A session's channel carried on in the binary that took the node's place:
//! from the keys and the nonces that the binary before it handed over,
//! between a new pipe to the layer and the target's connection that moved
//! with it. The bytes cut short each way go first: those of the operator to
//! the channel's reading, those of the channel's messages to the layer. The
//! channel holds again for a later handover, as each does.

use tokio::io::{AsyncRead, AsyncWrite, DuplexStream};

use super::{ChannelState, after, again, scoped};
use crate::channel::Start;
use crate::ends::Node;
use pod_identity::PublicKey;
use pod_session::SessionId;

/// Each direction of the pipe between the layer and a channel, as the
/// node's handlers make it.
const PIPE: usize = 256 * 1024;

/// The channel of the layer's session `id`, from `bytes` (its
/// [`ChannelState`]), carried on above `target` with `node`'s events, its
/// documents of the net, its holds, its tokens of one leg and its chunk: the layer's
/// end of its pipe, which the session's slot holds as its target. Bytes
/// that this binary does not read are refused with why, and nothing starts.
pub fn resume<T>(id: SessionId, bytes: &[u8], target: T, node: &Node) -> Result<DuplexStream, String>
where
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let state = ChannelState::decode(bytes).map_err(|e| e.to_string())?;
    let (ours, theirs) = tokio::io::duplex(PIPE);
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
    let lease = state.lease.map(|(seed, low)| node.leases.restore(seed, low));
    let ChannelState { out_ended, in_ended, unread, to_layer, .. } = state;
    let start = Start { out_ended, in_ended, unread, to_layer };
    let (hold, events) = (node.holds.register(id), node.events.clone());
    let inner = hold.clone();
    tokio::spawn(scoped(node.holds.clone(), id, hold, async move {
        let carried = channel.carry_held(target, Some(&*inner), start).await;
        after(carried, Some(&*inner), peer, lease, &*events).await;
    }));
    Ok(ours)
}
