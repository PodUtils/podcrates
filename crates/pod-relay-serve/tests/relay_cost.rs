//! What the reverse road costs, for each part in a process of its own: the
//! road of `podrelay`, the node and the operator. `RELAY_COST` names what a run
//! measures:
//!
//! * `stream`: the CPU time of a bulk stream for each MB, and the memory of each
//!   part after it, at once and after a rest. With `RELAY_COST_STRACE=1` also the
//!   system calls that map memory (as root where a process may not trace another
//!   one; the CPU time is then not that of a run without it);
//! * `idle`: the memory of `RELAY_COST_SESSIONS` sessions that do nothing, before
//!   their first byte, and after 256 KiB each way and a rest;
//! * `small`: the time of a command that opens a session and has one answer, and
//!   of an answer in a session that is open.
//!
//! It prints lines, and it asserts nothing. For Linux. The parts have the
//! allocator and the runtime of `podrelay`. The feature `system-alloc`, and so
//! `--all-features`, turns that allocator off, and each line names the one that
//! the build has. Two builds of two trees in turns give a comparison:
//!
//! ```sh
//! cargo zigbuild --release --target x86_64-unknown-linux-musl -p pod-relay-serve --features cli --test relay_cost
//! RELAY_COST=stream relay_cost-HASH --ignored --exact --nocapture the_cost_of_the_reverse_road
//! ```
#![cfg(all(target_os = "linux", feature = "cli"))]

mod chain_harness;
mod relays_harness;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use chain_harness::{node, relay_of, stream, take};
use pod_relay::pair::{self, Pair};
use pod_relay::relay::Relay;
use pod_relay::reverse;
use pod_relay_serve::ssh::now_ms;
use relays_harness::reverse_harness::Role;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::oneshot;

#[global_allocator]
static ALLOC: pod_alloc::Alloc = pod_alloc::Alloc;

const MB: usize = 1_000_000;
const WARM: usize = 16 * MB;
const COUNTED: usize = 400 * MB;
/// What each idle session carried, each way, before its rest.
const USED: usize = 256 << 10;
/// Longer than the allocator takes to give back what is free.
const REST: Duration = Duration::from_secs(12);
/// The sessions of one node in the measure of the idle ones.
const EACH: usize = 50;
/// What a part does, as JSON, in the environment of its process.
const PART: &str = "RELAY_COST_PART";
const NAMES: [&str; 3] = ["relay", "node", "operator"];

struct Part {
    child: Child,
    to: ChildStdin,
    lines: BufReader<ChildStdout>,
}

