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
    let handing = Handing::new(listener, [7; 32]);
    let ask = json!({ "listen": at, "to": leaf.0 });

    let other = json!({ "listen": "127.0.0.1:1", "to": leaf.0 });
    assert_eq!(handing.answer(&other).unwrap_err().code, Code::Refused);
    assert_eq!(handing.answer(&json!({})).unwrap_err().code, Code::BadParams);

    assert_eq!(handing.answer(&ask).unwrap(), json!({ "handed": true }));
    let (first, trial) = taken(&here);
    assert_eq!(first.local_addr().unwrap(), at);
    assert_eq!(handing.answer(&ask).unwrap(), json!({ "handed": false }), "one new server at a time");
    drop((first, trial));

    let deadline = Instant::now() + limit;
    while handing.answer(&ask).unwrap() != json!({ "handed": true }) {
        assert!(Instant::now() < deadline, "the listener did not come back");
        std::thread::sleep(Duration::from_millis(5));
    }
    let (_second, new) = taken(&here);
    let mut new = Old(new);
    new.serves(&[7; 32]).unwrap();
    let trial = tokio::time::timeout(limit, handing.gone()).await.expect("the old server stops its accepts");
    new.release();
    assert!(trial.died().await.is_none(), "the new server lives");
    handing.close();
    assert_eq!(handing.answer(&ask).unwrap(), json!({ "handed": false }));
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
        let trial = Trial { listener, new: serves(old, &[7; 32]).expect("the word of the new server") };
        let again = trial.died().await.map(|listener| listener.local_addr().unwrap());
        assert_eq!(again, back.then_some(at), "{words:?}");
    }
}
