//! The place of a new session in the budget while its target is dialed
//! (T-4640, `PodUtils/podnet@T-1020`): sessions that dial at one moment do not
//! pass the budget together, and a place whose session does not come goes
//! back. Each target answers when the test says so.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use pod_session::client::{self, Outcome};
use pod_session::handover::{Handed, Kept, LayerState, Moved};
use pod_session::keep::{Admitted, Keeper, admitted_at_once};
use pod_session::link::Link;
use pod_session::pump::CarryParts;
use pod_session::resume::{self, Next};
use pod_session::{Ask, End, OsEntropy, Role, Secret, SessionId, Settings, far};

const PIPE: usize = 64 * 1024;
const EACH: usize = 4 << 20;
const LIMIT: Duration = Duration::from_secs(60);

/// The answer of a target, which the test gives.
type Answer = oneshot::Sender<Result<DuplexStream, String>>;

/// What the test sees of an opening.
enum Seen {
    /// Its target is dialed, and waits for the answer.
    Dial(Answer),
    /// Its client ended, with these words.
    Ended(String),
    /// Its client came again on a new link.
    Again,
}

/// A far end with a budget of whole sessions, and what its openings do.
struct Far {
    keeper: Arc<Keeper<DuplexStream>>,
    budget: usize,
    to: mpsc::UnboundedSender<(usize, Seen)>,
    seen: mpsc::UnboundedReceiver<(usize, Seen)>,
}

fn settings() -> Settings {
    Settings { replay_capacity: EACH, resume_deadline: LIMIT, ..Settings::default() }
}

/// One link of opening `n` at the far end.
async fn serve(
    link: DuplexStream,
    n: usize,
    keeper: Arc<Keeper<DuplexStream>>,
    budget: usize,
    to: mpsc::UnboundedSender<(usize, Seen)>,
    admitted: Admitted,
) {
    let open = || async move {
        let (answer, answered) = oneshot::channel();
        let _ = to.send((n, Seen::Dial(answer)));
        answered.await.unwrap_or_else(|_| Err("the test left".to_string()))
    };
    far::serve_admitted(link, Role::NODE, settings(), &keeper, budget, open, admitted).await;
}

/// The words of a client's end.
fn words(outcome: Outcome) -> String {
    match outcome {
        Outcome::Layer(ended) => match ended.end {
            End::Closed(reason) => reason,
            other => format!("{other:?}"),
        },
        other => format!("{other:?}"),
    }
}

impl Far {
    /// A far end whose budget has room for `sessions`.
    fn of(sessions: usize) -> Far {
        let (to, seen) = mpsc::unbounded_channel();
        Far { keeper: Arc::new(Keeper::new(LIMIT)), budget: sessions * EACH, to, seen }
    }

    fn serve(&self, link: DuplexStream, n: usize, admitted: Admitted) -> JoinHandle<()> {
        tokio::spawn(serve(link, n, self.keeper.clone(), self.budget, self.to.clone(), admitted))
    }

    /// Opening `n`, on one link: the far end's task and the client's app.
    fn open_as(&self, n: usize, admitted: Admitted) -> (JoinHandle<()>, DuplexStream) {
        let (ours, theirs) = tokio::io::duplex(PIPE);
        let (app, app_end) = tokio::io::duplex(PIPE);
        let to = self.to.clone();
        tokio::spawn(async move {
            let client = client::start(ours, Ask::New, settings(), &mut OsEntropy).await.unwrap();
            let _ = to.send((n, Seen::Ended(words(client.run(app_end).await))));
        });
        (self.serve(theirs, n, admitted), app)
    }

    fn open(&self, n: usize) -> (JoinHandle<()>, DuplexStream) {
        self.open_as(n, admitted_at_once())
    }

    async fn next(&mut self) -> (usize, Seen) {
        tokio::time::timeout(LIMIT, self.seen.recv()).await.expect("an opening moves within the limit").unwrap()
    }

    /// The next thing that opening `n` does.
    async fn next_of(&mut self, n: usize) -> Seen {
        loop {
            let (of, seen) = self.next().await;
            if of == n {
                return seen;
            }
        }
    }

    /// Opening `n` got a place: its target is dialed.
    async fn dial(&mut self, n: usize) -> Answer {
        match self.next_of(n).await {
            Seen::Dial(answer) => answer,
            Seen::Ended(why) => panic!("opening {n} ended: {why}"),
            Seen::Again => panic!("opening {n} came again"),
        }
    }

