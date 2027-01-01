//! One session over roads that have byte limits and fall at random: each byte
//! arrives once and in order, also after one side ended its direction.

#[path = "support/carrier.rs"]
mod carrier;
mod support;

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use carrier::{Carrier, PIPE};
use pod_core::{BoxFuture, BoxedIo, NoEvents};
use pod_session::pipe;
use pod_session::{Ask, End, OsEntropy, Settings, client, keep::Keeper};
use pod_ways::{Door, Facts, Miss, Road, Shared, Stand, Ways};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf, split};
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};

const UP: usize = 3 << 20;
const DOWN: usize = 5 << 20;
/// More than the greeting of one link that a race drops.
const GREETING: u64 = 1024;

/// A carrier with a limit, and the bytes that its links carried.
struct Counted {
    carrier: Arc<Carrier>,
    facts: Facts,
    bytes: Arc<AtomicU64>,
    links: AtomicU64,
}

struct Count(BoxedIo, Arc<AtomicU64>);

impl AsyncRead for Count {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let result = Pin::new(&mut self.0).poll_read(cx, buf);
        self.1.fetch_add((buf.filled().len() - before) as u64, Ordering::Relaxed);
        result
    }
}
impl AsyncWrite for Count {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.0).poll_write(cx, buf);
        if let Poll::Ready(Ok(n)) = result {
            self.1.fetch_add(n as u64, Ordering::Relaxed);
        }
        result
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

impl Road for Counted {
    fn facts(&self) -> &Facts {
        &self.facts
    }
    fn link(&self) -> BoxFuture<'_, Result<BoxedIo, Miss>> {
        Box::pin(async {
            let link = self.carrier.link().await?;
            self.links.fetch_add(1, Ordering::Relaxed);
            Ok(Box::new(Count(link, self.bytes.clone())) as BoxedIo)
        })
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, most: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % most
    }
}

fn byte(at: usize) -> u8 {
    (at ^ (at >> 8) ^ (at >> 16)) as u8
}

async fn send(mut to: impl AsyncWrite + Unpin, size: usize) {
    let mut at = 0;
    while at < size {
        let next = (at + 20_011).min(size);
        let piece: Vec<u8> = (at..next).map(byte).collect();
        to.write_all(&piece).await.unwrap();
        sleep(Duration::from_millis(5)).await;
        at = next;
    }
    to.shutdown().await.unwrap();
}

/// Up to the end of the direction, which must come after the last byte.
async fn receive(mut from: impl AsyncRead + Unpin, size: usize) {
    let (mut at, mut buf) = (0, vec![0; 16 * 1024]);
    loop {
        let n = from.read(&mut buf).await.unwrap();
        if n == 0 {
            break;
        }
        for got in &buf[..n] {
            assert_eq!(*got, byte(at), "byte {at}");
            at += 1;
        }
    }
    assert_eq!(at, size);
}

