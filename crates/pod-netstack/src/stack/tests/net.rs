//! The net under the reactor (T-4566): a panic in smoltcp ends one socket, the
//! app and the peer of it get a reset, and each other one goes on. A net that
//! does not hold ends the stack, and nobody waits for ever.

use pod_core::entropy::{Entropy, NoRandom};

use super::super::net::{MOST, MOST_LOOSE, Net, drawn_key, planted};
use super::reset::{Panics, reset_with};
use super::*;

const LIMIT: Duration = Duration::from_secs(5);
const FAULT: &str = "a fault in the stack ended the connection";

/// A client stack and a server stack over one link, with three connections
/// from the first to the second, in the order of their sockets.
struct Lab {
    server_net: NetStack,
    client_net: NetStack,
    pumps: Vec<tokio::task::JoinHandle<()>>,
    listener: TcpListener,
    streams: Vec<(TcpStream, TcpStream)>,
}

impl Lab {
    async fn new() -> Lab {
        let server = StackConfig { nodelay: true, ..StackConfig::default() };
        let client = StackConfig { local_v4: Ipv4Addr::new(10, 66, 0, 3), ..server.clone() };
        let (server_net, client_net, pumps) = pair(server, client, |_| {});
        let listener = server_net.listen(at(LOCAL_IP, 8480)).await.unwrap();
        let mut lab = Lab { server_net, client_net, pumps, listener, streams: Vec::new() };
        for _ in 0..3 {
            let new = lab.connect().await;
            lab.streams.push(new);
        }
        lab
    }

    async fn connect(&mut self) -> (TcpStream, TcpStream) {
        let mut client = self.client_net.connect(self.listener.local_addr()).await.unwrap();
        tokio::time::timeout(LIMIT, client.established()).await.expect("no handshake").unwrap();
        let server = tokio::time::timeout(LIMIT, self.listener.accept()).await.expect("no accept").unwrap();
        (client, server)
    }

    /// Each connection that stays carries bytes both ways, a new one too, and
    /// the stacks hold no socket of the ones that went.
    async fn goes_on(mut self, panics: [u64; 2]) {
        let new = self.connect().await;
        self.streams.push(new);
        for (client, server) in &mut self.streams {
            for back in [false, true] {
                let (from, to) = if back { (&mut *server, &mut *client) } else { (&mut *client, &mut *server) };
                from.write_all(b"ping").await.unwrap();
                let mut got = [0u8; 4];
                tokio::time::timeout(LIMIT, to.read_exact(&mut got)).await.expect("no data").unwrap();
                assert_eq!(&got, b"ping");
            }
        }
        assert_eq!([&self.server_net, &self.client_net].map(|net| net.stats().panics), panics);
        assert_eq!((self.server_net.stop_reason(), self.client_net.stop_reason()), (None, None));
        let open = self.streams.len() as u64;
        // The listener keeps one socket.
        assert_eq!(settle(&self.server_net, open + 1).await, open + 1, "a socket stays");
        assert_eq!(settle(&self.client_net, open).await, open, "a socket stays");
        super::burst::stop(self.server_net, self.client_net, self.pumps).await;
    }
}

