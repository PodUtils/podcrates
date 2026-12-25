//! The events of a stack: none is kept before the caller takes the stream,
//! each one comes after it, and the stream ends with the stack.

use super::*;

/// Send `count` datagrams to a port of the stack itself, and wait until the
/// stack counted them.
async fn datagrams(net: &NetStack, from: &UdpSocket, count: u64) {
    let before = net.stats().datagrams;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    for sent in 1..=count {
        from.send_to(b"x", at(LOCAL_IP, 40002)).await.unwrap();
        while net.stats().datagrams < before + sent {
            assert!(tokio::time::Instant::now() < deadline, "{sent} datagrams: not in 5 s");
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }
}

#[tokio::test]
async fn a_stack_whose_events_nobody_takes_keeps_none() {
    let mut net = NetStack::loopback();
    let from = net.bind_udp(at(LOCAL_IP, 40001)).await.unwrap();
    datagrams(&net, &from, 100).await;

    let mut events = net.take_events().expect("the first stream");
    assert!(events.try_recv().is_err(), "an event from before the stream was taken");
    assert!(net.take_events().is_none(), "a second stream");

    datagrams(&net, &from, 1).await;
    let event = tokio::time::timeout(Duration::from_secs(3), events.recv()).await.expect("no event");
    assert!(matches!(event, Some(StackEvent::Datagram { len: 1, .. })), "{event:?}");

    drop(from);
    net.shutdown().await;
    let end = async { while events.recv().await.is_some() {} };
    tokio::time::timeout(Duration::from_secs(3), end).await.expect("the stream goes on after the stack");
    assert!(net.take_events().is_none(), "a stream of a stack that ended");
}
