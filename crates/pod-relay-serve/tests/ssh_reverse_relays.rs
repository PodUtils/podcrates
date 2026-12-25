//! One stream of the resumable layer past the limits of a relay's session
//! and past the loss of a relay, over the daemon's reverse road with
//! `pod-relay`'s own node and operator (`reverse::several`):
//!
//! * more than two times the contract's 64 MiB of a session go through one
//!   relay in one stream, which moves to a new leg before each cap;
//! * the relay of the stream dies in its middle, with no Close, as a host
//!   that is lost: the stream goes on over the other relay, with the one
//!   connection of the node to its target;
//! * the first relay is down at the start of the node and of the operator;
//! * the first relay is up, and the node is not joined there.
//!
//! Each stream comes back whole, compared by its SHA-256 digest. A relay of
//! these tests runs in a runtime of its own, whose end drops its listener and
//! each of its sockets at once.

mod reverse_harness;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_relay::pair::{OperatorPart, Pair};
use pod_relay::reverse::several::{self, Config, Several};
use pod_relay::reverse::{self, ChannelHandler, Exit, Layered, NodeConfig, OperatorLimits, Wire};
use pod_relay_core::contract::ssh::reverse::SESSION_BYTES_MAX;
use pod_session::client::Outcome;
use pod_session::resume::Note;
use pod_session::{End, Settings};
use pod_ws::Trust;
use reverse_harness::{Role, context, echo, pattern};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{oneshot, watch};

const MIB: usize = 1 << 20;
/// The bound on each step.
const LIMIT: Duration = Duration::from_secs(30);
/// The bound on a whole test: a slow host carries the long streams too.
const WHOLE: Duration = Duration::from_secs(400);
/// One write of the test's stream.
const CHUNK: usize = 64 * 1024;
/// A long stream, each way: more than one session of a relay carries both
/// ways together.
const LONG: usize = 80 * MIB;
/// A short stream, each way.
const SHORT: usize = MIB;
/// Each direction of the pipe between the application and the layer.
const PIPE: usize = 256 * 1024;

const _: () = assert!(LONG as u64 > SESSION_BYTES_MAX);

/// The layer's settings on the pair's road, at both ends.
fn layer() -> Settings {
    Settings { require_layer: true, ..Settings::default() }.on_the_pair()
}

/// A relay that can die.
struct Mortal {
    role: Role,
    runtime: Option<tokio::runtime::Runtime>,
}

impl Mortal {
    async fn start() -> Mortal {
        let mut builder = tokio::runtime::Builder::new_multi_thread();
        let runtime = builder.worker_threads(2).enable_all().build().expect("a runtime");
        let role = runtime.spawn(Role::start()).await.expect("the relay");
        Mortal { role, runtime: Some(runtime) }
    }

