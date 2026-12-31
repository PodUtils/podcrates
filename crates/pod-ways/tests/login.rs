//! The round trips of a login (T-4658), over a road that takes a fixed time
//! each way: from the start of the link to the first line of the server, and
//! to its answer to the first line of the client. The clock is paused, so
//! each count is exact, and one more wait of an end for the other fails.

mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::{BoxFuture, BoxedIo, Event, NoEvents};
use pod_e2e::ends::{self, Node, Operator};
use pod_identity::Identity;
use pod_session::early::{self, Early};
use pod_session::keep::Keeper;
use pod_session::pipe::{self, Pipe};
use pod_session::{OsEntropy, Settings, client};
use pod_ways::{Facts, Miss, Open, Road, Shared, Ways};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf, duplex};
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep_until, timeout};

const PIPE: usize = 256 * 1024;
/// The time of each way, half a round trip of 60 ms.
const ONE_WAY: Duration = Duration::from_millis(30);
const LIMIT: Duration = Duration::from_secs(20);
/// The first line of each end of SSH, and what stands for the server's
/// answer to the line of the client.
const CLIENT: &[u8] = b"SSH-2.0-client\r\n";
const SERVER: &[u8] = b"SSH-2.0-server\r\n";
const ANSWER: &[u8] = b"the keys of the server\n";

/// One way of the road: each read comes out [`ONE_WAY`] later, in order.
fn one_way(mut from: ReadHalf<DuplexStream>, mut to: WriteHalf<DuplexStream>, mut cut: watch::Receiver<bool>) {
    let (tx, mut rx) = mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
    tokio::spawn(async move {
        let mut buf = vec![0u8; 64 * 1024];
        while let Ok(n) = from.read(&mut buf).await {
            if tx.send((Instant::now() + ONE_WAY, buf[..n].to_vec())).is_err() || n == 0 {
                break;
            }
        }
    });
    tokio::spawn(async move {
        let carry = async {
            while let Some((at, bytes)) = rx.recv().await {
                sleep_until(at).await;
                if bytes.is_empty() || to.write_all(&bytes).await.is_err() {
                    break;
                }
            }
            let _ = to.shutdown().await;
        };
        tokio::select! {
            () = carry => {}
            _ = cut.wait_for(|cut| *cut) => {}
        }
    });
}

/// A road to `shared`, the node: the server of it greets at once.
struct Slow {
    facts: Facts,
    shared: Arc<Shared>,
    /// When the last link started.
    started: Mutex<Instant>,
    /// Ends the last link.
    cut: Mutex<watch::Sender<bool>>,
}

impl Slow {
    fn new(shared: Shared) -> Arc<Slow> {
        let (facts, shared) = (support::facts("slow", 1, false), Arc::new(shared));
        Arc::new(Slow { facts, shared, started: Mutex::new(Instant::now()), cut: Mutex::new(watch::channel(false).0) })
    }

    /// The ways that passed since the last link started: 1 is the first byte
    /// of the node, 2 more are a round trip.
    fn flights(&self) -> f64 {
        self.started.lock().unwrap().elapsed().as_secs_f64() / ONE_WAY.as_secs_f64()
    }
}

impl Road for Slow {
    fn facts(&self) -> &Facts {
        &self.facts
    }

    fn link(&self) -> BoxFuture<'_, Result<BoxedIo, Miss>> {
        Box::pin(async {
            let ((near, near_road), (far_road, far)) = (duplex(PIPE), duplex(PIPE));
            let (near_r, near_w) = tokio::io::split(near_road);
            let (far_r, far_w) = tokio::io::split(far_road);
            let (cut, cuts) = watch::channel(false);
            one_way(near_r, far_w, cuts.clone());
            one_way(far_r, near_w, cuts);
            let shared = self.shared.clone();
            tokio::spawn(async move { shared.serve(far, String::new(), shared.settings).await });
            *self.started.lock().unwrap() = Instant::now();
            *self.cut.lock().unwrap() = cut;
            Ok(Box::new(near) as BoxedIo)
        })
    }
}