    /// Opening `n` ended, with these words.
    async fn end(&mut self, n: usize) -> String {
        match self.next_of(n).await {
            Seen::Ended(why) => why,
            _ => panic!("opening {n} did not end"),
        }
    }

    /// The sessions' worth of the budget that is held, and the sessions kept.
    fn holds(&self) -> (usize, usize) {
        (self.keeper.census(EACH).held / EACH, self.keeper.kept())
    }
}

/// The target answers: bytes pass from `app` to it.
async fn reach(answer: Answer, app: &mut DuplexStream) -> DuplexStream {
    let (target, mut theirs) = tokio::io::duplex(PIPE);
    answer.send(Ok(target)).expect("the far end waits for its target");
    app.write_all(b"ping").await.unwrap();
    let mut got = [0u8; 4];
    tokio::time::timeout(LIMIT, theirs.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(&got, b"ping");
    theirs
}

#[tokio::test]
async fn sessions_that_dial_at_one_moment_do_not_pass_the_budget() {
    let mut far = Far::of(2);
    let mut apps: Vec<_> = (0..5).map(|n| far.open(n).1).collect();
    let (mut dials, mut refused) = (Vec::new(), Vec::new());
    for _ in 0..5 {
        match far.next().await {
            (n, Seen::Dial(answer)) => dials.push((n, answer)),
            (_, Seen::Ended(why)) => refused.push(why),
            (n, Seen::Again) => panic!("opening {n} came again"),
        }
    }
    assert_eq!((dials.len(), refused.len()), (2, 3), "a budget of 2 sessions, and no target answered: {refused:?}");
    for why in &refused {
        let head = "this node keeps 2 resumable sessions (8 MiB of replay buffers): 2 with a link, none waiting";
        assert!(why.starts_with(head), "{why}");
    }
    assert_eq!(far.holds(), (2, 0), "a place counts in the census, and is no session kept");
    let mut targets = Vec::new();
    for (n, answer) in dials {
        targets.push(reach(answer, &mut apps[n]).await);
    }
    assert_eq!(far.holds(), (2, 2), "each session counts one time");
}

#[tokio::test]
async fn a_dial_that_fails_gives_its_place_back() {
    let mut far = Far::of(1);
    let _first = far.open(0);
    let answer = far.dial(0).await;
    let _second = far.open(1);
    assert!(far.end(1).await.starts_with("this node keeps 1 resumable session "));
    answer.send(Err("connection refused".to_string())).unwrap();
    assert_eq!(far.end(0).await, "the node could not reach its target: connection refused");
    assert_eq!(far.holds(), (0, 0));
    let _third = far.open(2);
    far.dial(2).await;
}

#[tokio::test(start_paused = true)]
async fn a_dial_with_no_answer_gives_its_place_back_at_its_limit() {
    let mut far = Far::of(1);
    let _first = far.open(0);
    let _silent = far.dial(0).await;
    assert_eq!(far.holds(), (1, 0));
    assert_eq!(far.end(0).await, "the node's target did not answer within 10 s");
    assert_eq!(far.holds(), (0, 0));
    let _second = far.open(1);
    far.dial(1).await;
}

/// The caller drops the future of a link, in the dial and while the link
/// carries its session: the place goes back, and the session is forgotten.
#[tokio::test]
async fn a_link_whose_future_is_dropped_gives_its_place_back() {
    let mut far = Far::of(1);
    for (n, carried) in [(0, false), (1, true)] {
        let (link, mut app) = far.open(n);
        let answer = far.dial(n).await;
        let _target = if carried { Some(reach(answer, &mut app).await) } else { None };
        assert_eq!(far.holds(), (1, usize::from(carried)));
        link.abort();
        assert!(link.await.unwrap_err().is_cancelled());
        assert_eq!(far.holds(), (0, 0), "carried: {carried}");
        assert!(far.keeper.sessions.lock().unwrap().is_empty(), "no client can resume it");
    }
    let _next = far.open(2);
    far.dial(2).await;
}

/// The first link falls while the target is dialed: the resume waits for the
/// session and takes its place, with no second one.
#[tokio::test(start_paused = true)]
async fn a_resume_of_a_session_whose_target_is_dialed_needs_no_place_of_its_own() {
    let mut far = Far::of(1);
    let (ours, theirs) = tokio::io::duplex(PIPE);
    let _link = far.serve(theirs, 0, admitted_at_once());
    // The link goes through a task, which the test cuts.
    let (near, mut relay_near) = tokio::io::duplex(PIPE);
    let relay = tokio::spawn(async move {
        let mut ours = ours;
        let _ = tokio::io::copy_bidirectional(&mut relay_near, &mut ours).await;
    });
    let client = client::start(near, Ask::New, settings(), &mut OsEntropy).await.unwrap();
    let (keeper, budget, to) = (far.keeper.clone(), far.budget, far.to.clone());
    let connect = move |_: &pod_session::Ended| {
        let (ours, theirs) = tokio::io::duplex(PIPE);
        tokio::spawn(serve(theirs, 0, keeper.clone(), budget, to.clone(), admitted_at_once()));
        let _ = to.send((0, Seen::Again));
        async move { Next::Link(ours) }
    };
    let (mut app, app_end) = tokio::io::duplex(PIPE);
    tokio::spawn(async move { resume::run(client, app_end, connect, |_| {}, &mut OsEntropy).await });
    let answer = far.dial(0).await;
    relay.abort();
    assert!(matches!(far.next_of(0).await, Seen::Again));
    // The paused clock moves when each task waits: the resume looked.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(far.holds(), (1, 0), "one place for the session and its resume");
    let _other = far.open(1);
    assert!(far.end(1).await.starts_with("this node keeps 1 resumable session "));
    let _target = reach(answer, &mut app).await;
    assert_eq!(far.holds(), (1, 1));
}

/// A session whose client was not let in takes nothing while its target is
/// dialed; once it is let in, it counts one time, before the target answers
/// and after.
#[tokio::test]
async fn a_client_let_in_while_its_target_is_dialed_counts_one_time() {
    let mut far = Far::of(1);
    let visitors: [Admitted; 2] = [Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false))];
    let (_first, mut app) = far.open_as(0, visitors[0].clone());
    let answer = far.dial(0).await;
    let _second = far.open_as(1, visitors[1].clone());
    let _waits = far.dial(1).await;
    assert_eq!(far.holds(), (0, 0), "no visitor holds a place");
    assert!(far.keeper.admit(&visitors[0], EACH, far.budget));
    assert_eq!(far.holds(), (1, 0));
    assert!(!far.keeper.admit(&visitors[1], EACH, far.budget), "the budget is full");
    assert!(!visitors[1].load(Ordering::SeqCst));
    let _target = reach(answer, &mut app).await;
    assert_eq!(far.holds(), (1, 1));
    let _third = far.open(2);
    assert!(far.end(2).await.starts_with("this node keeps 1 resumable session "));
}