async fn run(seed: u64) {
    let limits = [Some(300_000), Some(2_000_000), None];
    let roads: Vec<_> = limits
        .into_iter()
        .enumerate()
        .map(|(n, session_bytes)| {
            let carrier = Carrier::new(&format!("road{n}"), n as u32, false);
            let facts = Facts { session_bytes, ..Road::facts(&*carrier).clone() };
            Arc::new(Counted { carrier, facts, bytes: Arc::default(), links: AtomicU64::new(0) })
        })
        .collect();
    let settings = Settings { half_close: true, ..Settings::default() };
    let (tx, mut targets) = mpsc::unbounded_channel();
    let shared = Shared {
        keeper: Arc::new(Keeper::new(settings.resume_deadline)),
        settings,
        budget: 64 << 20,
        open: Arc::new(move |admit| {
            assert!(admit());
            let (app, target) = pipe::pair(PIPE);
            tx.send(target).unwrap();
            Box::pin(async move { Ok(app) })
        }),
    };
    let doors = roads.iter().map(|road| road.carrier.clone() as Arc<dyn Door>).collect();
    let stand = Stand::start(doors, shared, Arc::new(NoEvents));
    while stand.providers() < roads.len() {
        sleep(Duration::from_millis(1)).await;
    }
    let ways = Ways::new(roads.iter().map(|r| r.clone() as Arc<dyn Road>).collect(), &[], Arc::new(NoEvents));
    let client = client::start(ways.link().await.unwrap(), Ask::New, settings, &mut OsEntropy).await.unwrap();
    let (app, driver) = pipe::pair(PIPE);
    let mut entropy = OsEntropy;
    let session = ways.carry(client, driver, |_| {}, &mut entropy);
    let target = targets.recv().await.unwrap();
    let ((up_from, up_to), (down_from, down_to)) = (split(target), split(app));
    // One road falls, or each one at the same moment, and returns.
    let falls = async {
        let mut random = Random(seed);
        loop {
            sleep(Duration::from_millis(50 + random.below(400))).await;
            let one = random.below(roads.len() as u64 + 1) as usize;
            let some = || roads.iter().enumerate().filter(|(n, _)| one == roads.len() || *n == one);
            for (_, road) in some() {
                road.carrier.cut().await;
            }
            sleep(Duration::from_millis(1 + random.below(300))).await;
            for (_, road) in some() {
                road.carrier.up.send_replace(true);
            }
        }
    };
    let all = async {
        // The client ends its direction while the node still sends.
        tokio::join!(session, send(down_to, UP), receive(up_from, UP), send(up_to, DOWN), receive(down_from, DOWN)).0
    };
    let outcome = tokio::select! {
        outcome = all => outcome,
        () = falls => unreachable!(),
    };
    assert!(
        matches!(&outcome, client::Outcome::Layer(end) if matches!(end.end, End::Closed(_) | End::LocalEnd)),
        "seed {seed}: {outcome:?}"
    );
    assert!(targets.try_recv().is_err(), "seed {seed}: one application");
    for road in &roads {
        let (bytes, links) = (road.bytes.load(Ordering::Relaxed), road.links.load(Ordering::Relaxed));
        if let Some(limit) = road.facts.session_bytes {
            assert!(bytes <= limit + links * GREETING, "seed {seed}: {bytes} bytes in {links} links over {limit}");
        }
    }
    let (_, first) = ways.health().remove(0);
    assert!(matches!(&first.failure, Some(Miss::Over(_, why)) if why.contains("byte limit")), "{first:?}");
    stand.stop().await;
}

#[tokio::test(start_paused = true)]
async fn roads_with_limits_that_fall_at_random_lose_and_repeat_no_byte() {
    for seed in 1..=12 {
        timeout(Duration::from_secs(1200), run(seed)).await.unwrap_or_else(|_| panic!("seed {seed}: no end"));
    }
}

fn limited_road(carrier: Arc<Carrier>, limit: u64) -> Arc<Counted> {
    Arc::new(Counted {
        facts: Facts { session_bytes: Some(limit), ..Road::facts(&*carrier).clone() },
        carrier,
        bytes: Arc::default(),
        links: AtomicU64::new(0),
    })
}

