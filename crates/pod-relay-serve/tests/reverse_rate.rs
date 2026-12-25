//! Two measures of the reverse road on the loopback, with no root and no live
//! relay, with 75 ms from end to end each way. Both take about two minutes
//! together, print a table and assert nothing.
//!
//! * The rate of one stream of the resumable layer and of four, from the node
//!   and to it, at a relay that holds 1 MiB for a slow receiver and publishes
//!   nothing, and at one that publishes 8 MiB, there with the whole window in
//!   flight and with the one that follows the path. In brackets: the rate of
//!   the second half alone. After the table come the steps of the window.
//! * The rate of one copy from the operator, and the delay of a small message
//!   in the same stream, on a way of 10 Mbit/s, of 100 Mbit/s and with no
//!   limit. Each has the fixed window of 768 KiB, the fixed one of 6 MiB, and
//!   the one that follows the path. The delay is one way, from the write of the
//!   application to the read of the target. The queue of 6 MiB on the way of
//!   10 Mbit/s still grows while it counts: it is 5 s at the end of that.
//!
//! ```sh
//! cargo test --release -p pod-relay-serve --all-features --test reverse_rate -- \
//!     --ignored --nocapture --test-threads=1 the_
//! ```
//!
//! The relay, the node and the operator are a process each, so that the peak
//! of the memory of each one is its own (`VmHWM`, on Linux; `-` elsewhere).
//! They are this test binary, which runs [`a_part_of_the_measure`]. The delay
//! is in the process of the measure: a way before the relay for each end,
//! which gives each byte to the other side 37.5 ms after it came, or after the
//! limit of its speed let it go. It holds what waits, with no bound.

mod pace_trace;
mod relays_harness;

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pod_relay::pair::{self, OperatorPart, Pair};
use pod_relay::relay::{Relay, reverse_window};
use pod_relay::reverse::several::Place;
use pod_relay::reverse::{self, ChannelHandler, Layered, layered::NODE_BUDGET};
use pod_relay_serve::budget::MEMORY;
use pod_relay_serve::ssh::now_ms;
use pod_relay_serve::ssh::reverse::queues::{QUEUE, Queues};
use pod_relay_serve::ssh::reverse::{Pairs, outbox};
use pod_session::Settings;
use pod_session::resume::Note;
use relays_harness::reverse_harness::Role;
use relays_harness::{Lines, PIPE, layer, node, over, start, until_line};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio::task::block_in_place;

/// The delay from one end to the other, each way.
const DELAY: Duration = Duration::from_millis(75);
/// The first bytes are not counted for this long, then the rest for so long.
const WARM: Duration = Duration::from_millis(1500);
const COUNTED: Duration = Duration::from_secs(3);
/// The bound on one part of one run.
const PART_LIMIT: Duration = Duration::from_secs(60);
/// What a part does, as JSON, in the environment of its process.
const PART: &str = "PODRELAY_RATE_PART";

/// One write of a copy whose messages are timed, and the pipe to its session:
/// little waits before the session.
const PIECE: usize = 4 << 10;
const SHORT_PIPE: usize = 32 << 10;

/// The bytes in flight.
#[derive(Clone, Copy)]
enum Window {
    /// 768 KiB, at a relay that holds 1 MiB and publishes nothing.
    Small,
    /// 6 MiB, at a relay that publishes 8 MiB.
    Whole,
    /// As the path takes them, 6 MiB at most, at the same relay.
    Path,
}

impl Window {
    fn published(self) -> Option<u64> {
        (!matches!(self, Window::Small)).then_some(QUEUE as u64)
    }

    fn name(self) -> &'static str {
        match self {
            Window::Small => "768 KiB",
            Window::Whole => "6 MiB",
            Window::Path => "follows the path",
        }
    }
}

/// One run: its window, the streams at once, whether the node sends, whether
/// the operator times the messages in its copy, and the speed of the
/// operator's way in Mbit/s.
#[derive(Clone, Copy)]
struct Run {
    window: Window,
    streams: u64,
    down: bool,
    timed: bool,
    mbit: Option<u64>,
}

/// What one run gave.
struct Row {
    rate: String,
    delay: String,
    lost: String,
    ended: String,
    /// The relay's, the node's and the operator's.
    peaks: [String; 3],
    /// The steps of the window at the sender.
    steps: Vec<String>,
}

/// One process of the measure.
struct Part {
    child: Child,
    lines: BufReader<ChildStdout>,
    steps: Vec<String>,
}

impl Part {
    fn start(asked: &Value) -> Part {
        let mut command = Command::new(std::env::current_exe().expect("this test binary"));
        command.args(["a_part_of_the_measure", "--exact", "--ignored", "--nocapture", "--test-threads=1"]);
        command.env(PART, asked.to_string()).stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.spawn().expect("a process of the measure");
        let lines = BufReader::new(child.stdout.take().expect("its output"));
        Part { child, lines, steps: Vec::new() }
    }

