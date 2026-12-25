//! A target that acknowledges nothing, a slow one, and one with no count:
//! streams in memory with the clock paused, and one real socket.

use std::sync::{Arc, Mutex};

use tokio::io::AsyncWriteExt as _;

use super::*;

const LIMIT: Duration = Duration::from_secs(80);

/// The send buffer of a host in front of a target: it never wakes a writer.
#[derive(Default)]
struct Buffer {
    /// The bytes that the next pushes take, one item for each push.
    room: Vec<usize>,
    /// The bytes that the target did not acknowledge.
    queued: u64,
    /// The system tells `queued`.
    tells: bool,
}

#[derive(Clone, Default)]
struct Target(Arc<Mutex<Buffer>>);

impl Target {
    fn new(room: Vec<usize>, tells: bool) -> Target {
        Target(Arc::new(Mutex::new(Buffer { room, queued: 0, tells })))
    }
}

impl AsyncRead for Target {
    fn poll_read(self: Pin<&mut Self>, _: &mut Context<'_>, _: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Poll::Pending
    }
}

impl AsyncWrite for Target {
    fn poll_write(self: Pin<&mut Self>, _: &mut Context<'_>, _: &[u8]) -> Poll<io::Result<usize>> {
        Poll::Pending
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

impl Up for Target {
    fn push(&self, bytes: &[u8]) -> io::Result<usize> {
        let mut buffer = self.0.lock().unwrap();
        let took = buffer.room.pop().unwrap_or(0).min(bytes.len());
        buffer.queued += took as u64;
        if took == 0 { Err(io::ErrorKind::WouldBlock.into()) } else { Ok(took) }
    }

    fn queued(&self) -> Option<u64> {
        let buffer = self.0.lock().unwrap();
        buffer.tells.then_some(buffer.queued)
    }
}

/// The time until a write of many bytes to `target` fails as stalled.
async fn stalls(target: Target) -> Duration {
    let (start, held) = (Instant::now(), Held::default());
    let failed = Watched::new(target, LIMIT, &held).write_all(&[7; 1 << 20]).await.unwrap_err();
    assert_eq!(failed.kind(), io::ErrorKind::TimedOut);
    assert!(!held.waits());
    start.elapsed()
}

/// The send buffer of this host takes a part at each look, and the target
/// acknowledges nothing: the parts give the target no more time.
#[tokio::test(start_paused = true)]
async fn room_in_the_own_buffer_is_no_byte_of_the_target() {
    let took = stalls(Target::new(vec![100; 1000], true)).await;
    assert!(took >= LIMIT && took <= LIMIT + LOOK * 3, "{took:?}");
}

/// Where the system does not tell what the target acknowledged, the buffer
/// is full after some looks, and the time counts from there.
#[tokio::test(start_paused = true)]
async fn a_target_with_no_count_stalls_once_the_buffer_is_full() {
    let took = stalls(Target::new(vec![100; 5], false)).await;
    assert!(took >= LIMIT && took <= LIMIT + LOOK * 7, "{took:?}");
}

/// A target that acknowledges one byte before each end of the limit is slow:
/// it is not cut, also when the buffer has no room for a new part.
#[tokio::test(start_paused = true)]
async fn a_target_that_acknowledges_slowly_is_not_cut() {
    let target = Target::new(vec![100], true);
    let far = target.clone();
    let task = tokio::spawn(stalls(target));
    for _ in 0..50 {
        tokio::time::sleep(LIMIT - LOOK * 3).await;
        far.0.lock().unwrap().queued -= 1;
        assert!(!task.is_finished());
    }
    let last = Instant::now();
    task.await.unwrap();
    assert!(last.elapsed() >= LIMIT, "{:?}", last.elapsed());
}

/// A target that has each byte of this host does not stall: the bytes wait
/// in the memory of this program alone.
#[tokio::test(start_paused = true)]
async fn a_target_with_nothing_queued_does_not_stall() {
    let held = Held::default();
    let mut up = Watched::new(Target::new(Vec::new(), true), LIMIT, &held);
    let waited = tokio::time::timeout(LIMIT * 10, up.write_all(&[7; 9])).await;
    assert!(waited.is_err() && held.waits(), "{waited:?}");
}

/// A real target that reads nothing, while the send buffer of this host gets
/// new room before each end of the limit: the write still ends in its time.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn new_room_in_the_buffer_of_a_socket_does_not_restart_the_clock() {
    pod_testkit::need_loopback!();
    const ROUNDS: usize = 24;
    let listener = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
    listener.set_recv_buffer_size(4096).unwrap();
    listener.bind(&std::net::SocketAddr::from(([127, 0, 0, 1], 0)).into()).unwrap();
    listener.listen(1).unwrap();
    let at = listener.local_addr().unwrap().as_socket().unwrap();
    let tcp = TcpStream::connect(at).await.unwrap();
    let (_unread, _) = listener.accept().unwrap();
    let buffer = socket2::SockRef::from(&tcp).try_clone().unwrap();
    buffer.set_send_buffer_size(8192).unwrap();
    let task = tokio::spawn(async move {
        let held = Held::default();
        let mut up = Watched::new(tcp, Duration::from_secs(2), &held);
        let done = up.write_all(&vec![7; 32 << 20]).await;
        done.unwrap_err().kind()
    });
    let mut rounds = 0;
    while !task.is_finished() && rounds < ROUNDS {
        tokio::time::sleep(Duration::from_millis(500)).await;
        rounds += 1;
        buffer.set_send_buffer_size(8192 + rounds * 4096).unwrap();
    }
    assert!(rounds < ROUNDS, "each new room gave the target more time");
    assert_eq!(task.await.unwrap(), io::ErrorKind::TimedOut);
}
