//! The handover of a session of [`Routed`] (podssh T-668) with no relay and
//! no layer: the operator's ciphertext goes to the layer's side of the
//! session's pipe through a bridge that the test stops between two of its
//! writes. The target of a route is the `Prefixed<Stream>` of
//! `Routes::open`: its socket moves to the channel that the next binary
//! carries on ([`hold::resume`]), and the bytes go on both ways over the same
//! TCP connection to the target.

#![cfg(feature = "pair")]

mod support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::{Event, Events};
use pod_e2e::ends::{self, Node};
use pod_e2e::hold;
use pod_identity::{Identity, PublicKey};
use pod_relay::reverse::routes::{Grant, Route, Routed, Routes};
use pod_relay::reverse::{Handler, SessionId as RelayId};
use pod_session::SessionId;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

/// The bound on each wait of a test.
const LIMIT: Duration = Duration::from_secs(20);
const PIPE: usize = 256 * 1024;
/// The bytes of each part of the exchange: more than one message of the
/// channel.
const PART: usize = 300 * 1024;

fn pseudo_random(len: usize, seed: u32) -> Vec<u8> {
    let mut x = seed;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

/// An echo service on the loopback: its port, and the count of its
/// connections, which a handover must not add to.
async fn echo() -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let count = Arc::new(AtomicUsize::new(0));
    let counted = count.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            counted.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let (mut read, mut write) = stream.split();
                let _ = tokio::io::copy(&mut read, &mut write).await;
            });
        }
    });
    (port, count)
}

/// A node with the one route `echo` to `port`, open to each key; and the
/// lines of its events.
fn routed(port: u16) -> (Routed, Node, Arc<Mutex<Vec<String>>>) {
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let events: Arc<dyn Events> = {
        let lines = lines.clone();
        Arc::new(move |event: Event| lines.lock().unwrap().push(event.text))
    };
    let node = Node::open_to_all(Arc::new(Identity::from_seed(&[2; 32])), events);
    let grant: Arc<Grant> = Arc::new(|_: &PublicKey, _: &str| Ok(()));
    let route = Route { name: Some("echo".into()), host: "127.0.0.1".into(), port };
    let routes = Routes {
        routes: Arc::new(vec![route]),
        grant,
        timeout: LIMIT,
        sshd: false,
        exit: None,
        shared: None,
        dialer: support::dialer(),
    };
    (Routed::new(routes, node.clone()), node, lines)
}

/// Both ways between `a` and `b` until `stop`, which comes between two
/// writes: then both, whole, with no byte read and not written.
fn bridge(
    a: pod_session::pipe::Pipe,
    b: pod_session::pipe::Pipe,
    stop: oneshot::Receiver<()>,
) -> tokio::task::JoinHandle<(pod_session::pipe::Pipe, pod_session::pipe::Pipe)> {
    tokio::spawn(async move {
        let ((mut ar, mut aw), (mut br, mut bw)) = (tokio::io::split(a), tokio::io::split(b));
        let (mut from_a, mut from_b) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
        tokio::pin!(stop);
        loop {
            tokio::select! {
                _ = &mut stop => break,
                n = ar.read(&mut from_a) => match n {
                    Ok(n) if n > 0 => bw.write_all(&from_a[..n]).await.unwrap(),
                    _ => break,
                },
                n = br.read(&mut from_b) => match n {
                    Ok(n) if n > 0 => aw.write_all(&from_b[..n]).await.unwrap(),
                    _ => break,
                },
            }
        }
        (ar.unsplit(aw), br.unsplit(bw))
    })
}

/// `sent` through the operator's application, and the same bytes back.
async fn echoed(app: &mut DuplexStream, sent: &[u8]) {
    let mut back = vec![0u8; sent.len()];
    let (mut read, mut write) = tokio::io::split(app);
    let both = async { tokio::join!(write.write_all(sent), read.read_exact(&mut back)) };
    let (wrote, read) = tokio::time::timeout(LIMIT, both).await.expect("the echo within the limit");
    wrote.unwrap();
    read.unwrap();
    assert!(back == sent, "the target's echo came back whole");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_of_a_route_moves_its_socket_and_goes_on_over_the_same_connection() {
    pod_testkit::need_loopback!();
    let (port, connections) = echo().await;
    let (handler, node, lines) = routed(port);
    let id = SessionId([7; 16]);
    let relay_id = RelayId::parse(&[b'7'; 32]).unwrap();
    // As the layer opens a session: the channel's task takes a hold by the
    // layer's id of the session.
    let layer = pod_session::handover::scope(id, async { handler.open(relay_id).await }).await.unwrap();

    let (mut app, app_end) = tokio::io::duplex(PIPE);
    let operator_key = Arc::new(Identity::from_seed(&[1; 32]));
    let (cipher, operator) = ends::operator_to(app_end, operator_key, |_| Ok(()), Some("echo".into()));
    let operator = tokio::spawn(operator);
    let (stop, stopped) = oneshot::channel();
    let first = bridge(cipher, layer, stopped);
    echoed(&mut app, &pseudo_random(PART, 3)).await;

    let _ = stop.send(());
    let (cipher, layer) = tokio::time::timeout(LIMIT, first).await.unwrap().unwrap();
    let moved = tokio::time::timeout(LIMIT, node.holds.move_out(layer, id)).await.unwrap();
    let moved = moved.unwrap_or_else(|why| panic!("the session of a route did not move: {why}"));
    let channel = moved.channel.expect("the channel's state moved with the socket");
    moved.socket.set_nonblocking(true).unwrap();
    let tcp = TcpStream::from_std(moved.socket).unwrap();
    assert_eq!(tcp.peer_addr().unwrap().port(), port, "the socket is the connection to the target");
    // The next binary: the same channel above the same connection.
    let layer = hold::resume(id, &channel, tcp, &node).unwrap();
    let (_stop, stopped) = oneshot::channel();
    let _second = bridge(cipher, layer, stopped);
    echoed(&mut app, &pseudo_random(PART, 4)).await;

    assert_eq!(connections.load(Ordering::SeqCst), 1, "the same connection to the target");
    let lines = lines.lock().unwrap().clone();
    assert!(!lines.iter().any(|line| line.contains("ended")), "no session of the channel ended: {lines:?}");
    operator.abort();
}
