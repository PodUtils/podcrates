//! What a bulk stream over the reverse road costs, for each MB: the CPU time and
//! the page faults of `podrelay`'s road, of the node and of the operator, and
//! with `RELAY_COST_STRACE=1` their system calls that map memory (as root where
//! a process may not trace another one; its CPU time is not that of a run
//! without it). A user-mode kernel counts no page fault, and gives 0. With
//! `RELAY_COST_IDLE=N`, the memory of N idle sessions in place of that. It
//! prints one line for each run, and it asserts nothing. For Linux.
//!
//! Each part is a process: this test binary, which runs [`a_part_of_the_cost`].
//! Two builds of two trees in alternation give a comparison. Build them as the
//! daemon of a release is built, as the cost is that of the allocator:
//!
//! ```sh
//! cargo zigbuild --release --target x86_64-unknown-linux-musl -p pod-relay-serve --all-features --test relay_cost
//! relay_cost-HASH --ignored --exact --nocapture the_cost_of_a_bulk_stream
//! ```
#![cfg(target_os = "linux")]

mod chain_harness;
mod relays_harness;

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use chain_harness::{node, pour, relay_of, stream, take};
use pod_relay::pair::{self, Pair};
use pod_relay::relay::Relay;
use pod_relay::reverse;
use pod_relay_serve::ssh::now_ms;
use relays_harness::reverse_harness::Role;
use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio::task::block_in_place;

const MB: usize = 1_000_000;
const WARM: usize = 16 * MB;
const COUNTED: usize = 400 * MB;
/// What a part does, as JSON, in the environment of its process.
const PART: &str = "RELAY_COST_PART";
/// The sessions of one node in the measure of the idle ones.
const EACH: usize = 50;

struct Part {
    child: Child,
    lines: BufReader<ChildStdout>,
}

impl Part {
    fn start(asked: &Value) -> Part {
        let mut command = Command::new(std::env::current_exe().expect("this test binary"));
        command.args(["a_part_of_the_cost", "--exact", "--ignored", "--nocapture", "--test-threads=1"]);
        command.env(PART, asked.to_string()).stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.spawn().expect("a process of the measure");
        let lines = BufReader::new(child.stdout.take().expect("its output"));
        Part { child, lines }
    }

    /// The value that the part says for `key`.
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

    /// The CPU time in ms, and the page faults, until now.
    fn cost(&self) -> (f64, f64) {
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", self.child.id())).expect("its stat");
        let fields: Vec<f64> = stat.rsplit(')').next().unwrap_or("").split_whitespace().skip(1).map(number).collect();
        // The fields after the state: minflt is the 7th, utime and stime the
        // 11th and the 12th; a tick is 10 ms.
        ((fields[10] + fields[11]) * 10.0, fields[6])
    }
}

fn number(text: &str) -> f64 {
    text.parse().unwrap_or(0.0)
}

impl Drop for Part {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `strace` of one process: the calls that map memory, once it ends.
struct Calls(Option<(Child, std::path::PathBuf)>);

impl Calls {
    fn of(part: &Part) -> Calls {
        if std::env::var_os("RELAY_COST_STRACE").is_none() {
            return Calls(None);
        }
        let (pid, file) = (part.child.id().to_string(), std::env::temp_dir());
        let file = file.join(format!("relay-cost-{pid}.strace"));
        let mut strace = Command::new("strace");
        strace.args(["-c", "-f", "-p", &pid, "-o"]).arg(&file).stderr(Stdio::null());
        let strace = strace.spawn().expect("strace");
        // A count of a process that nothing traces would be 0, not an error.
        let status = format!("/proc/{pid}/status");
        let until = Instant::now() + Duration::from_secs(5);
        while std::fs::read_to_string(&status).is_ok_and(|text| text.contains("TracerPid:\t0\n")) {
            assert!(Instant::now() < until, "strace does not trace {pid}: run the measure as root");
            std::thread::sleep(Duration::from_millis(1));
        }
        Calls(Some((strace, file)))
    }

