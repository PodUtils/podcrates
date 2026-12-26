//! What the app holds of a connection: a bound in bytes, few events for many
//! bytes, a read that takes what is there, and the end after the bytes.

use super::*;

/// The largest MTU, and a socket buffer of 1 MiB.
pub(super) fn large() -> StackConfig {
    StackConfig { mtu: 65520, tcp_buffer: 1024 * 1024, ..StackConfig::default() }
}

/// A connected pair of streams over a link of two stacks: the one that
/// connects, and the one that the listener accepted.
pub(super) struct Two {
    pub(super) server_net: NetStack,
    pub(super) client_net: NetStack,
    pub(super) pumps: Vec<tokio::task::JoinHandle<()>>,
    pub(super) client: TcpStream,
    pub(super) server: TcpStream,
}

pub(super) async fn two(config: StackConfig) -> Two {
    let other = StackConfig { local_v4: Ipv4Addr::new(10, 66, 0, 3), ..config.clone() };
    let (server_net, client_net, pumps) = pair(config, other, |_| {});
    let addr = at(LOCAL_IP, 8450);
    let mut listener = server_net.listen(addr).await.unwrap();
    let mut client = client_net.connect(addr).await.unwrap();
    client.established().await.unwrap();
    let server = tokio::time::timeout(Duration::from_secs(3), listener.accept()).await.expect("no accept").unwrap();
    Two { server_net, client_net, pumps, client, server }
}

impl Two {
    pub(super) async fn stop(self) {
        super::burst::stop(self.server_net, self.client_net, self.pumps).await;
    }
}

/// The bytes that `stream` holds.
fn held(stream: &TcpStream) -> usize {
    stream.held.bytes()
}

/// Wait at most 5 s until `done` is true.
async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(tokio::time::Instant::now() < deadline, "{what}: not in 5 s");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

/// An app that reads nothing holds at most `APP_BYTES`, in few events; the
/// other bytes stay in the socket. Its reads then fill their buffer, and the
/// stream has each byte.
#[tokio::test]
async fn an_app_that_reads_nothing_holds_a_bound_of_bytes_in_few_events() {
    let mut two = two(large()).await;
    let sent: Vec<u8> = (0..2 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect();
    let (mut server, data) = (two.server, sent.clone());
    let writer = tokio::spawn(async move {
        server.write_all(&data).await.unwrap();
        server
    });
    // The socket is full behind the app: 1 MiB crossed the link, and more.
    let net = &two.client_net;
    until("1 MiB on the link", || net.device_stats().rx_bytes > (1024 * 1024 + APP_BYTES / 2) as u64).await;
    until("the app holds its bound", || held(&two.client) >= APP_BYTES).await;
    assert!(held(&two.client) <= APP_BYTES, "the app holds {} bytes", held(&two.client));
    // One event is one allocation and one message: with pieces of 4 KiB,
    // these are 64.
    let events = two.client.read_rx.len();
    assert!(events <= 8, "{events} events for {APP_BYTES} bytes");
    let mut got = Vec::new();
    let mut buffer = vec![0u8; 64 * 1024];
    for _ in 0..APP_BYTES / buffer.len() {
        let n = two.client.read(&mut buffer).await.unwrap();
        assert_eq!(n, buffer.len(), "a read left bytes that were there");
        got.extend_from_slice(&buffer[..n]);
    }
    while got.len() < sent.len() {
        let n = two.client.read(&mut buffer).await.unwrap();
        assert!(n > 0, "the end after {} bytes", got.len());
        got.extend_from_slice(&buffer[..n]);
    }
    assert!(got == sent, "the stream has other bytes");
    two.server = writer.await.unwrap();
    two.stop().await;
}

/// A read takes each event that waits and does not wait for more, also for
/// one byte. A stream with no byte keeps no buffer.
#[tokio::test]
async fn a_read_takes_what_is_there_and_an_idle_stream_keeps_no_buffer() {
    let mut two = two(StackConfig { nodelay: true, ..large() }).await;
    let mut buffer = vec![0u8; 64 * 1024];
    for (writes, size) in [(10, 100), (1, 1), (40, 1), (3, 20_000)] {
        for _ in 0..writes {
            two.server.write_all(&vec![7u8; size]).await.unwrap();
            tokio::task::yield_now().await;
        }
        until("the bytes are there", || held(&two.client) == writes * size).await;
        let read = tokio::time::timeout(Duration::from_secs(3), two.client.read(&mut buffer)).await;
        assert_eq!(read.expect("the read waits for more").unwrap(), writes * size);
        assert_eq!((held(&two.client), two.client.read_buf.capacity()), (0, 0), "an idle stream keeps a buffer");
    }
    two.stop().await;
}

/// A read that finds the end behind its bytes gives the bytes; the next read
/// gives the end: a clean one, or the reset.
#[tokio::test]
async fn the_end_comes_in_the_read_after_the_bytes() {
    for reset in [false, true] {
        let mut two = two(large()).await;
        two.server.write_all(&[7u8; 100]).await.unwrap();
        until("the bytes are there", || held(&two.client) == 100).await;
        if reset {
            two.server.abort();
        } else {
            two.server.shutdown();
        }
        until("the end is there", || two.client.read_rx.len() == 2).await;
        let mut buffer = [0u8; 4096];
        assert_eq!(two.client.read(&mut buffer).await.unwrap(), 100);
        let end = two.client.read(&mut buffer).await.map_err(|err| err.kind());
        assert_eq!(end, if reset { Err(io::ErrorKind::ConnectionReset) } else { Ok(0) });
        two.stop().await;
    }
}

/// A transfer of 16 MiB each way uses its buffers again: the packets, the
/// events and the bytes of the app. After it, an idle stack gives them back.
#[tokio::test]
async fn a_transfer_uses_its_buffers_again_and_gives_them_back() {
    let mut two = two(large()).await;
    // The pump of a consumer: it takes each packet in from the pool of its
    // stack, and gives it back after it left.
    two.pumps.drain(..).for_each(|pump| pump.abort());
    for (from, to) in [(&two.server_net, &two.client_net), (&two.client_net, &two.server_net)] {
        let (out, old, into, new) = (from.link_out(), from.buffers(), to.link_in(), to.buffers());
        two.pumps.push(tokio::spawn(async move {
            loop {
                let packet = out.recv().await;
                into.push(new.copy(&packet));
                old.give(packet);
            }
        }));
    }
    let made = |two: &Two| two.server_net.buffers().made() + two.client_net.buffers().made();
    let data = vec![7u8; 64 * 1024];
    let mut buffer = vec![0u8; 64 * 1024];
    let mut first = 0;
    for round in 0..2 {
        for _ in 0..256 {
            let (sent, got) = tokio::join!(two.server.write_all(&data), two.client.read_exact(&mut buffer));
            sent.unwrap();
            got.unwrap();
        }
        if round == 0 {
            first = made(&two);
        }
    }
    // 512 events, 512 writes and about as many packets go through the pool.
    let last = made(&two);
    assert!(last <= 100 && last - first <= 20, "{first} buffers in the first 16 MiB, then {last}");
    let free = |two: &Two| two.server_net.buffers().free_bytes() + two.client_net.buffers().free_bytes();
    until("the idle stacks give the memory back", || free(&two) == 0).await;
    two.stop().await;
}
