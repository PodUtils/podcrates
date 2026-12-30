//! Run the long loopback measurement with --ignored --nocapture.
#![cfg(all(unix, feature = "cli"))]

mod relays_harness;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use pod_relay::pair::{self, OperatorPart, Pair};
use pod_relay::relay::Relay;
use pod_relay::reverse;
use pod_session::pipe::{self, Pipe};
use relays_harness::{Lines, MIB, PIPE, layer, node, over_in, sessions, start, until_line};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{Barrier, watch};

struct Roads {
    child: Child,
    output: BufReader<ChildStdout>,
}

impl Roads {
    fn new() -> Self {
        let mut child = Command::new("python3")
            .args(["-I", "tests/limits_trial/relays.py", env!("CARGO_BIN_EXE_podrelay")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start the two roads");
        let output = BufReader::new(child.stdout.take().unwrap());
        Self { child, output }
    }

    fn line(&mut self) -> String {
        let mut line = String::new();
        assert_ne!(self.output.read_line(&mut line).unwrap(), 0, "the trial roads stopped");
        line
    }

    fn pair(&mut self) -> Pair {
        let (port, body): (u16, serde_json::Value) = serde_json::from_str(&self.line()).expect("the local pair");
        let relay = Relay { host: "127.0.0.1".into(), port };
        pair::parse(&relay, body.to_string().as_bytes(), pod_relay_serve::ssh::now_ms() as i64).expect("the pair")
    }

    fn command(&mut self, command: &str) -> String {
        writeln!(self.child.stdin.as_mut().unwrap(), "{command}").unwrap();
        self.line()
    }
}

impl Drop for Roads {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

const BLOCK: usize = 64 * 1024;
const TOTAL: usize = 2048 * MIB;

async fn exchange(stream: Pipe, side: u8, done: Arc<Barrier>, mut halfway: impl FnMut()) -> Duration {
    let (mut read, mut write) = tokio::io::split(stream);
    let send = async {
        let mut block = vec![side; BLOCK];
        for index in 0..TOTAL / BLOCK {
            block[..8].copy_from_slice(&(index as u64).to_le_bytes());
            write.write_all(&block).await.unwrap();
        }
        done.wait().await;
        write.shutdown().await.unwrap();
    };
    let receive = async {
        let mut block = vec![0; BLOCK];
        let mut expected = vec![1 - side; BLOCK];
        let mut last = Instant::now();
        let mut longest = Duration::ZERO;
        for index in 0..TOTAL / BLOCK {
            let mut rest = &mut block[..];
            while !rest.is_empty() {
                let n = read.read(rest).await.unwrap();
                assert_ne!(n, 0, "early end at block {index}");
                let now = Instant::now();
                longest = longest.max(now - last);
                last = now;
                rest = &mut rest[n..];
            }
            expected[..8].copy_from_slice(&(index as u64).to_le_bytes());
            assert!(block == expected, "wrong bytes at block {index}");
            if index + 1 == TOTAL / BLOCK / 2 {
                halfway();
            }
        }
        done.wait().await;
        assert_eq!(read.read(&mut block).await.unwrap(), 0, "extra bytes after the stream");
        longest
    };
    tokio::join!(send, receive).1
}

async fn trial(restart: bool) {
    pod_testkit::need_loopback!();
    let mut roads = Roads::new();
    let (a, b) = (roads.pair(), roads.pair());
    let heard = Arc::new(std::sync::Mutex::new(std::collections::HashSet::new()));
    let messages = heard.clone();
    let ctx = relays_harness::reverse_harness::context().with_events(Arc::new(move |event: pod_core::Event| {
        if event.kind == "relay.limit" {
            messages.lock().unwrap().insert(event.text);
        }
    }));
    let several = over_in([OperatorPart::of(&a), OperatorPart::of(&b)], ctx);
    let (target, mut accepted) = reverse::channel(2);
    let handler = sessions(target);
    let beside = handler.beside();
    let (stop, stopped) = watch::channel(false);
    let (left, right) = (Lines::default(), Lines::default());
    let nodes = [
        tokio::spawn(node(a, handler, left.clone(), stopped.clone())),
        tokio::spawn(node(b, beside, right.clone(), stopped)),
    ];
    for lines in [left, right] {
        until_line(&lines, "online").await;
    }
    let session = start(&several, layer()).await;
    let legs = session.legs();
    let (app, pipe) = pipe::pair(PIPE);
    let pump = tokio::spawn(async move { session.carry(pipe, |_| {}).await });
    let (_, target) = accepted.recv().await.unwrap();
    let done = Arc::new(Barrier::new(4));
    let started = Instant::now();
    let (up, down) = tokio::join!(
        exchange(target, 1, done.clone(), || {}),
        exchange(app, 0, done, || {
            if restart {
                assert_eq!(roads.command(&legs.at().to_string()).trim(), "ready");
            }
        })
    );
    let seconds = started.elapsed().as_secs_f64();
    let counts: serde_json::Value = serde_json::from_str(&roads.command("end")).unwrap();
    for cap in ["bytes", "age", "sessions"] {
        assert!(counts[cap].as_u64().unwrap() >= 3, "{counts}");
    }
    for limit in ["the byte limit", "the time limit", "the limit on concurrent sessions"] {
        assert!(heard.lock().unwrap().iter().any(|line| line.contains(limit)), "no client message for {limit}");
    }
    assert!(accepted.try_recv().is_err(), "a second target connection");
    println!(
        "restart={restart} each_way_mib=2048 seconds={seconds:.3} each_way_mib_s={:.2} longest_ms={:.2} {counts}",
        2048.0 / seconds,
        up.max(down).as_secs_f64() * 1000.0
    );
    pump.await.unwrap();
    stop.send_replace(true);
    for task in nodes {
        task.await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "2 GiB each way through two local daemons"]
async fn relay_limits_without_restart() {
    tokio::time::timeout(Duration::from_secs(900), trial(false)).await.expect("the run ended");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "2 GiB each way through two local daemons"]
async fn relay_limits_with_restart() {
    tokio::time::timeout(Duration::from_secs(900), trial(true)).await.expect("the run ended");
}
