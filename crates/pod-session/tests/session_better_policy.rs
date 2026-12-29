//! Which offers may replace the running link, on a paused clock.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_session::beside::{BETTER_EVERY, Offer, faster};
use pod_session::client;
use pod_session::keep::Keeper;
use pod_session::resume::{self, Next, Note};
use pod_session::{Ask, Ended, OsEntropy, Role, Settings, far};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::{Instant, timeout};

const MS: Duration = Duration::from_millis(1);
const LIMIT: Duration = Duration::from_secs(2);
const PIPE: usize = 65536;

struct Session {
    keeper: Arc<Keeper<DuplexStream>>,
    offers: mpsc::Sender<Offer<DuplexStream>>,
    notes: mpsc::UnboundedReceiver<Note>,
    app: DuplexStream,
    target: DuplexStream,
    /// What the client sent on the first link.
    first: Arc<Mutex<Vec<u8>>>,
}

impl Session {
    async fn new() -> Self {
        let settings = Settings::default();
        let keeper = Arc::new(Keeper::new(settings.resume_deadline));
        let server = keeper.clone();
        let (first, proxy) = tokio::io::duplex(PIPE);
        let (far_link, far_end) = tokio::io::duplex(PIPE);
        let sent = Arc::new(Mutex::new(Vec::new()));
        tokio::spawn(tap(proxy, far_end, sent.clone()));
        let (end, target) = tokio::io::duplex(PIPE);
        tokio::spawn(async move {
            let accepted = far::accept(far_link, Role::NODE, settings, &server.sessions, &mut OsEntropy).await.unwrap();
            server.run_new(accepted, end).await
        });
        let client = client::start(first, Ask::New, settings, &mut OsEntropy).await.unwrap();
        let (offers, rx) = mpsc::channel(4);
        let (tx, notes) = mpsc::unbounded_channel();
        let (end, app) = tokio::io::duplex(PIPE);
        tokio::spawn(async move {
            let connect = |_: &Ended| async { Next::Stop("the original road was lost".into()) };
            let roads = Some(resume::Roads::new(rx));
            resume::run_with_offers(client, end, connect, |n| tx.send(n).unwrap(), &mut OsEntropy, roads).await
        });
        Self { keeper, offers, notes, app, target, first: sent }
    }

    fn link(&self) -> (DuplexStream, JoinHandle<()>) {
        let (probe, far_link) = tokio::io::duplex(PIPE);
        let keeper = self.keeper.clone();
        let ended = tokio::spawn(async move {
            if let Ok(accepted) =
                far::accept(far_link, Role::NODE, Settings::default(), &keeper.sessions, &mut OsEntropy).await
            {
                assert!(accepted.established().resumed);
                keeper.run_resumed(accepted).await.unwrap();
            }
        });
        (probe, ended)
    }

    async fn probe(&self, road: u64, ms: u32) -> JoinHandle<()> {
        let (probe, ended) = self.link();
        self.offers.send(Offer::answered(road, probe, ms * MS, 100 * MS)).await.unwrap();
        ended
    }

    async fn discarded(&self, road: u64, ms: u32) {
        timeout(LIMIT, self.probe(road, ms).await).await.expect("probe closed without taking the session").unwrap();
    }

    async fn moved(&mut self, road: u64) {
        let _running = self.probe(road, 80).await;
        assert!(matches!(timeout(LIMIT, self.notes.recv()).await.unwrap(), Some(Note::Moved { .. })));
    }

    async fn exchange(&mut self, n: u8) {
        self.app.write_u8(n).await.unwrap();
        assert_eq!(timeout(LIMIT, self.target.read_u8()).await.unwrap().unwrap(), n);
        self.target.write_u8(n + 1).await.unwrap();
        assert_eq!(timeout(LIMIT, self.app.read_u8()).await.unwrap().unwrap(), n + 1);
    }
}

/// Carry both ways, and keep what goes up.
async fn tap(client: DuplexStream, far: DuplexStream, sent: Arc<Mutex<Vec<u8>>>) {
    let ((mut r, mut w), (mut down, mut up)) = (tokio::io::split(client), tokio::io::split(far));
    let upload = async {
        let mut buf = vec![0; PIPE];
        while let Ok(n) = r.read(&mut buf).await {
            sent.lock().unwrap().extend_from_slice(&buf[..n]);
            if n == 0 || up.write_all(&buf[..n]).await.is_err() {
                break;
            }
        }
    };
    let download = async {
        let _ = tokio::io::copy(&mut down, &mut w).await;
        let _ = w.shutdown().await;
    };
    tokio::join!(upload, download);
}

