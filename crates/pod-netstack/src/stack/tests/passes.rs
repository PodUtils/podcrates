//! What a pass of the reactor leaves for the next one (T-4577): nothing waits
//! for the tick when it can go now, and a fast link does not hold the reactor.

use smoltcp::wire::TcpControl;

use super::closed::accepted;
use super::peer::{PEER, Peer};
use super::storm::Lab;
use super::*;

const LIMIT: Duration = Duration::from_secs(5);
/// No tick in the time of a test.
const LONG: Duration = Duration::from_secs(3600);

/// A packet that comes in while the reactor serves its sockets: the app gets
/// what it brings at once.
#[tokio::test]
async fn a_packet_during_the_service_does_not_wait_for_the_tick() {
    type Work = Box<dyn FnOnce() + Send>;
    for control in [TcpControl::Rst, TcpControl::Fin] {
        let work = Arc::new(Mutex::new(None::<Work>));
        let run = work.clone();
        // The admit of a datagram runs in the service of the sockets.
        let admit = move |_: SocketAddr| {
            if let Some(work) = run.lock().unwrap().take() {
                work();
            }
            true
        };
        let config = StackConfig { admit: Some(Arc::new(admit)), max_poll_interval: LONG, ..StackConfig::default() };
        let (mut net, mut peer, mut stream) = accepted(config).await;
        let udp = net.bind_udp(at(LOCAL_IP, 5000)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        *work.lock().unwrap() = Some(Box::new(move || peer.send(control, &[])));
        udp.send_to(b"x", at(PEER.ip(), 9)).await.unwrap();
        let read = tokio::time::timeout(LIMIT, stream.read(&mut [0; 1])).await;
        let read = read.unwrap_or_else(|_| panic!("the {control:?} waits for the tick"));
        assert_eq!(read.is_err(), control == TcpControl::Rst, "{read:?}");
        net.shutdown().await;
    }
}

/// A burst of datagrams of which the send buffer holds three: each one goes,
/// with no other event after the burst.
#[tokio::test]
async fn a_burst_of_large_datagrams_does_not_wait_for_the_tick() {
    let config = StackConfig { mtu: 65520, max_poll_interval: LONG, ..StackConfig::default() };
    let mut net = NetStack::over_link(config);
    let udp = net.bind_udp(at(LOCAL_IP, 5000)).await.unwrap();
    for _ in 0..64 {
        udp.send_to(&[7; 20_000], at(PEER.ip(), 9)).await.unwrap();
    }
    for n in 0..64 {
        let packet = tokio::time::timeout(LIMIT, net.link_out().recv()).await;
        assert!(packet.is_ok(), "datagram {n} of 64 waits for the tick");
    }
    net.shutdown().await;
}

/// A pass takes a part of the packets that wait, then it serves the sockets.
/// The others come in the next passes, with no other event.
#[test]
fn a_pass_takes_a_bound_of_packets() {
    let config = StackConfig::default();
    let device = link_device(&config, false);
    let mut lab = Lab::over(config, device);
    let peer = Peer::new(lab.into.clone(), lab.out.clone(), at(LOCAL_IP, 9));
    (0..2 * MOST_PACKETS + 1).for_each(|_| peer.send_at(peer.seq, TcpControl::Rst, &[]));
    for left in [MOST_PACKETS + 1, 1, 0] {
        lab.pass(0);
        assert_eq!((lab.into.len(), lab.core.goes_on()), (left, left > 0));
    }
}
