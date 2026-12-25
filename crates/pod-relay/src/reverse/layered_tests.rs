//! The window of a link that the node opens: what the relay published, the
//! window of 768 KiB with nothing published and after a session that the
//! relay ended for its slow operator, and the caller's own.

use pod_session::replay::{DEFAULT_CAPACITY, PAIR_WINDOW, PAIR_WINDOW_MAX};

use super::*;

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
