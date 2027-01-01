//! A session that moves to a new link before the relay's limits. A
//! stand-in relay caps each link at 1 MiB both ways, as the relay caps a
//! session at 64 MiB; the client moves at 768 KiB, its 75 %. 8 MiB go each
//! way over more than 8 links, with equal SHA-256 digests, and no link meets
//! its cap: each move opened a new link while the old one still carried the
//! session, then retired the old one. The same at full speed both ways, with
//! a move each 256 KiB: the offsets of each new link's handshake are taken
//! after the old link stopped, so none is one that the other side no longer
//! keeps. And both ends end their bytes at once, 50 times, while the
//! session moves each 16 KiB: no loss is said, as a move cuts no `CLOSE` in
//! flight. Four sessions at once, each at full speed both ways, move at
//! `resume::move_under` of the cap and the window of the pair's road, whose
//! heads the window counts (T-1450): no link meets the cap.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream};
use tokio::sync::mpsc;

use pod_session::client::{self, Outcome};
use pod_session::keep::Keeper;
use pod_session::resume::{self, Next, Note};
use pod_session::{Ask, Decoder, End, Ended, OsEntropy, Record, Role, Settings, far};

const PIPE: usize = 256 * 1024;
const KIB: usize = 1 << 10;
const MIB: usize = 1 << 20;
/// The stand-in relay's cap on each link, both ways together.
const CAP: usize = MIB;
const LIMIT: Duration = Duration::from_secs(120);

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

#[derive(Default)]
struct Tail {
    last_read: Option<&'static str>,
    last_forwarded: Option<&'static str>,
    data_end: u64,
    close_at: Option<Duration>,
}

impl std::fmt::Display for Tail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let read = self.last_read.unwrap_or("-");
        let forwarded = self.last_forwarded.unwrap_or("-");
        write!(f, "read {read}, forwarded {forwarded}, DATA end {}", self.data_end)?;
        if let Some(at) = self.close_at {
            write!(f, ", CLOSE at {at:?}")?;
        }
        Ok(())
    }
}

type History = Arc<Mutex<VecDeque<String>>>;

async fn copy_until<R, W>(from: &mut R, to: &mut W, left: &AtomicI64, tail: &mut Tail, start: Instant) -> &'static str
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buf = vec![0u8; 16 * KIB];
    let mut decoder = Decoder::new();
    let mut ends = VecDeque::new();
    loop {
        let n = match from.read(&mut buf).await {
            Ok(0) => return "EOF",
            Err(_) => return "read failed",
            Ok(n) => n,
        };
        let before = left.fetch_sub(n as i64, Ordering::SeqCst);
        decoder.push(&buf[..n]);
        while let Some(record) = decoder.next().expect("a relay record") {
            tail.last_read = Some(record.name());
            ends.push_back((n - decoder.buffered(), record.name()));
            match record {
                Record::Close { .. } => tail.close_at = Some(start.elapsed()),
                Record::Data { offset, bytes } => {
                    tail.data_end = offset + bytes.len() as u64;
                    decoder.recycle(bytes);
                }
                _ => {}
            }
        }
        let limit = n.min(before.max(0) as usize);
        let mut sent = 0;
        while sent < limit {
            match to.write(&buf[sent..limit]).await {
                Ok(0) | Err(_) => return "write failed",
                Ok(count) => sent += count,
            }
            while let Some(&(end, name)) = ends.front() {
                if end > sent {
                    break;
                }
                tail.last_forwarded = Some(name);
                ends.pop_front();
            }
        }
        if before <= n as i64 {
            return "cap";
        }
    }
}

/// A link through a stand-in relay that ends it at `cap` bytes both ways,
/// as the relay ends a session with `1009 session byte cap`; each cap met is
/// counted in `capped`.
fn capped_link(capped: Arc<AtomicUsize>, cap: usize, history: History) -> (DuplexStream, DuplexStream) {
    let (client, relay_client) = tokio::io::duplex(PIPE);
    let (relay_far, far) = tokio::io::duplex(PIPE);
    tokio::spawn(async move {
        let left = AtomicI64::new(cap as i64);
        let (mut cr, mut cw) = tokio::io::split(relay_client);
        let (mut fr, mut fw) = tokio::io::split(relay_far);
        let start = Instant::now();
        let (mut up, mut down) = (Tail::default(), Tail::default());
        let (side, end) = tokio::select! {
            end = copy_until(&mut cr, &mut fw, &left, &mut up, start) => ("client", end),
            end = copy_until(&mut fr, &mut cw, &left, &mut down, start) => ("far", end),
        };
        let mut history = history.lock().unwrap();
        if history.len() == 3 {
            history.pop_front();
        }
        history.push_back(format!("{side} {end} at {:?}, up [{up}], down [{down}]", start.elapsed()));
        if end == "cap" {
            capped.fetch_add(1, Ordering::SeqCst);
        }
    });
    (client, far)
}

