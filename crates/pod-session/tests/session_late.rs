//! What a resume finds after the far end heard, or said, something that the client
//! does not know: a resume that was late on its way, and a `CLOSE` that was lost.

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use pod_session::client::{self, Outcome};
use pod_session::keep::Keeper;
use pod_session::resume::{self, Next};
use pod_session::{Ask, End, OsEntropy, Role, Secret, SessionId, Settings, far};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream, ReadBuf};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

const PIPE: usize = 64 * 1024;
const LIMIT: Duration = Duration::from_secs(30);

/// What a road does with the bytes of the far end.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Road {
    Open,
    /// It loses them, and says nothing.
    Deaf,
    Cut,
}

/// A target whose read fails once it was told so.
struct Target(DuplexStream, watch::Receiver<bool>, Pin<Box<dyn Future<Output = ()> + Send>>);

impl Target {
    fn new(app: DuplexStream, mut reset: watch::Receiver<bool>) -> Target {
        let told = reset.clone();
        let wait = Box::pin(async move { drop(reset.wait_for(|reset| *reset).await.map(|_| ())) });
        Target(app, told, wait)
    }
}

impl AsyncRead for Target {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        if *self.1.borrow() || self.2.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Err(std::io::ErrorKind::ConnectionReset.into()));
        }
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl AsyncWrite for Target {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

/// A far end, and the road of each link to it.
#[derive(Clone)]
struct Far {
    keeper: Arc<Keeper<Target>>,
    roads: Arc<Mutex<Vec<watch::Sender<Road>>>>,
    settings: Settings,
}

/// A far end with one kept session, and the client's application.
struct Session {
    far: Far,
    reset: watch::Sender<bool>,
    target: DuplexStream,
    app: DuplexStream,
    known: (SessionId, [u8; 32]),
    client: JoinHandle<Outcome>,
}

fn settings() -> Settings {
    Settings { half_close: true, ..Settings::default() }
}

/// A new link to the far end over a road of its own.
fn link(far_end: &Far, target: Option<Target>) -> DuplexStream {
    let (state, road) = watch::channel(Road::Open);
    far_end.roads.lock().unwrap().push(state);
    let (near, road_near) = tokio::io::duplex(PIPE);
    let (road_far, far) = tokio::io::duplex(PIPE);
    tokio::spawn(async move {
        let ((mut near_read, mut near_write), (mut far_read, mut far_write)) =
            (tokio::io::split(road_near), tokio::io::split(road_far));
        let (mut cut, deaf) = (road.clone(), road);
        let down = async {
            let mut part = [0; 4096];
            while let Ok(n @ 1..) = far_read.read(&mut part).await {
                if *deaf.borrow() == Road::Open && near_write.write_all(&part[..n]).await.is_err() {
                    return;
                }
            }
            std::future::pending::<()>().await;
        };
        tokio::select! {
            _ = tokio::io::copy(&mut near_read, &mut far_write) => {}
            () = down => {}
            _ = cut.wait_for(|road| *road == Road::Cut) => {}
        }
    });
    let Far { keeper, settings, .. } = far_end.clone();
    tokio::spawn(async move {
        let accepted = far::accept(far, Role::NODE, settings, &keeper.sessions, &mut OsEntropy).await.unwrap();
        match target {
            Some(target) => drop(keeper.run_new(accepted, target).await),
            None => drop(keeper.run_resumed(accepted).await),
        }
    });
    near
}

async fn session(settings: Settings) -> Session {
    let far = Far { keeper: Arc::new(Keeper::new(Duration::from_secs(600))), roads: Arc::default(), settings };
    let (reset, resets) = watch::channel(false);
    let (target, host) = tokio::io::duplex(PIPE);
    let first = link(&far, Some(Target::new(host, resets)));
    let client = client::start(first, Ask::New, settings, &mut OsEntropy).await.unwrap();
    let established = client.established().unwrap();
    let known = (established.id, *established.secret.bytes());
    let (app, app_end) = tokio::io::duplex(PIPE);
    let again = far.clone();
    let connect = move |_: &pod_session::Ended| {
        let new = link(&again, None);
        async move { Next::Link(new) }
    };
    let client = tokio::spawn(async move { resume::run(client, app_end, connect, |_| {}, &mut OsEntropy).await });
    Session { far, reset, target, app, known, client }
}

impl Session {
    /// What the road of the newest link does from now on.
    fn road(&self, road: Road) {
        self.far.roads.lock().unwrap().last().unwrap().send_replace(road);
    }

    async fn says(&mut self, word: &[u8; 4]) {
        self.target.write_all(word).await.unwrap();
        let mut got = [0; 4];
        timeout(LIMIT, self.app.read_exact(&mut got)).await.expect("in time").unwrap();
        assert_eq!(&got, word);
    }

    async fn end(self) -> End {
        match timeout(LIMIT, self.client).await.expect("the end of the session").unwrap() {
            Outcome::Layer(ended) => ended.end,
            other => panic!("not a layer: {other:?}"),
        }
    }
}

/// An offset that the far end never sent: the word of a client that leaves. It stops
/// the link and ends the session.
#[tokio::test]
async fn an_offset_that_nobody_sent_ends_the_session() {
    let mut session = session(settings()).await;
    session.says(b"word").await;
    let (id, secret) = session.known;
    let leaves = Ask::Resume { id, secret: Secret::from_bytes(secret), received: u64::MAX };
    let leaves = client::start(link(&session.far, None), leaves, settings(), &mut OsEntropy).await.unwrap();
    let (_app, app_end) = tokio::io::duplex(PIPE);
    timeout(LIMIT, leaves.run(app_end)).await.expect("an answer");
    assert_eq!(session.far.keeper.kept(), 0);
}

/// A resume that its client gave up, and that a slow line brings after the session
/// went on: its offset is of then. It takes nothing, and the link that carries the
/// session goes on.
#[tokio::test]
async fn a_resume_that_comes_late_takes_nothing() {
    let mut session = session(settings()).await;
    session.says(b"word").await;
    // The acknowledgement goes after 200 ms.
    sleep(Duration::from_millis(600)).await;
    let (id, secret) = session.known;
    let late = Ask::Resume { id, secret: Secret::from_bytes(secret), received: 0 };
    let late = client::start(link(&session.far, None), late, settings(), &mut OsEntropy).await.unwrap();
    let (_app, app_end) = tokio::io::duplex(PIPE);
    let Outcome::Layer(refused) = timeout(LIMIT, late.run(app_end)).await.expect("an answer") else { panic!() };
    assert!(matches!(refused.end, End::Broken(_)), "{:?}", refused.end);
    session.says(b"more").await;
    assert_eq!(session.far.keeper.kept(), 1);
    session.app.write_all(b"up").await.unwrap();
    let mut got = [0; 2];
    timeout(LIMIT, session.target.read_exact(&mut got)).await.expect("in time").unwrap();
}

/// The client ended its side last, and the answer to its `CLOSE` was lost: each byte
/// arrived, and the resume says so.
#[tokio::test]
async fn a_lost_answer_to_a_close_is_still_a_good_end() {
    let mut session = session(settings()).await;
    session.says(b"word").await;
    session.target.shutdown().await.unwrap();
    assert_eq!(session.app.read(&mut [0; 4]).await.unwrap(), 0, "the end of the target");
    session.road(Road::Deaf);
    session.app.write_all(b"last").await.unwrap();
    session.app.shutdown().await.unwrap();
    let mut got = Vec::new();
    timeout(LIMIT, session.target.read_to_end(&mut got)).await.expect("in time").unwrap();
    assert_eq!(got, b"last");
    sleep(Duration::from_millis(100)).await;
    session.road(Road::Cut);
    let end = session.end().await;
    let good = matches!(&end, End::LocalEnd) || matches!(&end, End::Closed(why) if why.is_empty());
    assert!(good, "{end:?}");
}

/// The target was reset while the far end's words were lost: the resume says it, and
/// it is no good end.
#[tokio::test]
async fn a_lost_close_still_says_that_the_target_failed() {
    let mut session = session(settings()).await;
    session.says(b"word").await;
    sleep(Duration::from_millis(600)).await;
    session.road(Road::Deaf);
    session.reset.send_replace(true);
    sleep(Duration::from_millis(200)).await;
    session.road(Road::Cut);
    let end = session.end().await;
    assert_eq!(end.far_failure(), Some("target read failed: connection reset"), "{end:?}");
}

/// A write to the target failed: the same.
#[tokio::test]
async fn a_lost_close_still_says_that_a_write_failed() {
    let mut session = session(settings()).await;
    session.says(b"word").await;
    session.road(Road::Deaf);
    drop(std::mem::replace(&mut session.target, tokio::io::duplex(1).0));
    session.app.write_all(b"more").await.unwrap();
    sleep(Duration::from_millis(200)).await;
    session.road(Road::Cut);
    let end = session.end().await;
    assert!(end.far_failure().is_some(), "{end:?}");
}

/// A target that takes nothing, and one resume after the other: the far end holds the
/// window of its client, and not one more for each resume. No byte is lost.
#[tokio::test]
async fn the_bytes_held_do_not_grow_with_each_resume() {
    const WINDOW: usize = 256 * 1024;
    let session = session(Settings { replay_capacity: WINDOW, ..settings() }).await;
    let (taken, far, mut app) = (Arc::new(Mutex::new(0)), session.far.clone(), session.app);
    let count = taken.clone();
    let writer = tokio::spawn(async move {
        for at in 0u32..1 << 20 {
            app.write_all(&at.to_be_bytes().repeat(256)).await.unwrap();
            *count.lock().unwrap() += 1024;
        }
    });
    let steady = async || loop {
        let before = *taken.lock().unwrap();
        sleep(Duration::from_millis(400)).await;
        if before == *taken.lock().unwrap() {
            return before;
        }
    };
    for resumes in 1..=6 {
        timeout(LIMIT, steady()).await.expect("the writer waits");
        far.roads.lock().unwrap().last().unwrap().send_replace(Road::Cut);
        let resumed = async {
            while far.roads.lock().unwrap().len() <= resumes {
                sleep(Duration::from_millis(5)).await;
            }
        };
        timeout(LIMIT, resumed).await.expect("a new link");
    }
    let held = timeout(LIMIT, steady()).await.expect("the writer waits");
    assert!(held <= WINDOW + 4 * PIPE, "{held} bytes are held for a window of {WINDOW}");
    writer.abort();
    let mut target = session.target;
    for at in 0..(held / 1024 - 1) as u32 {
        let mut got = [0; 1024];
        timeout(LIMIT, target.read_exact(&mut got)).await.expect("in time").unwrap();
        assert_eq!(got[..], at.to_be_bytes().repeat(256)[..], "part {at}");
    }
}

/// The `ACCEPT` of a new session was lost: its client has no secret to come back with.
/// The session does not wait for the whole deadline, and one with a client does.
#[tokio::test]
async fn a_session_that_its_client_never_got_waits_a_short_time() {
    use pod_session::{ClientHandshake, Record};
    let first = Record::Data { offset: 0, bytes: b"first".to_vec() }.to_bytes().unwrap();
    let ping = Record::Ping { value: 2 }.to_bytes().unwrap();
    // What goes with the OPEN, what goes after the ACCEPT, and whether it waits on.
    for (with, after, kept) in [(&first, None, 0), (&first, Some(&ping), 1), (&Vec::new(), Some(&first), 1)] {
        let keeper = Arc::new(Keeper::new(Duration::from_secs(600)));
        let far = Far { keeper, roads: Arc::default(), settings: settings() };
        let ((_target, host), (_reset, resets)) = (tokio::io::duplex(PIPE), watch::channel(false));
        let mut link = link(&far, Some(Target::new(host, resets)));
        let features = ["replay.v1", pod_session::HEARTBEAT];
        let (_, open) = ClientHandshake::start(Ask::New, &features, &mut OsEntropy).unwrap();
        link.write_all(&[open.to_bytes().unwrap(), with.clone()].concat()).await.unwrap();
        if let Some(after) = after {
            sleep(Duration::from_millis(200)).await;
            link.write_all(after).await.unwrap();
        }
        sleep(Duration::from_millis(200)).await;
        assert_eq!(far.keeper.kept(), 1);
        drop(link);
        sleep(Duration::from_millis(200)).await;
        far.keeper.expire_at(tokio::time::Instant::now() + Duration::from_secs(121)).await;
        assert_eq!(far.keeper.kept(), kept, "{after:?}");
    }
}
