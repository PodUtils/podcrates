//! The hub's parts that need no connection, from podssh's
//! `serve/derp_tests.rs` (PodUtils/podssh@f88aedc9) and its rate of the
//! lines of a refused key (PodUtils/podssh@1b257772).

use super::*;
use crate::frame::Decoder;

fn key(byte: u8) -> Key {
    Key([byte; 32])
}

#[test]
fn a_packet_goes_to_the_key_that_it_names_with_its_sender() {
    let mut hub = Hub::new();
    let (a, b) = (key(1), key(2));
    hub.join(a, "a");
    hub.join(b, "b");
    let (queue, frame) = hub.route(&a, &[&b.0[..], b"wg"].concat()).expect("b is up");
    assert_eq!(*queue, "b");
    assert_eq!(frame, frame::encode(kind::RECV_PACKET, &[&a.0[..], b"wg"]));
    // To a key that is not up: lost.
    assert_eq!(hub.route(&a, &[&[9u8; 32][..], b"wg"].concat()).err(), Some(Unrouted::NoPeer));
    // Too short to name a key, or past DERP's largest packet: lost.
    assert_eq!(hub.route(&a, &[1, 2, 3]).err(), Some(Unrouted::Malformed));
    let large = hub.route(&a, &[&b.0[..], &vec![0u8; MAX_PACKET + 1][..]].concat());
    assert_eq!(large.err(), Some(Unrouted::Malformed));
    assert!(hub.route(&a, &[&b.0[..], &vec![0u8; MAX_PACKET][..]].concat()).is_ok());
}

#[test]
fn of_three_keys_a_packet_reaches_the_named_one_alone() {
    let mut hub = Hub::new();
    let (a, b, c) = (key(1), key(2), key(3));
    for (k, q) in [(a, 'a'), (b, 'b'), (c, 'c')] {
        hub.join(k, q);
    }
    assert_eq!(hub.route(&a, &[&c.0[..], b"for c"].concat()).map(|(q, _)| *q), Ok('c'));
    assert_eq!(hub.route(&a, &[&b.0[..], b"for b"].concat()).map(|(q, _)| *q), Ok('b'));
}

#[test]
fn a_newer_connection_of_a_key_takes_its_queue() {
    let mut hub = Hub::new();
    let a = key(1);
    let (old, none) = hub.join(a, "old");
    assert!(none.is_none());
    let (new, older) = hub.join(a, "new");
    assert_eq!(older, Some("old"), "the caller ends the older connection");
    // The older one's end leaves the newer one in place.
    assert!(!hub.leave(&a, old));
    assert!(hub.is_up(&a, new) && !hub.is_up(&a, old));
    assert!(hub.leave(&a, new));
    assert!(hub.is_empty());
}

#[test]
fn a_refused_key_is_said_once_in_ten_minutes_with_the_count_between() {
    let mut hub = Hub::<()>::new();
    let start = Instant::now();
    let (a, b) = (key(1), key(2));
    assert_eq!(hub.to_say(&a, start), Some(0));
    assert_eq!(hub.to_say(&a, start + Duration::from_secs(1)), None);
    assert_eq!(hub.to_say(&a, start + Duration::from_secs(599)), None);
    assert_eq!(hub.to_say(&b, start + Duration::from_secs(2)), Some(0), "each key has its own rate");
    assert_eq!(hub.to_say(&a, start + SAID_EVERY), Some(2), "the two refusals between");
    assert_eq!(hub.to_say(&a, start + SAID_EVERY + Duration::from_secs(1)), None);
}

#[test]
fn the_rate_of_the_lines_holds_a_bounded_count_of_keys() {
    let mut hub = Hub::<()>::new();
    let now = Instant::now();
    for n in 0..SAID_MOST as u32 + 10 {
        let mut raw = [0u8; 32];
        raw[..4].copy_from_slice(&n.to_be_bytes());
        assert_eq!(hub.to_say(&Key(raw), now), Some(0));
    }
    assert!(hub.said.len() <= SAID_MOST);
}

#[test]
fn the_handshake_s_frames_open_with_the_two_keys() {
    let server = Secret::from_bytes([7; 32]);
    let node = Secret::from_bytes([8; 32]);
    let mut decoder = Decoder::new();
    decoder.push(&server_key_frame(&server.public()));
    assert_eq!(decoder.decode(), Ok(Some(frame::Frame::ServerKey { key: server.public().0 })));
    let sealed = node.seal(&server.public(), br#"{"version":2}"#, [3; NONCE]);
    let info = [&node.public().0[..], &sealed[..]].concat();
    assert_eq!(client_key(&server, &info), Ok(node.public()));
    // A box that another key sealed, or a short one, does not open.
    let other = Secret::from_bytes([9; 32]).seal(&server.public(), b"{}", [3; NONCE]);
    assert!(client_key(&server, &[&node.public().0[..], &other[..]].concat()).is_err());
    assert!(client_key(&server, &info[..KEY + NONCE]).is_err());
    decoder.push(&server_info_frame(&server, &node.public(), [4; NONCE]));
    let Ok(Some(frame::Frame::ServerInfo { sealed })) = decoder.decode() else { panic!("the server's info") };
    assert_eq!(node.open(&server.public(), &sealed).unwrap(), SERVER_INFO);
}

#[test]
fn a_ping_gets_its_pong_and_other_frames_ask_nothing() {
    assert_eq!(asked(kind::PING, b"12345678"), Asked::Pong(frame::pong(*b"12345678")));
    assert_eq!(asked(kind::PING, b"short"), Asked::Nothing);
    assert_eq!(asked(kind::SEND_PACKET, b"x"), Asked::Send(b"x"));
    assert_eq!(asked(kind::NOTE_PREFERRED, &[1]), Asked::Nothing);
    assert_eq!(asked(kind::WATCH_CONNS, &[]), Asked::Nothing);
}

/// The restart frame reads back, in this crate's client, as the values of
/// `pod_relay_core::stop::derp`.
#[test]
fn the_restart_frame_names_when_to_connect_again_and_for_how_long() {
    use pod_relay_core::stop::derp::{RECONNECT_MS, TRY_MS};
    let mut decoder = Decoder::new();
    decoder.push(&restarting_frame());
    let restarting = frame::Frame::Restarting { reconnect_ms: RECONNECT_MS, total_ms: TRY_MS };
    assert_eq!(decoder.decode(), Ok(Some(restarting)));
}
