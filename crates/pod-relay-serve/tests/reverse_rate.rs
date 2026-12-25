//! A measure of the reverse road on the loopback, with no root and no live
//! relay: the rate of one stream of the resumable layer and of four, from the
//! node and to it, with 75 ms from end to end each way, at a relay that holds
//! 1 MiB for a slow receiver and publishes nothing, and at one that publishes
//! 8 MiB. It takes about a minute, and it prints a table and asserts nothing:
//!
//! ```sh
//! cargo test --release -p pod-relay-serve --all-features --test reverse_rate -- \
//!     --ignored --nocapture the_rate_of_one_stream_and_of_four
//! ```
//!
//! The relay, the node and the operator are a process each, so that the peak
//! of the memory of each one is its own (`VmHWM`, on Linux; `-` elsewhere).
//! They are this test binary, which runs [`a_part_of_the_measure`]. The delay
//! is in the process of the measure: a way before the relay for each end,
//! which gives each byte to the other side 37.5 ms after it came.

mod relays_harness;

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use pod_relay::pair::{self, OperatorPart, Pair};
use pod_relay::relay::{Relay, reverse_window};
use pod_relay::reverse::several::Place;
use pod_relay::reverse::{self, ChannelHandler};
use pod_relay_serve::budget::MEMORY;
use pod_relay_serve::ssh::now_ms;
use pod_relay_serve::ssh::reverse::queues::{QUEUE, Queues};
use pod_relay_serve::ssh::reverse::{Pairs, outbox};
use pod_session::resume::Note;
use relays_harness::reverse_harness::Role;
use relays_harness::{Lines, PIPE, layer, node, over, sessions, start, until_line};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio::task::block_in_place;

/// The delay from one end to the other, each way.
const DELAY: Duration = Duration::from_millis(75);
/// The first bytes are not counted for this long, then the rest for so long.
const WARM: Duration = Duration::from_millis(1500);
const COUNTED: Duration = Duration::from_secs(4);
/// The bound on one part of one run.
const PART_LIMIT: Duration = Duration::from_secs(60);
/// What a part does, as JSON, in the environment of its process.
const PART: &str = "PODRELAY_RATE_PART";

/// One run: the queue that the relay publishes (`None`: 1 MiB, and nothing
/// published), the streams at once, and whether the node sends.
#[derive(Clone, Copy)]
struct Run {
    published: Option<u64>,
    streams: u64,
    down: bool,
}

/// One process of the measure.
struct Part {
    child: Child,
    lines: BufReader<ChildStdout>,
}

impl Part {
    fn start(asked: &Value) -> Part {
        let mut command = Command::new(std::env::current_exe().expect("this test binary"));
        command.args(["a_part_of_the_measure", "--exact", "--ignored", "--nocapture", "--test-threads=1"]);
        command.env(PART, asked.to_string()).stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.spawn().expect("a process of the measure");
        let lines = BufReader::new(child.stdout.take().expect("its output"));
        Part { child, lines }
    }

    /// The value that the part says for `key`; the lines before it go.
    fn said(&mut self, key: &str) -> String {
        let mark = format!("@{key} ");
        loop {
            let mut line = String::new();
            let read = self.lines.read_line(&mut line).expect("the output of a part");
            assert!(read > 0, "a part ended before it said {key:?}");
            if let Some(at) = line.find(&mark) {
                return line[at + mark.len()..].trim().to_string();
            }
        }
    }

