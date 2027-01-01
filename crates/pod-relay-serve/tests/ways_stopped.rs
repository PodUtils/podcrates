//! A pair that its owner stopped, at a node with several ways: what the relay
//! answers to each token, and how the node ends on each way.

mod ways_harness;

use std::sync::Arc;
use std::time::Duration;

use pod_core::NoEvents;
use pod_derp::standin::StandIn;
use pod_relay::pair::{OperatorPart, Pair};
use pod_relay_core::ssh::pairs::LIFETIME_MS;
use pod_relay_serve::ssh::now_ms;
use pod_relay_serve::ssh::state::State as Kept;
use pod_session::End;
use pod_session::client::Outcome;
use pod_ways::{Cause, Miss, State};
use pod_ws::client::ConnectError;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use ways_harness::relays_harness::reverse_harness::Role;
use ways_harness::relays_harness::until;
use ways_harness::{LIMIT, NodeEnd, Session, echo, plain, roads};

const FORBIDDEN: &str = "reverse: forbidden";
const STOPPED: &str = "reverse: pair stopped";
/// More than the longest wait of a node between two tries.
const BACK: Duration = Duration::from_secs(90);

/// A way to the relay at `to` that a test can take away: each connection of
/// it ends, and each new one too.
async fn way(to: u16) -> (u16, watch::Sender<bool>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
    let port = listener.local_addr().expect("its address").port();
    let (away, gone) = watch::channel(false);
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            let mut gone = gone.clone();
            tokio::spawn(async move {
                let carry = async {
                    let mut relay = TcpStream::connect(("127.0.0.1", to)).await.expect("the relay");
                    let _ = tokio::io::copy_bidirectional(&mut tcp, &mut relay).await;
                };
                tokio::select! {
                    biased;
                    _ = gone.wait_for(|away| *away) => {}
                    () = carry => {}
                }
            });
        }
    });
    (port, away)
}

async fn stop(role: &Role, pair: &Pair) {
    let (status, body) = role.http("POST", &format!("/v1/stop/{}", pair.name), Some(pair.stop_token())).await;
    assert_eq!(status, 200, "{body}");
}

/// The words of the `403` to `token` at the node's upgrade and at a renewal of
/// `name`. A line end follows them on the wire.
async fn refused(role: &Role, name: &str, token: &str) -> [String; 2] {
    let upgrade = match role.socket(&format!("/v1/node/{name}"), token).await {
        Err(ConnectError::Refused { status: 403, body, .. }) => body,
        Err(other) => panic!("{other}"),
        Ok(_) => panic!("the relay took the token"),
    };
    let (status, renewal) = role.http("POST", &format!("/v1/renew/{name}"), Some(token)).await;
    assert_eq!(status, 403, "{renewal}");
    let (status, plain) = role.http("GET", &format!("/v1/node/{name}"), Some(token)).await;
    assert_eq!((status, plain), (403, format!("{upgrade}\n")), "the bytes of the node's path");
    [upgrade, renewal.strip_suffix('\n').expect("a line end").to_string()]
}

fn cause(node: &NodeEnd, kind: &str) -> Option<Cause> {
    let door = node.stand.doors().into_iter().find(|door| door.facts.kind == kind).expect("the door");
    assert!(door.state != State::Up || door.failure.is_none());
    door.failure.as_ref().map(Miss::cause)
}

/// Each door is closed for the stop, for good.
fn assert_closed(node: &NodeEnd) {
    for door in node.stand.doors() {
        assert!(matches!(door.failure, Some(Miss::Over(Cause::Stopped, _))), "{door:?}");
        assert_eq!((door.state, door.next_try), (State::Down, None), "{door:?}");
    }
    assert_eq!((node.stand.providers(), node.keeper.kept()), (0, 0));
}

