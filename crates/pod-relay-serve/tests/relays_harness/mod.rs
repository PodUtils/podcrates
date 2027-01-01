//! A node and an operator's streams over several relays, for the tests of
//! `reverse::several`: relays that can die, a way to a relay that a test can
//! silence or cut, the node of a pair, and a stream that compares what comes
//! back by its SHA-256 digest.

// Each test binary uses a part of it.
#![allow(dead_code)]

#[path = "../reverse_harness/mod.rs"]
pub mod reverse_harness;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_relay::pair::{OperatorPart, Pair};
use pod_relay::reverse::several::{Config, Place, Session, Several};
use pod_relay::reverse::{self, ChannelHandler, Exit, Layered, NodeConfig, OperatorLimits, Wire};
use pod_session::client::Outcome;
use pod_session::resume::Note;
use pod_session::{End, Settings};
use pod_ws::Trust;
use reverse_harness::{Role, context, pattern};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, watch};
use tokio::time::Instant;

pub const MIB: usize = 1 << 20;
/// The bound on each step.
pub const LIMIT: Duration = Duration::from_secs(30);
/// The bound on a whole test, for a slow host.
pub const WHOLE: Duration = Duration::from_secs(180);
/// One write of the test's stream.
const CHUNK: usize = 64 * 1024;
/// A stream, each way, that a loss meets in its middle: more than each queue
/// and window on the way holds.
pub const LOSS: usize = 8 * MIB;
/// A short stream, each way.
pub const SHORT: usize = MIB;
/// Each direction of the pipe between the application and the layer.
pub const PIPE: usize = 256 * 1024;

/// The settings of an operator: the window of the pair's road is
/// `Several::start`'s to give.
pub fn layer() -> Settings {
    Settings { require_layer: true, ..Settings::default() }
}

/// [`layer`] with a short silence limit for the speed of the host.
pub fn dead_soon() -> Settings {
    Settings {
        ping_every: Duration::from_secs(1),
        dead_after: pod_testkit::host::scaled(Duration::from_secs(3)),
        ..layer()
    }
}

/// The node's sessions, in front of `target`.
pub fn sessions(target: ChannelHandler) -> Layered<ChannelHandler> {
    Layered::new(target, layer().on_the_pair(), reverse::layered::NODE_BUDGET)
}

/// A relay that can die.
pub struct Mortal {
    pub role: Role,
    runtime: Option<tokio::runtime::Runtime>,
}

impl Mortal {
    pub async fn start() -> Mortal {
        let mut builder = tokio::runtime::Builder::new_multi_thread();
        let runtime = builder.worker_threads(2).enable_all().build().expect("a runtime");
        let role = runtime.spawn(Role::start()).await.expect("the relay");
        Mortal { role, runtime: Some(runtime) }
    }

    /// The relay is gone: no Close, and no answer to a new connection.
    pub fn die(&mut self) {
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

/// What a [`Door`] does with its connections, by their numbers from 0: each
/// one below `silent` carries nothing more, and each one below `cut` ends.
#[derive(Debug, Clone, Copy, Default)]
struct Hold {
    silent: usize,
    cut: usize,
    /// The relay hears it when the client of a silent connection leaves.
    tells: bool,
}

/// One connection of a [`Door`].
#[derive(Debug, Clone, Copy)]
struct Hop {
    opened: Instant,
    /// It ended, and not by the test.
    left: bool,
}

/// A way of its own to a relay, on the loopback. A test can make it silent:
/// both sockets of a connection stay open, and no byte passes. The relay's
/// socket stays open after the client left too, as on a dead path: nothing
/// arrives there, no end and no reset. Nothing reads it, so what the relay
/// writes fills the buffers of the kernel and then waits, as it does with no
/// acknowledgement of the far side; no write fails.
pub struct Door {
    port: u16,
    hold: watch::Sender<Hold>,
    hops: Arc<Mutex<Vec<Hop>>>,
}

impl Door {
    /// A way to the relay at `to` on the loopback.
    pub async fn before(to: u16) -> Door {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
        let port = listener.local_addr().expect("its address").port();
        let (hold, held) = watch::channel(Hold::default());
        let hops: Arc<Mutex<Vec<Hop>>> = Arc::default();
        let seen = hops.clone();
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                let number = {
                    let mut hops = seen.lock().unwrap();
                    hops.push(Hop { opened: Instant::now(), left: false });
                    hops.len() - 1
                };
                let (held, seen) = (held.clone(), seen.clone());
                let left = move || seen.lock().unwrap()[number].left = true;
                tokio::spawn(hop(client, to, number, held, left));
            }
        });
        Door { port, hold, hops }
    }

    /// The port of the way.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// `pair` of the relay, for a node that reaches it by this way.
    pub fn pair(&self, mut pair: Pair) -> Pair {
        pair.relay.port = self.port;
        pair
    }

    /// The operator's part of `pair`, for an operator that reaches the relay
    /// by this way.
    pub fn part(&self, pair: &Pair) -> OperatorPart {
        let mut part = OperatorPart::of(pair);
        part.relay.port = self.port;
        part
    }

    /// No byte passes from now on, also of a new connection.
    pub fn silence(&self) {
        self.hold.send_modify(|hold| hold.silent = usize::MAX);
    }

    /// No byte of the connections that are open passes from now on.
    pub fn silence_open(&self) {
        let open = self.opened().len();
        self.hold.send_modify(|hold| hold.silent = open);
    }

    /// [`Door::silence_open`], and the relay's socket ends once the client
    /// of a silent connection left: a way whose far part lives.
    pub fn silence_open_until_left(&self) {
        let open = self.opened().len();
        self.hold.send_modify(|hold| (hold.silent, hold.tells) = (open, true));
    }

    /// The connections that are open end.
    pub fn cut_open(&self) {
        let open = self.opened().len();
        self.hold.send_modify(|hold| hold.cut = open);
    }

    /// When each connection opened.
    pub fn opened(&self) -> Vec<Instant> {
        self.hops.lock().unwrap().iter().map(|hop| hop.opened).collect()
    }

    /// Whether the connection `number` ended, and not by the test: a silent
    /// one ends so when its client leaves.
    pub fn left(&self, number: usize) -> bool {
        self.hops.lock().unwrap()[number].left
    }
}

