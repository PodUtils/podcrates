//! The place of a new session of the road while its target is dialed
//! (T-4640): the keeper counts it from the handshake to the end of the
//! session. Each target answers when the test says so.

use pod_session::client::{self, Outcome};
use pod_session::resume::{self, Next};
use pod_session::{Ask, End, Ended};
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use super::*;

const EACH: usize = 4 << 20;
const LIMIT: Duration = Duration::from_secs(60);

type Answer = oneshot::Sender<Result<TcpStream, String>>;

/// A road with room for `sessions`, the dials that wait for their answer, and
/// the lines that its owner hears.
struct Road {
    resumes: Arc<Resumes>,
    dialed: mpsc::UnboundedSender<Answer>,
    dials: mpsc::UnboundedReceiver<Answer>,
    said: Arc<Mutex<Vec<String>>>,
}

impl Road {
    fn of(sessions: usize) -> Road {
        let settings = Settings { replay_capacity: EACH, ..Settings::default() };
        let (dialed, dials) = mpsc::unbounded_channel();
        Road { resumes: Arc::new(Resumes::new(settings, sessions * EACH)), dialed, dials, said: Arc::default() }
    }

    /// Serves a link: its task, and the client's end.
    fn link(&self) -> (JoinHandle<()>, DuplexStream) {
        let (ours, theirs) = tokio::io::duplex(PIPE);
        let (resumes, dialed, said) = (self.resumes.clone(), self.dialed.clone(), self.said.clone());
        let serving = tokio::spawn(async move {
            let open = || async move {
                let (answer, answered) = oneshot::channel();
                let _ = dialed.send(answer);
                answered.await.unwrap_or_else(|_| Err("the test left".to_string()))
            };
            let say = |line: &str| said.lock().unwrap().push(line.to_string());
            serve_link(theirs, &resumes, open, &say, || said.lock().unwrap().push("resumed".into())).await;
        });
        (serving, ours)
    }

    /// The client of a new session on `link`, or why the road refused it.
    async fn client(link: DuplexStream) -> Result<client::Client<DuplexStream>, String> {
        let mut entropy = OsEntropy;
        let started = client::start(link, Ask::New, Settings::default(), &mut entropy);
        tokio::time::timeout(LIMIT, started).await.expect("the handshake in time").map_err(|e| e.to_string())
    }

    /// A new session that waits for its target: its task, its client and the
    /// answer of its target.
    async fn dialing(&mut self) -> (JoinHandle<()>, client::Client<DuplexStream>, Answer) {
        let (serving, link) = self.link();
        let client = Road::client(link).await.expect("room for the session");
        (serving, client, self.dial().await)
    }

    async fn dial(&mut self) -> Answer {
        tokio::time::timeout(LIMIT, self.dials.recv()).await.expect("a dial in time").unwrap()
    }

    /// The sessions' worth of the budget that the keeper counts, and those kept.
    fn holds(&self) -> (usize, usize) {
        (self.resumes.keeper.census(EACH).held / EACH, self.resumes.kept())
    }
}

/// The words with which the road ends the session of `client`.
async fn end(client: client::Client<DuplexStream>) -> String {
    let (_app, app_end) = tokio::io::duplex(PIPE);
    match tokio::time::timeout(LIMIT, client.run(app_end)).await.expect("the end in time") {
        Outcome::Layer(Ended { end: End::Closed(why), .. }) => why,
        other => panic!("{other:?}"),
    }
}

/// A target of the loopback, and its other end.
async fn target() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ours = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
    (ours, listener.accept().await.unwrap().0)
}

async fn passes(app: &mut DuplexStream, target: &mut TcpStream, word: &[u8; 4]) {
    app.write_all(word).await.unwrap();
    let mut got = [0u8; 4];
    tokio::time::timeout(LIMIT, target.read_exact(&mut got)).await.expect("the bytes in time").unwrap();
    assert_eq!(&got, word);
}

