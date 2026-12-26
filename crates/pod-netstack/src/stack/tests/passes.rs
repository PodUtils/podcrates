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
    // More packets wait than the queue of a link holds.
    let device = link_device(&config, false).with_inbound_limit(usize::MAX);
    let mut lab = Lab::over(config, device);
    let peer = Peer::new(lab.into.clone(), lab.out.clone(), at(LOCAL_IP, 9));
    (0..2 * MOST_PACKETS + 1).for_each(|_| peer.send_at(peer.seq, TcpControl::Rst, &[]));
    for left in [MOST_PACKETS + 1, 1, 0] {
        lab.pass(0);
        assert_eq!((lab.into.len(), lab.core.goes_on()), (left, left > 0));
    }
}

/// Eight streams fill the link of a stack. The one that receives takes the
/// packets as fast as its pump brings them: its queue drops none.
#[tokio::test]
async fn eight_streams_lose_no_packet_in_the_queue_of_the_receiver() {
    const STREAMS: usize = 8;
    // With less, the windows do not grow enough to fill the queue.
    const BYTES: usize = 8 << 20;
    const BLOCK: usize = 64 << 10;
    let stats = [(); 2].map(|()| Arc::new(crate::DeviceStats::default()));
    let config = |last: u8| StackConfig {
        mtu: 1500,
        tcp_buffer: 1 << 20,
        nodelay: true,
        local_v4: Ipv4Addr::new(10, 66, 0, last),
        link_stats: Some(stats[usize::from(last) - 2].clone()),
        ..StackConfig::default()
    };
    let (sends, takes, pumps) = pair(config(2), config(3), |_| {});
    let addr = at(IpAddr::V4(Ipv4Addr::new(10, 66, 0, 2)), 8460);
    let mut listener = sends.listen(addr).await.unwrap();
    let mut streams = tokio::task::JoinSet::new();
    for _ in 0..STREAMS {
        let mut to = takes.connect(addr).await.unwrap();
        to.established().await.unwrap();
        let mut from = listener.accept().await.unwrap();
        streams.spawn(async move {
            for _ in 0..BYTES / BLOCK {
                from.write_all(&[7; BLOCK]).await?;
            }
            Ok::<_, io::Error>(from)
        });
        streams.spawn(async move {
            let mut block = vec![0; BLOCK];
            for _ in 0..BYTES / BLOCK {
                to.read_exact(&mut block).await?;
            }
            Ok(to)
        });
    }
    let limit = pod_testkit::host::scaled(Duration::from_secs(60));
    let done = tokio::time::timeout(limit, async { while streams.join_next().await.is_some() {} }).await;
    let dropped = stats.map(|stats| stats.snapshot().rx_dropped);
    assert_eq!((done.is_ok(), dropped), (true, [0, 0]), "the streams ended, the packets that the queues dropped");
    pumps.iter().for_each(|pump| pump.abort());
}