async fn at_limit(first_cap: u64, backup: Option<u64>, lose_close: bool) {
    let first = Carrier::new("first", 1, false);
    let second = Carrier::new("second", 2, false);
    let mut roads = vec![limited_road(first, first_cap)];
    if let Some(limit) = backup {
        roads.push(limited_road(second.clone(), limit));
        second.up.send_replace(false);
    }
    let settings = Settings::default();
    let (tx, mut targets) = mpsc::unbounded_channel();
    let (log, mut events) = mpsc::unbounded_channel();
    let tell = pod_session::budget::Tell::new(
        Arc::new(move |e: pod_core::Event| {
            let _ = log.send(e);
        }),
        "",
    );
    let shared = Shared {
        keeper: Arc::new(Keeper::new(settings.resume_deadline).with_tell(tell)),
        settings,
        budget: 64 << 20,
        open: Arc::new(move |admit| {
            assert!(admit());
            let (app, target) = pipe::pair(PIPE);
            tx.send(target).unwrap();
            Box::pin(async move { Ok(app) })
        }),
    };
    let doors = roads.iter().map(|r| r.carrier.clone() as Arc<dyn Door>).collect();
    let stand = Stand::start(doors, shared, Arc::new(NoEvents));
    assert!(stand.ready().await);
    let ways = Ways::new(roads.iter().map(|r| r.clone() as Arc<dyn Road>).collect(), &[], Arc::new(NoEvents));
    let client = client::start(ways.link().await.unwrap(), Ask::New, settings, &mut OsEntropy).await.unwrap();
    let (mut app, driver) = pipe::pair(PIPE);
    let mut target = targets.recv().await.unwrap();
    let payload: Vec<_> = (0..PIPE).map(byte).collect();
    app.write_all(&payload).await.unwrap();
    let (tx, mut lost) = mpsc::unbounded_channel();
    let mut replay = 0;
    let note = |step| match step {
        pod_session::resume::Note::Lost { .. } => {
            if lose_close {
                roads[0].carrier.up.send_replace(false);
            }
            let _ = tx.send(());
        }
        pod_session::resume::Note::Resumed { resent, .. } => replay = resent,
        _ => {}
    };
    let mut entropy = OsEntropy;
    let mut session = Box::pin(ways.carry(client, driver, note, &mut entropy));
    if backup.is_some() {
        tokio::select! {
            _ = &mut session => panic!("the second road has bytes left"),
            _ = lost.recv() => {}
        }
        assert!(timeout(Duration::from_secs(3), &mut session).await.is_err());
        second.up.send_replace(true);
    }
    if lose_close {
        let result = timeout(Duration::from_secs(2), session).await.unwrap();
        let client::Outcome::Layer(ended) = result else { panic!("no session") };
        let End::GaveUp(why) = ended.end else { panic!("no byte limit") };
        assert_eq!(why.cause, pod_session::GiveUp::ByteLimit { delivered: 0, peer_delivered: None });
        assert!(why.reason.contains("unconfirmed"));
        stand.stop().await;
        return;
    }
    let (mut bytes, mut reply) = (Vec::new(), Vec::new());
    let target_io = async {
        if backup == Some(1 << 20) {
            let mut data = vec![0; payload.len()];
            target.read_exact(&mut data).await.unwrap();
            assert_eq!(data, payload);
            target.write_all(&data).await.unwrap();
            target.shutdown().await.unwrap();
        }
        target.read_to_end(&mut bytes).await.unwrap();
    };
    let limit = if backup.is_none() { 2 } else { 15 };
    let (result, _, _) =
        timeout(Duration::from_secs(limit), async { tokio::join!(session, target_io, app.read_to_end(&mut reply)) })
            .await
            .expect("both ends close");
    if backup == Some(1 << 20) {
        assert_eq!(reply, payload);
        assert!(matches!(result, client::Outcome::Layer(ref e) if matches!(e.end, End::LocalEnd | End::Closed(_))));
    } else {
        let client::Outcome::Layer(ended) = result else { panic!("no session") };
        let End::GaveUp(why) = ended.end else { panic!("no byte limit") };
        assert_eq!(
            why.cause,
            pod_session::GiveUp::ByteLimit { delivered: 0, peer_delivered: Some(bytes.len() as u64) }
        );
        assert!(why.reason.contains(&format!("{} sent bytes not delivered", ended.sent - bytes.len() as u64)), "{why}");
        assert_eq!(bytes, payload[..bytes.len()]);
        assert!(std::iter::from_fn(|| events.try_recv().ok()).any(|e| e.kind == "session.byte_limit"));
    }
    if let Some(limit) = backup {
        assert!(replay > 4096 || limit > 4096, "{replay} replay bytes");
    }
    for road in roads {
        assert!(road.bytes.load(Ordering::SeqCst) <= road.facts.session_bytes.unwrap());
    }
    stand.stop().await;
}

#[tokio::test(start_paused = true)]
async fn the_last_byte_limit_ends_both_applications() {
    at_limit(8192, None, false).await;
    at_limit(800, None, false).await;
}

