//! The whole way of a stream over the reverse road: the daemon's road, a node
//! and an operator of `pod-relay`, with the resumable layer, and with the
//! end-to-end channel in it where a test asks. Each part can run in a process
//! of its own.

// Each test binary uses a part of it.
#![allow(dead_code)]

use std::sync::Arc;

use pod_e2e::ends::{self, Node};
use pod_identity::Identity;
use pod_relay::pair::{OperatorPart, Pair};
use pod_relay::relay::UNLIMITED;
use pod_relay::reverse::several::{Place, Several};
use pod_relay::reverse::{self, ChannelHandler, E2e, Handler, Layered, NodeConfig, Wire};
use pod_relay_serve::ssh::reverse::queues::QUEUE;
use pod_ws::Trust;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream};
use tokio::sync::oneshot;

use crate::relays_harness::reverse_harness::context;
use crate::relays_harness::{LIMIT, PIPE, layer, over, start};

/// The key of one end: a made-up seed.
fn identity(seed: u8) -> Arc<Identity> {
    Arc::new(Identity::from_seed(&[seed; 32]))
}

/// The node of `pair` until the caller drops the task, with `target` behind the
/// layer, and behind the channel where the session is `sealed`; `budget` for
/// its replay buffers. It says on `online` that the relay has it.
pub async fn node(pair: Pair, target: ChannelHandler, sealed: bool, budget: usize, online: oneshot::Sender<()>) {
    if sealed {
        let node = Node::open_to_all(identity(2), Arc::new(pod_core::NoEvents));
        serve(pair, E2e::new(target, node), budget, online).await;
    } else {
        serve(pair, target, budget, online).await;
    }
}

async fn serve<H: Handler>(pair: Pair, inner: H, budget: usize, online: oneshot::Sender<()>) {
    let handler = Layered::new(inner, layer().on_the_pair(), budget)
        .within(pod_relay::relay::reverse_window(Some(QUEUE as u64), None));
    let online = std::sync::Mutex::new(Some(online));
    let say = |line: String| {
        if line.starts_with("online")
            && let Some(online) = online.lock().unwrap().take()
        {
            let _ = online.send(());
        }
    };
    let (trust, ctx) = (Trust::Default, context());
    let mut config = NodeConfig {
        pair,
        label: None,
        trust: &trust,
        ctx: &ctx,
        timeout: LIMIT,
        settings: reverse::Settings::default(),
        repair: None,
        wire: Wire::PlainLoopback,
        say: Some(&say),
    };
    let exit = reverse::run(&mut config, Arc::new(handler), std::future::pending()).await;
    panic!("the node ended: {exit:?}");
}

/// The operator's relay of `pair`, whose queue and cap it knows.
pub fn relay_of(pair: &Pair) -> Several {
    over([Place { part: OperatorPart::of(pair), byte_cap: Some(UNLIMITED), queue_bytes: Some(QUEUE as u64) }])
}

/// A new session of `several`, `sealed` or not: the application's end of it.
pub async fn stream(several: &Several, sealed: bool) -> DuplexStream {
    let session = start(several, layer()).await;
    let (app, app_end) = tokio::io::duplex(PIPE);
    if sealed {
        let (cipher, channel) = ends::operator(app_end, identity(1), |_| Ok(()));
        tokio::spawn(channel);
        tokio::spawn(async move { session.carry(cipher, |_| {}).await });
    } else {
        tokio::spawn(async move { session.carry(app_end, |_| {}).await });
    }
    app
}

/// Bytes into `to` until it ends.
pub async fn pour(mut to: impl AsyncWrite + Unpin) {
    let piece = vec![0x5a_u8; 64 * 1024];
    while to.write_all(&piece).await.is_ok() {}
}

/// Take `count` bytes of `from`.
pub async fn take(from: &mut (impl AsyncRead + Unpin), count: usize, buf: &mut [u8]) {
    let mut left = count;
    while left > 0 {
        let most = left.min(buf.len());
        let n = from.read(&mut buf[..most]).await.expect("a read");
        assert!(n > 0, "the stream ended {left} bytes early");
        left -= n;
    }
}
