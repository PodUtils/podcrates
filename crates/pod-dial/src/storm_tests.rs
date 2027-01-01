//! Sessions in a storm: both directions are busy, and each WebSocket is cut, stands
//! still, or is heard late at a byte that a seed gives, also in an upgrade and in the
//! handshake of a resume. Each end gets each byte one time, or an error.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, AtomicUsize};

use pod_portal::Settings as Server;
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, mpsc};

use super::*;
use crate::testing::{Dir, Served, client, settings as server};

/// Numbers from a seed (SplitMix64).
#[derive(Clone)]
struct Rng(u64);

impl Rng {
    fn of(seed: u64, part: u64) -> Rng {
        let mut rng = Rng(seed ^ part.wrapping_mul(0xd6e8_feb8_6659_fd93));
        rng.next();
        rng
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = [(30, 0xbf58_476d_1ce4_e5b9), (27, 0x94d0_49bb_1331_11eb)]
            .iter()
            .fold(self.0, |z, (by, times)| (z ^ (z >> by)).wrapping_mul(*times));
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, most: u64) -> u64 {
        self.next() % most.max(1)
    }

    fn one_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }

    fn millis(&mut self, from: u64, to: u64) -> Duration {
        Duration::from_millis(from + self.below(to - from))
    }
}

/// The bytes of one direction from `at` on: eight of them for each number.
fn bytes(key: u64, at: usize, len: usize) -> Vec<u8> {
    let first = at / 8;
    let words = (first..=(at + len) / 8).flat_map(|word| Rng::of(key, word as u64).next().to_le_bytes());
    words.skip(at % 8).take(len).collect()
}

/// What happens to one connection of the road, once `after` bytes went, both ways
/// together.
#[derive(Clone, Copy, Debug)]
enum Fault {
    None,
    Refused,
    Cut {
        after: u64,
        reset: bool,
    },
    /// The ways that stand still do so for a time. The bytes wait, also after the end
    /// of the sender, and then go on, or are lost.
    Still {
        after: u64,
        time: Duration,
        ways: [bool; 2],
        lost: bool,
    },
}

impl Fault {
    fn of(rng: &mut Rng, total: u64, long: bool) -> Fault {
        // In the upgrade and the handshake, or in the bytes.
        let after = if rng.one_in(3) { rng.below(1_600) } else { rng.below(total + 2_000) };
        let time = match rng.below(10) {
            0 if long => rng.millis(31_000, 75_000),
            1 | 2 if long => rng.millis(5_000, 14_000),
            _ => rng.millis(20, 1_500),
        };
        let ways = [[true, true], [true, true], [true, false], [false, true]][rng.below(4) as usize];
        match rng.below(10) {
            0 => Fault::Refused,
            1..=4 => Fault::Cut { after, reset: rng.one_in(2) },
            _ => Fault::Still { after, time, ways, lost: rng.one_in(2) },
        }
    }
}

/// One direction of a connection: the sender is read ahead, so what it sent before
/// its end still comes, as from the kernel of a host behind a dead line.
async fn half(
    mut from: tokio::net::tcp::OwnedReadHalf,
    mut to: tokio::net::tcp::OwnedWriteHalf,
    (count, fault, way): (Arc<AtomicU64>, Fault, usize),
    (mut rng, still, over): (Rng, watch::Sender<bool>, watch::Sender<bool>),
) {
    let (ahead, mut parts) = mpsc::channel::<Vec<u8>>(64);
    let reads = async move {
        loop {
            let mut part = vec![0; 1 + rng.below(20_000) as usize];
            match from.read(&mut part).await {
                Ok(n @ 1..) => part.truncate(n),
                _ => return,
            }
            if ahead.send(part).await.is_err() {
                return;
            }
        }
    };
    let writes = async move {
        let mut stands = still.subscribe();
        while let Some(part) = parts.recv().await {
            let before = count.fetch_add(part.len() as u64, Ordering::SeqCst);
            let mut rest = &part[..];
            if let Fault::Cut { after, .. } | Fault::Still { after, .. } = fault
                && (before..before + part.len() as u64).contains(&after)
            {
                let (now, later) = part.split_at((after - before) as usize);
                let _ = to.write_all(now).await;
                rest = later;
                match fault {
                    Fault::Still { time, lost, .. } => {
                        still.send_replace(true);
                        let (still, over) = (still.clone(), over.clone());
                        tokio::spawn(async move {
                            sleep(time).await;
                            still.send_replace(false);
                            over.send_if_modified(|over| std::mem::replace(over, lost) != lost);
                        });
                    }
                    _ => {
                        over.send_replace(true);
                        return std::future::pending().await;
                    }
                }
            }
            if let Fault::Still { ways, .. } = fault
                && ways[way]
            {
                let _ = stands.wait_for(|stands| !*stands).await;
            }
            if to.write_all(rest).await.is_err() {
                break;
            }
        }
        let _ = to.shutdown().await;
    };
    tokio::join!(reads, writes);
}

