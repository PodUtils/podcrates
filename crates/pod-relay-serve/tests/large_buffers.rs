//! A bulk stream over the reverse road asks the allocator for no large block for
//! each message, at any layer: `pod-ws`, `podrelay`'s road, `pod-relay`'s node
//! and operator, `pod-session` and `pod-e2e`.
//!
//! The allocator of a static binary can map each block over 32 KiB by itself: a
//! system call for the block, one for its end, and a page fault for each page.
//! The whole way runs in this process, so that the count is of each layer. One
//! layer that asks for a block for each message brings 15 of them for each MB
//! at least, as no message is over 64 KiB.

mod chain_harness;
mod relays_harness;

use chain_harness::{node, pour, relay_of, stream, take};
use pod_relay::reverse;
use pod_testkit::alloc::{Counting, large_blocks};
use relays_harness::reverse_harness::Role;
use tokio::sync::oneshot;

#[global_allocator]
static ALLOC: Counting = Counting;

const MB: usize = 1_000_000;
/// The bytes before the count: the window grows, and the buffers come.
const WARM: usize = 32 * MB;
const COUNTED: usize = 32 * MB;
/// The most large blocks for each MB, over all layers of both ends and the
/// relay: half of what one layer with a block for each message brings. The
/// queues between the tasks change their length, so a pool misses at times: 0.2
/// to 2 blocks for each MB in twelve runs.
const MOST: f64 = 8.0;

/// The large blocks for each MB of a stream.
async fn blocks(sealed: bool, from_node: bool) -> f64 {
    let role = Role::start().await;
    let pair = role.pair();
    let (target, mut opened) = reverse::channel(1);
    let (online, is_online) = oneshot::channel();
    let several = relay_of(&pair);
    let node = tokio::spawn(node(pair, target, sealed, reverse::layered::NODE_BUDGET, online));
    is_online.await.expect("the node joins");
    let near = stream(&several, sealed).await;
    let (_, far) = opened.recv().await.expect("a session at the node");
    let (far, near): (pod_core::BoxedIo, pod_core::BoxedIo) = (Box::new(far), Box::new(near));
    let (from, to) = if from_node { (far, near) } else { (near, far) };
    let poured = tokio::spawn(pour(from));
    let (mut to, mut buf) = (to, vec![0; 64 * 1024]);
    take(&mut to, WARM, &mut buf).await;
    let before = large_blocks().expect("the counting allocator");
    take(&mut to, COUNTED, &mut buf).await;
    let made = large_blocks().expect("the counting allocator") - before;
    poured.abort();
    node.abort();
    made as f64 / (COUNTED / MB) as f64
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bulk_stream_asks_for_no_large_block_for_each_message() {
    let mut all = Vec::new();
    for sealed in [false, true] {
        for from_node in [true, false] {
            let blocks = blocks(sealed, from_node).await;
            println!("sealed {sealed}, from the node {from_node}: {blocks:.2} large blocks for each MB");
            all.push(((sealed, from_node), blocks));
        }
    }
    assert!(all.iter().all(|(_, blocks)| *blocks <= MOST), "a layer asks for a block for each message: {all:?}");
}
