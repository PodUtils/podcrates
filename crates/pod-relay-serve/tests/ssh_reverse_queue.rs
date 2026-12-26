//! The window of a stream of the reverse road and the queue of the relay,
//! with `pod-relay`'s own node and operators (`reverse::several`) over the
//! daemon's road:
//!
//! * the window follows what `/relays.json` of the daemon publishes;
//! * an operator behind a slow way meets the bound of its queue: its own
//!   stream resumes with the small window and stays whole, and the stream of
//!   another operator loses no link;
//! * a node and an operator that do not both know the published queue carry a
//!   stream whole, with no loss;
//! * sixteen uploads at once to one node share the queue of the node, and each
//!   is whole with no loss.

mod relays_harness;

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::time::Duration;

use pod_core::Event;
use pod_relay::forward_layer::offer;
use pod_relay::pair::OperatorPart;
use pod_relay::relay::reverse_window;
use pod_relay::reverse::several::{Place, Several};
use pod_relay::reverse::{ChannelHandler, Layered, layered::NODE_BUDGET};
use pod_relay_serve::ssh::reverse::queues::{QUEUE, Queues};
use pod_relay_serve::ssh::reverse::{Pairs, outbox};
use pod_session::Settings;
use pod_session::budget::Tell;
use pod_session::replay::{PAIR_WINDOW, PAIR_WINDOW_MAX};
use relays_harness::reverse_harness::{Role, echo};
use relays_harness::{
    Carried, LIMIT, LOSS, Lines, MIB, SHORT, Seen, WHOLE, assert_ended_well, layer, node, over, sessions, start,
    stream, stream_seen, until, until_line,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket};
use tokio::sync::watch;

/// The bound of one operator at the relay that a slow way meets.
const SMALL: usize = 2 * MIB;
/// The bytes a second of the slow way, from the relay to the operator.
const SLOW: usize = 8 * MIB;
/// What the first connection of the slow way gives before it holds: more than
/// the handshake of the layer.
const FIRST: usize = 64 << 10;

/// A node of `role` with the sessions of `handler`, while `test` runs with the
/// part of two operators.
async fn with_node<T>(
    role: &Role,
    handler: Layered<ChannelHandler>,
    test: impl AsyncFnOnce([OperatorPart; 2]) -> T,
) -> T {
    let pair = role.pair();
    let parts = [OperatorPart::of(&pair), OperatorPart::of(&pair)];
    let (lines, (stop, stopped)) = (Lines::default(), watch::channel(false));
    let tested = async {
        until_line(&lines, "online").await;
        let got = test(parts).await;
        let _ = stop.send(true);
        got
    };
    let both = async { tokio::join!(tested, node(pair, handler, lines.clone(), stopped)) };
    tokio::time::timeout(pod_testkit::host::scaled(WHOLE), both).await.expect("in time").0
}

/// The operator's relay, of which the caller knows the queue, or not.
fn at(part: OperatorPart, queue_bytes: Option<u64>) -> Several {
    over([Place { queue_bytes, ..Place::from(part) }])
}

/// Each of `futures`, all at once.
async fn all<F: Future>(futures: Vec<F>) -> Vec<F::Output> {
    let mut left: Vec<Pin<Box<F>>> = futures.into_iter().map(Box::pin).collect();
    let mut done = Vec::new();
    std::future::poll_fn(move |cx| {
        left.retain_mut(|future| match future.as_mut().poll(cx) {
            Poll::Ready(output) => {
                done.push(output);
                false
            }
            Poll::Pending => true,
        });
        if left.is_empty() { Poll::Ready(std::mem::take(&mut done)) } else { Poll::Pending }
    })
    .await
}