/// Carry the connection `number` to the relay at `to`, as `held` says. `left`
/// hears that it ended, and not by the test.
async fn hop(mut client: TcpStream, to: u16, number: usize, mut held: watch::Receiver<Hold>, left: impl FnOnce()) {
    let mut held_too = held.clone();
    let mut relay = None;
    let carried = async {
        let to_relay = relay.insert(TcpStream::connect(("127.0.0.1", to)).await?);
        client.set_nodelay(true)?;
        to_relay.set_nodelay(true)?;
        tokio::io::copy_bidirectional(&mut client, to_relay).await.map(|_| ())
    };
    let silent = tokio::select! {
        biased;
        _ = held.wait_for(|hold| number < hold.silent) => true,
        _ = held_too.wait_for(|hold| number < hold.cut) => false,
        _ = carried => return left(),
    };
    if !silent {
        return;
    }
    // Both sockets stay open: what the client sends is taken and goes nowhere,
    // and what the relay sends waits.
    let mut buf = vec![0u8; CHUNK];
    let leaves = async { while matches!(client.read(&mut buf).await, Ok(n) if n > 0) {} };
    tokio::select! {
        () = leaves => left(),
        _ = held_too.wait_for(|hold| number < hold.cut) => return,
    }
    // The relay hears nothing of it until the test ends its door.
    let _ = held_too.wait_for(|hold| hold.tells || number < hold.cut).await;
    drop(relay);
}

/// The lines of a node.
pub type Lines = Arc<Mutex<Vec<String>>>;

/// The node of `pair`, with the sessions of `handler`, until `stop`.
pub async fn node<H: reverse::Handler>(
    pair: Pair,
    handler: Layered<H>,
    lines: Lines,
    mut stop: watch::Receiver<bool>,
) -> Exit {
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
pub async fn until_line(lines: &Lines, head: &str) {
    let found = until(LIMIT, || lines.lock().unwrap().iter().any(|line| line.starts_with(head))).await;
    assert!(found, "the node said no {head:?}: {:?}", lines.lock().unwrap());
}

/// Whether `true_now` is true within `limit`.
pub async fn until(limit: Duration, true_now: impl Fn() -> bool) -> bool {
    let looked = async {
        while !true_now() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(limit, looked).await.is_ok()
}

/// The operator's relays that hold `places`.
pub fn over<P: Into<Place>>(places: impl IntoIterator<Item = P>) -> Several {
    over_in(places, context())
}

pub fn over_in<P: Into<Place>>(places: impl IntoIterator<Item = P>, ctx: pod_relay::Context) -> Several {
    let config = Config {
        places: places.into_iter().map(Into::into).collect(),
        trust: Trust::Default,
        ctx,
        timeout: LIMIT,
        limits: OperatorLimits::default(),
        wire: Wire::PlainLoopback,
    };
    Several::new(config).unwrap_or_else(|why| panic!("no relays: {why}"))
}

/// A new session over `several`.
pub async fn start(several: &Several, settings: Settings) -> Session {
    let starting = tokio::time::timeout(4 * LIMIT, several.start(settings));
    starting.await.expect("a start in time").unwrap_or_else(|e| panic!("no session: {e}"))
}

/// What a stream did so far, for the words of a test that meets its time
/// limit.
#[derive(Clone, Default)]
pub struct Seen {
    notes: Arc<Mutex<Vec<(Instant, Note)>>>,
    /// The bytes that the application wrote, and those that came back.
    went: Arc<AtomicUsize>,
    back: Arc<AtomicUsize>,
}

impl Seen {
    /// The bytes that the application wrote, and those that came back.
    pub fn bytes(&self) -> (usize, usize) {
        (self.went.load(Ordering::SeqCst), self.back.load(Ordering::SeqCst))
    }
}

impl std::fmt::Display for Seen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (went, back) = self.bytes();
        write!(f, "{went} bytes went, {back} came back, the steps: {:?}", self.notes.lock().unwrap())
    }
}