    /// The relay is gone: no Close, and no answer to a new connection.
    fn die(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

impl Drop for Mortal {
    // A runtime that drops inside another one panics.
    fn drop(&mut self) {
        self.die();
    }
}

/// The lines of a node.
type Lines = Arc<Mutex<Vec<String>>>;

/// The node of `pair`, with the sessions of `handler`, until `stop`.
async fn node(pair: Pair, handler: Layered<ChannelHandler>, lines: Lines, mut stop: watch::Receiver<bool>) -> Exit {
    let (trust, ctx) = (Trust::Default, context());
    let say = move |line: String| lines.lock().unwrap().push(line);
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
    let stopped = async move {
        let _ = stop.wait_for(|stop| *stop).await;
    };
    Box::pin(reverse::run(&mut config, Arc::new(handler), stopped)).await
}

/// Until `lines` holds one that starts with `head`.
async fn until_line(lines: &Lines, head: &str) {
    let looked = async {
        while !lines.lock().unwrap().iter().any(|line| line.starts_with(head)) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let found = tokio::time::timeout(LIMIT, looked).await;
    assert!(found.is_ok(), "the node said no {head:?}: {:?}", lines.lock().unwrap());
}

/// The operator's legs over `parts`.
fn legs(parts: Vec<OperatorPart>) -> Arc<Several> {
    let config = Config {
        parts,
        trust: Trust::Default,
        ctx: context(),
        timeout: LIMIT,
        limits: OperatorLimits::default(),
        wire: Wire::PlainLoopback,
    };
    Arc::new(Several::new(config).expect("a relay"))
}

/// `size` bytes into `to`, no two chunks the same: their digest. At half of
/// them, `half` hears it, and the rest waits for `go`.
async fn send<W: AsyncWrite + Unpin>(
    to: &mut W,
    size: usize,
    half: oneshot::Sender<()>,
    go: oneshot::Receiver<()>,
) -> Vec<u8> {
    let mut digest = Sha256::new();
    let mut gate = Some((half, go));
    for n in 0..size / CHUNK {
        if n >= size / CHUNK / 2
            && let Some((half, go)) = gate.take()
        {
            let _ = half.send(());
            let _ = go.await;
        }
        let chunk = pattern(CHUNK, 2 * n as u32 + 1);
        digest.update(&chunk);
        to.write_all(&chunk).await.expect("the application writes");
    }
    digest.finalize().to_vec()
}

/// `size` bytes of `from`, or what came before its end: the count and the
/// digest.
async fn take<R: AsyncRead + Unpin>(from: &mut R, size: usize) -> (usize, Vec<u8>) {
    let (mut digest, mut count) = (Sha256::new(), 0);
    let mut buf = vec![0u8; CHUNK];
    while count < size {
        let most = (size - count).min(CHUNK);
        match from.read(&mut buf[..most]).await {
            Ok(n) if n > 0 => {
                digest.update(&buf[..n]);
                count += n;
            }
            _ => break,
        }
    }
    (count, digest.finalize().to_vec())
}

/// What the user of a stream saw of it.
struct Carried {
    notes: Vec<Note>,
    outcome: Outcome,
}

impl Carried {
    fn count(&self, what: impl Fn(&Note) -> bool) -> usize {
        self.notes.iter().filter(|note| what(note)).count()
    }

    fn moves(&self) -> usize {
        self.count(|note| matches!(note, Note::Moved { .. }))
    }

    fn losses(&self) -> usize {
        self.count(|note| matches!(note, Note::Lost { .. }))
    }

    fn resumes(&self) -> usize {
        self.count(|note| matches!(note, Note::Resumed { .. }))
    }
}

/// One stream over `legs`: `size` bytes go to the node's echo and come back,
/// whole by their digest. `half` runs when half of them went, and the rest
/// waits for its end.
async fn stream(legs: &Arc<Several>, size: usize, half: impl AsyncFnOnce()) -> Carried {
    let starting = tokio::time::timeout(4 * LIMIT, legs.start(layer()));
    let client = starting.await.expect("a start in time").unwrap_or_else(|e| panic!("no session: {e}"));
    let notes: Arc<Mutex<Vec<Note>>> = Arc::default();
    let (app, app_end) = tokio::io::duplex(PIPE);
    // A consumer runs the session in a task of its own.
    let session = {
        let (legs, notes) = (legs.clone(), notes.clone());
        let note = move |note: Note| notes.lock().unwrap().push(note);
        tokio::spawn(async move { several::carry(&legs, client, app_end, note).await })
    };
    let (mut r, mut w) = tokio::io::split(app);
    let ((at_half, half_sent), (go, gone)) = (oneshot::channel(), oneshot::channel());
    let middle = async {
        half_sent.await.expect("half of the stream went");
        half().await;
        let _ = go.send(());
    };
    let (sent, (count, back), ()) = tokio::join!(send(&mut w, size, at_half, gone), take(&mut r, size), middle);
    let seen = || notes.lock().unwrap().clone();
    assert_eq!(count, size, "each byte came back; the steps: {:?}", seen());
    assert_eq!(back, sent, "the digest of what came back is the digest of what went; the steps: {:?}", seen());
    w.shutdown().await.expect("the end of the input");
    let outcome = tokio::time::timeout(2 * LIMIT, session).await.expect("the end in time").expect("the session");
    Carried { notes: seen(), outcome }
}

fn assert_ended_well(carried: &Carried) {
    let ended = matches!(&carried.outcome, Outcome::Layer(ended) if matches!(ended.end, End::LocalEnd));
    assert!(ended, "{:?}; the steps: {:?}", carried.outcome, carried.notes);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_past_the_byte_cap_of_a_session_goes_on_with_equal_digests() {
    let relay = Role::start().await;
    let pair = relay.pair();
    let legs = legs(vec![OperatorPart::of(&pair)]);
    let opened = Arc::new(AtomicUsize::new(0));
    let handler = Layered::new(echo(opened.clone()), layer(), reverse::layered::NODE_BUDGET);
    let (lines, (stop, stopped)) = (Lines::default(), watch::channel(false));
    let test = async {
        until_line(&lines, "online").await;
        let carried = stream(&legs, LONG, async || {}).await;
        let _ = stop.send(true);
        carried
    };
    let both = async { tokio::join!(test, node(pair, handler, lines.clone(), stopped)) };
    let (carried, exit) = tokio::time::timeout(WHOLE, both).await.expect("in time");

    assert_ended_well(&carried);
    // 160 MiB both ways, and a move at 48 MiB of each leg.
    assert!(carried.moves() >= 2, "the stream moved before each cap: {:?}", carried.notes);
    assert_eq!(carried.losses(), 0, "no leg met the cap: {:?}", carried.notes);
    assert_eq!(opened.load(Ordering::SeqCst), 1, "one connection of the node to its target");
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_goes_on_over_the_other_relay_when_its_relay_dies() {
    let mut relays = [Mortal::start().await, Mortal::start().await];
    let (a, b) = (relays[0].role.pair(), relays[1].role.pair());
    let legs = legs(vec![OperatorPart::of(&a), OperatorPart::of(&b)]);
    let opened = Arc::new(AtomicUsize::new(0));
    let at_a = Layered::new(echo(opened.clone()), layer(), reverse::layered::NODE_BUDGET);
    let at_b = at_a.beside();
    let (a_lines, b_lines) = (Lines::default(), Lines::default());
    let (stop, stopped) = watch::channel(false);
    let test = async {
        until_line(&a_lines, "online").await;
        until_line(&b_lines, "online").await;
        let mut died = 0;
        let carried = stream(&legs, LONG, async || {
            // The relay of the stream now: a move can change it.
            died = legs.at();
            relays[died].die();
        })
        .await;
        let _ = stop.send(true);
        (carried, died)
    };
    let all = async {
        tokio::join!(
            test,
            node(a, at_a, a_lines.clone(), stopped.clone()),
            node(b, at_b, b_lines.clone(), stopped.clone())
        )
    };
    let ((carried, died), a_exit, b_exit) = tokio::time::timeout(WHOLE, all).await.expect("in time");

    assert_ended_well(&carried);
    assert!(carried.losses() >= 1 && carried.resumes() >= 1, "a loss, then a resume: {:?}", carried.notes);
    assert_eq!(legs.at(), 1 - died, "the stream ended over the relay that lives");
    assert!(relays[1 - died].role.said("reverse open"), "the other relay carried a leg");
    assert_eq!(opened.load(Ordering::SeqCst), 1, "one connection of the node to its target");
    assert!(matches!((&a_exit, &b_exit), (Exit::Stopped, Exit::Stopped)), "{a_exit:?} {b_exit:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_and_a_stream_start_with_the_first_relay_down() {
    let (mut first, second) = (Mortal::start().await, Mortal::start().await);
    let (a, b) = (first.role.pair(), second.role.pair());
    first.die();
    let legs = legs(vec![OperatorPart::of(&a), OperatorPart::of(&b)]);
    let at_a = Layered::new(echo(Arc::default()), layer(), reverse::layered::NODE_BUDGET);
    let at_b = at_a.beside();
    let (a_lines, b_lines) = (Lines::default(), Lines::default());
    let (stop, stopped) = watch::channel(false);
    let test = async {
        until_line(&b_lines, "online").await;
        let carried = stream(&legs, SHORT, async || {}).await;
        // The node says that it does not reach the first relay, and tries on.
        until_line(&a_lines, "the node could not connect to the relay").await;
        let _ = stop.send(true);
        carried
    };
    let all = async {
        tokio::join!(
            test,
            node(a, at_a, a_lines.clone(), stopped.clone()),
            node(b, at_b, b_lines.clone(), stopped.clone())
        )
    };
    let (carried, a_exit, b_exit) = tokio::time::timeout(WHOLE, all).await.expect("in time");

    assert_ended_well(&carried);
    assert_eq!(carried.losses(), 0, "the stream started on a relay that is up: {:?}", carried.notes);
    assert_eq!(legs.at(), 1);
    assert!(matches!((&a_exit, &b_exit), (Exit::Stopped, Exit::Stopped)), "{a_exit:?} {b_exit:?}");
}

/// A relay takes the operator's leg while no node is joined there, and ends
/// it with `1011 node unavailable`: the session starts on the next relay.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_starts_on_the_relay_where_the_node_is_joined() {
    let (first, second) = (Role::start().await, Role::start().await);
    let (a, b) = (first.pair(), second.pair());
    let legs = legs(vec![OperatorPart::of(&a), OperatorPart::of(&b)]);
    let handler = Layered::new(echo(Arc::default()), layer(), reverse::layered::NODE_BUDGET);
    let (lines, (stop, stopped)) = (Lines::default(), watch::channel(false));
    let test = async {
        until_line(&lines, "online").await;
        let carried = stream(&legs, SHORT, async || {}).await;
        let _ = stop.send(true);
        carried
    };
    let both = async { tokio::join!(test, node(b, handler, lines.clone(), stopped)) };
    let (carried, exit) = tokio::time::timeout(WHOLE, both).await.expect("in time");

    assert_ended_well(&carried);
    assert_eq!(legs.at(), 1);
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
}
