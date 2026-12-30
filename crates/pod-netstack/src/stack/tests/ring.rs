//! The memory of the large socket buffers: it grows with use, a closed
//! connection leaves it for the next one up to a bound, and no app sees the
//! bytes of another connection. Each test of the streams runs on both forms:
//! the ranges of Linux, and the heap of the other systems.

use super::held::{large, two};
use super::*;

/// Run `test` with the ranges of this system, then with the heap.
async fn both_forms<F: Future<Output = ()>>(test: impl Fn(bool) -> F) {
    for plain in [false, true] {
        PLAIN.set(plain);
        test(cfg!(target_os = "linux") && !plain).await;
    }
    PLAIN.set(false);
}

/// A new connection of `client` to the listener.
async fn connected(client: &NetStack, listener: &mut TcpListener) -> (TcpStream, TcpStream) {
    let mut stream = client.connect(listener.local_addr()).await.unwrap();
    stream.established().await.unwrap();
    (stream, listener.accept().await.unwrap())
}

/// The bound of one stream guards a hang. Miri runs the code some thousand
/// times slower.
const LIMIT: Duration = Duration::from_secs(if cfg!(miri) { 3600 } else { 20 });

async fn carry(from: &mut TcpStream, to: &mut TcpStream, sent: &[u8]) {
    let mut got = vec![0u8; sent.len()];
    let work = async { tokio::join!(from.write_all(sent), to.read_exact(&mut got)) };
    let (wrote, read) = tokio::time::timeout(LIMIT, work).await.expect("the stream stands");
    wrote.unwrap();
    read.unwrap();
    assert!(got == sent, "the stream has other bytes");
}

/// The next connection takes the memory of a closed one. That memory is full
/// of the bytes of the closed connection, and a lost segment leaves a gap in
/// the receive buffer: the app reads the bytes of its own connection only.
#[tokio::test]
async fn a_connection_never_sees_the_bytes_of_the_one_before_it() {
    both_forms(|ranges| async move {
        // The packets with data to the client until one gets lost: the ones
        // behind it wait at a gap of the receive buffer.
        let left = Arc::new(AtomicUsize::new(0));
        let counter = left.clone();
        let lose = move |packet: &[u8]| {
            packet.len() > 600
                && counter.try_update(Ordering::Relaxed, Ordering::Relaxed, |left| left.checked_sub(1)) == Ok(1)
        };
        // Miri takes the smallest buffer that has a range of its own.
        let tcp_buffer = if cfg!(miri) { LEAST } else { 1024 * 1024 };
        let config = StackConfig { tcp_buffer, ..StackConfig::default() };
        let (server_net, client_net, gate, pumps) = super::burst::gated(config, lose);
        gate.notify_one();
        let mut listener = server_net.listen(at(LOCAL_IP, 8452)).await.unwrap();
        for round in 0..3u8 {
            let (mut client, mut server) = connected(&client_net, &mut listener).await;
            // The first connection fills the buffers with one byte.
            let sizes: &[usize] = if round == 0 { &[tcp_buffer * 3 / 2] } else { &[40_000] };
            for &size in sizes {
                left.store(3, Ordering::Relaxed);
                carry(&mut client, &mut server, &vec![0xa0 + round; size]).await;
                carry(&mut server, &mut client, &vec![0xb0 + round; size]).await;
            }
            drop((client, server));
            // The listen socket stays.
            assert_eq!(settle(&server_net, 1).await, 1);
        }
        let reused = server_net.stats().buffers_reused;
        assert_eq!(reused > 0, ranges, "{reused} buffers used again");
        super::burst::stop(server_net, client_net, pumps).await;
    })
    .await;
}

/// The free memory has a bound, an unused range goes after some passes, and
/// a small buffer never gets one.
#[test]
fn the_free_ranges_have_a_bound_and_go_with_no_use() {
    let rings = Rings::default();
    let size = 1024 * 1024;
    drop(rings.take(32 * 1024));
    assert_eq!(rings.free_bytes(), 0, "a small buffer has a range");
    let taken: Vec<_> = (0..40).map(|_| rings.take(size)).collect();
    assert_eq!(rings.free_bytes(), 0);
    drop(taken);
    let most = if cfg!(target_os = "linux") { MOST_FREE } else { 0 };
    assert_eq!(rings.free_bytes(), most, "the free ranges have another bound");
    // Another size takes none of them.
    let other = rings.take(2 * size);
    assert_eq!((rings.free_bytes(), rings.reused()), (most, 0));
    drop(other);
    rings.trim();
    drop(rings.take(size));
    assert_eq!(rings.reused(), u64::from(most > 0));
    rings.trim();
    rings.trim();
    assert!(rings.free_bytes() <= 2 * size, "{} free bytes with no use", rings.free_bytes());
    rings.trim();
    assert_eq!(rings.free_bytes(), 0, "an idle stack keeps ranges");
}