    /// The value that the part says for `key`; of the lines before it, the
    /// steps of the window stay.
    fn said(&mut self, key: &str) -> String {
        let mark = format!("@{key} ");
        loop {
            let mut line = String::new();
            let read = self.lines.read_line(&mut line).expect("the output of a part");
            assert!(read > 0, "a part ended before it said {key:?}");
            if let Some(at) = line.find(&mark) {
                return line[at + mark.len()..].trim().to_string();
            }
            if let Some(at) = line.find(pace_trace::MARK) {
                self.steps.push(line[at + pace_trace::MARK.len()..].to_string());
            }
        }
    }

    /// End the part: its losses, or 0, the peak of its memory, and its steps.
    fn end(mut self) -> (String, String, Vec<String>) {
        drop(self.child.stdin.take());
        (self.said("lost"), self.said("peak"), std::mem::take(&mut self.steps))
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

/// The time of the host's clock in microseconds, which each process reads
/// alike.
fn clock() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_micros() as u64)
}

/// When each piece came, and how long it took, in microseconds.
type Delays = Arc<Mutex<Vec<(u64, u64)>>>;

/// The delay that 50 and 95 of 100 pieces stay under, in ms, of those that
/// came from `from` on.
fn shown(delays: &Delays, from: u64) -> String {
    let came = delays.lock().unwrap();
    let mut took: Vec<u64> = came.iter().filter(|(at, _)| *at >= from).map(|(_, took)| *took).collect();
    took.sort_unstable();
    let part = |of: usize| took.get(took.len() * of / 100).map_or("-".to_string(), |us| (us / 1000).to_string());
    format!("{} / {}", part(50), part(95))
}

/// Pieces into `to` until it ends, each with the time of its write.
async fn pour_timed(mut to: impl AsyncWrite + Unpin) {
    let mut piece = vec![0x5a_u8; PIECE];
    loop {
        piece[..8].copy_from_slice(&clock().to_be_bytes());
        if to.write_all(&piece).await.is_err() {
            return;
        }
    }
}

/// Each piece of [`pour_timed`] until the end, counted, with its delay.
async fn drain_timed(mut from: impl AsyncRead + Unpin, counted: Arc<AtomicU64>, delays: Delays) {
    let mut piece = vec![0u8; PIECE];
    while from.read_exact(&mut piece).await.is_ok() {
        let (now, went) = (clock(), u64::from_be_bytes(piece[..8].try_into().expect("8 bytes")));
        delays.lock().unwrap().push((now, now.saturating_sub(went)));
        counted.fetch_add(PIECE as u64, Ordering::Relaxed);
    }
}