    /// The counts of `mmap`, `munmap`, `madvise` and `futex` for each MB of the
    /// whole stream.
    fn end(self) -> String {
        let Some((mut strace, file)) = self.0 else { return String::new() };
        let _ = Command::new("kill").args(["-INT", &strace.id().to_string()]).status();
        let _ = strace.wait();
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let _ = std::fs::remove_file(file);
        let count = |name: &str| {
            let line = text.lines().find(|line| line.split_whitespace().next_back() == Some(name));
            line.and_then(|line| line.split_whitespace().nth(3)).map_or(0.0, number) / ((WARM + COUNTED) / MB) as f64
        };
        let names = ["mmap", "munmap", "madvise", "futex"];
        names.iter().map(|name| format!(" {name} {:.1}", count(name))).collect()
    }
}

fn say(key: &str, value: impl std::fmt::Display) {
    println!("@{key} {value}");
}

/// Until the measure ends this part.
async fn ended() {
    let _ = tokio::task::spawn_blocking(|| std::io::stdin().read_to_end(&mut Vec::new())).await;
}

fn pair_of(asked: &Value) -> Pair {
    let port = asked["port"].as_str().and_then(|port| port.parse().ok()).expect("a port");
    let relay = Relay { host: "127.0.0.1".into(), port };
    pair::parse(&relay, asked["pair"].to_string().as_bytes(), now_ms() as i64).expect("the pair of the relay")
}

/// Take a stream, and say when its count starts and ends.
async fn count(mut from: tokio::io::DuplexStream) {
    let mut buf = vec![0; 64 * 1024];
    take(&mut from, WARM, &mut buf).await;
    say("warm", "");
    take(&mut from, COUNTED, &mut buf).await;
    say("done", "");
    // The rest, so that no part waits.
    while tokio::io::AsyncReadExt::read(&mut from, &mut buf).await.is_ok_and(|n| n > 0) {}
}

/// One process of the measure, which gives it its part; nothing with none.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a part of the measure, which starts it"]
async fn a_part_of_the_cost() {
    let Ok(text) = std::env::var(PART) else { return };
    let asked: Value = serde_json::from_str(&text).expect("the part of the measure");
    let (sealed, down) = (asked["sealed"] == true, asked["down"] == true);
    match asked["part"].as_str() {
        Some("relay") => {
            let role = Role::start().await;
            let made = role.ssh.pairs.make(now_ms()).expect("a pair");
            say("port", role.relay.port);
            let pair = json!({
                "name": made.name, "node_token": made.node, "connect_token": made.connect,
                "stop_token": made.stop, "expires": made.expires_ms,
            });
            say("pair", pair);
            ended().await;
        }
        Some("node") => {
            let (target, mut opened) = reverse::channel(1);
            let (online, is_online) = oneshot::channel();
            tokio::spawn(node(pair_of(&asked), target, sealed, reverse::layered::NODE_BUDGET, online));
            is_online.await.expect("the node joins");
            say("online", "");
            let (_, far) = opened.recv().await.expect("a session");
            if down {
                pour(far).await
            } else {
                count(far).await
            }
            ended().await;
        }
        _ => {
            let several = relay_of(&pair_of(&asked));
            let near = stream(&several, sealed).await;
            if down {
                count(near).await
            } else {
                pour(near).await
            }
            ended().await;
        }
    }
}

/// One run: the cost of each part for each MB.
fn run(sealed: bool, down: bool) {
    let mut asked = json!({ "part": "relay", "sealed": sealed, "down": down });
    let mut relay = Part::start(&asked);
    asked["port"] = json!(relay.said("port"));
    asked["pair"] = serde_json::from_str(&relay.said("pair")).expect("a pair");
    asked["part"] = json!("node");
    let mut far = Part::start(&asked);
    far.said("online");
    asked["part"] = json!("operator");
    let mut near = Part::start(&asked);
    // From the start of the stream, as the attach takes its time.
    let calls = [&far, &near, &relay].map(Calls::of);
    let receiver = if down { &mut near } else { &mut far };
    receiver.said("warm");
    let parts = [&far, &near, &relay];
    let (before, start) = (parts.map(Part::cost), Instant::now());
    let receiver = if down { &mut near } else { &mut far };
    receiver.said("done");
    let took = start.elapsed().as_secs_f64();
    let after = [&far, &near, &relay].map(Part::cost);
    let calls = calls.map(Calls::end);
    let (mode, sender) = (if sealed { "sealed" } else { "resumable" }, if down { "node" } else { "operator" });
    let counted = (COUNTED / MB) as f64;
    let mut line = format!("{mode}, the {sender} sends: {:.0} MB/s", counted / took);
    for (i, name) in ["node", "operator", "relay"].into_iter().enumerate() {
        let (cpu, faults) = (after[i].0 - before[i].0, after[i].1 - before[i].1);
        line += &format!(" | {name} cpu {:.2} faults {:.1}{}", cpu / counted, faults / counted, calls[i]);
    }
    println!("{line}");
}

/// The resident memory of this process, in KiB.
fn resident() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").expect("its status");
    let line = status.lines().find_map(|line| line.strip_prefix("VmRSS:")).expect("VmRSS");
    line.trim().trim_end_matches("kB").trim().parse().expect("a count of KiB")
}