    /// End the part: its losses, or 0, and the peak of its memory.
    fn end(mut self) -> (String, String) {
        drop(self.child.stdin.take());
        (self.said("lost"), self.said("peak"))
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What a part says to the measure.
fn say(key: &str, value: impl std::fmt::Display) {
    println!("@{key} {value}");
}

/// Until the measure ends this part: the end of its input.
async fn ended() {
    let read = tokio::task::spawn_blocking(|| std::io::stdin().read_to_end(&mut Vec::new()));
    let _ = read.await;
}

/// The peak of the resident memory of this process, in MiB.
fn peak() -> String {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let kib = status.lines().find_map(|line| line.strip_prefix("VmHWM:")?.trim().strip_suffix("kB"));
    let kib = kib.and_then(|kib| kib.trim().parse::<u64>().ok());
    kib.map_or("-".to_string(), |kib| format!("{} MiB", kib.div_ceil(1024)))
}

/// The bytes a second that `counted` grows by, in MB, after [`WARM`].
async fn rate(counted: &AtomicU64) -> String {
    while counted.load(Ordering::Relaxed) == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(WARM).await;
    let (before, at) = (counted.load(Ordering::Relaxed), Instant::now());
    tokio::time::sleep(COUNTED).await;
    let bytes = counted.load(Ordering::Relaxed) - before;
    format!("{:.1}", bytes as f64 / at.elapsed().as_secs_f64() / 1e6)
}

/// Bytes into `to` until it ends.
async fn pour(mut to: impl AsyncWrite + Unpin) {
    let piece = vec![0x5a_u8; 64 * 1024];
    while to.write_all(&piece).await.is_ok() {}
}

/// Each byte of `from` until its end, counted.
async fn drain(mut from: impl AsyncRead + Unpin, counted: Arc<AtomicU64>) {
    let mut buf = vec![0u8; 64 * 1024];
    while let Ok(n) = from.read(&mut buf).await {
        if n == 0 {
            return;
        }
        counted.fetch_add(n as u64, Ordering::Relaxed);
    }
}

/// The target of the node: it sends without an end, or takes and counts.
fn target(down: bool, counted: Arc<AtomicU64>) -> ChannelHandler {
    let (handler, mut taken) = reverse::channel(16);
    tokio::spawn(async move {
        while let Some((_, stream)) = taken.recv().await {
            if down {
                tokio::spawn(pour(stream));
            } else {
                tokio::spawn(drain(stream, counted.clone()));
            }
        }
    });
    handler
}

/// The pair of `asked`, at the way whose port it names.
fn pair_of(asked: &Value) -> Pair {
    let port = asked["port"].as_u64().and_then(|port| u16::try_from(port).ok()).expect("a port");
    let relay = Relay { host: "127.0.0.1".into(), port };
    pair::parse(&relay, asked["pair"].to_string().as_bytes(), now_ms() as i64).expect("the pair of the relay")
}

async fn relay_part(asked: &Value) {
    let queue = asked["published"].as_u64().map_or(outbox::BOUND, |queue| queue as usize);
    let role = Role::with_pairs(Pairs::in_memory().with_queues(Queues::new(queue, Some(MEMORY)))).await;
    let made = role.ssh.pairs.make(now_ms()).expect("a pair");
    say("port", role.relay.port);
    let pair = json!({
        "name": made.name, "node_token": made.node, "connect_token": made.connect,
        "stop_token": made.stop, "expires": made.expires_ms,
    });
    say("pair", pair);
    ended().await;
    say("lost", role.lines("reverse backpressure").len());
}

async fn node_part(asked: &Value) {
    let (down, counted) = (asked["down"] == true, Arc::new(AtomicU64::new(0)));
    let mut handler = sessions(target(down, counted.clone()));
    if let Some(queue) = asked["published"].as_u64() {
        handler = handler.within(reverse_window(Some(queue), None));
    }
    let (lines, (stop, stopped)) = (Lines::default(), watch::channel(false));
    let measured = async {
        until_line(&lines, "online").await;
        say("online", "");
        if !down {
            say("rate", rate(&counted).await);
        }
        ended().await;
        let _ = stop.send(true);
    };
    tokio::join!(measured, node(pair_of(asked), handler, lines.clone(), stopped));
    say("lost", 0);
}

async fn operator_part(asked: &Value) {
    let (down, counted) = (asked["down"] == true, Arc::new(AtomicU64::new(0)));
    let place = Place { queue_bytes: asked["published"].as_u64(), ..Place::from(OperatorPart::of(&pair_of(asked))) };
    let (several, lost) = (over([place]), Arc::new(AtomicUsize::new(0)));
    for _ in 0..asked["streams"].as_u64().unwrap_or(1) {
        let session = start(&several, layer()).await;
        let (app, app_end) = tokio::io::duplex(PIPE);
        let losses = lost.clone();
        tokio::spawn(async move {
            let note = move |note: Note| {
                if matches!(note, Note::Lost { .. }) {
                    losses.fetch_add(1, Ordering::Relaxed);
                }
            };
            session.carry(app_end, note).await
        });
        if down {
            tokio::spawn(drain(app, counted.clone()));
        } else {
            tokio::spawn(pour(app));
        }
    }
    if down {
        say("rate", rate(&counted).await);
    }
    ended().await;
    say("lost", lost.load(Ordering::Relaxed));
}

/// One process of the measure, which gives it its part; nothing with none.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a part of the measure, which starts it"]
async fn a_part_of_the_measure() {
    let Ok(text) = std::env::var(PART) else { return };
    let asked: Value = serde_json::from_str(&text).expect("the part of the measure");
    let work = async {
        match asked["part"].as_str() {
            Some("relay") => relay_part(&asked).await,
            Some("node") => node_part(&asked).await,
            _ => operator_part(&asked).await,
        }
    };
    tokio::time::timeout(PART_LIMIT, work).await.expect("a part in time");
    say("peak", peak());
}

/// One direction of a way: each piece goes to `to` once `delay` passed since
/// it came, and the way never waits with a read, as a network does not.
async fn later(mut from: impl AsyncRead + Unpin, mut to: impl AsyncWrite + Unpin, delay: Duration) {
    let (due, mut pieces) = mpsc::unbounded_channel::<(tokio::time::Instant, Vec<u8>)>();
    let take = async move {
        loop {
            let mut piece = Vec::with_capacity(64 * 1024);
            let read = from.read_buf(&mut piece).await.unwrap_or(0);
            if read == 0 || due.send((tokio::time::Instant::now() + delay, piece)).is_err() {
                return;
            }
        }
    };
    let give = async move {
        while let Some((at, piece)) = pieces.recv().await {
            tokio::time::sleep_until(at).await;
            if to.write_all(&piece).await.is_err() {
                return;
            }
        }
        let _ = to.shutdown().await;
    };
    tokio::join!(take, give);
}

/// The port of a way to the relay at `to`, with `delay` each way.
async fn way(to: u16, delay: Duration) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
    let port = listener.local_addr().expect("its address").port();
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let Ok(relay) = TcpStream::connect(("127.0.0.1", to)).await else { return };
            let _ = (client.set_nodelay(true), relay.set_nodelay(true));
            let ((from_client, to_client), (from_relay, to_relay)) = (client.into_split(), relay.into_split());
            tokio::spawn(later(from_client, to_relay, delay));
            tokio::spawn(later(from_relay, to_client, delay));
        }
    });
    port
}