/// The bytes a second that `counted` grows by, in MB, after [`WARM`], and in
/// the second half of that.
async fn rate(counted: &AtomicU64) -> String {
    while counted.load(Ordering::Relaxed) == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(WARM).await;
    let now = || (counted.load(Ordering::Relaxed), Instant::now());
    let since = |(bytes, at): (u64, Instant)| {
        (counted.load(Ordering::Relaxed) - bytes) as f64 / at.elapsed().as_secs_f64() / 1e6
    };
    let start = now();
    tokio::time::sleep(COUNTED / 2).await;
    let half = now();
    tokio::time::sleep(COUNTED / 2).await;
    format!("{:.1} ({:.1})", since(start), since(half))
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

/// The target of the node: it sends without an end, or takes and counts, with
/// the delay of each piece where they are `timed`.
fn target(down: bool, counted: Arc<AtomicU64>, timed: Option<Delays>) -> ChannelHandler {
    let (handler, mut taken) = reverse::channel(16);
    tokio::spawn(async move {
        while let Some((_, stream)) = taken.recv().await {
            match &timed {
                _ if down => tokio::spawn(pour(stream)),
                Some(delays) => tokio::spawn(drain_timed(stream, counted.clone(), delays.clone())),
                None => tokio::spawn(drain(stream, counted.clone())),
            };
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

/// The settings of both ends of `asked`.
fn settings(asked: &Value) -> Settings {
    Settings { paced: asked["paced"] == true, ..layer() }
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
    let delays = Delays::default();
    let timed = (asked["timed"] == true).then(|| delays.clone());
    let target = target(down, counted.clone(), timed);
    let mut handler = Layered::new(target, settings(asked).on_the_pair(), NODE_BUDGET);
    if let Some(queue) = asked["published"].as_u64() {
        handler = handler.within(reverse_window(Some(queue), None));
    }
    let (lines, (stop, stopped)) = (Lines::default(), watch::channel(false));
    let measured = async {
        until_line(&lines, "online").await;
        say("online", "");
        if !down {
            say("rate", rate(&counted).await);
            say("delay", shown(&delays, clock() - COUNTED.as_micros() as u64));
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
    let timed = asked["timed"] == true;
    for _ in 0..asked["streams"].as_u64().unwrap_or(1) {
        let session = start(&several, settings(asked)).await;
        let (app, app_end) = tokio::io::duplex(if timed { SHORT_PIPE } else { PIPE });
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
        } else if timed {
            tokio::spawn(pour_timed(app));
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
    pace_trace::listen();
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
/// it came, or since the ones before it went at `mbit`. The way never waits
/// with a read, as a network does not.
async fn later(mut from: impl AsyncRead + Unpin, mut to: impl AsyncWrite + Unpin, delay: Duration, mbit: Option<u64>) {
    let (due, mut pieces) = mpsc::unbounded_channel::<(tokio::time::Instant, Vec<u8>)>();
    let take = async move {
        let mut busy = tokio::time::Instant::now();
        loop {
            let mut piece = Vec::with_capacity(64 * 1024);
            let read = from.read_buf(&mut piece).await.unwrap_or(0);
            let takes = mbit.map_or(0, |mbit| read as u64 * 8 / mbit);
            busy = busy.max(tokio::time::Instant::now()) + Duration::from_micros(takes);
            if read == 0 || due.send((busy + delay, piece)).is_err() {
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

/// The port of a way to the relay at `to`, with `delay` and `mbit` each way.
async fn way(to: u16, delay: Duration, mbit: Option<u64>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
    let port = listener.local_addr().expect("its address").port();
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let Ok(relay) = TcpStream::connect(("127.0.0.1", to)).await else { return };
            let _ = (client.set_nodelay(true), relay.set_nodelay(true));
            let ((from_client, to_client), (from_relay, to_relay)) = (client.into_split(), relay.into_split());
            tokio::spawn(later(from_client, to_relay, delay, mbit));
            tokio::spawn(later(from_relay, to_client, delay, mbit));
        }
    });
    port
}

/// One run, with a process for each part.
async fn carried(run: Run) -> Row {
    let Run { window, streams, down, timed, mbit } = run;
    let paced = matches!(window, Window::Path);
    let mut asked = json!({
        "part": "relay", "published": window.published(), "paced": paced, "streams": streams, "down": down,
        "timed": timed,
    });
    let mut relay = Part::start(&asked);
    let port = block_in_place(|| relay.said("port")).parse().expect("the port of the relay");
    asked["pair"] = serde_json::from_str(&block_in_place(|| relay.said("pair"))).expect("a pair");
    (asked["part"], asked["port"]) = (json!("node"), json!(way(port, DELAY / 2, None).await));
    let mut far = Part::start(&asked);
    block_in_place(|| far.said("online"));
    (asked["part"], asked["port"]) = (json!("operator"), json!(way(port, DELAY / 2, mbit).await));
    let mut near = Part::start(&asked);
    let receiver = if down { &mut near } else { &mut far };
    let rate = block_in_place(|| receiver.said("rate"));
    let delay = if down { String::new() } else { block_in_place(|| far.said("delay")) };
    // The operator first: the end of the node would be a loss.
    let (lost, near, near_steps) = block_in_place(|| near.end());
    let (_, far, far_steps) = block_in_place(|| far.end());
    let (ended, relay, _) = block_in_place(|| relay.end());
    let steps = if down { far_steps } else { near_steps };
    Row { rate, delay, lost, ended, peaks: [relay, far, near], steps }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a measure of about a minute: run it by hand, in release mode, with --nocapture"]
async fn the_rate_of_one_stream_and_of_four() {
    let (delay, counted) = (DELAY.as_millis(), COUNTED.as_secs());
    println!("\n{delay} ms each way between the ends; MB = 10^6 bytes; {counted} s for each row\n");
    println!("| Window | Streams | Sender | MB/s | Lost / ended | Peak: relay | node | operator |");
    println!("| --- | --- | --- | --- | --- | --- | --- | --- |");
    let mut steps = String::new();
    for down in [true, false] {
        for streams in [1, 4] {
            for window in [Window::Small, Window::Whole, Window::Path] {
                let row = carried(Run { window, streams, down, timed: false, mbit: None }).await;
                let (from, [relay, far, near]) = (if down { "node" } else { "operator" }, &row.peaks);
                println!(
                    "| {} | {streams} | {from} | {} | {} / {} | {relay} | {far} | {near} |",
                    window.name(),
                    row.rate,
                    row.lost,
                    row.ended
                );
                if matches!(window, Window::Path) {
                    let told = pace_trace::told(&row.steps, streams == 1);
                    steps.push_str(&format!("\n{streams} from the {from}:\n{told}"));
                }
            }
        }
    }
    println!("{steps}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a measure of about a minute: run it by hand, in release mode, with --nocapture"]
async fn the_delay_of_a_small_message_during_a_copy() {
    let (delay, counted) = (DELAY.as_millis(), COUNTED.as_secs());
    println!("\n{delay} ms each way between the ends; MB = 10^6 bytes; {counted} s for each row\n");
    println!("| Way of the operator | Window | MB/s | Delay in ms, p50 / p95 | Lost / ended |");
    println!("| --- | --- | --- | --- | --- |");
    for mbit in [Some(10), Some(100), None] {
        let way = mbit.map_or("no limit".to_string(), |mbit| format!("{mbit} Mbit/s"));
        for window in [Window::Small, Window::Whole, Window::Path] {
            let row = carried(Run { window, streams: 1, down: false, timed: true, mbit }).await;
            println!("| {way} | {} | {} | {} | {} / {} |", window.name(), row.rate, row.delay, row.lost, row.ended);
        }
    }
}
