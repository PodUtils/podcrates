//! Session routing on one node with two operators.

use super::*;
use crate::ssh::reverse::{link::NodeLink, spares};
use pod_relay::reverse::Said;
use tokio::sync::oneshot;

#[tokio::test(start_paused = true)]
async fn retirement_preserves_the_other_operators_payload() {
    let ssh = Ssh::new(Vec::new(), Arc::new(pod_core::NoEvents)).unwrap();
    let (pair, serial, node) = joined(&ssh);
    let of = Of::client(None);

    let (near, far) = tokio::io::duplex(4096);
    let neighbour = Outbox::start(Arc::new(server::session(near, Vec::new(), None)), ssh.pairs.writers.clone());
    let receiver = RelaySession::new(far, Vec::new(), None, CLOSE_WAIT);
    let (cancelled, _writer) = Outbox::unstarted(&ssh.pairs.writers);
    let admit = |operator: &Outbox| spares::admit(&pair, operator, oneshot::channel().0, Said::default()).unwrap().0;
    let retired = admit(&cancelled);
    let live = admit(&neighbour);
    for id in [retired, live] {
        control_frame(&pair, serial, &control::ready(&id).unwrap(), &ssh, &of).unwrap();
    }
    assert_eq!(receiver.read_frame().await.unwrap().opcode, frame::OPCODE_TEXT);

    let pending = [retired.as_bytes().as_slice(), b"cancelled"].concat();
    assert!(pair.lock().sockets.forget(&retired).is_some());
    tokio::time::advance(Duration::from_secs(5)).await;
    data(&pair, serial, &node, pending.into(), &ssh, &of).unwrap();
    control_frame(&pair, serial, &control::ready(&retired).unwrap(), &ssh, &of).unwrap();

    let payload = [live.as_bytes().as_slice(), b"neighbour"].concat();
    data(&pair, serial, &node, payload.into(), &ssh, &of).unwrap();
    let received = tokio::time::timeout(CLOSE_WAIT, receiver.read_frame()).await.unwrap().unwrap();
    assert_eq!((received.opcode, received.payload.as_slice()), (frame::OPCODE_BINARY, b"neighbour".as_slice()));
}

/// A pair whose node has a socket that nobody writes, its serial and its writer.
fn joined(ssh: &Ssh) -> (Arc<Pair>, u64, Outbox) {
    let made = ssh.pairs.make(now_ms()).unwrap();
    let pair = ssh.pairs.named(&made.name).unwrap();
    let (node, _writer) = Outbox::unstarted(&ssh.pairs.writers);
    let serial = ssh.pairs.serial();
    pair.lock().sockets.node = Some(NodeLink::new(serial, Some(node.clone())));
    (pair, serial, node)
}

/// More than the cap of a session, 64 MiB, in one minute: a node on a fast line
/// whose operators cancel their downloads.
#[tokio::test(start_paused = true)]
async fn no_count_of_late_bytes_closes_a_node() {
    let ssh = Ssh::new(Vec::new(), Arc::new(pod_core::NoEvents)).unwrap();
    let (pair, serial, node) = joined(&ssh);
    let id = pair.lock().sockets.new_id().unwrap();
    let late = [id.as_bytes().as_slice(), &[0; 64 * 1024]].concat();
    for n in 0..1100 {
        assert_eq!(data(&pair, serial, &node, late.clone().into(), &ssh, &Of::client(None)), Ok(()), "frame {n}");
    }
}

/// An id that the relay never gave closes the node at a `ready` or at bytes. A
/// `reject` or a `close` of it is the race of a teardown.
#[tokio::test]
async fn an_id_that_a_node_made_up_closes_it_and_the_end_of_one_does_not() {
    let ssh = Ssh::new(Vec::new(), Arc::new(pod_core::NoEvents)).unwrap();
    let (pair, serial, node) = joined(&ssh);
    let given = pair.lock().sockets.new_id().unwrap();
    // The number of the next session, with the tag of this one.
    let next = SessionId::parse(format!("{}{:016x}", &given.as_str()[..16], 2).as_bytes()).unwrap();
    assert_ne!(pair.lock().sockets.new_id().unwrap(), next);
    let (of, unknown) = (Of::client(None), Err((1003, "unknown session id")));
    let bytes = [next.as_bytes().as_slice(), b"x"].concat();
    assert_eq!(data(&pair, serial, &node, bytes.into(), &ssh, &of), unknown);
    assert_eq!(control_frame(&pair, serial, &control::ready(&next).unwrap(), &ssh, &of), unknown);
    for end in [control::reject(&next, "no").unwrap(), control::close(&next, None).unwrap()] {
        assert_eq!(control_frame(&pair, serial, &end, &ssh, &of), Ok(()));
    }
}