async fn carried(near: TcpStream, server: SocketAddr, fault: Fault, rng: Rng) {
    let Ok(far) = TcpStream::connect(server).await else { return };
    let reset = matches!(fault, Fault::Cut { reset: true, .. });
    for tcp in [&near, &far] {
        let _ = tcp.set_nodelay(true);
        if reset {
            let _ = tcp.set_zero_linger();
        }
    }
    let (over, still) = (watch::Sender::new(false), watch::Sender::new(false));
    let ((near_read, near_write), (far_read, far_write)) = (near.into_split(), far.into_split());
    let count = Arc::new(AtomicU64::new(0));
    let mut cut = over.subscribe();
    let up = half(near_read, far_write, (count.clone(), fault, 0), (rng.clone(), still.clone(), over.clone()));
    let down = half(far_read, near_write, (count, fault, 1), (rng, still, over));
    tokio::select! {
        _ = async { tokio::join!(up, down) } => {}
        _ = cut.wait_for(|cut| *cut) => {}
    }
}

/// A road whose first connections have faults.
async fn road(
    server: SocketAddr,
    seed: u64,
    (faults, total, long): (u64, u64, bool),
    shut: watch::Receiver<bool>,
) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let mut number = 0;
        while let Ok((near, _)) = listener.accept().await {
            number += 1;
            let mut rng = Rng::of(seed, 100 + number);
            let fault = if number <= faults { Fault::of(&mut rng, total, long) } else { Fault::None };
            if *shut.borrow() || matches!(fault, Fault::Refused) {
                continue;
            }
            let mut shut = shut.clone();
            tokio::spawn(async move {
                tokio::select! {
                    () = carried(near, server, fault, rng) => {}
                    _ = shut.wait_for(|shut| *shut) => {}
                }
            });
        }
    });
    at
}

/// How the target ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ends {
    /// Both sides end after their last byte.
    Well,
    /// The target is reset after a part of its bytes, or after the last one.
    Reset,
    /// The line is away for longer than the server keeps the session.
    TooLate,
}

/// What one end got: the count, the digest, and whether the end was a good one.
type Got = (usize, [u8; 32], Result<(), String>);

fn digest(key: u64, len: usize) -> [u8; 32] {
    let mut sum = Sha256::new();
    (0..len).step_by(1 << 16).for_each(|at| sum.update(bytes(key, at, (len - at).min(1 << 16))));
    sum.finalize().into()
}

async fn sends(mut to: impl AsyncWrite + Unpin, key: u64, (len, ends): (usize, bool), mut rng: Rng) -> bool {
    let mut at = 0;
    while at < len {
        let part = bytes(key, at, (1 + rng.below(60_000) as usize).min(len - at));
        if to.write_all(&part).await.is_err() {
            return false;
        }
        at += part.len();
        sleep(Duration::from_millis(rng.below(4))).await;
    }
    !ends || to.shutdown().await.is_ok()
}

