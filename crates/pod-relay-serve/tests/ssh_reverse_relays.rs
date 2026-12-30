//! One stream of the resumable layer past the byte cap of a relay's session
//! and past the loss of a relay, over the daemon's reverse road with
//! `pod-relay`'s own node and operator (`reverse::several`):
//!
//! * more than the contract's 64 MiB of a session go through one relay in one
//!   stream, which moves to a new leg before the cap;
//! * the relay of the stream dies in its middle, with no Close, as a host
//!   that is lost: the stream goes on over the other relay, with the one
//!   connection of the node to its target;
//! * the first relay is down at the start of the node and of the operator;
//! * the first relay is up, and the node is not joined there;
//! * the pair of the stream's relay ends, the node makes a new one there, and
//!   the stream takes it when the pair of the other relay ends too;
//! * a program that ends with its stream leaves no session at the node.
//!
//! Each stream comes back whole, compared by its SHA-256 digest. A relay of
//! these tests that dies runs in a runtime of its own, whose end drops its
//! listener and each of its sockets at once. `ssh_reverse_silent.rs` has the
//! relays that go silent and keep their sockets.

mod relays_harness;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pod_relay::pair::OperatorPart;
use pod_relay::reverse::{self, Exit};
use pod_relay_core::contract::ssh::UNPUBLISHED_SESSION_BYTES;
use pod_session::client::Outcome;
use relays_harness::reverse_harness::{Role, echo, pattern};
use relays_harness::{
    LIMIT, LOSS, Lines, MIB, Mortal, PIPE, SHORT, Seen, WHOLE, assert_ended_well, layer, node, over, sessions, start,
    stream, stream_seen, until, until_line,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::watch;

/// A long stream, each way: both ways together are more than a session of a
/// relay carries.
const LONG: usize = 40 * MIB;

const _: () = assert!(2 * LONG as u64 > UNPUBLISHED_SESSION_BYTES);

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_past_the_byte_cap_of_a_session_goes_on_with_equal_digests() {
    let relay = Role::capped(UNPUBLISHED_SESSION_BYTES).await;
    let pair = relay.pair();
    let several = over([OperatorPart::of(&pair)]);
    let opened = Arc::new(AtomicUsize::new(0));
    let (lines, (stop, stopped)) = (Lines::default(), watch::channel(false));
    let seen = Seen::default();
    let test = async {
        until_line(&lines, "online").await;
        let carried = stream_seen(start(&several, layer()).await, LONG, async || {}, |_| {}, seen.clone()).await;
        let _ = stop.send(true);
        carried
    };
    let both = async { tokio::join!(test, node(pair, sessions(echo(opened.clone())), lines.clone(), stopped)) };
    let (carried, exit) = tokio::time::timeout(pod_testkit::host::scaled(WHOLE), both)
        .await
        .unwrap_or_else(|_| panic!("stream timed out: {seen}"));

    assert_ended_well(&carried);
    // 80 MiB both ways, and a move at 48 MiB of each leg.
    assert!(carried.moves() >= 1, "the stream moved before the cap: {:?}", carried.notes);
    assert_eq!(carried.losses(), 0, "no leg met the cap: {:?}", carried.notes);
    assert_eq!(opened.load(Ordering::SeqCst), 1, "one connection of the node to its target");
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_goes_on_over_the_other_relay_when_its_relay_dies() {
    let (mut first, second) = (Mortal::start().await, Mortal::start().await);
    let (a, b) = (first.role.pair(), second.role.pair());
    let several = over([OperatorPart::of(&a), OperatorPart::of(&b)]);
    let opened = Arc::new(AtomicUsize::new(0));
    let at_a = sessions(echo(opened.clone()));
    let at_b = at_a.beside();
    let (a_lines, b_lines) = (Lines::default(), Lines::default());
    let (stop, stopped) = watch::channel(false);
    let test = async {
        until_line(&a_lines, "online").await;
        until_line(&b_lines, "online").await;
        let session = start(&several, layer()).await;
        let legs = session.legs();
        assert_eq!(legs.at(), 0, "the stream starts on the first relay");
        let carried = stream(session, LOSS, async || first.die()).await;
        let _ = stop.send(true);
        (carried, legs.at())
    };
    let all = async {
        tokio::join!(
            test,
            node(a, at_a, a_lines.clone(), stopped.clone()),
            node(b, at_b, b_lines.clone(), stopped.clone())
        )
    };
    let ((carried, at), a_exit, b_exit) = tokio::time::timeout(WHOLE, all).await.expect("in time");

    assert_ended_well(&carried);
    assert!(carried.losses() >= 1 && carried.resumes() >= 1, "a loss, then a resume: {:?}", carried.notes);
    assert_eq!(at, 1, "the stream ended over the relay that lives");
    assert!(second.role.said("reverse open"), "the other relay carried a leg");
    assert_eq!(opened.load(Ordering::SeqCst), 1, "one connection of the node to its target");
    assert!(matches!((&a_exit, &b_exit), (Exit::Stopped, Exit::Stopped)), "{a_exit:?} {b_exit:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_and_a_stream_start_with_the_first_relay_down() {
    let (mut first, second) = (Mortal::start().await, Mortal::start().await);
    let (a, b) = (first.role.pair(), second.role.pair());
    first.die();
    let several = over([OperatorPart::of(&a), OperatorPart::of(&b)]);
    let at_a = sessions(echo(Arc::default()));
    let at_b = at_a.beside();
    let (a_lines, b_lines) = (Lines::default(), Lines::default());
    let (stop, stopped) = watch::channel(false);
    let test = async {
        until_line(&b_lines, "online").await;
        let session = start(&several, layer()).await;
        let legs = session.legs();
        let carried = stream(session, SHORT, async || {}).await;
        // The node says that it does not reach the first relay, and tries on.
        until_line(&a_lines, "the node could not connect to the relay").await;
        let _ = stop.send(true);
        (carried, legs.at())
    };
    let all = async {
        tokio::join!(
            test,
            node(a, at_a, a_lines.clone(), stopped.clone()),
            node(b, at_b, b_lines.clone(), stopped.clone())
        )
    };
    let ((carried, at), a_exit, b_exit) = tokio::time::timeout(WHOLE, all).await.expect("in time");

    assert_ended_well(&carried);
    assert_eq!(carried.losses(), 0, "the stream started on a relay that is up: {:?}", carried.notes);
    assert_eq!(at, 1);
    assert!(matches!((&a_exit, &b_exit), (Exit::Stopped, Exit::Stopped)), "{a_exit:?} {b_exit:?}");
}

/// A relay takes the operator's leg while no node is joined there, and ends
/// it with `1011 node unavailable`: the session starts on the next relay.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_starts_on_the_relay_where_the_node_is_joined() {
    let (first, second) = (Role::start().await, Role::start().await);
    let (a, b) = (first.pair(), second.pair());
    let several = over([OperatorPart::of(&a), OperatorPart::of(&b)]);
    let (lines, (stop, stopped)) = (Lines::default(), watch::channel(false));
    let test = async {
        until_line(&lines, "online").await;
        let session = start(&several, layer()).await;
        let legs = session.legs();
        let carried = stream(session, SHORT, async || {}).await;
        let _ = stop.send(true);
        (carried, legs.at())
    };
    let both = async { tokio::join!(test, node(b, sessions(echo(Arc::default())), lines.clone(), stopped)) };
    let ((carried, at), exit) = tokio::time::timeout(WHOLE, both).await.expect("in time");

    assert_ended_well(&carried);
    assert_eq!(at, 1);
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
}

/// The pair of the stream's relay is stopped, so the stream goes to the other
/// relay and does not ask the first one again; the operator gets the node's
/// new pair at the first one, and the stream is back there once the pair of
/// the other relay is stopped too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_running_stream_takes_the_new_pair_of_a_relay_whose_pair_ended() {
    let (first, second) = (Role::start().await, Role::start().await);
    let (old, other, new) = (first.pair(), second.pair(), first.pair());
    let several = over([OperatorPart::of(&old), OperatorPart::of(&other)]);
    let new_part = OperatorPart::of(&new);
    let (old_name, other_name) = (old.name.clone(), other.name.clone());
    let opened = Arc::new(AtomicUsize::new(0));
    let at_old = sessions(echo(opened.clone()));
    let (at_other, at_new) = (at_old.beside(), at_old.beside());
    let lines: [Lines; 3] = Default::default();
    let (stop, stopped) = watch::channel(false);
    let test = async {
        for lines in &lines {
            until_line(lines, "online").await;
        }
        let session = start(&several, layer()).await;
        let legs = session.legs();
        let carried = stream(session, LOSS, async || {
            assert!(first.ssh.pairs.end(&old_name, 1001, "operator stopped reverse relay").is_some());
            assert!(until(LIMIT, || legs.at() == 1).await, "the stream goes to the other relay");
            several.replace(0, new_part).expect("a new pair of the same relay");
            assert!(second.ssh.pairs.end(&other_name, 1001, "pair expired").is_some());
            assert!(until(LIMIT, || legs.at() == 0).await, "the stream goes to the new pair");
        })
        .await;
        let _ = stop.send(true);
        carried
    };
    let all = async {
        tokio::join!(
            test,
            node(old, at_old, lines[0].clone(), stopped.clone()),
            node(other, at_other, lines[1].clone(), stopped.clone()),
            node(new, at_new, lines[2].clone(), stopped.clone())
        )
    };
    let (carried, _, _, exit) = tokio::time::timeout(WHOLE, all).await.expect("in time");

    assert_ended_well(&carried);
    assert_eq!((carried.losses(), carried.resumes()), (2, 2), "{:?}", carried.notes);
    assert_eq!(opened.load(Ordering::SeqCst), 1, "one connection of the node to its target");
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
}

/// The target ends the stream, and the operator's program ends as `carry`
/// returns: its runtime runs no task after that. The node has the operator's
/// `CLOSE` then, and keeps nothing of the session.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_program_that_ends_with_its_stream_leaves_no_session_at_the_node() {
    let relay = Role::start().await;
    let pair = relay.pair();
    let part = OperatorPart::of(&pair);
    let answer = pattern(64 * 1024, 7);
    let (target, mut taken) = reverse::channel(1);
    let answers = answer.clone();
    tokio::spawn(async move {
        while let Some((_, mut stream)) = taken.recv().await {
            let mut ask = [0u8; 3];
            stream.read_exact(&mut ask).await.expect("the ask");
            stream.write_all(&answers).await.expect("the answer goes");
            stream.shutdown().await.expect("the target ends the stream");
        }
    });
    let handler = sessions(target);
    // The same sessions, for the test to count.
    let kept = handler.beside();
    let (lines, (stop, stopped)) = (Lines::default(), watch::channel(false));
    let (mut app, app_end) = tokio::io::duplex(PIPE);
    // The user of the stream is not on the runtime of the program: a task that
    // waits there would give the last leg one more turn.
    let program = move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
        let ended = runtime.block_on(async move { start(&over([part]), layer()).await.carry(app_end, |_| {}).await });
        runtime.shutdown_background();
        ended
    };
    let user = async move {
        app.write_all(b"ask").await.expect("the ask goes");
        let mut back = Vec::new();
        app.read_to_end(&mut back).await.expect("the answer");
        back
    };
    let test = async {
        until_line(&lines, "online").await;
        let (outcome, back) = tokio::join!(tokio::task::spawn_blocking(program), user);
        let outcome = outcome.expect("the program");
        let none = until(Duration::from_secs(5), || kept.kept() == 0 && kept.closed() == 0).await;
        let left = (kept.kept(), kept.closed());
        let _ = stop.send(true);
        (outcome, back, none, left)
    };
    let both = async { tokio::join!(test, node(pair, handler, lines.clone(), stopped)) };
    let ((outcome, back, none, left), exit) = tokio::time::timeout(WHOLE, both).await.expect("in time");

    assert!(matches!(outcome, Outcome::Layer(_)), "{outcome:?}");
    assert!(back == answer, "the answer came whole: {} bytes", back.len());
    assert!(none, "the node still waits for the client: {left:?} sessions kept and closed");
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
}
