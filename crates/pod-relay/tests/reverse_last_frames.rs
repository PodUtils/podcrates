//! The last frames of an operator's link that breaks: its writes fail while
//! its reads still hold the node's last data, the layer's `CLOSE` and then the
//! end. Each byte that arrived goes to the local side, and the session ends by
//! the node's word. Each schedule comes from its number, which a failure says.
#![cfg(feature = "pair")]

use std::io::{Error, ErrorKind};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use pod_relay::reverse::operator::exchange;
use pod_relay::reverse::{OperatorLimits, Outcome};
use pod_session::client::{self, Outcome as Layered};
use pod_session::keep::Keeper;
use pod_session::record::Role as Side;
use pod_session::resume::{self, Next};
use pod_session::{End, OsEntropy, Settings, far};
use pod_ws::frame::{self, Frame, Role};
use pod_ws::session::RelaySession;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream, ReadBuf, duplex};
use tokio::time::{Instant, sleep, timeout};

const ID: &str = "4914e9e009a64fcb88d47bb8bd1a8417";
const PIPE: usize = 256 * 1024;
const SCHEDULES: u32 = 1000;
/// The bound of a send that failed on what came before it.
const BOUND: Duration = Duration::from_millis(500);

/// The next number of an xorshift, under `most`.
fn next(x: &mut u32, most: u32) -> u32 {
    *x ^= *x << 13;
    *x ^= *x >> 17;
    *x ^= *x << 5;
    *x % most
}

/// The operator's socket, whose writes fail once it is torn.
struct Link {
    inner: DuplexStream,
    torn: Arc<AtomicBool>,
}