/// One run: a row of the table.
async fn row(run: Run) -> String {
    let Run { published, streams, down } = run;
    let mut asked = json!({ "part": "relay", "published": published, "streams": streams, "down": down });
    let mut relay = Part::start(&asked);
    let port = block_in_place(|| relay.said("port")).parse().expect("the port of the relay");
    asked["pair"] = serde_json::from_str(&block_in_place(|| relay.said("pair"))).expect("a pair");
    (asked["part"], asked["port"]) = (json!("node"), json!(way(port, DELAY / 2).await));
    let mut far = Part::start(&asked);
    block_in_place(|| far.said("online"));
    (asked["part"], asked["port"]) = (json!("operator"), json!(way(port, DELAY / 2).await));
    let mut near = Part::start(&asked);
    let receiver = if down { &mut near } else { &mut far };
    let rate = block_in_place(|| receiver.said("rate"));
    // The operator first: the end of the node would be a loss.
    let (lost, near) = block_in_place(|| near.end());
    let (_, far) = block_in_place(|| far.end());
    let (ended, relay) = block_in_place(|| relay.end());
    let queue = published.map_or("1 MiB, not published".to_string(), |queue| format!("{} MiB", queue >> 20));
    let window = reverse_window(published, None) >> 10;
    let from = if down { "node" } else { "operator" };
    format!("| {queue} | {window} KiB | {streams} | {from} | {rate} | {lost} / {ended} | {relay} | {far} | {near} |")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a measure of about a minute: run it by hand, in release mode, with --nocapture"]
async fn the_rate_of_one_stream_and_of_four() {
    let (delay, counted) = (DELAY.as_millis(), COUNTED.as_secs());
    println!("\n{delay} ms each way between the ends; MB = 10^6 bytes; {counted} s for each row\n");
    println!("| Queue | Window | Streams | Sender | MB/s | Lost / ended | Peak: relay | node | operator |");
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for down in [true, false] {
        for streams in [1, 4] {
            for published in [None, Some(QUEUE as u64)] {
                println!("{}", row(Run { published, streams, down }).await);
            }
        }
    }
}
