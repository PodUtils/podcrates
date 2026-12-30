//! The layer's window on the pair's road (podssh T-443), against a stand-in of the
//! relay's bound: the relay of the contract holds at most 1 MiB for a slow
//! receiver, and past it drops a frame and closes with `1011 relay
//! backpressure`. Between the node's far end and the operator's client, the
//! stand-in reads each side at once into a queue with no bound, as a relay
//! that reads its sender at once, and gives the other side 4 MiB a second,
//! as to a receiver whose network is slow; it counts the most that waited in
//! each queue. A target that sends 8 MiB and takes 8 MiB, with the settings
//! of the pair's road at both ends: each byte arrives, the session ends
//! well, and no queue passes 1 MiB. With the buffer's 4 MiB as the window,
//! both pass it.
//!
//! At a relay that publishes a larger queue, each end keeps three quarters of
//! it in flight. Each receiver waits for 5 MiB in its queue after the
//! handshake. No queue passes what the relay published. The window is
//! of the sender alone, so an end that knows no published queue keeps 768 KiB
//! beside one that does. Sixteen sessions that share one queue of 1 MiB for
//! the node stay under it together when each has its part of the window.
#![cfg(feature = "pair")]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::{Notify, mpsc};

use pod_relay::relay::reverse_window;
use pod_relay::reverse::{Handler, Layered, Opening, SessionId as RelayId};
use pod_session::client::{self, Outcome};
use pod_session::resume::{self, Next};
use pod_session::{Ask, End, Ended, OsEntropy, Settings};

const MIB: usize = 1 << 20;
const PIPE: usize = 256 * 1024;
/// What the relay holds for a slow receiver before `1011 relay backpressure`.
const BOUND: usize = MIB;
/// What a relay that publishes its queue holds here.
const PUBLISHED: usize = 8 * MIB;
/// How fast the stand-in gives each side its bytes, a slice at a time.
const RATE: Drain = Drain::Paced(4 * MIB);
/// The rate of a stand-in that holds [`PUBLISHED`].
const FAST: Drain = Drain::Paced(24 * MIB);
/// Above the replay buffer, with room for the first pipe in the 6 MiB window.
const FILL: usize = 5 * MIB;

#[derive(Clone, Copy)]
enum Drain {
    Paced(usize),
    AfterFill,
}

/// The slices of a second.
const SLICES: usize = 256;
/// Each way: twice the replay buffer, so that the window fills again and
/// again.
const LEN: usize = 8 * MIB;
const LIMIT: Duration = Duration::from_secs(60);