/// The memory of `count` idle sessions, with the relay, the nodes and the
/// operators in this process: before they carry a byte, and after each one
/// carried 256 KiB both ways and rested.
async fn idle(count: usize, sealed: bool) {
    let role = Role::start().await;
    let before = resident();
    let mut streams = Vec::new();
    for _ in 0..count.div_ceil(EACH) {
        let (target, mut opened) = reverse::channel(EACH);
        let (online, is_online) = oneshot::channel();
        let pair = role.pair();
        let several = relay_of(&pair);
        tokio::spawn(node(pair, target, sealed, usize::MAX / 2, online));
        is_online.await.expect("the node joins");
        for _ in 0..EACH {
            let near = stream(&several, sealed).await;
            let (_, far) = opened.recv().await.expect("a session at the node");
            streams.push((near, far));
        }
    }
    tokio::time::sleep(Duration::from_secs(3)).await;
    let fresh = resident();
    let mut buf = vec![0; 64 * 1024];
    let piece = vec![7_u8; 256 * 1024];
    for (near, far) in &mut streams {
        for down in [true, false] {
            let (from, to) = if down { (&mut *far, &mut *near) } else { (&mut *near, &mut *far) };
            let (sent, ()) =
                tokio::join!(tokio::io::AsyncWriteExt::write_all(from, &piece), take(to, piece.len(), &mut buf));
            sent.expect("the bytes go");
        }
    }
    let used = resident();
    tokio::time::sleep(Duration::from_secs(5)).await;
    let each = |now: usize| now.saturating_sub(before) / streams.len();
    let mode = if sealed { "sealed" } else { "resumable" };
    println!(
        "{} idle sessions, {mode}: {} KiB for each one before it carries a byte, {} after 256 KiB both ways, {} after a rest",
        streams.len(),
        each(fresh),
        each(used),
        each(resident())
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a measure: run it by hand, with a static build in release mode and --nocapture"]
async fn the_cost_of_a_bulk_stream() {
    let only = std::env::var("RELAY_COST_MODE").unwrap_or_default();
    for sealed in [true, false] {
        if only == (if sealed { "resumable" } else { "sealed" }) {
            continue;
        }
        if let Some(count) = std::env::var("RELAY_COST_IDLE").ok().and_then(|count| count.parse().ok()) {
            idle(count, sealed).await;
            continue;
        }
        for down in [true, false] {
            block_in_place(|| run(sealed, down));
        }
    }
}