/// Write `out`, at about 16 MiB/s as through a relay when `paced`, else at
/// once, and read as many bytes.
async fn exchange(stream: DuplexStream, out: Vec<u8>, paced: bool) -> Vec<u8> {
    let (mut r, mut w) = tokio::io::split(stream);
    let len = out.len();
    // The margin before a cap is a count of bytes; the handshake of the new
    // link takes time. An emulator makes the handshake slower than the
    // pace, so the pace slows with it and the margin keeps its time.
    let pace = pod_testkit::host::scaled(Duration::from_millis(2));
    let writer = tokio::spawn(async move {
        for chunk in out.chunks(32 * KIB) {
            w.write_all(chunk).await.unwrap();
            if paced {
                tokio::time::sleep(pace).await;
            }
        }
        w
    });
    let mut got = vec![0u8; len];
    r.read_exact(&mut got).await.unwrap();
    let mut w = writer.await.unwrap();
    w.shutdown().await.unwrap();
    got
}

/// The default settings, with a move at `move_at`.
fn moving_at(move_at: usize) -> Settings {
    Settings { move_bytes: move_at as u64, ..Settings::default() }
}

/// The settings of a session on the pair's road under a cap of [`CAP`], whose
/// heads the window counts.
fn under_the_cap() -> Settings {
    let window = pod_session::replay::PAIR_WINDOW;
    let move_at = resume::move_under(CAP as u64, window).expect("a move under 1 MiB with the window of the pair");
    let settings = Settings { pair_window: window, ..moving_at(move_at as usize) }.on_the_pair();
    settings.under_cap(CAP as u64).expect("the move fits the cap")
}

/// `len` bytes each way through links capped at `cap`, with `settings` at
/// both ends, whose new link never comes when `fails`: the notes, and the
/// count of links that met their cap.
async fn moved(settings: Settings, cap: usize, paced: bool, len: usize, fails: bool) -> (Vec<Note>, usize) {
    let capped = Arc::new(AtomicUsize::new(0));
    let keeper = Arc::new(Keeper::new(Duration::from_secs(30)));
    let (links_tx, mut links_rx) = mpsc::unbounded_channel::<DuplexStream>();
    let (targets_tx, mut targets_rx) = mpsc::unbounded_channel::<DuplexStream>();
    {
        let keeper = keeper.clone();
        tokio::spawn(async move {
            while let Some(link) = links_rx.recv().await {
                let (keeper, targets) = (keeper.clone(), targets_tx.clone());
                tokio::spawn(async move {
                    let Ok(accepted) = far::accept(link, Role::NODE, settings, &keeper.sessions, &mut OsEntropy).await
                    else {
                        return;
                    };
                    if accepted.established().resumed {
                        let _ = keeper.run_resumed(accepted).await;
                    } else {
                        let (target, app) = tokio::io::duplex(PIPE);
                        let _ = targets.send(app);
                        keeper.run_new(accepted, target).await;
                    }
                });
            }
        });
    }

    let history = History::default();
    let (client_link, far_link) = capped_link(capped.clone(), cap, history.clone());
    links_tx.send(far_link).unwrap();
    let client = client::start(client_link, Ask::New, settings, &mut OsEntropy).await.unwrap();
    let notes: Arc<Mutex<Vec<Note>>> = Arc::default();
    let connect = {
        let (links_tx, capped, history) = (links_tx.clone(), capped.clone(), history.clone());
        move |_: &Ended| {
            let link = (!fails).then(|| {
                let (client_link, far_link) = capped_link(capped.clone(), cap, history.clone());
                links_tx.send(far_link).unwrap();
                client_link
            });
            async move { link.map_or_else(|| Next::Retry("no new link".into()), Next::Link) }
        }
    };
    let note = {
        let notes = notes.clone();
        move |n: Note| notes.lock().unwrap().push(n)
    };
    let (app, app_end) = tokio::io::duplex(PIPE);
    let session = tokio::spawn(async move { resume::run(client, app_end, connect, note, &mut OsEntropy).await });

    let target = tokio::time::timeout(LIMIT, targets_rx.recv()).await.unwrap().unwrap();
    let up = pseudo_random(len, 3);
    let down = pseudo_random(len, 4);
    let (at_target, at_client) = tokio::time::timeout(LIMIT, async {
        tokio::join!(exchange(target, down.clone(), paced), exchange(app, up.clone(), paced))
    })
    .await
    .expect("the bytes came through within the limit");
    assert_eq!(Sha256::digest(&at_target), Sha256::digest(&up), "the client's bytes reached the target whole");
    assert_eq!(Sha256::digest(&at_client), Sha256::digest(&down), "the target's bytes reached the client whole");

    let outcome = tokio::time::timeout(LIMIT, session)
        .await
        .unwrap_or_else(|_| {
            panic!("session still open, verified {len} bytes each way, last links {:?}", history.lock().unwrap())
        })
        .unwrap();
    let notes = notes.lock().unwrap().clone();
    let clean = matches!(&outcome, Outcome::Layer(e) if matches!(e.end, End::LocalEnd | End::Closed(_)) && e.end.far_failure().is_none());
    if !clean || notes.iter().any(|note| matches!(note, Note::Lost { .. })) {
        eprintln!("move ended {outcome:?}, verified {len} bytes each way, last links {:?}", history.lock().unwrap());
    }
    assert!(clean, "{outcome:?}");
    (notes, capped.load(Ordering::SeqCst))
}