impl Part {
    fn start(asked: &Value) -> Part {
        let mut command = Command::new(std::env::current_exe().expect("this test binary"));
        command.args(["a_part_of_the_cost", "--exact", "--ignored", "--nocapture", "--test-threads=1"]);
        command.env(PART, asked.to_string()).stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.spawn().expect("a process of the measure");
        let lines = BufReader::new(child.stdout.take().expect("its output"));
        let to = child.stdin.take().expect("its input");
        Part { child, to, lines }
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

    /// The next step of the part.
    fn go(&mut self) {
        writeln!(self.to, "go").expect("the input of a part");
    }

    /// The CPU time in ms until now.
    fn cpu(&self) -> f64 {
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", self.child.id())).expect("its stat");
        let fields: Vec<f64> = stat.rsplit(')').next().unwrap_or("").split_whitespace().skip(1).map(number).collect();
        // utime and stime are the 11th and the 12th after the state; a tick is
        // 10 ms.
        (fields[10] + fields[11]) * 10.0
    }

    /// A count of KiB of its status: `VmRSS`, or `VmHWM`, the most until now.
    fn memory(&self, name: &str) -> i64 {
        let status = std::fs::read_to_string(format!("/proc/{}/status", self.child.id())).expect("its status");
        let line = status.lines().find_map(|line| line.strip_prefix(name)).expect("the memory of a part");
        line.trim_matches([':', '\t', ' ']).trim_end_matches(" kB").parse().expect("a count of KiB")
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
        let pid = part.child.id().to_string();
        let file = std::env::temp_dir().join(format!("relay-cost-{pid}.strace"));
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

    /// The counts for each MB of the whole stream.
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
        names.iter().map(|name| format!(" {name} {:.2}", count(name))).collect()
    }
}

fn say(key: &str, value: impl std::fmt::Display) {
    println!("@{key} {value}");
}

/// Until the measure asks for the next step, or ends.
async fn next() {
    let _ = tokio::task::spawn_blocking(|| std::io::stdin().read_line(&mut String::new())).await;
}

/// Send the whole stream, and keep it open: the parts rest with a session.
async fn send<T: tokio::io::AsyncWrite + Unpin>(mut to: T) -> T {
    let piece = vec![0x5a_u8; 64 * 1024];
    let mut left = WARM + COUNTED;
    while left > 0 {
        let most = left.min(piece.len());
        to.write_all(&piece[..most]).await.expect("the bytes go");
        left -= most;
    }
    to
}

/// Take the whole stream, and say when its count starts and ends.
async fn count<T: tokio::io::AsyncRead + Unpin>(mut from: T) -> T {
    let mut buf = vec![0; 64 * 1024];
    take(&mut from, WARM, &mut buf).await;
    say("warm", "");
    take(&mut from, COUNTED, &mut buf).await;
    say("done", "");
    from
}

/// `size` bytes to the echo of the node, and back.
async fn there_and_back(stream: &mut DuplexStream, size: usize, buf: &mut [u8]) {
    let (mut from, mut to) = tokio::io::split(stream);
    let piece = vec![7_u8; size];
    let (sent, ()) = tokio::join!(to.write_all(&piece), take(&mut from, size, buf));
    sent.expect("the bytes go");
}

/// The sessions of a node: each one sends, counts or echoes.
async fn serve(asked: &Value, pairs: Vec<Pair>) {
    let mut taken = Vec::new();
    for pair in pairs {
        let (target, opened) = reverse::channel(EACH);
        let (online, is_online) = oneshot::channel();
        tokio::spawn(node(pair, target, asked["sealed"] == true, usize::MAX / 2, online));
        is_online.await.expect("the node joins");
        taken.push(opened);
    }
    say("ready", "");
    for mut opened in taken {
        let what = asked["node"].as_str().unwrap_or("echo").to_string();
        tokio::spawn(async move {
            while let Some((_, mut far)) = opened.recv().await {
                match what.as_str() {
                    "send" => drop(tokio::spawn(async { std::mem::forget(send(far).await) })),
                    "count" => drop(tokio::spawn(async { std::mem::forget(count(far).await) })),
                    _ => drop(tokio::spawn(async move {
                        let (mut from, mut to) = tokio::io::split(&mut far);
                        let _ = tokio::io::copy(&mut from, &mut to).await;
                        let _ = to.shutdown().await;
                    })),
                }
            }
        });
    }
}

/// The operator of the idle sessions, a step for each word of the measure.
async fn idle(sessions: usize, sealed: bool, pairs: &[Pair]) {
    let relays: Vec<_> = pairs.iter().map(relay_of).collect();
    say("ready", "");
    next().await;
    let mut open = Vec::new();
    for n in 0..sessions {
        open.push(stream(&relays[n / EACH], sealed).await);
    }
    say("open", "");
    next().await;
    let mut buf = vec![0; 64 * 1024];
    for stream in &mut open {
        there_and_back(stream, USED, &mut buf).await;
    }
    say("used", "");
    next().await;
}

/// The times of small commands, in microseconds: the median and the 95th of 100.
async fn small(sealed: bool, pair: &Pair) {
    let relay = relay_of(pair);
    let mut buf = [0; 256];
    let (mut commands, mut answers, mut late) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..300 {
        let start = Instant::now();
        let mut stream = stream(&relay, sealed).await;
        there_and_back(&mut stream, 100, &mut buf).await;
        commands.push(start.elapsed().as_micros());
        stream.shutdown().await.expect("the end goes");
        let _ = stream.read(&mut buf).await;
    }
    let mut stream = stream(&relay, sealed).await;
    for _ in 0..3000 {
        let start = Instant::now();
        there_and_back(&mut stream, 100, &mut buf).await;
        answers.push(start.elapsed().as_micros());
    }
    for _ in 0..15 {
        tokio::time::sleep(Duration::from_millis(1300)).await;
        let start = Instant::now();
        there_and_back(&mut stream, 100, &mut buf).await;
        late.push(start.elapsed().as_micros());
    }
    let of = |mut times: Vec<u128>| {
        times.sort_unstable();
        format!("{} p95 {}", times[times.len() / 2], times[times.len() * 95 / 100])
    };
    say("times", format!("command {} | answer {} | answer after a rest {}", of(commands), of(answers), of(late)));
}

/// One process of the measure, which gives it its part; nothing with none.
#[test]
#[ignore = "a part of the measure, which starts it"]
fn a_part_of_the_cost() {
    let Ok(text) = std::env::var(PART) else { return };
    let asked: Value = serde_json::from_str(&text).expect("the part of the measure");
    let mut builder = tokio::runtime::Builder::new_multi_thread();
    let runtime = pod_alloc::runtime(builder.enable_all()).expect("a runtime");
    runtime.block_on(async {
        let sealed = asked["sealed"] == true;
        if asked["part"] == "relay" {
            let role = Role::start().await;
            let made = (0..asked["pairs"].as_u64().unwrap_or(1)).map(|_| {
                let made = role.ssh.pairs.make(now_ms()).expect("a pair");
                json!({
                    "name": made.name, "node_token": made.node, "connect_token": made.connect,
                    "stop_token": made.stop, "expires": made.expires_ms,
                })
            });
            let made: Vec<Value> = made.collect();
            say("port", role.relay.port);
            say("pairs", Value::from(made));
            return next().await;
        }
        let port = asked["port"].as_str().and_then(|port| port.parse().ok()).expect("a port");
        let relay = Relay { host: "127.0.0.1".into(), port };
        let read = |made: &Value| pair::parse(&relay, made.to_string().as_bytes(), now_ms() as i64).expect("a pair");
        let pairs: Vec<Pair> = asked["made"].as_array().expect("the pairs").iter().map(read).collect();
        match asked["part"].as_str() {
            Some("node") => serve(&asked, pairs).await,
            _ if asked["do"] == "idle" => {
                return idle(asked["sessions"].as_u64().unwrap_or(1) as usize, sealed, &pairs).await;
            }
            _ if asked["do"] == "small" => small(sealed, &pairs[0]).await,
            _ => {
                let near = stream(&relay_of(&pairs[0]), sealed).await;
                std::mem::forget(if asked["node"] == "send" { count(near).await } else { send(near).await });
            }
        }
        next().await;
    });
}

/// The three parts, with the node ready: the road, the node and the operator.
fn parts(mut asked: Value, pairs: usize) -> [Part; 3] {
    asked["pairs"] = json!(pairs);
    asked["part"] = json!("relay");
    let mut relay = Part::start(&asked);
    asked["port"] = json!(relay.said("port"));
    asked["made"] = serde_json::from_str(&relay.said("pairs")).expect("the pairs");
    asked["part"] = json!("node");
    let mut node = Part::start(&asked);
    node.said("ready");
    asked["part"] = json!("operator");
    [relay, node, Part::start(&asked)]
}

/// One value of each part.
fn each(values: [impl std::fmt::Display; 3]) -> String {
    NAMES.iter().zip(values).map(|(name, value)| format!(" | {name} {value}")).collect()
}

fn a_stream(sealed: bool, down: bool) {
    let node = if down { "send" } else { "count" };
    let mut parts = parts(json!({ "do": "stream", "sealed": sealed, "node": node }), 1);
    let calls = [0, 1, 2].map(|n| Calls::of(&parts[n]));
    let receiver = if down { 2 } else { 1 };
    parts[receiver].said("warm");
    let (before, start) = ([0, 1, 2].map(|n| parts[n].cpu()), Instant::now());
    parts[receiver].said("done");
    let took = start.elapsed().as_secs_f64();
    let counted = (COUNTED / MB) as f64;
    let cpu = [0, 1, 2].map(|n| format!("{:.2}", (parts[n].cpu() - before[n]) / counted));
    let calls = calls.map(Calls::end);
    let now = [0, 1, 2].map(|n| (parts[n].memory("VmHWM"), parts[n].memory("VmRSS")));
    std::thread::sleep(REST);
    let memory = [0, 1, 2].map(|n| format!("{} {} {}", now[n].0, now[n].1, parts[n].memory("VmRSS")));
    let mode = format!("{} {}", mode(sealed), if down { "node-sends" } else { "operator-sends" });
    println!("cpu ms/MB {mode} {:.0} MB/s{}", counted / took, each(cpu));
    println!("burst KiB most, at once, after a rest {mode}{}", each(memory));
    if !calls[0].is_empty() {
        println!("calls/MB {mode}{}", each(calls));
    }
}

fn mode(sealed: bool) -> &'static str {
    if sealed { "sealed" } else { "resumable" }
}