#[tokio::test(start_paused = true)]
async fn a_road_with_bytes_left_can_return() {
    at_limit(8192, Some(1 << 20), false).await;
}

#[tokio::test(start_paused = true)]
async fn the_last_road_reaches_its_limit_during_replay() {
    at_limit(8192, Some(4096), false).await;
}

#[tokio::test(start_paused = true)]
async fn a_short_allowance_cannot_open_a_target_and_lose_its_accept() {
    // One byte short of the default handshake and the close reserve.
    let carrier = Carrier::new("short", 1, false);
    let road = limited_road(carrier.clone(), 673);
    let settings = Settings::default();
    let (tx, mut opened) = mpsc::unbounded_channel();
    let shared = Shared {
        keeper: Arc::new(Keeper::new(settings.resume_deadline)),
        settings,
        budget: 64 << 20,
        open: Arc::new(move |admit| {
            assert!(admit());
            let (app, target) = pipe::pair(PIPE);
            tx.send(target).unwrap();
            Box::pin(async move { Ok(app) })
        }),
    };
    let stand = Stand::start(vec![carrier], shared, Arc::new(NoEvents));
    assert!(stand.ready().await);
    let ways = Ways::new(vec![road], &[], Arc::new(NoEvents));
    assert!(client::start(ways.link().await.unwrap(), Ask::New, settings, &mut OsEntropy).await.is_err());
    stand.stop().await;
    assert!(opened.try_recv().is_err(), "a target without a client");
}

#[tokio::test(start_paused = true)]
async fn a_lost_close_leaves_the_peer_count_unknown() {
    at_limit(8192, None, true).await;
}

/// The smallest limit that `ways.json` takes carries a byte each way, and the
/// session ends whole.
#[tokio::test(start_paused = true)]
async fn the_smallest_limit_of_a_file_carries_a_byte_each_way() {
    let carrier = Carrier::new("small", 1, false);
    let road = limited_road(carrier.clone(), pod_ways::file::LEAST_BYTES);
    let settings = Settings::default();
    let (tx, mut targets) = mpsc::unbounded_channel();
    let shared = Shared {
        keeper: Arc::new(Keeper::new(settings.resume_deadline)),
        settings,
        budget: 64 << 20,
        open: Arc::new(move |admit| {
            assert!(admit());
            let (app, target) = pipe::pair(PIPE);
            tx.send(target).unwrap();
            Box::pin(async move { Ok(app) })
        }),
    };
    let stand = Stand::start(vec![carrier], shared, Arc::new(NoEvents));
    assert!(stand.ready().await);
    let ways = Ways::new(vec![road.clone()], &[], Arc::new(NoEvents));
    let client = client::start(ways.link().await.unwrap(), Ask::New, settings, &mut OsEntropy).await.unwrap();
    let (mut app, driver) = pipe::pair(PIPE);
    let mut entropy = OsEntropy;
    let session = ways.carry(client, driver, |_| {}, &mut entropy);
    let mut target = targets.recv().await.unwrap();
    let both = async {
        app.write_all(b"u").await.unwrap();
        assert_eq!(target.read_u8().await.unwrap(), b'u');
        target.write_all(b"d").await.unwrap();
        assert_eq!(app.read_u8().await.unwrap(), b'd');
        app.shutdown().await.unwrap();
        assert_eq!(target.read(&mut [0]).await.unwrap(), 0);
        target.shutdown().await.unwrap();
        assert_eq!(app.read(&mut [0]).await.unwrap(), 0);
    };
    let (outcome, ()) = timeout(Duration::from_secs(10), async { tokio::join!(session, both) }).await.expect("an end");
    assert!(
        matches!(&outcome, client::Outcome::Layer(end) if matches!(end.end, End::Closed(_) | End::LocalEnd)),
        "{outcome:?}"
    );
    assert!(road.bytes.load(Ordering::SeqCst) <= pod_ways::file::LEAST_BYTES);
    stand.stop().await;
}