#[test]
fn a_faster_road_saves_a_fifth_and_twenty_milliseconds() {
    for (candidate, current, better) in
        [(80, 100, true), (81, 100, false), (4, 24, true), (5, 24, false), (1, 0, false)]
    {
        assert_eq!(faster(candidate * MS, current * MS), better, "{candidate} ms and {current} ms");
    }
}

#[tokio::test(start_paused = true)]
async fn two_answers_on_one_road_and_a_fresh_pair_after_the_cooldown() {
    let mut session = Session::new().await;
    session.discarded(2, 80).await;
    session.discarded(3, 80).await;
    session.offers.send(Offer::missed(3)).await.unwrap();
    session.discarded(3, 80).await;
    let (incomplete, mut peer) = tokio::io::duplex(PIPE);
    peer.write_u8(pod_session::record::kind::GREETING).await.unwrap();
    session.offers.send(Offer::answered(3, incomplete, 60 * MS, 100 * MS)).await.unwrap();
    session.exchange(9).await;
    drop(peer);
    session.discarded(3, 80).await;
    session.discarded(3, 81).await;
    session.discarded(3, 80).await;
    session.exchange(1).await;
    session.moved(3).await;
    let moved = Instant::now();
    session.exchange(3).await;
    // The old link says that it ends: a relay takes a leg that goes with no
    // word under the node's bytes for a fault of the node.
    let mut old = pod_session::Decoder::new();
    old.push(&session.first.lock().unwrap());
    let last = std::iter::from_fn(|| old.next().unwrap()).last();
    assert_eq!(last, Some(pod_session::Record::Retire));
    tokio::time::sleep_until(moved + BETTER_EVERY - MS).await;
    session.discarded(4, 60).await;
    session.discarded(4, 60).await;
    tokio::time::sleep_until(moved + BETTER_EVERY).await;
    session.discarded(4, 80).await;
    session.moved(4).await;
    assert_eq!(moved.elapsed(), Duration::from_secs(60));
    session.exchange(5).await;
}

/// Pass the greeting and the client's proof. Hold the peer's ACCEPT.
#[tokio::test(start_paused = true)]
async fn loss_of_accept_leaves_both_ends_on_the_original_road() {
    let mut session = Session::new().await;
    session.exchange(1).await;
    session.discarded(2, 70).await;
    let (far, ended) = session.link();
    let (probe, proxy) = tokio::io::duplex(PIPE);
    let (mut r, mut w) = tokio::io::split(proxy);
    let (mut down, mut up) = tokio::io::split(far);
    let (captured, accept) = oneshot::channel();
    let relay = tokio::spawn(async move {
        let upload = tokio::io::copy(&mut r, &mut up);
        let filter = async {
            let mut head = [0; 5];
            down.read_exact(&mut head).await.unwrap();
            let len = u32::from_be_bytes(head[1..].try_into().unwrap()) as usize;
            let mut body = vec![0; len];
            down.read_exact(&mut body).await.unwrap();
            w.write_all(&head).await.unwrap();
            w.write_all(&body).await.unwrap();
            assert_eq!(down.read_u8().await.unwrap(), pod_session::record::kind::ACCEPT);
            captured.send(()).unwrap();
            std::future::pending::<()>().await;
        };
        tokio::select! {
            result = upload => { result.unwrap(); },
            _ = filter => unreachable!(),
        }
    });
    let at = Instant::now();
    session.offers.send(Offer::answered(2, probe, 70 * MS, 100 * MS)).await.unwrap();
    timeout(LIMIT, accept).await.expect("the relay received ACCEPT").unwrap();
    let note = timeout(Duration::from_secs(6), session.notes.recv()).await.unwrap();
    assert!(matches!(note, Some(Note::MoveFailed { .. })), "{note:?}");
    assert_eq!(at.elapsed(), Duration::from_secs(5));
    relay.await.unwrap();
    ended.await.unwrap();
    session.exchange(3).await;
    session.discarded(2, 70).await;
    session.discarded(2, 70).await;
    tokio::time::sleep(BETTER_EVERY).await;
    session.discarded(2, 70).await;
    session.moved(2).await;
    session.exchange(5).await;
}

