//! The keys and echoes of a session on the iroh road over a lossy link on
//! the loopback (PodUtils/podssh#387, podssh@T-304): two endpoints with
//! direct UDP, a forwarder between them that drops a seeded share of the
//! datagrams and holds the others, and the time from each key to its echo.
//! The far end is on 127.0.0.2, which Linux alone has on its loopback.
#![cfg(target_os = "linux")]

mod common;

use std::net::SocketAddr;
use std::time::Duration;

use pod_iroh::lossy::{self, Counts, Link, Summary};
use pod_session::client::{self, Found};
use pod_session::{Ask, OsEntropy, Settings};
use tokio::io::{AsyncWriteExt, DuplexStream};

use common::limit;

const PIPE: usize = 64 * 1024;
const MIB: usize = 1 << 20;
/// The losses of the ask: none, then 2 %, 10 % and 29 %.
const LOSSES: [f64; 4] = [0.0, 0.02, 0.10, 0.29];

/// A target that sends back each byte that it reads.
fn echo_target() -> DuplexStream {
    let (target, mut test_end) = tokio::io::duplex(PIPE);
    tokio::spawn(async move {
        let (mut r, mut w) = tokio::io::split(&mut test_end);
        let _ = tokio::io::copy(&mut r, &mut w).await;
        let _ = w.shutdown().await;
    });
    target
}

/// What one session over a link gave.
struct Measured {
    summary: Summary,
    counts: Counts,
    around: Vec<SocketAddr>,
}

/// The keys and echoes of one session of the resumable layer over a link
/// of `link`: `keys` keys, one each `every`.
async fn measure(link: Link, keys: usize, every: Duration) -> Measured {
    let road = lossy::road(link).await.expect("two endpoints and the forwarder");
    let open = || async { Ok::<_, String>(echo_target()) };
    let client_key = road.near.id();
    let admit = move |key: &iroh::PublicKey| *key == client_key;
    tokio::spawn(pod_iroh::far::serve(road.far.clone(), Settings::default(), 64 * MIB, open, admit));
    let dial = road.near.connect(road.far_addr(), pod_iroh::ALPN);
    let connection = tokio::time::timeout(limit(), dial).await.expect("a connection in time").expect("a connection");
    let stream = pod_iroh::open_session(&connection).await.expect("a session's stream");
    let mut entropy = OsEntropy;
    let start = client::start(stream, Ask::New, Settings::default(), &mut entropy);
    let session = tokio::time::timeout(limit(), start).await.expect("the handshake in time").expect("the handshake");
    assert!(matches!(session.found(), Found::Layer { .. }), "{:?}", session.found());
    let (app, app_end) = tokio::io::duplex(PIPE);
    let run = tokio::spawn(session.run(app_end));
    let echoes = lossy::echoes(app, keys, every);
    let took = tokio::time::timeout(limit() + every * keys as u32, echoes).await.expect("the echoes in time");
    let took = match took {
        Ok(took) => took,
        Err(e) => panic!("the echoes: {e}; the session: {:?}", run.await),
    };
    let around = road.paths_around(&connection);
    let _ = tokio::time::timeout(limit(), run).await;
    let counts = road.forwarder.counts();
    road.close().await;
    Measured { summary: Summary::of(&took).expect("each key"), counts, around }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// Each loss of the ask over a link of 20 ms each way: each echo comes in
/// its order, each datagram passes the forwarder, the forwarder drops about
/// its share, and the keys take one round trip with no loss.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lossy_link_drops_its_share_and_each_echo_comes() {
    let delay = Duration::from_millis(20);
    for loss in LOSSES {
        let measured = measure(Link { loss, delay, seed: 387 }, 100, Duration::from_millis(40)).await;
        let Measured { summary, counts, around } = measured;
        eprintln!("loss {:.0} %: {summary}; {counts:?}", loss * 100.0);
        assert!(around.is_empty(), "a path went around the forwarder: {around:?}");
        assert!(counts.passed > 2 * summary.keys as u64, "{counts:?}");
        let share = counts.dropped as f64 / (counts.passed + counts.dropped) as f64;
        if loss == 0.0 {
            assert_eq!(counts.dropped, 0);
            assert!(summary.p50 >= 2 * delay, "a key came back before a round trip: {summary}");
        } else {
            assert!(share > loss / 3.0 && share < loss * 2.0, "dropped {share:.3} for {loss}");
        }
    }
}

/// The measure of the ask (podssh@T-304), with its rule: QUIC datagrams
/// only if the p95 from a key to its echo at 2 % loss is longer than three
/// round trips. Three delays of the link, and two seeds for each: some
/// minutes, so it runs when asked:
/// `cargo test -p pod-iroh --all-features --test lossy -- --ignored --nocapture`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a measure of some minutes; run it when asked"]
async fn lossy_measure_of_keys_and_echoes() {
    const KEYS: usize = 400;
    const EVERY: Duration = Duration::from_millis(50);
    let mut verdicts = Vec::new();
    for one_way in [5u64, 20, 50] {
        let delay = Duration::from_millis(one_way);
        let mut round_trip = None;
        for loss in LOSSES {
            let mut runs = Vec::new();
            for seed in [387u64, 164] {
                let measured = measure(Link { loss, delay, seed }, KEYS, EVERY).await;
                assert!(measured.around.is_empty(), "a path went around the forwarder: {:?}", measured.around);
                eprintln!("  seed {seed}: {}; {:?}", measured.summary, measured.counts);
                runs.push(measured.summary);
            }
            // The two seeds together: the larger of each percentile.
            let worst = |pick: fn(&Summary) -> Duration| runs.iter().map(pick).max().expect("two runs");
            let (p50, p95, p99) = (worst(|s| s.p50), worst(|s| s.p95), worst(|s| s.p99));
            let rtt = *round_trip.get_or_insert(p50);
            eprintln!(
                "one way {one_way} ms, loss {:>2.0} %: p50 {:.1} ms, p95 {:.1} ms ({:.2} round trips), p99 {:.1} ms",
                loss * 100.0,
                ms(p50),
                ms(p95),
                p95.as_secs_f64() / rtt.as_secs_f64(),
                ms(p99)
            );
            if loss == 0.02 {
                verdicts.push((one_way, rtt, p95));
            }
        }
    }
    for (one_way, rtt, p95) in verdicts {
        let necessary = if p95 > 3 * rtt { "necessary" } else { "not necessary" };
        eprintln!(
            "rule at one way {one_way} ms: p95 {:.1} ms against 3 round trips of {:.1} ms: datagrams {necessary}",
            ms(p95),
            ms(3 * rtt)
        );
    }
}
