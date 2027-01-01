//! Streams of `reverse::several` over relays that go silent and keep their
//! sockets, so that no end of a connection says that a leg is lost, and over
//! a relay that ends each new leg at once:
//!
//! * the relay of a stream stops to forward: the stream goes on over the
//!   other relay once the link is dead, and the silent leg is dropped;
//! * the relay of a stream lives, and its way to the node is dead: a spare
//!   takes the stream to the other relay in a few seconds;
//! * two streams of one `Several`: the loss of one leaves the other alone;
//! * legs that end soon after they took the session get a backoff.
//!
//! A `Door` of the harness is the way that goes silent: the relay's own
//! sockets, and those of its client, stay open.

mod relays_harness;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pod_relay::pair::OperatorPart;
use pod_relay::reverse::Exit;
use pod_session::Settings;
use pod_session::resume::Note;
use relays_harness::reverse_harness::{Role, echo};
use relays_harness::{
    Door, LOSS, Lines, SHORT, WHOLE, assert_ended_well, dead_soon, layer, node, over, sessions, start, stream,
    stream_heard, until, until_line,
};
use tokio::sync::{oneshot, watch};
use tokio::time::Instant;

/// A relay waits this long for the node's answer to a new session.
const NODE_OPEN: Duration = Duration::from_secs(15);

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_leg_of_a_relay_that_stops_to_forward_is_dropped_and_the_stream_goes_on() {
    let (first, second) = (Role::start().await, Role::start().await);
    let (a, b) = (first.pair(), second.pair());
    let door = Door::before(first.relay.port).await;
    let several = over([door.part(&a), OperatorPart::of(&b)]);
    let opened = Arc::new(AtomicUsize::new(0));
    let at_a = sessions(echo(opened.clone()));
    let at_b = at_a.beside();
    let (a_lines, b_lines) = (Lines::default(), Lines::default());
    let (stop, stopped) = watch::channel(false);
    let test = async {
        until_line(&a_lines, "online").await;
        until_line(&b_lines, "online").await;
        let session = start(&several, dead_soon()).await;
        let legs = session.legs();
        let carried = stream(session, LOSS, async || door.silence()).await;
        // The leg's own watch finds a silent relay after 30 s, and the wait
        // for the node's end is longer: only a dropped leg ends so soon.
        let dropped = until(Duration::from_secs(5), || door.left(0)).await;
        let _ = stop.send(true);
        (carried, legs.at(), dropped)
    };
    let all = async {
        tokio::join!(
            test,
            node(a, at_a, a_lines.clone(), stopped.clone()),
            node(b, at_b, b_lines.clone(), stopped.clone())
        )
    };
    let ((carried, at, dropped), a_exit, b_exit) =
        tokio::time::timeout(pod_testkit::host::scaled(WHOLE), all).await.expect("in time");

    assert_ended_well(&carried);
    assert!(carried.losses() >= 1 && carried.resumes() >= 1, "a loss, then a resume: {:?}", carried.notes);
    assert_eq!(at, 1, "the stream ended over the relay that forwards");
    assert!(dropped, "the leg of the silent relay is dropped, and gives its place back");
    assert_eq!(opened.load(Ordering::SeqCst), 1, "one connection of the node to its target");
    assert!(matches!((&a_exit, &b_exit), (Exit::Stopped, Exit::Stopped)), "{a_exit:?} {b_exit:?}");
}

/// The first relay takes each new leg, and its node never answers. The
/// link of the stream has the dead time of 30 s, so only a spare that goes
/// to the other relay by itself resumes the stream sooner than the relay
/// gives up on its node.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_spare_goes_to_the_next_relay_when_the_way_to_the_node_is_dead() {
    let (first, second) = (Role::start().await, Role::start().await);
    let (a, b) = (first.pair(), second.pair());
    let several = over([OperatorPart::of(&a), OperatorPart::of(&b)]);
    let door = Door::before(first.relay.port).await;
    let a = door.pair(a);
    let at_a = sessions(echo(Arc::default()));
    let at_b = at_a.beside();
    let (a_lines, b_lines) = (Lines::default(), Lines::default());
    let (stop, stopped) = watch::channel(false);
    let test = async {
        until_line(&a_lines, "online").await;
        until_line(&b_lines, "online").await;
        let session = start(&several, Settings { spare_links: true, ..layer() }).await;
        let legs = session.legs();
        assert_eq!(legs.at(), 0, "the stream starts on the first relay");
        let mut silent = Instant::now();
        let carried = stream(session, LOSS, async || {
            door.silence();
            silent = Instant::now();
        })
        .await;
        let _ = stop.send(true);
        (carried, legs.at(), silent)
    };
    let all = async {
        tokio::join!(
            test,
            node(a, at_a, a_lines.clone(), stopped.clone()),
            node(b, at_b, b_lines.clone(), stopped.clone())
        )
    };
    let ((carried, at, silent), _, b_exit) = tokio::time::timeout(WHOLE, all).await.expect("in time");

    assert_ended_well(&carried);
    assert_eq!(at, 1, "the stream ended over the relay that reaches the node");
    let spare = |note: &Note| matches!(note, Note::Lost { why } if why.contains("a spare link answered"));
    assert!(carried.count(spare) >= 1, "a spare took the stream: {:?}", carried.notes);
    let took = carried.resumed_at().duration_since(silent);
    // The spare goes after 13 s of quiet, and its handshake is slow under an
    // emulator. The bound stays under the dead time of the link.
    let most = if pod_testkit::host::emulated() { NODE_OPEN + Duration::from_secs(5) } else { NODE_OPEN };
    assert!(took < most, "the stream resumed after {took:?}: {:?}", carried.notes);
    assert!(first.lines("reverse open").len() >= 2, "the first relay took the spare too");
    assert!(matches!(b_exit, Exit::Stopped), "{b_exit:?}");
}