/// Both ends know a window, and the client moves at [`resume::move_under`] of
/// the cap: the count of bytes that the old link can still carry does not
/// depend on the time of the new link's handshake, also on a busy host.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_moves_before_each_cap() {
    let (notes, capped) = moved(under_the_cap(), CAP, true, 8 * MIB, false).await;
    let moves = notes.iter().filter(|n| matches!(n, Note::Moved { .. })).count();
    let losses: Vec<&Note> = notes.iter().filter(|n| !matches!(n, Note::Moved { .. })).collect();
    assert!(moves > 8, "{moves} moves for 16 MiB under a cap of 1 MiB");
    assert!(losses.is_empty(), "no loss, no failed move: {losses:?}; {capped} links met the cap");
    assert_eq!(capped, 0, "no link met its cap");
}

/// Both ends send as fast as they can, and the session moves each 256 KiB:
/// the old link carries acknowledgements until it stops, and no move fails.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_moves_while_both_ends_send_at_full_speed() {
    let (notes, capped) = moved(moving_at(256 * KIB), 64 * MIB, false, 8 * MIB, false).await;
    let moves = notes.iter().filter(|n| matches!(n, Note::Moved { .. })).count();
    let losses: Vec<&Note> = notes.iter().filter(|n| !matches!(n, Note::Moved { .. })).collect();
    assert!(moves > 16, "{moves} moves for 16 MiB, with a mark at 256 KiB of each link");
    assert!(losses.is_empty(), "no loss, no failed move: {losses:?}; {capped} links met the cap");
    assert_eq!(capped, 0);
}

/// Both ends end their bytes at once, as each has read the other's, while
/// the session moves each 16 KiB, so that a move is due or in flight as the
/// `CLOSE`s cross: 50 sessions, and none says a loss.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn both_ends_close_at_once_while_the_session_moves() {
    for round in 0..50 {
        let (notes, capped) = moved(moving_at(16 * KIB), 64 * MIB, false, 64 * KIB, false).await;
        let losses: Vec<&Note> = notes.iter().filter(|n| !matches!(n, Note::Moved { .. })).collect();
        assert!(losses.is_empty(), "session {round}: no loss, no failed move: {losses:?}; {capped} links met the cap");
        assert_eq!(capped, 0);
    }
}

/// A move whose new link never comes lifts the hold of the old link at
/// once: the old link carries each byte both ways at full speed, and no
/// wait holds (PodUtils/podssh#325).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failed_move_does_not_stall_the_session() {
    let (notes, capped) = moved(moving_at(256 * KIB), 64 * MIB, false, 4 * MIB, true).await;
    assert_eq!(notes, vec![Note::MoveFailed { why: "no new link".into() }], "one failed move, and no other step");
    assert_eq!(capped, 0);
}

/// Four sessions at once, each at full speed both ways, move at
/// `resume::move_under` of a cap of 1 MiB and the window of the pair's
/// road, which `Settings::under_cap` takes: no link meets the cap of the
/// stand-in relay (PodUtils/podnet#756, T-1450), and no move fails or
/// loses its link.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sessions_at_the_move_under_a_cap_never_meet_it() {
    let settings = under_the_cap();
    let move_at = settings.move_bytes;
    let runs: Vec<_> = (0..4).map(|_| tokio::spawn(moved(settings, CAP, false, 2 * MIB, false))).collect();
    for run in runs {
        let (notes, capped) = run.await.unwrap();
        let moves = notes.iter().filter(|n| matches!(n, Note::Moved { .. })).count();
        let losses: Vec<&Note> = notes.iter().filter(|n| !matches!(n, Note::Moved { .. })).collect();
        assert!(moves > 4 * MIB / CAP, "{moves} moves for 4 MiB, with a mark at {move_at} bytes of each link");
        assert!(losses.is_empty(), "no loss, no failed move: {losses:?}; {capped} links met the cap");
        assert_eq!(capped, 0, "no link met the cap of 1 MiB");
    }
}

#[tokio::test]
async fn the_trace_includes_the_record_at_the_exact_cap() {
    let data = Record::Data { offset: 0, bytes: vec![1] }.to_bytes().unwrap();
    let mut bytes = data.clone();
    bytes.extend(Record::Close { reason: String::new() }.to_bytes().unwrap());
    for (cap, last) in
        [(0, None), (data.len(), Some("DATA")), (bytes.len() - 1, Some("DATA")), (bytes.len(), Some("CLOSE"))]
    {
        let mut output = Vec::new();
        let mut tail = Tail::default();
        let left = AtomicI64::new(cap as i64);
        let end = copy_until(&mut bytes.as_slice(), &mut output, &left, &mut tail, Instant::now()).await;
        assert_eq!(end, "cap");
        assert_eq!(output, bytes[..cap]);
        assert_eq!(tail.last_read, Some("CLOSE"));
        assert_eq!(tail.last_forwarded, last);
    }
}