#[test]
fn a_closed_default_socket_returns_its_heap_buffers() {
    for size in [StackConfig::default().tcp_buffer, usize::from(u16::MAX)] {
        let rings = Rings::default();
        drop(rings.take(size));
        assert_eq!(rings.free_bytes(), 2 * size);
        let buffers = rings.take(size);
        assert_eq!(rings.reused(), 1);
        rings.discard(true);
        drop(buffers);
        assert_eq!(rings.free_bytes(), 0);
    }
}

/// The buffers of a socket own their memory: it stays while one lives, also
/// after the stack is gone, and comes back in full. The memory of a socket that
/// a panic left does not come back.
#[test]
fn a_buffer_owns_its_memory() {
    let rings = Rings::default();
    let size = LEAST;
    let range = if cfg!(target_os = "linux") { size } else { 0 };
    let [mut receive, send] = rings.take(size);
    drop(send);
    assert_eq!(rings.free_bytes(), range);
    let [mut one, two] = rings.take(size);
    for (buffer, byte) in [(&mut receive, 1), (&mut one, 2)] {
        assert_eq!(buffer.enqueue_slice(&vec![byte; size]), size);
    }
    assert!(receive.dequeue_many(size).iter().all(|byte| *byte == 1), "two buffers share a range");
    assert!(one.dequeue_many(size).iter().all(|byte| *byte == 2));
    rings.discard(true);
    drop((one, two));
    rings.discard(false);
    assert_eq!(rings.free_bytes(), 0, "the memory of a broken socket comes back");
    drop(rings);
    // The last buffer outlives the stack.
    assert_eq!((receive.enqueue_slice(&[3; 100]), receive.dequeue_many(100)[99]), (100, 3));
}

/// 1 MiB buffers in both forms: a stream carries more than its buffer each
/// way, and the connections leave no socket.
#[tokio::test]
async fn a_large_buffer_carries_a_stream_in_both_forms() {
    both_forms(|_| async {
        let mut two = two(large()).await;
        let size = if cfg!(miri) { 256 * 1024 } else { 3 * 1024 * 1024u32 };
        let sent: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        carry(&mut two.client, &mut two.server, &sent).await;
        carry(&mut two.server, &mut two.client, &sent).await;
        two.stop().await;
    })
    .await;
}

/// 300 open connections with buffers of 1 MiB cost little before their use:
/// all of their buffers are 1.2 GiB. The test runs alone in a process: it
/// reads the memory of the process.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn an_open_connection_costs_the_pages_that_it_used() {
    if std::env::var_os("ALONE").is_none() {
        let name = "stack::tests::ring::an_open_connection_costs_the_pages_that_it_used";
        let mut alone = std::process::Command::new(std::env::current_exe().unwrap());
        let out = alone.args([name, "--exact", "--nocapture"]).env("ALONE", "1").output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && text.contains("1 passed"), "{text}{}", String::from_utf8_lossy(&out.stderr));
        return;
    }
    let resident = || {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let line = status.lines().find_map(|line| line.strip_prefix("RssAnon:")).unwrap();
        line.trim().trim_end_matches(" kB").parse::<usize>().unwrap() * 1024
    };
    let mut net = NetStack::loopback_with(large());
    let mut listener = net.listen(at(LOCAL_IP, 8451)).await.unwrap();
    let before = resident();
    let mut open = Vec::new();
    for _ in 0..300 {
        open.push(connected(&net, &mut listener).await);
    }
    let cost = resident().saturating_sub(before);
    assert!(cost < 40 * 1024 * 1024, "300 open connections cost {cost} bytes");
    drop(open);
    assert_eq!(settle(&net, 1).await, 1);
    net.shutdown().await;
}
