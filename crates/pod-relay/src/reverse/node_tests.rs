//! The tests of the node's words, apart from `node.rs` for its length.

use super::*;
use pod_ws::SessionError;

fn closed(code: u16, reason: &str) -> End {
    End::Closed(RelayClose { code, reason: reason.into(), clean: true })
}

#[test]
fn a_socket_that_served_is_taken_again_at_once_once_each_10_s() {
    let now = Instant::now();
    assert!(again_at_once(true, None, now), "the first time after a socket that served");
    assert!(!again_at_once(false, None, now), "a try that never had a socket backs off");
    assert!(!again_at_once(true, Some(now), now + Duration::from_secs(3)), "twice within 10 s");
    assert!(again_at_once(true, Some(now), now + AT_ONCE_EVERY), "10 s after the last time");
}

#[test]
fn the_words_of_an_end_name_a_restart_a_fault_a_close_and_a_drop() {
    assert_eq!(
        ended_words(&closed(1012, "relay restarting")).as_deref(),
        Some("the relay is restarting (relay close 1012: relay restarting)")
    );
    assert_eq!(
        ended_words(&closed(1003, "unknown session id")).as_deref(),
        Some("the relay closed the node for a fault of this node: 1003 unknown session id")
    );
    assert_eq!(
        ended_words(&closed(1011, "")).as_deref(),
        Some("the relay closed the node's socket (relay close 1011: no reason)")
    );
    let dropped = ended_words(&End::Failed(SessionError::ClosedWithoutClose("the peer went".into())));
    let words = dropped.as_deref().unwrap_or_default();
    assert!(words.starts_with("the link to the relay ended with no Close ("), "{words}");
    assert_eq!(ended_words(&End::Stopped), None, "a stop of the caller's is said by the caller");
    assert_eq!(ended_words(&End::Unread("why".into())), None, "the node ends with its own words");
}

/// A refused connect and a link that ended say no "(os error N)" of the
/// system, as each other line of the crate (PodUtils/podssh#389).
#[test]
fn the_lines_of_the_node_say_no_os_error() {
    let refused = std::io::Error::from_raw_os_error(111);
    let dial = DialError::Connect {
        target: "relay.example:443".into(),
        detail: refused.to_string(),
        cut: None,
        kind: Some(refused.kind()),
    };
    let line = unreached(&ConnectError::Dial(dial));
    assert!(line.starts_with("the node could not connect to the relay ("), "{line}");
    assert!(!line.contains("os error"), "{line}");
    let ended = ended_words(&End::Failed(SessionError::ClosedWithoutClose(refused.to_string())));
    let ended = ended.unwrap_or_default();
    assert!(ended.starts_with("the link to the relay ended with no Close ("), "{ended}");
    assert!(!ended.contains("os error"), "{ended}");
}

/// podssh T-643: a `426` keeps the relay's sentence on one line, and one with
/// no words still says what it may be.
#[test]
fn a_426_says_the_relay_s_sentence() {
    let said = refused_upgrade("reverse: the node speaks dialect 2,\nand the relay reads 1: update the relay");
    assert_eq!(
        said,
        "the relay refused this node's upgrade (426): reverse: the node speaks dialect 2, and the relay reads \
         1: update the relay"
    );
    assert!(refused_upgrade("  ").contains("update this node or the relay"));
}