impl AsyncRead for Link {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for Link {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<std::io::Result<usize>> {
        if self.torn.load(Ordering::SeqCst) {
            return Poll::Ready(Err(Error::from(ErrorKind::BrokenPipe)));
        }
        Pin::new(&mut self.inner).poll_write(cx, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

fn encoded(opcode: u8, payload: &[u8]) -> Vec<u8> {
    frame::encode(&Frame { fin: true, opcode, payload: payload.to_vec() }, Role::Server, [0; 4])
}

/// The relay's side of the operator's socket.
struct Relay {
    peer: DuplexStream,
    torn: Arc<AtomicBool>,
}

impl Relay {
    /// The operator over `limits`: the relay's side after its `ready`, the
    /// user's side, and the outcome.
    async fn start(limits: OperatorLimits) -> (Relay, DuplexStream, tokio::task::JoinHandle<Outcome>) {
        let ((inner, mut peer), (io, local)) = (duplex(PIPE), duplex(PIPE));
        let torn = Arc::new(AtomicBool::new(false));
        let link = Link { inner, torn: torn.clone() };
        let task = tokio::spawn(exchange(RelaySession::new(link, Vec::new(), None, BOUND), io, limits));
        let ready = format!(r#"{{"type":"ready","id":"{ID}"}}"#);
        peer.write_all(&encoded(frame::OPCODE_TEXT, ready.as_bytes())).await.unwrap();
        (Relay { peer, torn }, local, task)
    }

    /// The operator's writes fail from now on, and `bytes` still arrive, in
    /// frames and reads of the schedule `x`, then `close`, when one comes, and
    /// the end. They take less than the bound: no read is shorter than 200 bytes.
    async fn tear(mut self, bytes: &[u8], close: bool, x: &mut u32) {
        let mut sent = Vec::new();
        let mut rest = bytes;
        while !rest.is_empty() {
            let (one, more) = rest.split_at((1 + next(x, 1500) as usize).min(rest.len()));
            sent.extend(encoded(frame::OPCODE_BINARY, one));
            rest = more;
        }
        if close {
            sent.extend(encoded(frame::OPCODE_CLOSE, &1000u16.to_be_bytes()));
        }
        let early = next(x, sent.len() as u32 + 1) as usize;
        self.peer.write_all(&sent[..early]).await.unwrap();
        self.torn.store(true, Ordering::SeqCst);
        for part in sent[early..].chunks(200 + next(x, 4000) as usize) {
            self.peer.write_all(part).await.unwrap();
            if next(x, 3) == 0 {
                tokio::task::yield_now().await;
            }
            if next(x, 8) == 0 {
                sleep(Duration::from_millis(1)).await;
            }
        }
    }
}

/// Input that goes on until nobody takes it.
async fn type_on(mut to: impl AsyncWrite + Unpin, mut x: u32) {
    while to.write_all(&vec![7; 1 + next(&mut x, 1000) as usize]).await.is_ok() {
        match next(&mut x, 3) {
            0 => sleep(Duration::from_millis(1)).await,
            _ => tokio::task::yield_now().await,
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_node_s_last_bytes_reach_the_local_side_of_a_link_whose_writes_fail() {
    for seed in 1..=SCHEDULES {
        let mut x = seed.wrapping_mul(2_654_435_761);
        let (relay, local, task) = Relay::start(OperatorLimits::default()).await;
        let (mut from, to) = tokio::io::split(local);
        let input = tokio::spawn(type_on(to, x));
        sleep(Duration::from_millis(next(&mut x, 3).into())).await;
        let last: Vec<u8> = (0..1 + next(&mut x, 20_000)).map(|n| (n % 251) as u8).collect();
        let close = next(&mut x, 2) == 0;
        let begun = Instant::now();
        relay.tear(&last, close, &mut x).await;
        let torn = begun.elapsed();
        let outcome = task.await.unwrap();
        assert!(begun.elapsed() <= torn + Duration::from_millis(5), "schedule {seed}: {:?}", begun.elapsed());
        let mut came = Vec::new();
        from.read_to_end(&mut came).await.unwrap();
        assert!(came == last, "schedule {seed}: {} of {} bytes came", came.len(), last.len());
        let code = if close { 1000 } else { 1006 };
        assert!(matches!(outcome, Outcome::Ended { code: c, .. } if c == code), "schedule {seed}: {outcome:?}");
        input.abort();
    }
}

/// The relay between the operator and the node's far end: the node's target
/// ends, the link tears, and the node's last records still arrive.
async fn carry(mut relay: Relay, mut node: DuplexStream, ended: Arc<AtomicBool>, mut x: u32) {
    let (mut buf, mut sent, mut got) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024], Vec::new());
    while !ended.load(Ordering::SeqCst) {
        tokio::select! {
            n = node.read(&mut buf) => {
                let n = n.unwrap();
                relay.peer.write_all(&encoded(frame::OPCODE_BINARY, &buf[..n])).await.unwrap();
            }
            n = relay.peer.read(&mut sent) => {
                got.extend_from_slice(&sent[..n.unwrap()]);
                while let Some((f, used)) = frame::decode(&got, Role::Client).unwrap() {
                    got.drain(..used);
                    if f.opcode == frame::OPCODE_BINARY {
                        node.write_all(&f.payload).await.unwrap();
                    }
                }
            }
        }
    }
    // The node says all that it has, its `CLOSE` last.
    let mut last = Vec::new();
    while let Ok(Ok(n)) = timeout(Duration::from_millis(20), node.read(&mut buf)).await {
        if n == 0 {
            break;
        }
        last.extend_from_slice(&buf[..n]);
    }
    let close = next(&mut x, 2) == 0;
    relay.tear(&last, close, &mut x).await;
}

#[tokio::test(start_paused = true)]
async fn a_session_of_the_layer_ends_by_the_close_that_came_before_the_link_broke() {
    for seed in 1..=SCHEDULES {
        let mut x = seed.wrapping_mul(2_654_435_761);
        let settings = Settings { require_layer: true, ..Settings::default() }.on_the_pair();
        let limits = OperatorLimits { node_ends: Some(Duration::from_secs(35)), ..OperatorLimits::default() };
        let (relay, local, task) = Relay::start(limits).await;
        let (node, far_link) = duplex(PIPE);
        let ended = Arc::new(AtomicBool::new(false));
        let size = 1 + next(&mut x, 20_000);
        let last: Vec<u8> = (0..size).map(|n| (n % 251) as u8).collect();
        let (mut target, app) = duplex(PIPE);
        let node_side = tokio::spawn(async move {
            let keeper = Keeper::new(Duration::from_secs(600));
            far::serve(far_link, Side::NODE, settings, &keeper, 64 << 20, || async { Ok::<_, String>(app) }).await;
        });
        let relaying = tokio::spawn(carry(relay, node, ended.clone(), x));
        let client = client::start_early(local, settings, &mut OsEntropy, &[]).await.expect("a session");
        let (ours, theirs) = duplex(PIPE);
        let (mut from, to) = tokio::io::split(ours);
        let input = tokio::spawn(type_on(to, x));
        let given = last.clone();
        let over = ended.clone();
        tokio::spawn(async move {
            let mut first = [0u8; 1000];
            target.read_exact(&mut first).await.unwrap();
            over.store(true, Ordering::SeqCst);
            target.write_all(&given).await.unwrap();
        });
        let (begun, dials) = (Instant::now(), AtomicUsize::new(0));
        let connect = |_: &pod_session::Ended| {
            dials.fetch_add(1, Ordering::SeqCst);
            async { Next::<DuplexStream>::Stop("a resume of a session that ended".into()) }
        };
        let outcome = Box::pin(resume::run(client, theirs, connect, |_| {}, &mut OsEntropy)).await;
        let ended = matches!(&outcome, Layered::Layer(ended) if matches!(ended.end, End::Closed(_)));
        assert!(ended && dials.load(Ordering::SeqCst) == 0, "schedule {seed}: {outcome:?}");
        assert!(begun.elapsed() < BOUND, "schedule {seed}: {:?}", begun.elapsed());
        let mut came = Vec::new();
        from.read_to_end(&mut came).await.unwrap();
        assert!(came == last, "schedule {seed}: {} of {} bytes came", came.len(), last.len());
        relaying.await.unwrap();
        task.await.unwrap();
        input.abort();
        node_side.abort();
    }
}

/// A local side that takes nothing holds the end for the bound, and no more.
#[tokio::test(start_paused = true)]
async fn a_local_side_that_takes_nothing_holds_the_end_for_the_bound_alone() {
    let ((inner, mut peer), (io, mut local)) = (duplex(PIPE), duplex(1000));
    let torn = Arc::new(AtomicBool::new(false));
    let link = Link { inner, torn: torn.clone() };
    let task = tokio::spawn(exchange(RelaySession::new(link, Vec::new(), None, BOUND), io, OperatorLimits::default()));
    let ready = format!(r#"{{"type":"ready","id":"{ID}"}}"#);
    peer.write_all(&encoded(frame::OPCODE_TEXT, ready.as_bytes())).await.unwrap();
    sleep(Duration::from_millis(1)).await;
    torn.store(true, Ordering::SeqCst);
    local.write_all(b"input").await.unwrap();
    sleep(Duration::from_millis(1)).await;
    let begun = Instant::now();
    peer.write_all(&encoded(frame::OPCODE_BINARY, &[1; 5000])).await.unwrap();
    let outcome = task.await.unwrap();
    assert!(matches!(outcome, Outcome::Ended { code: 1006, .. }), "{outcome:?}");
    assert!(begun.elapsed() <= BOUND, "{:?}", begun.elapsed());
}
