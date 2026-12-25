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
    let handing = Handing::new(listener);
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
    let (_second, trial) = taken(&here);
    Old(trial).end().unwrap();
    tokio::time::timeout(limit, handing.gone()).await.expect("the old server ends");
    handing.close();
    assert_eq!(handing.answer(&ask).unwrap(), json!({ "handed": false }));
    drop(leaf);
    let _ = std::fs::remove_dir(&dir.0);
}