async fn takes(mut from: impl AsyncRead + Unpin, count: Arc<AtomicUsize>, mut rng: Rng) -> Got {
    let (mut sum, mut part) = (Sha256::new(), vec![0; 1 << 16]);
    let slow = rng.one_in(4);
    loop {
        let end = match from.read(&mut part).await {
            Ok(0) => Ok(()),
            Ok(n) => {
                sum.update(&part[..n]);
                count.fetch_add(n, Ordering::SeqCst);
                if slow && rng.one_in(20) {
                    sleep(rng.millis(50, 2_500)).await;
                }
                continue;
            }
            Err(e) => Err(e.to_string()),
        };
        return (count.load(Ordering::SeqCst), sum.finalize().into(), end);
    }
}

/// One schedule: its outcome in a word, or what is wrong.
async fn schedule(seed: u64, long: bool) -> Result<&'static str, String> {
    let mut rng = Rng::of(seed, 0);
    let ends = match rng.below(10) {
        0 | 1 => Ends::Reset,
        2 => Ends::TooLate,
        _ => Ends::Well,
    };
    let sizes = [0, 1].map(|_| if rng.one_in(8) { rng.below(40) } else { rng.below(1_500_000) } as usize);
    let faults = 1 + rng.below(if long { 7 } else { 4 });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dir = Dir::new(&format!("storm-{seed:x}"));
    let keeps = Duration::from_secs(if ends == Ends::TooLate { 2 } else { 600 });
    let served = Served::new(Server { resume: keeps, ..server(listener.local_addr().unwrap()) }).await;
    let shut = watch::Sender::new(false);
    let total = (sizes[0] + sizes[1]) as u64;
    let at = road(served.at, seed, (faults, total, long), shut.subscribe()).await;
    let (target, told) = client(&dir, at);
    let keys = [1, 2].map(|way| Rng::of(seed, way).next());
    let stream = loop {
        // A dial that fails gives no stream, and the caller comes again.
        if let Ok(stream) = target.open().await {
            break stream;
        }
    };
    let end = stream.end();
    // The dials that failed in the upgrade reached the target too.
    let mut tcp = listener.accept().await.unwrap().0;
    while let Ok(more) = timeout(Duration::from_millis(300), listener.accept()).await {
        tcp = more.unwrap().0;
    }
    let counts: [Arc<AtomicUsize>; 2] = Default::default();
    let (near_read, near_write) = tokio::io::split(stream);
    let sent = rng.clone();
    let near = tokio::spawn(takes(near_read, counts[1].clone(), Rng::of(seed, 11)));
    let writer = tokio::spawn(sends(near_write, keys[0], (sizes[0], true), sent));
    let part = if rng.one_in(3) { sizes[1] } else { rng.below(sizes[1] as u64 + 1) as usize };
    let (far, whole) = if ends == Ends::Reset {
        tcp.set_zero_linger().unwrap();
        let wait = rng.millis(0, if long { 8_000 } else { 1_500 });
        let (mut tcp, key, more) = (tcp, keys[1], Rng::of(seed, 12));
        let task = tokio::spawn(async move {
            let (mut read, mut write) = tcp.split();
            let mut rest = vec![0; 1 << 16];
            let reads = async {
                while matches!(read.read(&mut rest).await, Ok(1..)) {}
                std::future::pending::<()>().await
            };
            let writes = async {
                sends(&mut write, key, (part, false), more).await;
                sleep(wait).await;
            };
            tokio::select! { () = reads => {}, () = writes => {} }
        });
        task.await.unwrap();
        (None, false)
    } else {
        let (read, write) = tcp.into_split();
        let far = tokio::spawn(takes(read, counts[0].clone(), Rng::of(seed, 13)));
        let back = tokio::spawn(sends(write, keys[1], (sizes[1], true), Rng::of(seed, 12)));
        if ends == Ends::TooLate {
            sleep(rng.millis(0, 1_200)).await;
            shut.send_replace(true);
            sleep(Duration::from_secs(14)).await;
            shut.send_replace(false);
        }
        (Some(far), back.await.unwrap())
    };
    let near = near.await.unwrap();
    let wrote = writer.await.unwrap();
    let far = match far {
        Some(far) => Some(far.await.unwrap()),
        None => None,
    };
    let (log, good) = (told.text(), near.2.is_ok());
    let wrong = |what: &str| {
        let (near, far) = (near.0, far.as_ref().map(|far| far.0));
        let head = format!("seed {seed:#x} {ends:?}: {what}: sizes {sizes:?}, target wrote {part}/{whole}");
        Err(format!("{head}, near got {near} {:?}, far got {far:?}, wrote {wrote}, end {:?}\n{log}", good, end.get()))
    };
    if near.1 != digest(keys[1], near.0) {
        return wrong("the client got other bytes");
    }
    if far.as_ref().is_some_and(|far| far.1 != digest(keys[0], far.0)) {
        return wrong("the target got other bytes");
    }
    if good && ends == Ends::Reset {
        return wrong("a reset target is a good end");
    }
    if good && (near.0 != sizes[1] || far.as_ref().is_some_and(|far| far.0 != sizes[0])) {
        return wrong("a good end with bytes lost");
    }
    let why = near.2.as_ref().err().cloned().unwrap_or_default();
    let opening = why.contains("did not open the session");
    if !good && ends == Ends::Well && !opening {
        return wrong(&format!("the session ended: {why}"));
    }
    let free = async {
        while served.portal.status().open > 0 {
            sleep(Duration::from_millis(20)).await;
        }
    };
    // A session that its client never got has two minutes, and the next look at the
    // times.
    if long && timeout(Duration::from_secs(190), free).await.is_err() {
        // The last word of the client was lost: nobody can know that it has each byte.
        let status = served.portal.status();
        let said = ends != Ends::TooLate && !opening && status.connections[0].bytes_out as usize == near.0;
        return if said { Ok("over, and the server waits") } else { wrong(&format!("a slot is not free: {status:?}")) };
    }
    Ok(match (ends, good) {
        _ if opening => "lost in the opening",
        (Ends::Well, _) => "well",
        (Ends::Reset, _) => "reset, and said so",
        (Ends::TooLate, true) => "too late, and well",
        (Ends::TooLate, false) => "too late, and said so",
    })
}