/// The ACCEPT comes late. The first link carries bytes both ways meanwhile,
/// and each side acknowledges more there than the proof says.
#[tokio::test(start_paused = true)]
async fn the_link_carries_and_acknowledges_while_the_new_one_proves_itself() {
    let mut session = Session::new().await;
    session.exchange(1).await;
    session.discarded(2, 70).await;
    let (far, _running) = session.link();
    let (probe, proxy) = tokio::io::duplex(PIPE);
    let ((mut r, mut w), (mut down, mut up)) = (tokio::io::split(proxy), tokio::io::split(far));
    let (captured, accept) = oneshot::channel();
    let (pass, passes) = oneshot::channel::<()>();
    tokio::spawn(async move { tokio::io::copy(&mut r, &mut up).await });
    tokio::spawn(async move {
        let mut head = [0; 5];
        down.read_exact(&mut head).await.unwrap();
        let mut body = vec![0; u32::from_be_bytes(head[1..].try_into().unwrap()) as usize];
        down.read_exact(&mut body).await.unwrap();
        w.write_all(&head).await.unwrap();
        w.write_all(&body).await.unwrap();
        let kind = down.read_u8().await.unwrap();
        assert_eq!(kind, pod_session::record::kind::ACCEPT);
        captured.send(()).unwrap();
        passes.await.unwrap();
        w.write_u8(kind).await.unwrap();
        tokio::io::copy(&mut down, &mut w).await
    });
    session.offers.send(Offer::answered(2, probe, 70 * MS, 100 * MS)).await.unwrap();
    timeout(LIMIT, accept).await.expect("the far end accepted").unwrap();
    for n in [3, 5, 7] {
        session.exchange(n).await;
        // Past the delay of an ACK, so that each side acknowledged the byte.
        tokio::time::sleep(300 * MS).await;
    }
    pass.send(()).unwrap();
    let note = timeout(LIMIT, session.notes.recv()).await.unwrap();
    assert!(matches!(note, Some(Note::Moved { resent: 0, .. })), "{note:?}");
    session.exchange(9).await;
}

/// A caller that races its own roads gets the time for each of them.
#[tokio::test(start_paused = true)]
async fn an_attempt_of_the_callers_own_roads_has_no_bound_of_the_driver() {
    let settings = Settings::default();
    let keeper = Arc::new(Keeper::new(settings.resume_deadline));
    let (first, proxy) = tokio::io::duplex(PIPE);
    let (far_link, far_end) = tokio::io::duplex(PIPE);
    let road = tokio::spawn(tap(proxy, far_end, Arc::default()));
    let (end, _target) = tokio::io::duplex(PIPE);
    let server = keeper.clone();
    tokio::spawn(async move {
        let accepted = far::accept(far_link, Role::NODE, settings, &server.sessions, &mut OsEntropy).await.unwrap();
        server.run_new(accepted, end).await
    });
    let client = client::start(first, Ask::New, settings, &mut OsEntropy).await.unwrap();
    let (_offers, rx) = mpsc::channel(1);
    let (tx, mut notes) = mpsc::unbounded_channel();
    let (end, _app) = tokio::io::duplex(PIPE);
    let connect = move |_: &Ended| {
        let keeper = keeper.clone();
        async move {
            tokio::time::sleep(Duration::from_secs(9)).await;
            let (link, far_link) = tokio::io::duplex(PIPE);
            tokio::spawn(async move {
                let accepted = far::accept(far_link, Role::NODE, settings, &keeper.sessions, &mut OsEntropy).await;
                keeper.run_resumed(accepted.unwrap()).await
            });
            Next::Link(link)
        }
    };
    tokio::spawn(async move {
        let roads = Some(resume::Roads::new(rx));
        resume::run_with_offers(client, end, connect, |n| tx.send(n).unwrap(), &mut OsEntropy, roads).await
    });
    road.abort();
    assert!(matches!(notes.recv().await, Some(Note::Lost { .. })));
    let note = notes.recv().await;
    assert!(matches!(note, Some(Note::Resumed { after, .. }) if after.as_secs() == 9), "{note:?}");
}