/// Wait until the stack caught `panics` panics.
async fn caught(net: &NetStack, panics: u64) {
    let wait = async {
        while net.stats().panics < panics {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    tokio::time::timeout(LIMIT, wait).await.expect("no panic");
}

async fn read(stream: &mut TcpStream) -> io::Result<usize> {
    tokio::time::timeout(LIMIT, stream.read(&mut [0u8; 64])).await.expect("the read waits for ever")
}

/// A panic at an inbound packet: its connection ends at both ends.
#[tokio::test]
async fn a_panic_at_a_packet_ends_its_connection_only() {
    let mut lab = Lab::new().await;
    let (mut client, mut server) = lab.streams.remove(1);
    client.write_all(planted::PACKET).await.unwrap();
    reset_with(read(&mut server).await, FAULT);
    assert_eq!(read(&mut client).await.unwrap_err().kind(), io::ErrorKind::ConnectionReset, "the peer gets no RST");
    lab.goes_on([1, 0]).await;
}

/// A panic at an outbound packet names no packet that came in: the socket at
/// work tells which connection ends.
#[tokio::test]
async fn a_panic_at_a_send_ends_its_connection_only() {
    let mut lab = Lab::new().await;
    let (mut client, mut server) = lab.streams.remove(1);
    server.write_all(planted::SEND).await.unwrap();
    reset_with(read(&mut server).await, FAULT);
    assert_eq!(read(&mut client).await.unwrap_err().kind(), io::ErrorKind::ConnectionReset, "the peer gets no RST");
    lab.goes_on([1, 0]).await;
}

/// A panic at the look at the timers: the last socket that smoltcp looked at
/// goes. In the client stack, it is the last connection; in the server stack,
/// it is the free listen socket, and the listener gets another one.
#[tokio::test]
async fn a_panic_at_a_timer_ends_one_socket() {
    let mut lab = Lab::new().await;
    let (mut client, mut server) = lab.streams.pop().unwrap();
    server.write_all(planted::TIMER).await.unwrap();
    // The bytes that the app has come before the cause.
    assert_eq!(read(&mut client).await.unwrap(), planted::TIMER.len());
    reset_with(read(&mut client).await, FAULT);
    assert_eq!(read(&mut server).await.unwrap_err().kind(), io::ErrorKind::ConnectionReset, "the peer gets no RST");
    let (client, server) = &mut lab.streams[0];
    client.write_all(planted::TIMER).await.unwrap();
    assert_eq!(read(server).await.unwrap(), planted::TIMER.len());
    lab.goes_on([1, 1]).await;
}

/// The memory of a closed connection waits for the next one. The memory of a
/// connection that a panic ended is gone in the same pass.
#[test]
fn the_memory_of_a_socket_that_a_panic_left_is_not_used_again() {
    use smoltcp::wire::TcpControl;

    use super::peer::{Peer, Segment};
    let both = if cfg!(target_os = "linux") { 2 * LEAST } else { 0 };
    for (text, control, panics, free) in
        [(&b"no panic"[..], TcpControl::Rst, 0, both), (planted::PACKET, TcpControl::None, 1, 0)]
    {
        let config = StackConfig { tcp_buffer: LEAST, ..StackConfig::default() };
        let device = link_device(&config, false);
        let mut lab = super::storm::Lab::over(config, device);
        let (reply, mut listener) = oneshot::channel();
        lab.core.handle(Command::Listen { local: Local::of(at(LOCAL_IP, 80)), reply });
        let _listener = listener.try_recv().unwrap().unwrap();
        let mut peer = Peer::new(lab.into.clone(), lab.out.clone(), at(LOCAL_IP, 80));
        peer.send(TcpControl::Syn, &[]);
        lab.pass(0);
        peer.ack = Some(Segment::parse(&lab.out.pop().expect("no SYN-ACK")).seq + 1);
        assert_eq!(lab.core.rings.free_bytes(), 0);
        peer.send(control, text);
        lab.pass_with_the_net(0);
        let seen = (lab.core.stats.panics.load(Ordering::Relaxed), lab.core.rings.free_bytes());
        assert_eq!(seen, (panics, free), "{}", String::from_utf8_lossy(text));
    }
}

/// A panic at a datagram: the UDP socket loses it, and keeps its port.
#[tokio::test]
async fn a_panic_at_a_datagram_keeps_the_socket() {
    let mut net = NetStack::loopback();
    let mut server = net.bind_udp(at(LOCAL_IP, 5353)).await.unwrap();
    let client = net.bind_udp(at(LOCAL_IP, 5354)).await.unwrap();
    for (panics, text) in [(1, planted::PACKET), (2, planted::SEND)] {
        client.send_to(text, server.local_addr()).await.unwrap();
        caught(&net, panics).await;
        client.send_to(b"ping", server.local_addr()).await.unwrap();
        let mut got = [0u8; 64];
        let (len, _) = tokio::time::timeout(LIMIT, server.recv_from(&mut got)).await.expect("no datagram").unwrap();
        assert_eq!(&got[..len], b"ping");
    }
    assert_eq!((net.stats().panics, net.stop_reason()), (2, None));
    net.shutdown().await;
}

/// Packets that name no socket, each with a panic: the stack drops them.
#[tokio::test]
async fn many_panics_at_packets_do_not_stop_the_stack() {
    let mut net = NetStack::over_link(StackConfig::default());
    let mut listener = net.listen(at(LOCAL_IP, 80)).await.unwrap();
    let mut closed = super::peer::Peer::new(net.link_in(), net.link_out(), at(LOCAL_IP, 81));
    for _ in 0..MOST {
        closed.send(smoltcp::wire::TcpControl::None, planted::PACKET);
    }
    caught(&net, MOST.into()).await;
    net.link_out().clear();
    let mut peer = super::peer::Peer::new(net.link_in(), net.link_out(), at(LOCAL_IP, 80));
    peer.open(false).await;
    peer.send(smoltcp::wire::TcpControl::None, b"ping");
    tokio::time::timeout(LIMIT, listener.accept()).await.expect("no accept").unwrap();
    assert_eq!((net.stats().panics, net.stop_reason()), (MOST.into(), None));
    net.shutdown().await;
}

/// The bounds of a minute: many panics that end with their packet or their
/// socket, few after which nothing went away.
#[test]
fn the_net_breaks_at_its_bounds_in_a_minute() {
    let second = SmolInstant::from_secs;
    for (loose, most) in [(false, MOST), (true, MOST_LOOSE)] {
        let mut net = Net::default();
        for minute in 0..3 {
            for n in 0..most {
                net.count(second(100 + 60 * minute), loose);
                assert_eq!(net.broken, None, "panic {n} of minute {minute}");
            }
        }
        net.count(second(279), loose);
        assert!(net.broken.is_some(), "no bound: loose {loose}");
        // It stays broken.
        net.count(second(900), loose);
        assert!(net.broken.is_some());
    }
}

/// Each one that waits in a stack when `end` ends its reactor, with the cause.
async fn nobody_waits(net: &NetStack, end: impl AsyncFnOnce(), why: &str) {
    let addr = at(LOCAL_IP, 8481);
    let mut listener = net.listen(addr).await.unwrap();
    let mut reads = net.connect(addr).await.unwrap();
    let mut writes = tokio::time::timeout(LIMIT, listener.accept()).await.expect("no accept").unwrap();
    // A peer that does not answer.
    let mut opens = net.connect(at("10.66.0.77".parse().unwrap(), 9)).await.unwrap();
    let mut udp = net.bind_udp(at(LOCAL_IP, 5355)).await.unwrap();
    tokio::time::timeout(LIMIT, reads.established()).await.expect("no handshake").unwrap();
    let mut buffer = [0u8; 16];
    let waiting = async {
        tokio::join!(
            async { listener.accept().await.map(|_| ()) },
            async { reads.read(&mut buffer).await.map(|_| ()) },
            async {
                // The reader takes nothing after its first bytes: a write waits.
                loop {
                    writes.write_all(&[1u8; 64 * 1024]).await?;
                }
            },
            async { opens.established().await },
            async { udp.recv_from(&mut [0u8; 16]).await.map(|_| ()) },
            net.stopped(),
            async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                end().await;
                Ok::<_, io::Error>(())
            },
        )
    };
    let (accept, read, write, open, receive, _, _): (_, _, io::Result<()>, _, _, _, _) =
        tokio::time::timeout(LIMIT, waiting).await.expect("one waits for ever");
    // The first bytes came before the end; the next read has the cause.
    read.unwrap();
    let mut rest = Vec::new();
    let read = tokio::time::timeout(LIMIT, reads.read_to_end(&mut rest)).await.expect("the read waits");
    for (what, result) in [("write", write), ("open", open), ("receive", receive), ("read", read.map(|_| ()))] {
        let err = result.expect_err(what);
        assert_eq!(
            (err.kind(), err.to_string().contains(why)),
            (io::ErrorKind::ConnectionReset, true),
            "{what}: {err}"
        );
    }
    let late = net.connect(addr).await.map(|_| ());
    for (what, result) in [("accept", accept), ("a connect after it", late)] {
        let err = result.expect_err(what);
        assert_eq!((err.kind(), err.to_string().contains(why)), (io::ErrorKind::BrokenPipe, true), "{what}: {err}");
    }
    assert!(net.stop_reason().is_some_and(|reason| reason.contains(why)));
}

/// A panic that comes back and that nothing caused breaks the net: the stack
/// ends at once, and each one that waits gets the cause.
#[tokio::test]
async fn a_net_that_does_not_hold_ends_the_stack_and_nobody_waits() {
    let net = NetStack::over_link(StackConfig::default());
    nobody_waits(&net, async || planted::TIMERS.set(u32::MAX), "again and again").await;
    let looks = u32::MAX - planted::TIMERS.get();
    planted::TIMERS.set(0);
    assert!(looks < 50, "{looks} looks at the timers: a loop");
}

/// A panic that the net does not catch, in the service of the consumer.
#[tokio::test]
async fn a_panic_outside_the_net_ends_the_stack_and_nobody_waits() {
    let net = NetStack::over_link(StackConfig { gateway_service: Some(Arc::new(Panics)), ..StackConfig::default() });
    let client = net.bind_udp(at(LOCAL_IP, 5356)).await.unwrap();
    let ask = async || drop(client.send_to(b"boom", at("10.66.0.1".parse().unwrap(), 53)).await);
    nobody_waits(&net, ask, "a panic").await;
}

/// A panic hook that ends the process, unless the net catches the panic. The
/// test runs alone in a process: the hook belongs to the process.
#[tokio::test]
async fn a_panic_hook_can_ask_the_net() {
    if std::env::var_os("ALONE").is_none() {
        for (case, code) in [("caught", 0), ("not caught", 97)] {
            let name = "stack::tests::net::a_panic_hook_can_ask_the_net";
            let mut alone = std::process::Command::new(std::env::current_exe().unwrap());
            let out = alone.args([name, "--exact", "--nocapture"]).env("ALONE", case).output().unwrap();
            assert_eq!(out.status.code(), Some(code), "{case}: {}", String::from_utf8_lossy(&out.stderr));
        }
        return;
    }
    std::panic::set_hook(Box::new(|_| {
        if !crate::panic_is_caught() {
            std::process::exit(97);
        }
    }));
    assert!(!crate::panic_is_caught());
    let mut lab = Lab::new().await;
    for (mark, at_server) in [(planted::PACKET, false), (planted::SEND, true)] {
        let (mut client, mut server) = lab.streams.remove(0);
        let from = if at_server { &mut server } else { &mut client };
        from.write_all(mark).await.unwrap();
        reset_with(read(&mut server).await, FAULT);
        assert!(!crate::panic_is_caught(), "the net does not leave the thread");
    }
    lab.goes_on([2, 0]).await;
    if std::env::var_os("ALONE").is_some_and(|case| case == "not caught") {
        panic!("the hook ends the process here");
    }
}

/// The key of an interface has each byte of the random source. A system that
/// gives none leaves the seed (T-4567).
#[test]
fn the_key_of_an_interface_comes_from_the_random_source() {
    struct Source(bool);
    impl Entropy for Source {
        fn fill(&mut self, buf: &mut [u8]) -> Result<(), NoRandom> {
            buf.iter_mut().zip(1..).for_each(|(byte, n)| *byte = n);
            self.0.then_some(()).ok_or(NoRandom)
        }
    }
    assert_eq!(drawn_key(&mut Source(true), 7), [0x0807_0605_0403_0201, 0x100f_0e0d_0c0b_0a09]);
    assert_eq!(drawn_key(&mut Source(false), 7), [7, !7]);
}