/// A server that speaks first, as an sshd: its line, and its answer to the
/// line of the client; then it gives each byte back.
fn sshd() -> Pipe {
    let (ours, theirs) = pipe::pair(PIPE);
    tokio::spawn(async move {
        let (r, mut w) = tokio::io::split(theirs);
        let (mut r, mut line) = (BufReader::new(r), Vec::new());
        w.write_all(SERVER).await?;
        r.read_until(b'\n', &mut line).await?;
        assert_eq!(line, CLIENT, "the first line of the client, once and whole");
        w.write_all(ANSWER).await?;
        tokio::io::copy(&mut r, &mut w).await
    });
    ours
}

fn identity(seed: u8) -> Arc<Identity> {
    Arc::new(Identity::from_seed(&[seed; 32]))
}

/// The node of a host: with the channel above the layer as `sealed` says,
/// and an admission that lets in or refuses.
fn node(sealed: bool, lets_in: bool) -> Shared {
    let settings = Settings::default().on_the_pair();
    let open: Open = Arc::new(move |admit| {
        if !sealed {
            assert!(admit());
            return Box::pin(async { Ok(sshd()) });
        }
        let (ours, theirs) = pipe::pair(PIPE);
        tokio::spawn(async move {
            let mut node = Node::open_to_all(identity(2), Arc::new(|_: Event| {}));
            if !lets_in {
                node.admit = Arc::new(|_, _| Err("not in the list of the test".into()));
            }
            ends::serve_node(theirs, &node, || {
                assert!(lets_in && admit(), "the target of a refused operator opened");
                std::future::ready(Ok::<_, String>(sshd()))
            })
            .await;
        });
        Box::pin(async move { Ok(ours) })
    });
    Shared { keeper: Arc::new(Keeper::new(settings.resume_deadline)), open, settings, budget: 64 << 20 }
}

/// The session of the operator, as podnet runs it over its ways: the end of
/// the channel, `None` with no channel or when the layer ended first.
async fn session(ways: &Ways, sealed: bool, app: DuplexStream) -> Option<Result<(), pod_e2e::Error>> {
    let (settings, mut entropy) = (ways.settings(Settings::default()), OsEntropy);
    if !sealed {
        let mut app = Early::new(app);
        let first = app.beside(ways.link()).await.unwrap();
        let line = early::ssh_line(app.held()).to_vec();
        let client = client::start_early(first, settings, &mut entropy, &line).await.unwrap();
        app.went(line.len());
        ways.carry(client, app, |_| {}, &mut entropy).await;
        return None;
    }
    let begun = Operator::new(identity(1)).begin().unwrap();
    let first = ways.link().await.unwrap();
    let client = client::start_early(first, settings, &mut entropy, begun.first()).await.unwrap();
    let (records, channel) = begun.bound(app, |_| Ok(()), |_, _| std::future::ready(None), |_| {});
    let layer = ways.carry(client, records, |_| {}, &mut entropy);
    tokio::pin!(channel, layer);
    tokio::select! {
        ended = &mut channel => Some(ended.map(drop)),
        _ = &mut layer => channel.await.map(drop).into(),
    }
}