/// A session that the binary before handed over.
fn handed() -> Handed {
    let carry = CarryParts { undelivered: Vec::new(), app_ended: false, app_shut: false };
    let kept = Kept::Carried { link: Link::new(0, 0).with_replay(EACH).parts(), carry };
    let state = LayerState { id: SessionId([7; 16]), secret: Secret::from_bytes([7; 32]), left: LIMIT, kept };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let socket = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    Handed { state, target: Ok(Moved { socket, channel: None }) }
}

/// A handover has nothing to move of a session whose target is dialed, and
/// leaves its place; a session taken over holds its place beside it.
#[tokio::test]
async fn a_handover_leaves_the_place_of_a_dial_and_a_session_taken_over_has_its_own() {
    pod_testkit::need_loopback!();
    let mut far = Far::of(2);
    let _first = far.open(0);
    let answer = far.dial(0).await;
    let moved = far.keeper.hand_over_with(|_, _| Box::pin(async { Err("never asked".to_string()) })).await;
    assert!(moved.is_empty());
    assert_eq!(far.holds(), (1, 0), "the dial goes on, and holds its place");
    let said = far.keeper.take_over(vec![handed()], |_, _| Ok(tokio::io::duplex(64).0));
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(far.holds(), (2, 1));
    let _second = far.open(1);
    let why = far.end(1).await;
    assert!(why.contains("1 with a link, 1 waiting for its client"), "{why}");
    answer.send(Err("connection refused".to_string())).unwrap();
    far.end(0).await;
    assert_eq!(far.holds(), (1, 1));
    let _third = far.open(2);
    far.dial(2).await;
}
