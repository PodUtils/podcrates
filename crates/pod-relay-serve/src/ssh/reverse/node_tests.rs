//! Session routing on one node with two operators.

use super::*;
use crate::ssh::reverse::{link::NodeLink, spares};
use pod_relay::reverse::Said;
use tokio::sync::oneshot;

#[tokio::test(start_paused = true)]
async fn retirement_preserves_the_other_operators_payload() {
    let ssh = Ssh::new(Vec::new(), Arc::new(pod_core::NoEvents)).unwrap();
    let made = ssh.pairs.make(now_ms()).unwrap();
    let pair = ssh.pairs.named(&made.name).unwrap();
    let of = Of::client(None);
    let (node, _writer) = Outbox::unstarted(&ssh.pairs.writers);
    let serial = ssh.pairs.serial();
    pair.lock().sockets.node = Some(NodeLink::new(serial, Some(node.clone())));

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
