//! A stream that lives longer than the relay lets a session live, on tokio's
//! paused clock, with the default settings: a stand-in relay ends each link
//! 12 h after its start, as the relay ends a session with `1001 session time
//! cap`. The stream sends 64 KiB each hour for 26 h through an echo. The
//! client moves it at the link's age of 11 h, so no link meets the cap, and
//! no loss is said.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_session::client::{self, Outcome};
use pod_session::keep::Keeper;
use pod_session::resume::{self, MOVE_AGE, Next, Note};
use pod_session::{Ask, End, Ended, OsEntropy, Role, Settings, far};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

const HOUR: Duration = Duration::from_secs(3600);
/// The relay's cap of the age of a session.
const CAP: Duration = Duration::from_secs(12 * 3600);
/// The hours of the stream: more than two caps.
const HOURS: u8 = 26;
const PIPE: usize = 256 * 1024;

const _: () = assert!(MOVE_AGE.as_secs() < CAP.as_secs());

/// A new link to the far end of `keeper` through the stand-in relay, which
/// ends it at [`CAP`] and counts it in `capped`: the client's end.
fn link(keeper: &Arc<Keeper<DuplexStream>>, capped: &Arc<AtomicUsize>) -> DuplexStream {
    let (client, mut relay_client) = tokio::io::duplex(PIPE);
    let (mut relay_far, far_end) = tokio::io::duplex(PIPE);
    let (keeper, capped) = (keeper.clone(), capped.clone());
    tokio::spawn(async move {
        let carrying = tokio::io::copy_bidirectional(&mut relay_client, &mut relay_far);
        if tokio::time::timeout(CAP, carrying).await.is_err() {
            capped.fetch_add(1, Ordering::SeqCst);
        }
    });
    tokio::spawn(async move {
        let mut entropy = OsEntropy;
        let accepting = far::accept(far_end, Role::NODE, Settings::default(), &keeper.sessions, &mut entropy);
        let Ok(accepted) = accepting.await else { return };
        if accepted.established().resumed {
            let _ = keeper.run_resumed(accepted).await;
            return;
        }
        let (target, echo) = tokio::io::duplex(PIPE);
        tokio::spawn(async move {
            let (mut r, mut w) = tokio::io::split(echo);
            let _ = tokio::io::copy(&mut r, &mut w).await;
        });
        keeper.run_new(accepted, target).await;
    });
    client
}

#[tokio::test(start_paused = true)]
async fn a_stream_of_26_hours_moves_before_each_time_cap() {
    let keeper = Arc::new(Keeper::new(Duration::from_secs(600)));
    let capped = Arc::new(AtomicUsize::new(0));
    let first = link(&keeper, &capped);
    let client = client::start(first, Ask::New, Settings::default(), &mut OsEntropy).await.expect("the session");
    let notes: Arc<Mutex<Vec<Note>>> = Arc::default();
    let connect = {
        let (keeper, capped) = (keeper.clone(), capped.clone());
        move |_: &Ended| {
            let new = link(&keeper, &capped);
            async move { Next::Link(new) }
        }
    };
    let heard = notes.clone();
    let note = move |n: Note| heard.lock().unwrap().push(n);
    let (mut app, app_end) = tokio::io::duplex(PIPE);
    let session = tokio::spawn(async move { resume::run(client, app_end, connect, note, &mut OsEntropy).await });

    for hour in 0..HOURS {
        let sent = vec![hour; 64 * 1024];
        app.write_all(&sent).await.expect("the stream takes the bytes");
        let mut back = vec![0u8; sent.len()];
        app.read_exact(&mut back).await.expect("the stream gives the bytes back");
        assert!(back == sent, "the bytes of hour {hour} came back whole");
        tokio::time::sleep(HOUR).await;
    }
    app.shutdown().await.expect("the end of the stream");
    let outcome = session.await.expect("the session's task");
    assert!(matches!(&outcome, Outcome::Layer(e) if matches!(e.end, End::LocalEnd)), "{outcome:?}");

    let notes = notes.lock().unwrap().clone();
    let moves = notes.iter().filter(|n| matches!(n, Note::Moved { .. })).count();
    assert_eq!(moves, 2, "a move at 11 h and at 22 h: {notes:?}");
    assert_eq!(notes.len(), moves, "no loss and no failed move: {notes:?}");
    assert_eq!(capped.load(Ordering::SeqCst), 0, "no link met the relay's cap");
}