/// The leg of the first stream goes silent, and that of the second one, a
/// later leg of the same `Several`, does not: the first stream resumes, and
/// the second one hears no loss.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_loss_of_one_stream_leaves_the_other_stream_of_its_relays_alone() {
    let relay = Role::start().await;
    let pair = relay.pair();
    let door = Door::before(relay.relay.port).await;
    let several = over([door.part(&pair)]);
    let opened = Arc::new(AtomicUsize::new(0));
    let (lines, (stop, stopped)) = (Lines::default(), watch::channel(false));
    let test = async {
        until_line(&lines, "online").await;
        let first = start(&several, dead_soon()).await;
        door.silence_open();
        let second = start(&several, dead_soon()).await;
        let (tell, first_ended) = oneshot::channel::<()>();
        let first = async {
            let carried = stream(first, SHORT, async || {}).await;
            let _ = tell.send(());
            carried
        };
        let second = stream(second, SHORT, async move || {
            let _ = first_ended.await;
        });
        let both = tokio::join!(first, second);
        let _ = stop.send(true);
        both
    };
    let all = async { tokio::join!(test, node(pair, sessions(echo(opened.clone())), lines.clone(), stopped)) };
    let ((first, second), exit) = tokio::time::timeout(WHOLE, all).await.expect("in time");

    assert_ended_well(&first);
    assert_ended_well(&second);
    assert!(first.losses() >= 1 && first.resumes() >= 1, "a loss, then a resume: {:?}", first.notes);
    assert_eq!((second.losses(), second.resumes()), (0, 0), "the second stream lost no leg: {:?}", second.notes);
    assert_eq!(opened.load(Ordering::SeqCst), 2, "one connection of the node for each stream");
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
}

/// The way cuts the leg of the stream in its middle, and the next two as
/// they take the session: the leg after the loss comes at once, and each one
/// after it waits longer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_leg_that_ends_soon_after_it_took_the_session_gets_a_backoff() {
    let relay = Role::start().await;
    let pair = relay.pair();
    let door = Arc::new(Door::before(relay.relay.port).await);
    let several = over([door.part(&pair)]);
    let (lines, (stop, stopped)) = (Lines::default(), watch::channel(false));
    let test = async {
        until_line(&lines, "online").await;
        let session = start(&several, layer()).await;
        let (way, mut cuts) = (door.clone(), 0);
        let hear = move |note: &Note| {
            if matches!(note, Note::Resumed { .. }) && cuts < 2 {
                cuts += 1;
                way.cut_open();
            }
        };
        let carried = stream_heard(session, LOSS, async || door.cut_open(), hear).await;
        let _ = stop.send(true);
        carried
    };
    let both = async { tokio::join!(test, node(pair, sessions(echo(Arc::default())), lines.clone(), stopped)) };
    let (carried, exit) = tokio::time::timeout(WHOLE, both).await.expect("in time");

    assert_ended_well(&carried);
    assert_eq!((carried.losses(), carried.resumes()), (3, 3), "{:?}", carried.notes);
    // The factor of a backoff is 0.5 at least: 1 s, then 2 s.
    let resumed = carried.notes.iter().filter(|(_, note)| matches!(note, Note::Resumed { .. }));
    let times: Vec<Instant> = resumed.map(|(at, _)| *at).collect();
    let (second, third) = (times[1] - times[0], times[2] - times[1]);
    assert!(second >= Duration::from_millis(500), "the second resume came after {second:?}");
    assert!(third >= Duration::from_secs(1), "the third resume came after {third:?}");
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
}
