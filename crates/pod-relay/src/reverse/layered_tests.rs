//! The window of a link that the node opens: what the relay published, the
//! window of 768 KiB with nothing published and after a session that the
//! relay ended for its slow operator, and the caller's own.

use pod_session::replay::{DEFAULT_CAPACITY, PAIR_WINDOW, PAIR_WINDOW_MAX};

use super::*;
use tokio::io::DuplexStream;

/// A target that nothing opens.
struct Nothing;

impl Handler for Nothing {
    type Stream = DuplexStream;

    fn open(&self, _id: RelayId) -> Opening<DuplexStream> {
        Box::pin(async { Err("no target".to_string()) })
    }
}

fn node(settings: Settings) -> Layered<Nothing> {
    Layered::new(Nothing, settings, NODE_BUDGET)
}

#[test]
fn the_window_of_a_node_follows_the_published_queue_and_no_word_keeps_768_kib() {
    let node = node(Settings::default().on_the_pair());
    assert_eq!(node.now().window, Some(PAIR_WINDOW));
    node.window(None);
    assert_eq!(node.now().window, Some(PAIR_WINDOW), "the relay published nothing");
    node.window(Some(crate::relay::reverse_window(Some(8 << 20), None)));
    let now = node.now();
    assert_eq!(now.window, Some(6 << 20));
    assert_eq!(now.replay_capacity, DEFAULT_CAPACITY, "the budget still charges 4 MiB for each session");
    node.window(None);
    assert_eq!(node.now().window, Some(6 << 20), "no word later changes nothing");
}

#[test]
fn a_window_of_the_caller_and_no_window_both_stay() {
    let own = Settings { window: Some(64 << 10), ..Settings::default() };
    assert_eq!(node(own).within(PAIR_WINDOW_MAX).now().window, Some(64 << 10));
    assert_eq!(node(Settings::default()).within(PAIR_WINDOW_MAX).now().window, None);
}

/// What the relay says on the socket goes before the kept page, under the
/// window that the caller gave; the next socket of a relay that says nothing
/// goes by the page again. No queue gives more than 6 MiB.
#[test]
fn the_window_of_a_node_follows_what_its_relay_says_in_the_hello() {
    const MIB: u64 = 1 << 20;
    let said = |queue: Option<u64>, cap: Option<u64>| Said { queue_bytes: queue, session_bytes: cap };
    let node = node(Settings::default().on_the_pair());
    let window = |node: &Layered<Nothing>, heard: Said| {
        node.limits_said(heard);
        node.now().window
    };
    assert_eq!(window(&node, said(Some(8 * MIB), None)), Some(6 << 20), "with no kept page");
    assert_eq!(window(&node, said(Some(u64::MAX), None)), Some(PAIR_WINDOW_MAX), "a queue that nobody has");
    assert_eq!(window(&node, said(Some(MIB / 2), None)), Some(384 << 10), "less than the 768 KiB of before");
    assert_eq!(window(&node, said(None, Some(4 * MIB))), Some(512 << 10), "an eighth of the cap");
    assert_eq!(window(&node, said(None, Some(1 << 40))), Some(PAIR_WINDOW), "a cap says nothing of the queue");
    node.window(Some(3 << 20));
    assert_eq!(node.now().window, Some(3 << 20), "a new socket, which said nothing yet");
    assert_eq!(window(&node, said(Some(MIB), None)), Some(PAIR_WINDOW));

    let given = node_at(2 << 20);
    assert_eq!(window(&given, said(Some(8 * MIB), None)), Some(2 << 20), "the limit of the caller");
    assert_eq!(window(&given, said(None, Some(1 << 40))), Some(2 << 20));
    let own = Layered::new(Nothing, Settings { window: Some(2 << 20), ..Settings::default() }, NODE_BUDGET);
    assert_eq!(window(&own, said(Some(8 * MIB), None)), Some(2 << 20), "a window of the caller's own");
    assert_eq!(window(&own, said(Some(MIB), None)), Some(PAIR_WINDOW), "and a relay that holds less");
}

/// Two relays that hold different amounts: each handler has the window of its
/// own relay, over the same sessions.
#[test]
fn each_relay_of_a_node_has_its_own_window() {
    let first = node(Settings::default().on_the_pair()).within(PAIR_WINDOW_MAX);
    let second = first.beside();
    assert_eq!((first.now().window, second.now().window), (Some(PAIR_WINDOW_MAX), Some(PAIR_WINDOW)));
    let third = first.beside().within(3 << 20);
    assert_eq!((first.now().window, third.now().window), (Some(PAIR_WINDOW_MAX), Some(3 << 20)));
}

#[tokio::test(start_paused = true)]
async fn a_relay_that_ended_a_slow_session_gets_the_small_window_for_a_minute() {
    let node = node(Settings::default().on_the_pair()).within(PAIR_WINDOW_MAX);
    node.backpressure();
    assert_eq!(node.now().window, Some(PAIR_WINDOW));
    tokio::time::advance(CROWDED - Duration::from_secs(1)).await;
    assert_eq!(node.now().window, Some(PAIR_WINDOW));
    tokio::time::advance(Duration::from_secs(1)).await;
    assert_eq!(node.now().window, Some(PAIR_WINDOW_MAX));
    // A window under 768 KiB stays as it is.
    let small = node_at(256 << 10);
    small.backpressure();
    assert_eq!(small.now().window, Some(256 << 10));
}

/// The links of one node socket have one number, and each other socket and
/// each other relay has its own: a session that moves takes its pace along only
/// over the same relay.
#[test]
fn each_node_socket_has_a_number_of_its_own() {
    let first = node(Settings::default().on_the_pair());
    let second = first.beside();
    // Another road's handler, whose far end shares the sessions.
    let third = Layered::with_keeper(Nothing, Settings::default(), NODE_BUDGET, first.keeper.clone());
    let of = |node: &Layered<Nothing>| node.now().road;
    let (one, two) = (of(&first), of(&second));
    assert!(one != 0 && two != 0 && one != two, "{one} and {two}");
    assert!(![0, one, two].contains(&of(&third)), "{}", of(&third));
    assert_eq!(of(&first), one, "each link of the socket");
    first.window(None);
    let again = of(&first);
    assert!(again != one && again != two, "a new socket: {again}, after {one} and {two}");
}

fn node_at(window: usize) -> Layered<Nothing> {
    node(Settings::default().on_the_pair()).within(window)
}