/// A way to the relay at `to` on the loopback that gives the client `rate`
/// bytes a second, and holds little itself, so that the rest waits at the
/// relay. Its first connection gives [`FIRST`] bytes, then nothing until
/// `open` is true. What the client sends passes at once.
async fn slow_way(to: u16, rate: usize, open: watch::Receiver<bool>) -> u16 {
    const PIECE: usize = 32 * 1024;
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
    let port = listener.local_addr().expect("its address").port();
    tokio::spawn(async move {
        let mut left = FIRST;
        while let Ok((client, _)) = listener.accept().await {
            let (mut left, mut open) = (std::mem::replace(&mut left, usize::MAX), open.clone());
            let relay = TcpSocket::new_v4().expect("a socket");
            // Set before the connect, so that the window of TCP stays small.
            relay.set_recv_buffer_size(PIECE as u32).expect("a small buffer");
            let relay = relay.connect(([127, 0, 0, 1], to).into()).await.expect("the relay");
            let ((mut from_client, mut to_client), (mut from_relay, mut to_relay)) =
                (client.into_split(), relay.into_split());
            tokio::spawn(async move {
                let _ = tokio::io::copy(&mut from_client, &mut to_relay).await;
                let _ = to_relay.shutdown().await;
            });
            tokio::spawn(async move {
                let pace = Duration::from_secs_f64(PIECE as f64 / rate as f64);
                let mut buf = vec![0u8; PIECE];
                while let Ok(n) = from_relay.read(&mut buf).await {
                    if n == 0 || to_client.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                    left = left.saturating_sub(n);
                    if left == 0 {
                        let _ = open.wait_for(|open| *open).await;
                    }
                    tokio::time::sleep(pace.mul_f64(n as f64 / PIECE as f64)).await;
                }
                let _ = to_client.shutdown().await;
            });
        }
    });
    port
}

fn assert_no_loss(carried: &Carried) {
    assert_ended_well(carried);
    assert_eq!(carried.losses(), 0, "{:?}", carried.notes);
}

/// A client reads the document of the daemon as it reads each relay's.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_window_follows_what_the_daemon_publishes() {
    let window = async |role: &Role| {
        let (status, body) = role.http("GET", "/relays.json", None).await;
        assert_eq!(status, 200, "{body}");
        let offer = offer::of(body.as_bytes(), &role.relay);
        (offer.reverse_queue_bytes, reverse_window(offer.reverse_queue_bytes, offer.max_reverse_session_bytes))
    };
    let role = Role::start().await;
    assert_eq!(window(&role).await, (Some(QUEUE as u64), 6 * MIB));
    let small = Role::with_pairs(Pairs::in_memory().with_queues(Queues::new(outbox::BOUND, None))).await;
    assert_eq!(window(&small).await, (Some(1 << 20), 768 << 10));
}

/// The node sends 3 MiB to a relay that says 4 MiB for an operator, and holds
/// 2 MiB for it once so much waits, as all queues share the memory: the way
/// of that operator gives nothing until the bound is met, so its session ends,
/// at most two times (call C2432). Its stream comes back with the small window,
/// on a slow way. The other operator's stream, on the same node socket at the
/// same time, loses no link.
///
/// The node echoes, so it has no more to send than the operator sent. An
/// operator with 768 KiB in flight never brings 2 MiB to its own queue, as its
/// acknowledgements wait behind the echo: this one hears the 4 MiB. Both
/// ends keep the whole window in flight (`Settings::paced`): one that follows
/// its path sends no more than the slow way takes, and meets no bound.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_slow_reader_ends_only_its_own_session() {
    let shared = Queues::new(2 * SMALL, Some(4 * SMALL as u64));
    let role = Role::with_pairs(Pairs::in_memory().with_queues(shared)).await;
    let whole = Settings { paced: false, ..layer() };
    // What the node's far end says of each resume, and of a wait that holds.
    let far: Arc<Mutex<Vec<String>>> = Arc::default();
    let heard = far.clone();
    let tell = Tell::new(Arc::new(move |event: Event| heard.lock().unwrap().push(event.text)), "");
    let handler = Layered::telling(echo(Arc::default()), whole.on_the_pair(), NODE_BUDGET, tell);
    let handler = handler.within(PAIR_WINDOW_MAX);
    let (slow_seen, other_seen) = (Seen::default(), Seen::default());
    let so_far = || {
        let (held, said, far) = (role.ssh.pairs.queues.held(), role.events.lock().unwrap(), far.lock().unwrap());
        format!(
            "{held} bytes wait at the relay\nthe slow stream: {slow_seen}\nthe other stream: {other_seen}\n\
             the relay: {said:?}\nthe node's far end: {far:?}"
        )
    };
    let (open, opened) = watch::channel(false);
    let port = slow_way(role.relay.port, SLOW, opened).await;
    let (slow, other) = with_node(&role, handler, async |[mut behind, direct]| {
        behind.relay.port = port;
        let (behind, direct) = (at(behind, Some(QUEUE as u64)), at(direct, None));
        let (slow, other) = (start(&behind, whole).await, start(&direct, layer()).await);
        // The other stream is open while the slow one meets the bound, and
        // carries less than the bound of its own queue.
        let met = async || {
            assert!(until(LIMIT, || role.said("reverse backpressure")).await, "no bound was met: {}", so_far());
            let _ = open.send(true);
        };
        let slow = stream_seen(slow, LOSS, async || {}, |_| {}, slow_seen.clone());
        let other = stream_seen(other, SHORT, met, |_| {}, other_seen.clone());
        let both = async { tokio::join!(slow, other) };
        let carried = tokio::time::timeout(3 * LIMIT, both).await;
        carried.unwrap_or_else(|_| panic!("the bound was met, and a stream stands still: {}", so_far()))
    })
    .await;
    assert_ended_well(&slow);
    // One loss, or a second one: the relay sends the close of the cut session
    // to the node after its bytes, and the `open` of the next link can come
    // before it. The node then opens that link with the large window (call
    // C2432). The link after it has the small one.
    let losses = slow.losses();
    assert!((1..=2).contains(&losses) && slow.resumes() == losses, "{:?}\n{}", slow.notes, so_far());
    assert_no_loss(&other);
    assert_eq!(role.lines("reverse backpressure").len(), losses, "the small window is under each bound");
    assert!(!role.said("reverse node closed"), "{:?}", role.events.lock().unwrap());
    assert!(until(WHOLE, || role.ssh.pairs.queues.held() == 0).await, "each byte of the queues went back");
}