/// `size` bytes into `to`, no two chunks the same: their digest. At half of
/// them, `half` hears it, and the rest waits for `go`.
async fn send<W: AsyncWrite + Unpin>(
    to: &mut W,
    size: usize,
    went: &AtomicUsize,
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
        went.fetch_add(chunk.len(), Ordering::SeqCst);
    }
    digest.finalize().to_vec()
}

/// `size` bytes of `from`, or what came before its end: the count and the
/// digest.
async fn take<R: AsyncRead + Unpin>(from: &mut R, size: usize, back: &AtomicUsize) -> (usize, Vec<u8>) {
    let (mut digest, mut count) = (Sha256::new(), 0);
    let mut buf = vec![0u8; CHUNK];
    while count < size {
        let most = (size - count).min(CHUNK);
        match from.read(&mut buf[..most]).await {
            Ok(n) if n > 0 => {
                digest.update(&buf[..n]);
                count += n;
                back.fetch_add(n, Ordering::SeqCst);
            }
            _ => break,
        }
    }
    (count, digest.finalize().to_vec())
}

/// What the user of a stream saw of it: each step with its time.
pub struct Carried {
    pub notes: Vec<(Instant, Note)>,
    pub outcome: Outcome,
}

impl Carried {
    pub fn count(&self, what: impl Fn(&Note) -> bool) -> usize {
        self.notes.iter().filter(|(_, note)| what(note)).count()
    }

    pub fn moves(&self) -> usize {
        self.count(|note| matches!(note, Note::Moved { .. }))
    }

    pub fn losses(&self) -> usize {
        self.count(|note| matches!(note, Note::Lost { .. }))
    }

    pub fn resumes(&self) -> usize {
        self.count(|note| matches!(note, Note::Resumed { .. }))
    }

    /// When the first resume came.
    pub fn resumed_at(&self) -> Instant {
        let resumed = self.notes.iter().find(|(_, note)| matches!(note, Note::Resumed { .. }));
        resumed.unwrap_or_else(|| panic!("no resume: {:?}", self.notes)).0
    }
}

/// One stream in `session`: `size` bytes go to the node's echo and come back,
/// whole by their digest. `half` runs when half of them went, and the rest
/// waits for its end.
pub async fn stream(session: Session, size: usize, half: impl AsyncFnOnce()) -> Carried {
    stream_heard(session, size, half, |_| {}).await
}

/// [`stream`], whose steps `hear` hears as they come.
pub async fn stream_heard(
    session: Session,
    size: usize,
    half: impl AsyncFnOnce(),
    hear: impl FnMut(&Note) + Send + 'static,
) -> Carried {
    stream_seen(session, size, half, hear, Seen::default()).await
}

/// [`stream_heard`], whose steps and bytes `so_far` has as they come.
pub async fn stream_seen(
    session: Session,
    size: usize,
    half: impl AsyncFnOnce(),
    mut hear: impl FnMut(&Note) + Send + 'static,
    so_far: Seen,
) -> Carried {
    let Seen { notes, went, back: returned } = so_far;
    let (app, app_end) = tokio::io::duplex(PIPE);
    // A consumer runs the session in a task of its own.
    let session = {
        let notes = notes.clone();
        let note = move |note: Note| {
            hear(&note);
            notes.lock().unwrap().push((Instant::now(), note));
        };
        tokio::spawn(async move { session.carry(app_end, note).await })
    };
    let (mut r, mut w) = tokio::io::split(app);
    let ((at_half, half_sent), (go, gone)) = (oneshot::channel(), oneshot::channel());
    let middle = async {
        half_sent.await.expect("half of the stream went");
        half().await;
        let _ = go.send(());
    };
    let (sent, (count, back), ()) =
        tokio::join!(send(&mut w, size, &went, at_half, gone), take(&mut r, size, &returned), middle);
    let seen = || notes.lock().unwrap().clone();
    assert_eq!(count, size, "each byte came back; the steps: {:?}", seen());
    assert_eq!(back, sent, "the digest of what came back is the digest of what went; the steps: {:?}", seen());
    w.shutdown().await.expect("the end of the input");
    let outcome = tokio::time::timeout(2 * LIMIT, session).await.expect("the end in time").expect("the session");
    Carried { notes: seen(), outcome }
}

pub fn assert_ended_well(carried: &Carried) {
    let ended = matches!(&carried.outcome, Outcome::Layer(ended) if matches!(ended.end, End::LocalEnd));
    assert!(ended, "{:?}; the steps: {:?}", carried.outcome, carried.notes);
}