/// The owner stops the pair while the node has no way to the relay and serves
/// over DERP. Once the node reaches the relay again, it ends on both ways, and
/// the session that DERP carried hears why.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_node_that_was_away_at_the_stop_leaves_derp_too() {
    let (role, derp) = (Role::start().await, StandIn::new(0));
    let (port, away) = way(role.relay.port).await;
    let mut pair = role.pair();
    pair.relay.port = port;
    let copy = pair.with_expiry(pair.expires_ms);
    let (part, paths) = (|| OperatorPart::of(&copy), plain(derp.dial()));
    let node = NodeEnd::start(pair, paths.clone(), echo);
    assert!(until(LIMIT, || node.stand.providers() == 2).await, "{:?}", node.stand.doors());
    away.send_replace(true);
    assert!(until(LIMIT, || !node.up("relay")).await);

    let (session, mut app) = Session::start("client", part(), paths.clone()).await;
    let mut said = async |text: &[u8; 5]| {
        let mut back = [0; 5];
        app.write_all(text).await.expect("the session takes it");
        app.read_exact(&mut back).await.expect("the echo");
        assert_eq!(&back, text);
    };
    said(b"first").await;
    stop(&role, &copy).await;
    said(b"after").await;
    assert_eq!(session.on(), "derp");
    assert!(node.up("derp") && cause(&node, "derp").is_none(), "the node did not hear of the stop yet");

    away.send_replace(false);
    tokio::time::timeout(BACK, node.stand.stopped()).await.expect("the node hears of the stop");
    assert_closed(&node);
    assert_eq!(role.lines("refused 403 reverse: pair stopped").len(), 1, "one try: {:?}", role.events);
    let outcome = tokio::time::timeout(LIMIT, session.task).await.expect("the session ends").expect("its task");
    let why = match &outcome {
        Outcome::Layer(ended) => match &ended.end {
            End::Closed(why) => why.clone(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    assert_eq!(why, "the owner stopped the pair of the node");
    for road in roads(part(), &paths, Arc::new(NoEvents)) {
        assert!(road.link().await.is_err(), "a way to the node still stands");
    }
    assert!(!node.stand.ready().await, "no door comes back");
}

/// The Close of a node that is there at the stop ends each way as well.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_node_on_its_socket_at_the_stop_leaves_derp_too() {
    let (role, derp) = (Role::start().await, StandIn::new(0));
    let pair = role.pair();
    let copy = pair.with_expiry(pair.expires_ms);
    let node = NodeEnd::start(pair, plain(derp.dial()), echo);
    assert!(until(LIMIT, || node.stand.providers() == 2).await);
    stop(&role, &copy).await;
    tokio::time::timeout(LIMIT, node.stand.stopped()).await.expect("the node hears of the stop");
    assert_closed(&node);
}

/// The answer for a stop goes to the right node token alone. Each other token
/// and each other pair looks the same: nobody can ask which pairs there are.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_right_node_token_alone_hears_of_the_stop() {
    let role = Role::start().await;
    let (pair, other) = (role.pair(), role.pair());
    let live = refused(&role, &pair.name, other.node_token()).await;
    assert_eq!(live, [FORBIDDEN, FORBIDDEN], "a pair that lives");
    stop(&role, &pair).await;
    assert_eq!(refused(&role, &pair.name, pair.node_token()).await, [STOPPED, STOPPED]);
    // Another last digit: a token can end with each one.
    let (most, last) = pair.node_token().split_at(63);
    let wrong = format!("{most}{}", if last == "0" { "1" } else { "0" });
    for token in [wrong.as_str(), pair.connect_token(), pair.stop_token(), other.node_token()] {
        assert_eq!(refused(&role, &pair.name, token).await, [FORBIDDEN, FORBIDDEN]);
    }
    let unknown = format!("p-{}", "0".repeat(32));
    assert_eq!(refused(&role, &unknown, pair.node_token()).await, [FORBIDDEN, FORBIDDEN], "an unknown pair");
    // The other requests of the pair, with each of its tokens.
    for (method, kind) in
        [("GET", "status"), ("POST", "stop"), ("POST", "halt"), ("POST", "rotate"), ("GET", "connect")]
    {
        for token in [pair.node_token(), pair.connect_token(), pair.stop_token()] {
            let answer = role.http(method, &format!("/v1/{kind}/{}", pair.name), Some(token)).await;
            assert_eq!(answer, (403, format!("{FORBIDDEN}\n")), "{kind}");
        }
    }
    let none = role.http("GET", &format!("/v1/node/{}", pair.name), None).await;
    assert_eq!(none, (403, format!("{FORBIDDEN}\n")), "no token");
}

/// A pair that expired says no stop: one that was never stopped, and one that
/// was stopped before its end.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_pair_past_its_end_says_no_stop() {
    let role = Role::start().await;
    let made = now_ms() - LIFETIME_MS;
    let (pair, stopped) = (role.pair_made_at(made), role.pair_made_at(made));
    assert!(role.ssh.pairs.stop(&stopped.name, made).is_some());
    for pair in [pair, stopped] {
        assert_eq!(refused(&role, &pair.name, pair.node_token()).await, [FORBIDDEN, FORBIDDEN]);
    }
}

/// A relay that comes back on its state with another secret still knows the
/// stop. The refusal of a relay that does not know the pair is no stop.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_restart_keeps_a_stop_and_a_relay_with_no_state_says_none() {
    let dir = std::env::temp_dir().join(format!("pod-relay-serve-stopped-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let read = |ssh: &mut pod_relay_serve::ssh::Ssh| {
        let state = Kept::open(&dir, Arc::new(NoEvents)).expect("the state");
        let (pairs, _) = state.read(ssh.pairs.session_bytes(), None, now_ms()).expect("the pairs");
        ssh.pairs = Arc::new(pairs);
    };
    let (name, token) = {
        // The run of before: its table and its lock go here.
        let state = Kept::open(&dir, Arc::new(NoEvents)).expect("the state");
        let (pairs, _) = state.read(1 << 30, None, now_ms()).expect("the pairs");
        let made = pairs.make(now_ms()).expect("a pair");
        assert!(pairs.stop(&made.name, now_ms()).is_some());
        (made.name, made.node)
    };
    let role = Role::shaped(|ssh| {
        read(ssh);
        ssh.forward = vec![pod_relay_core::token::Secret::new(&[7; 32]).expect("a secret")];
    })
    .await;
    assert_eq!(refused(&role, &name, &token).await, [STOPPED, STOPPED]);

    // The pair of a relay that lost its table, or drew each pair again.
    let (empty, derp) = (Role::start().await, StandIn::new(0));
    let mut pair = role.pair();
    pair.relay = empty.relay.clone();
    let node = NodeEnd::start(pair, plain(derp.dial()), echo);
    assert!(until(LIMIT, || node.up("derp") && cause(&node, "relay") == Some(Cause::Refused)).await);
    let door = node.stand.doors().remove(0);
    assert!(matches!(&door.failure, Some(Miss::Again(_, why)) if why.contains("403")), "{door:?}");
    assert!(
        until(LIMIT, || empty.lines("refused 403 reverse: forbidden").len() >= 2 || empty.said("no pair of its name"))
            .await
    );
    assert!(node.up("derp") && tokio::time::timeout(Duration::from_secs(1), node.stand.stopped()).await.is_err());
    node.stand.stop().await;
    let _ = std::fs::remove_dir_all(&dir);
}