async fn storm(seed: u64, count: u64, at_once: usize, long: bool) {
    let places = Arc::new(Semaphore::new(at_once));
    let mut all = tokio::task::JoinSet::new();
    for number in 0..count {
        let places = places.clone();
        all.spawn(async move {
            let _place = places.acquire_owned().await;
            let seed = seed.wrapping_add(number);
            let limit = Duration::from_secs(if long { 900 } else { 120 });
            let ended = timeout(limit, schedule(seed, long)).await;
            ended.unwrap_or_else(|_| Err(format!("seed {seed:#x}: it stands still")))
        });
    }
    let (mut words, mut wrong) = (BTreeMap::<&str, usize>::new(), Vec::new());
    while let Some(ended) = all.join_next().await {
        match ended.map_err(|e| e.to_string()).and_then(|ended| ended) {
            Ok(word) => *words.entry(word).or_default() += 1,
            Err(what) => wrong.push(what),
        }
    }
    println!("{words:?}, {} wrong", wrong.len());
    assert!(wrong.is_empty(), "{} of {count}:\n{}", wrong.len(), wrong.join("\n"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_storm_loses_no_byte() {
    pod_testkit::need_loopback!();
    storm(0x5eed, 40, 20, false).await;
}

/// `STORM_SEED`, `STORM_COUNT` and `STORM_AT_ONCE` give another storm.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "takes half an hour"]
async fn a_long_storm_loses_no_byte() {
    pod_testkit::need_loopback!();
    let given = |name: &str, usual: u64| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual);
    let at_once = given("STORM_AT_ONCE", 200) as usize;
    storm(given("STORM_SEED", 1), given("STORM_COUNT", 2_000), at_once, true).await;
}
