//! A node's handler whose sessions run the end-to-end channel (podssh T-088) over
//! the sessions of an inner handler: each session that the relay, or the
//! resumable layer above it, opens answers the channel's handshake, and
//! reaches the inner handler's target only once the operator's key is let
//! in (podssh T-087). Under the layer, a resume carries the same channel on.

use std::sync::Arc;

use pod_session::pipe::Pipe;

use super::framing::SessionId;
use super::node::{Admit, Handler, NO_ROOM, Opening};
use pod_e2e::Refusal;
use pod_e2e::ends::{Node, serve_node, serve_routed};

/// Each direction of the pipe between a session and its channel.
const PIPE: usize = 256 * 1024;

/// A handler whose sessions run the channel over the sessions of `inner`.
pub struct E2e<H: Handler> {
    inner: Arc<H>,
    node: Node,
}

impl<H: Handler> E2e<H> {
    /// The handler; a handover moves the socket of each target of this
    /// crate's kinds ([`super::tcp::socket`]).
    pub fn new(inner: H, node: Node) -> E2e<H> {
        node.holds.take_with(super::tcp::socket);
        E2e { inner: Arc::new(inner), node }
    }
}

impl<H: Handler> Handler for E2e<H> {
    type Stream = Pipe;

    fn open(&self, id: SessionId) -> Opening<Pipe> {
        let (ours, theirs) = pod_session::pipe::pair(PIPE);
        let (inner, node) = (self.inner.clone(), self.node.clone());
        let holds = node.holds.clone();
        tokio::spawn(holds.holding(async move {
            serve_node(theirs, &node, || inner.open(id)).await;
        }));
        Box::pin(async move { Ok(ours) })
    }

    /// The client is let in once the channel let its key in, before the
    /// target opens: a visitor with no key never is.
    fn open_admitted(&self, id: SessionId, admit: Admit) -> Opening<Pipe> {
        let (ours, theirs) = pod_session::pipe::pair(PIPE);
        let (inner, node) = (self.inner.clone(), self.node.clone());
        // A handover finds the channel by the layer's id of its session (podssh T-668).
        let holds = node.holds.clone();
        tokio::spawn(holds.holding(async move {
            // As `serve_node`, with the budget's own refusal.
            serve_routed(theirs, &node, move |_, route: Option<String>| async move {
                if let Some(route) = route {
                    return Err(Refusal::Other(format!("this node has no routes, so none named {route}")));
                }
                if !admit() {
                    return Err(Refusal::Other(NO_ROOM.to_string()));
                }
                inner.open(id).await.map_err(Refusal::NoTarget)
            })
            .await;
        }));
        Box::pin(async move { Ok(ours) })
    }

    fn queue_bytes(&self) -> usize {
        self.inner.queue_bytes()
    }

    /// Each session that the channel lets in gets the seed of its tokens of
    /// one leg, registered in `frames` (podssh T-615).
    fn registers(&self, frames: Option<pod_e2e::legs::Frames>) {
        self.node.leases.attach(frames);
    }

    fn scope(&self, name: &str) -> Option<pod_e2e::legs::Scope> {
        Some(self.node.leases.scope(name))
    }

    fn spent(&self, digest: &str) {
        self.node.leases.spent(digest);
    }

    fn liveness(&self, pace: Option<std::time::Duration>) {
        self.inner.liveness(pace);
    }

    fn window(&self, published: Option<usize>) {
        self.inner.window(published);
    }

    fn limits_said(&self, said: super::Said) {
        self.inner.limits_said(said);
    }

    fn backpressure(&self) {
        self.inner.backpressure();
    }
}
