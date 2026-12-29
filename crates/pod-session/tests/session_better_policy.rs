//! Which offers may replace the running link, on a paused clock.

use std::sync::Arc;
use std::time::Duration;

use pod_session::beside::{BETTER_EVERY, Offer};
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
}

impl Session {
    async fn new() -> Self {
        let settings = Settings::default();
        let keeper = Arc::new(Keeper::new(settings.resume_deadline));
        let server = keeper.clone();
        let (first, far_link) = tokio::io::duplex(PIPE);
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
            resume::run_with_offers(client, end, connect, |n| tx.send(n).unwrap(), &mut OsEntropy, Some(rx)).await
        });
        Self { keeper, offers, notes, app, target }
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