/// A node with the window of before, 768 KiB, sends to an operator with the one
/// that the relay says, and the other way round: no end has to know what the
/// other does. The caller's window and the caller's queue are limits, so the
/// relay's word does not raise them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_old_end_and_a_new_one_carry_a_stream_with_no_loss() {
    let role = Role::start().await;
    let published = Some(QUEUE as u64);
    let new = |handler: Layered<ChannelHandler>| handler.within(reverse_window(published, None));
    let old_node = sessions(echo(Arc::default())).within(PAIR_WINDOW);
    let carried = with_node(&role, old_node, async |[part, _]| {
        stream(start(&at(part, published), layer()).await, LOSS, async || {}).await
    });
    assert_no_loss(&carried.await);
    let new_node = new(sessions(echo(Arc::default())));
    let carried = with_node(&role, new_node, async |[part, _]| {
        stream(start(&at(part, Some(outbox::BOUND as u64)), layer()).await, LOSS, async || {}).await
    });
    assert_no_loss(&carried.await);
    let new_node = new(sessions(echo(Arc::default())));
    let carried = with_node(&role, new_node, async |[part, _]| {
        stream(start(&at(part, published), layer()).await, LOSS, async || {}).await
    });
    assert_no_loss(&carried.await);
}

/// Sixteen streams of one node at once, each operator with the window of the
/// published queue: 96 MiB may be in flight to a node whose queue at the relay
/// is 1 MiB. The relay waits for room, and ends no session and no node.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sixteen_uploads_at_once_to_one_node_lose_no_link() {
    const STREAMS: usize = 16;
    let role = Role::start().await;
    let handler = sessions(echo(Arc::default())).within(PAIR_WINDOW_MAX);
    let carried = with_node(&role, handler, async |[part, _]| {
        let several = at(part, Some(QUEUE as u64));
        let mut streams = Vec::new();
        for _ in 0..STREAMS {
            streams.push(stream(start(&several, layer()).await, 4 * MIB, async || {}));
        }
        all(streams).await
    })
    .await;
    assert_eq!(carried.len(), STREAMS);
    carried.iter().for_each(assert_no_loss);
    for line in ["reverse backpressure", "reverse node closed", "reverse node lost"] {
        assert!(!role.said(line), "{line}: {:?}", role.events.lock().unwrap());
    }
}