/// Bytes from a fixed xorshift, so that a run repeats.
fn pseudo_random(len: usize, seed: u32) -> Vec<u8> {
    let mut x = seed;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

/// What waits in one queue of the stand-in, and the most that ever did.
#[derive(Default)]
struct Held {
    now: AtomicUsize,
    most: AtomicUsize,
    filled: Notify,
}

impl Held {
    fn add(&self, n: usize) {
        let now = self.now.fetch_add(n, Ordering::SeqCst) + n;
        let old = self.most.fetch_max(now, Ordering::SeqCst);
        if old < FILL && now >= FILL {
            self.filled.notify_one();
        }
    }

    fn take(&self, n: usize) {
        self.now.fetch_sub(n, Ordering::SeqCst);
    }

    fn most(&self) -> usize {
        self.most.load(Ordering::SeqCst)
    }
}

/// One direction of the stand-in: `from` read at once into a queue with no
/// bound. Each receiver has its own queue.
async fn slow(
    mut from: impl tokio::io::AsyncRead + Unpin + Send + 'static,
    mut to: impl tokio::io::AsyncWrite + Unpin,
    held: Arc<Held>,
    drain: Drain,
) {
    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
    let reader = {
        let held = held.clone();
        tokio::spawn(async move {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                match from.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        held.add(n);
                        if tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        })
    };
    let slice = match drain {
        Drain::Paced(rate) => rate / SLICES,
        Drain::AfterFill => PIPE,
    };
    let mut sent = 0;
    while let Some(bytes) = rx.recv().await {
        for slice in bytes.chunks(slice) {
            match drain {
                Drain::Paced(_) => tokio::time::sleep(Duration::from_secs(1) / SLICES as u32).await,
                // Pass the handshake before we hold back the data. The reader
                // keeps counting while the receiver waits for the first peak.
                Drain::AfterFill if sent >= PIPE && held.most() < FILL => held.filled.notified().await,
                Drain::AfterFill => {}
            }
            if to.write_all(slice).await.is_err() {
                reader.abort();
                return;
            }
            sent += slice.len();
            held.take(slice.len());
        }
    }
    let _ = to.shutdown().await;
}

/// A node's target that sends `len` bytes and takes as many at once, then
/// ends: both ways of the session full. What it took goes into `took`.
struct Both {
    took: Arc<Mutex<Vec<u8>>>,
    len: usize,
}

impl Handler for Both {
    type Stream = DuplexStream;

    fn open(&self, _id: RelayId) -> Opening<DuplexStream> {
        let (took, len) = (self.took.clone(), self.len);
        Box::pin(async move {
            let (ours, theirs) = tokio::io::duplex(PIPE);
            tokio::spawn(async move {
                let (mut r, mut w) = tokio::io::split(theirs);
                let send = async {
                    for chunk in pseudo_random(len, 1).chunks(32 * 1024) {
                        if w.write_all(chunk).await.is_err() {
                            return;
                        }
                    }
                };
                let take = async {
                    let mut got = Vec::with_capacity(len);
                    let mut buf = vec![0u8; 64 * 1024];
                    while got.len() < len {
                        match r.read(&mut buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => got.extend_from_slice(&buf[..n]),
                        }
                    }
                    *took.lock().unwrap() = got;
                };
                tokio::join!(send, take);
                // Its bytes end only once it took each of the operator's: a
                // `CLOSE` ends the session both ways.
                let _ = w.shutdown().await;
            });
            Ok(ours)
        })
    }
}

/// The relay's session `n` between the node and the client's link, through
/// the stand-in: the link, its bytes for the operator and for the node
/// counted in `held`.
async fn relayed(node: &Layered<Both>, n: usize, held: &[Arc<Held>; 2], drain: Drain) -> DuplexStream {
    let id = RelayId::parse(format!("{n:032x}").as_bytes()).unwrap();
    let node_side = node.open(id).await.expect("the node takes the session");
    let (link, relay_client) = tokio::io::duplex(PIPE);
    let [to_operator, to_node] = held.clone();
    let (cr, cw) = tokio::io::split(relay_client);
    let (nr, nw) = tokio::io::split(node_side);
    tokio::spawn(slow(nr, cw, to_operator, drain));
    tokio::spawn(slow(cr, nw, to_node, drain));
    link
}

/// A session over `link` whose client has `settings`: `len` bytes each way,
/// the node's whole by their digest. What the client sent.
async fn carried(link: DuplexStream, settings: Settings, len: usize) -> Vec<u8> {
    let client = client::start(link, Ask::New, settings, &mut OsEntropy).await.unwrap();
    // The stand-in cuts no link: a loss is a failure of the test.
    let connect = |_: &Ended| async { Next::<DuplexStream>::Stop("the stand-in cuts no link".into()) };
    let (app, app_end) = tokio::io::duplex(PIPE);
    let session = tokio::spawn(async move { resume::run(client, app_end, connect, |_| {}, &mut OsEntropy).await });

    let sent = pseudo_random(len, 2);
    let (mut r, mut w) = tokio::io::split(app);
    let writer = {
        let sent = sent.clone();
        tokio::spawn(async move {
            for chunk in sent.chunks(32 * 1024) {
                w.write_all(chunk).await.unwrap();
            }
            // Its write side stays open: the node's `CLOSE` ends the session.
            w
        })
    };
    let mut got = Vec::new();
    tokio::time::timeout(pod_testkit::host::scaled(LIMIT), r.read_to_end(&mut got))
        .await
        .expect("the session ends in time")
        .unwrap();
    let _w = writer.await.unwrap();
    let outcome = tokio::time::timeout(LIMIT, session).await.unwrap().unwrap();
    assert_eq!(got.len(), len, "each byte of the node's: {outcome:?}");
    assert_eq!(Sha256::digest(&got), Sha256::digest(pseudo_random(len, 1)), "the node's bytes whole");
    assert!(matches!(&outcome, Outcome::Layer(e) if matches!(e.end, End::Closed(_) | End::LocalEnd)), "{outcome:?}");
    sent
}

/// One session between a node and a client with a window each (`None` is an
/// end that knows no published queue), `len` bytes each way: the
/// most that waited for the operator, and for the node. The whole window is in
/// flight, whatever the path takes.
async fn one_session(node: Option<usize>, client: Option<usize>, len: usize, drain: Drain) -> [usize; 2] {
    let settings = Settings { paced: false, ..Settings::default() }.on_the_pair();
    let took = Arc::new(Mutex::new(Vec::new()));
    let far = Layered::new(Both { took: took.clone(), len }, settings, 64 * MIB);
    let far = match node {
        Some(window) => far.within(window),
        None => far,
    };
    let near = client.map_or(settings, |window| settings.with_pair_window(window));
    let held: [Arc<Held>; 2] = Default::default();
    let link = relayed(&far, 1, &held, drain).await;
    let sent = carried(link, near, len).await;
    let took = took.lock().unwrap().clone();
    assert_eq!(Sha256::digest(&took), Sha256::digest(&sent), "the operator's bytes whole");
    held.map(|held| held.most())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_slow_operator_and_a_slow_node_never_wait_past_the_relays_bound() {
    let most = one_session(None, None, LEN, RATE).await;
    for (way, most) in ["for the operator", "for the node"].into_iter().zip(most) {
        assert!(
            most <= BOUND,
            "{most} bytes waited {way} at the stand-in: the relay would drop a frame and close with 1011 relay \
             backpressure"
        );
    }
    // The control: the stand-in was the slow part, and its queue was met.
    assert!(most[0] > 256 * 1024, "only {} bytes ever waited for the operator", most[0]);
}

/// Both ends know the queue of 8 MiB: more than the 4 MiB of a buffer with no
/// loan waits in it, and never more than the relay holds.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_published_queue_is_used_past_the_buffer_and_never_passed() {
    let window = reverse_window(Some(PUBLISHED as u64), None);
    let session = one_session(Some(window), Some(window), 3 * PUBLISHED, Drain::AfterFill);
    let most = tokio::time::timeout(pod_testkit::host::scaled(LIMIT), session)
        .await
        .expect("both queues fill and the session ends");
    for (way, most) in ["for the operator", "for the node"].into_iter().zip(most) {
        assert!(most <= PUBLISHED, "{most} bytes waited {way}, past what the relay holds");
        assert!(most > 4 * MIB, "only {most} bytes waited {way}: the window did not follow the queue");
    }
}

/// An end of before knows no published queue: it sends 768 KiB, and takes the
/// larger window of the other end.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_old_end_and_a_new_one_keep_a_window_each() {
    let window = Some(reverse_window(Some(PUBLISHED as u64), None));
    let [to_operator, to_node] = one_session(None, window, 2 * PUBLISHED, FAST).await;
    assert!(to_operator <= BOUND && to_node > 2 * MIB, "an old node: {to_operator} and {to_node} bytes waited");
    assert!(to_node <= PUBLISHED, "{to_node} bytes waited for the node");
    let [to_operator, to_node] = one_session(window, None, 2 * PUBLISHED, FAST).await;
    assert!(to_node <= BOUND && to_operator > 2 * MIB, "an old operator: {to_operator} and {to_node} bytes waited");
    assert!(to_operator <= PUBLISHED, "{to_operator} bytes waited for the operator");
}

/// Sixteen uploads at once to one node over a queue of 1 MiB for all of them,
/// as the default relay has: with a sixteenth of the window each, the relay
/// never meets its bound, and each session is whole.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sixteen_uploads_that_share_a_queue_stay_under_it() {
    const STREAMS: usize = 16;
    const EACH: usize = MIB / 2;
    let settings = Settings::default().on_the_pair();
    let part = Settings { window: settings.window.map(|window| window / STREAMS), ..settings };
    let node = Layered::new(Both { took: Arc::default(), len: EACH }, settings, 64 * MIB);
    // One count for the node: its queue is one. Each operator has its own.
    let to_node = Arc::new(Held::default());
    let mut streams = Vec::new();
    for n in 0..STREAMS {
        let link = relayed(&node, n + 1, &[Arc::default(), to_node.clone()], RATE).await;
        streams.push(tokio::spawn(carried(link, part, EACH)));
    }
    for stream in streams {
        stream.await.expect("a whole session");
    }
    assert!(to_node.most() <= BOUND, "{} bytes waited for the node", to_node.most());
}