/// The flights to the server's line and to its answer, then, on a new link
/// after a loss, to the echo of a byte that was sent while there was none.
async fn login(sealed: bool) -> [f64; 3] {
    let road = Slow::new(node(sealed, true));
    let ways = Ways::new(vec![road.clone() as Arc<dyn Road>], &[], Arc::new(NoEvents)).sealed();
    let (mut ssh, app) = duplex(PIPE);
    // An ssh writes its line as it starts.
    ssh.write_all(CLIENT).await.unwrap();
    let talk = async {
        let mut got = vec![0u8; SERVER.len()];
        ssh.read_exact(&mut got).await.unwrap();
        assert_eq!(got, SERVER);
        let line = road.flights();
        let mut got = vec![0u8; ANSWER.len()];
        ssh.read_exact(&mut got).await.unwrap();
        assert_eq!(got, ANSWER);
        let answer = road.flights();
        road.cut.lock().unwrap().send_replace(true);
        ssh.write_all(b"k").await.unwrap();
        ssh.read_exact(&mut got[..1]).await.unwrap();
        [line, answer, road.flights()]
    };
    tokio::select! {
        ended = session(&ways, sealed, app) => panic!("the session ended: {ended:?}"),
        flights = talk => flights,
    }
}

/// The flights that `login` counted are `want`, with less than a tenth of
/// one for the steps of the clock.
fn assert_flights(what: &str, got: [f64; 3], want: [u32; 3]) {
    for ((got, want), step) in got.iter().zip(want).zip(["the server's line", "its answer", "the echo of a resume"]) {
        let more = got - f64::from(want);
        assert!((0.0..0.4).contains(&more), "{what}, {step}: {got:.2} flights, not {want}");
    }
}

/// With no channel: the greeting, then the opening with the client's line,
/// and all that the server says to it comes with the node's answer.
#[tokio::test(start_paused = true)]
async fn a_login_with_no_channel_takes_these_round_trips() {
    let got = timeout(LIMIT, login(false)).await.unwrap();
    assert_flights("no channel", got, [3, 3, 5]);
}

/// With the channel above the layer, as over two ways: the greeting, the
/// opening with the first message, then the proof with the client's line.
#[tokio::test(start_paused = true)]
async fn a_sealed_login_takes_these_round_trips() {
    let got = timeout(LIMIT, login(true)).await.unwrap();
    assert_flights("sealed", got, [5, 5, 5]);
}

/// A refusal of the node comes through the layer whole, while the early data
/// of the operator is on its way; the target never opens.
#[tokio::test(start_paused = true)]
async fn a_refused_login_hears_the_refusal_and_opens_no_target() {
    let road = Slow::new(node(true, false));
    let ways = Ways::new(vec![road.clone() as Arc<dyn Road>], &[], Arc::new(NoEvents)).sealed();
    let (ssh, app) = duplex(PIPE);
    let (_r, mut w) = tokio::io::split(ssh);
    // A line at once, and more bytes at each moment around the refusal.
    let types = async {
        while w.write_all(CLIENT).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        std::future::pending::<()>().await
    };
    let ended = tokio::select! {
        ended = timeout(LIMIT, session(&ways, true, app)) => ended.unwrap(),
        () = types => unreachable!(),
    };
    let refused = matches!(&ended, Some(Err(pod_e2e::Error::Refused(pod_e2e::Refusal::NotAllowed))));
    assert!(refused, "{ended:?}");
}

/// The times of a login on the clock of the host, over a road of 60 ms there
/// and back: `cargo test -p pod-ways --release --test login -- --ignored
/// --nocapture`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a measurement"]
async fn the_times_of_a_login() {
    const RUNS: usize = 25;
    for (what, sealed) in [("no channel", false), ("sealed", true)] {
        let mut runs: [Vec<f64>; 2] = Default::default();
        for _ in 0..RUNS {
            let got = timeout(LIMIT, login(sealed)).await.unwrap();
            for (all, got) in runs.iter_mut().zip(got) {
                all.push(got * ONE_WAY.as_secs_f64() * 1000.0);
            }
        }
        let medians = runs.map(|mut all| {
            all.sort_by(f64::total_cmp);
            (all[RUNS / 2], all[0], all[RUNS - 1])
        });
        for ((median, least, most), step) in medians.iter().zip(["the server's line", "its answer"]) {
            println!("{what}, {step}: median {median:.1} ms, from {least:.1} to {most:.1} ms, {RUNS} runs");
        }
    }
}
