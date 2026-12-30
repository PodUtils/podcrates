//! Sending a burst does not require a reader to reclaim the spare bodies.

use pod_ws::{RelaySession, body::REST};
use std::time::Duration;

#[tokio::test(start_paused = true)]
async fn a_session_that_only_sends_releases_its_pool() {
    let (stream, _peer) = tokio::io::duplex(128 << 10);
    let session = RelaySession::new(stream, Vec::new(), None, Duration::from_secs(1));
    session.send_binary(&vec![7; 48 << 10]).await.unwrap();
    tokio::time::sleep(REST * 2).await;
    assert_eq!(session.pool().kept(), 0);
}