#[tokio::test]
async fn the_keeper_alone_counts_a_session_of_the_road_while_its_target_is_dialed() {
    let mut road = Road::of(2);
    let (_a, _first, _one) = road.dialing().await;
    let (_b, _second, _two) = road.dialing().await;
    assert_eq!(road.holds(), (2, 0));
    let (_c, link) = road.link();
    let why = Road::client(link).await.err().expect("no room for a third");
    let words = "this relay keeps 2 resumable sessions (8 MiB of replay buffers): 2 with a link";
    assert!(why.contains(words) && why.contains(CHANGES), "{why}");
    assert_eq!(road.holds(), (2, 0), "a refused session counts nothing");
    let said = road.said.lock().unwrap().clone();
    assert!(said.len() == 1 && said[0].starts_with(&format!("layer: {words}")), "the owner hears it: {said:?}");
}

#[tokio::test(start_paused = true)]
async fn a_session_of_the_road_with_no_target_gives_its_place_back() {
    let mut road = Road::of(1);
    let (_a, client, answer) = road.dialing().await;
    answer.send(Err("connection refused".to_string())).unwrap();
    assert_eq!(end(client).await, "the relay could not reach its target: connection refused");
    assert_eq!(road.holds(), (0, 0));
    let (_b, client, _silent) = road.dialing().await;
    assert_eq!(road.holds(), (1, 0));
    assert_eq!(end(client).await, "the target did not answer the relay within 10 s");
    assert_eq!(road.holds(), (0, 0));
    road.dialing().await;
}

#[tokio::test]
async fn a_link_of_the_road_whose_future_is_dropped_gives_its_place_back() {
    pod_testkit::need_loopback!();
    let mut road = Road::of(1);
    for carried in [false, true] {
        let (serving, client, answer) = road.dialing().await;
        let (mut app, app_end) = tokio::io::duplex(PIPE);
        tokio::spawn(client.run(app_end));
        let (ours, mut theirs) = target().await;
        if carried {
            answer.send(Ok(ours)).unwrap();
            passes(&mut app, &mut theirs, b"ping").await;
        }
        assert_eq!(road.holds(), (1, usize::from(carried)));
        serving.abort();
        assert!(serving.await.unwrap_err().is_cancelled());
        assert_eq!(road.holds(), (0, 0), "carried: {carried}");
    }
    road.dialing().await;
}

/// The first link falls while the target is dialed, and the next one while it
/// carries the session: each resume has the one place of its session.
#[tokio::test]
async fn a_session_of_the_road_has_one_place_across_its_resumes() {
    pod_testkit::need_loopback!();
    let mut road = Road::of(1);
    let (cuts_tx, mut cuts) = mpsc::unbounded_channel();
    // Each link goes through a task, which the test cuts.
    let through = move |mut link: DuplexStream| {
        let (near, mut far) = tokio::io::duplex(PIPE);
        let relay = tokio::spawn(async move {
            let _ = tokio::io::copy_bidirectional(&mut far, &mut link).await;
        });
        let _ = cuts_tx.send(relay.abort_handle());
        near
    };
    let (_serving, link) = road.link();
    let client = Road::client(through(link)).await.expect("room for the session");
    let answer = road.dial().await;
    let mut links: Vec<DuplexStream> = (0..2).map(|_| road.link().1).collect();
    let connect = move |_: &Ended| {
        let next = through(links.pop().expect("two resumes"));
        async move { Next::Link(next) }
    };
    let (mut app, app_end) = tokio::io::duplex(PIPE);
    tokio::spawn(async move { resume::run(client, app_end, connect, |_| {}, &mut OsEntropy).await });
    cuts.recv().await.unwrap().abort();
    let second = tokio::time::timeout(LIMIT, cuts.recv()).await.expect("a resume in time").unwrap();
    assert_eq!(road.holds(), (1, 0));
    let (ours, mut theirs) = target().await;
    answer.send(Ok(ours)).unwrap();
    passes(&mut app, &mut theirs, b"ping").await;
    assert_eq!(road.holds(), (1, 1));
    second.abort();
    tokio::time::timeout(LIMIT, cuts.recv()).await.expect("a second resume in time").unwrap();
    passes(&mut app, &mut theirs, b"pong").await;
    assert_eq!(road.holds(), (1, 1), "one place for the session and its resumes");
    let resumed = road.said.lock().unwrap().iter().filter(|line| *line == "resumed").count();
    assert_eq!(resumed, 2, "each resume was of the session that was kept");
}
