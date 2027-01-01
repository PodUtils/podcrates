//! The pass of a listener between two ends in one process.

use std::os::unix::net::UnixListener;
use std::time::Instant;

use serde_json::json;

use super::*;

/// The new end of a pass: the descriptor that comes to `here`.
fn taken(here: &UnixListener) -> (TcpListener, UnixStream) {
    let (old, _) = here.accept().unwrap();
    (TcpListener::from(pod_hold::netns::recv_fd(old.as_raw_fd()).unwrap()), old)
}

/// One new server at a time has the listener. The old server has it again
/// when the new one ends before it serves, and gives it to nobody once it
/// stops.
#[tokio::test]
async fn a_listener_on_trial_comes_back_when_the_new_server_ends() {
    pod_testkit::need_loopback!();
    let limit = pod_testkit::host::scaled(Duration::from_secs(20));
    let dir = Leaf(pod_testkit::host::socket_dir("portal-replace"));
    std::fs::create_dir_all(&dir.0).unwrap();
    let leaf = Leaf(dir.0.join("p"));
    let here = files::bind_staged(&leaf.0, 0o600).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    let (ancestor, _peer) = UnixStream::pair().unwrap();
    let handing = Handing::new(listener, [7; 32], Old(vec![ancestor]));
    let ask = json!({ "listen": at, "to": leaf.0 });

    let other = json!({ "listen": "127.0.0.1:1", "to": leaf.0 });
    assert_eq!(handing.answer(&other).unwrap_err().code, Code::Refused);
    assert_eq!(handing.answer(&json!({})).unwrap_err().code, Code::BadParams);

    assert_eq!(handing.answer(&ask).unwrap(), json!({ "handed": true, "streams": 0 }));
    let (first, trial) = taken(&here);
    assert_eq!(first.local_addr().unwrap(), at);
    assert_eq!(handing.answer(&ask).unwrap(), json!({ "handed": false, "streams": 0 }), "one new server at a time");
    drop((first, trial));

    let trial = tokio::time::timeout(limit, handing.gone()).await.unwrap();
    let (listener, old) = trial.died().await.expect("the new server died before its ready byte");
    assert_eq!(old.0.len(), 1, "an abandoned pass keeps the predecessor");
    let handing = Handing::new(listener, [7; 32], old);
    assert_eq!(handing.answer(&ask).unwrap()["handed"], true);
    let (_second, new) = taken(&here);
    let mut new = Old(vec![new]);
    new.serves(&[7; 32]).unwrap();
    let trial = tokio::time::timeout(limit, handing.gone()).await.expect("the old server stops its accepts");
    new.release();
    assert!(trial.died().await.is_none(), "the new server lives");
    handing.close();
    assert_eq!(handing.answer(&ask).unwrap(), json!({ "handed": false, "streams": 0 }));
    drop(leaf);
    let _ = std::fs::remove_dir(&dir.0);
}

/// A server that stops while a new one takes its listener keeps none: the port is
/// free when the new server ends, also while the old one still has connections.
#[tokio::test]
async fn a_server_that_stopped_keeps_no_listener_for_a_late_new_one() {
    pod_testkit::need_loopback!();
    let limit = pod_testkit::host::scaled(Duration::from_secs(20));
    let dir = Leaf(pod_testkit::host::socket_dir("portal-replace-late"));
    std::fs::create_dir_all(&dir.0).unwrap();
    let leaf = Leaf(dir.0.join("p"));
    let here = files::bind_staged(&leaf.0, 0o600).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    let handing = Handing::new(listener, [7; 32], Old::default());
    assert_eq!(handing.answer(&json!({ "listen": at, "to": leaf.0 })).unwrap()["handed"], true);
    let (listens, new) = taken(&here);
    handing.close();
    Old(vec![new]).serves(&[7; 32]).unwrap();
    drop(listens);
    let deadline = Instant::now() + limit;
    while let Err(e) = TcpListener::bind(at) {
        assert!(Instant::now() < deadline, "the old server holds the port: {e}");
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(leaf);
    let _ = std::fs::remove_dir(&dir.0);
}

/// The end of the stream with no word is the death of a new server that holds
/// it: the old one has its listener again. It has it not for a new server that
/// let other requests in, or that says nothing of that, as an older version.
#[tokio::test]
async fn only_the_death_of_a_new_server_gives_the_listener_back() {
    pod_testkit::need_loopback!();
    let said = |word: u8, entry: &[u8]| [&[word], entry].concat();
    for (words, back) in [
        (said(HOLDS, &[7; 32]), true),
        (said(HOLDS, &[8; 32]), false),
        (said(HOLDS, &[7; 31]), false),
        (said(HOLDS, &[]), false),
        (said(2, &[]), false),
        (said(1, &[]), false),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let (old, mut new) = UnixStream::pair().unwrap();
        new.write_all(&words).unwrap();
        drop(new);
        let Some(Ready::Serving(new)) = serves(old, &[7; 32]) else { panic!("no ready byte") };
        let trial = Trial { listener, new, entry: [7; 32], old: Old::default() };
        let again = trial.died().await.map(|(listener, _)| listener.local_addr().unwrap());
        assert_eq!(again, back.then_some(at), "{words:?}");
    }
}

/// A server that stands by goes on so while the next new ones serve, and ends
/// at the word of one that lets other requests in.
#[tokio::test(start_paused = true)]
async fn each_new_server_starts_the_time_of_a_server_that_stands_by_again() {
    pod_testkit::need_loopback!();
    let said = |entry: u8| [&[HOLDS], &[entry; 32][..]].concat();
    for (last, back) in [(7, true), (8, false)] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (old, mut new) = UnixStream::pair().unwrap();
        let trial = Trial { listener, new: Some(old), entry: [7; 32], old: Old::default() };
        let stands = tokio::spawn(trial.died());
        for _ in 0..3 {
            tokio::time::sleep(STANDBY).await;
            new.write_all(&said(7)).unwrap();
        }
        tokio::time::sleep(STANDBY).await;
        assert!(!stands.is_finished());
        new.write_all(&said(last)).unwrap();
        drop(new);
        assert_eq!(stands.await.unwrap().is_some(), back, "{last}");
    }
}