fn the_idle(sealed: bool, sessions: usize) {
    let asked = json!({ "do": "idle", "sealed": sealed, "node": "echo", "sessions": sessions });
    let mut parts = parts(asked, sessions.div_ceil(EACH));
    parts[2].said("ready");
    let mut steps = Vec::new();
    for step in ["", "open", "used"] {
        if !step.is_empty() {
            parts[2].go();
            parts[2].said(step);
        }
        std::thread::sleep(REST);
        steps.push([0, 1, 2].map(|n| parts[n].memory("VmRSS")));
    }
    let memory = [0, 1, 2].map(|n| format!("{} {} {}", steps[0][n], steps[1][n], steps[2][n]));
    println!("idle KiB none, open, used {} {sessions}{}", mode(sealed), each(memory));
}

#[test]
#[ignore = "a measure: run it by hand, with a static build in release mode and --nocapture"]
fn the_cost_of_the_reverse_road() {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    println!("allocator {}", pod_alloc::NAME);
    for sealed in [true, false] {
        match var("RELAY_COST").as_str() {
            "idle" => the_idle(sealed, var("RELAY_COST_SESSIONS").parse().unwrap_or(1)),
            "small" => {
                let mut parts = parts(json!({ "do": "small", "sealed": sealed, "node": "echo" }), 1);
                println!("small us {} {}", mode(sealed), parts[2].said("times"));
            }
            _ => [true, false].into_iter().for_each(|down| a_stream(sealed, down)),
        }
    }
}
