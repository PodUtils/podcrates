//! Each way in which a session ends while a sender waits for the window of
//! an upload (`?taken=frame`), and what wakes the sender there.
//!
//! The clock is paused, and it moves when each task waits: a wakeup that is
//! missing then shows as time that passed. So each test holds the time of the
//! end too, and not the end alone.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use pod_ws::frame::{OPCODE_BINARY, OPCODE_CLOSE};
use pod_ws::session::{RelaySession, close_code_and_reason};
use pod_ws::{SessionError, server, taken};
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream, ReadBuf};
use tokio::task::JoinHandle;
use tokio::time::Instant;

const WINDOW: usize = 3 << 20;
const CHUNK: usize = 32 * 1024;
/// The bound of one write.
const WRITE: Duration = Duration::from_secs(60);
const LIMIT: Duration = Duration::from_secs(3600);

type Session<S> = Arc<RelaySession<S>>;
type Sender = JoinHandle<Result<(), SessionError>>;

/// A session over `stream` whose relay said a window of [`WINDOW`].
fn session<S: AsyncRead + AsyncWrite>(stream: S) -> RelaySession<S> {
    let (_, offer) = taken::ask("/connect/target.test/22", "made-up-token");
    RelaySession::new(stream, Vec::new(), None, WRITE).with_taken(offer.answered(Some("3145728")))
}

/// Fill the window of `session`: the next send waits.
async fn fill<S: AsyncRead + AsyncWrite>(session: &RelaySession<S>) {
    for _ in 0..WINDOW / CHUNK {
        session.send_binary(&[7; CHUNK]).await.unwrap();
    }
}

/// A session whose window is full, and the far end that never counts.
async fn full() -> (Session<DuplexStream>, RelaySession<DuplexStream>) {
    let (near, far) = tokio::io::duplex(2 * WINDOW);
    let session = session(near);
    fill(&session).await;
    (Arc::new(session), server::session(far, Vec::new(), None))
}

/// A send in a task of its own, which waits for the window.
async fn waiting<S: AsyncRead + AsyncWrite + Send + 'static>(session: &Session<S>) -> Sender {
    let sender = session.clone();
    let mut send = tokio::spawn(async move { sender.send_binary(b"one more").await });
    let early = tokio::time::timeout(Duration::from_secs(300), &mut send).await;
    assert!(early.is_err(), "a full window is no error and no end: {early:?}");
    send
}

/// A reader in a task of its own, which holds the socket.
async fn reading<S: AsyncRead + AsyncWrite + Send + 'static>(
    session: &Session<S>,
) -> JoinHandle<Result<pod_ws::Frame, SessionError>> {
    let reader = session.clone();
    let read = tokio::spawn(async move { reader.read_frame().await });
    tokio::time::sleep(Duration::from_millis(1)).await;
    read
}

/// `send` ends with an error, and no time passes until then.
async fn ends_now(send: Sender, how: &str) {
    let start = Instant::now();
    let sent = tokio::time::timeout(LIMIT, send).await.unwrap_or_else(|_| panic!("{how}: a hang")).unwrap();
    assert!(sent.is_err(), "{how}: the bytes cannot have gone");
    assert_eq!(start.elapsed(), Duration::ZERO, "{how}: a timer ended the wait, and no wakeup");
}

/// The Close of this side. It wakes the senders itself: one that reads the
/// socket, one behind a reader, and the one behind each in the line. It
/// waits for no window, and each byte before it goes.
#[tokio::test(start_paused = true)]
async fn a_close_of_the_client_waits_for_nothing() {
    for reads in [false, true] {
        let (session, relay) = full().await;
        let read = if reads { Some(reading(&session).await) } else { None };
        let (first, second) = (waiting(&session).await, waiting(&session).await);
        let start = Instant::now();
        session.send_close(1000, "").await.unwrap();
        assert_eq!(start.elapsed(), Duration::ZERO, "the Close waits for nothing");
        ends_now(first, "the first sender").await;
        ends_now(second, "the second sender").await;
        let mut came = 0;
        loop {
            let f = relay.read_frame().await.unwrap();
            if f.opcode == OPCODE_CLOSE {
                break;
            }
            came += f.payload.len();
        }
        assert_eq!(came, WINDOW, "each byte before the Close, and none after it");
        if let Some(read) = read {
            assert_eq!(read.await.unwrap().unwrap().opcode, OPCODE_CLOSE, "the relay's answer");
        }
    }
}

/// The Close of the relay, and the end of its connection. The one who reads
/// the socket wakes the senders: a reader, or the sender itself. The reader
/// still hears how the session ended.
#[tokio::test(start_paused = true)]
async fn a_relay_that_goes_while_the_window_is_full_ends_the_wait() {
    for (reads, closes) in [(false, false), (true, false), (false, true), (true, true)] {
        let how = format!("reads {reads}, closes {closes}");
        let (session, relay) = full().await;
        let read = if reads { Some(reading(&session).await) } else { None };
        let send = waiting(&session).await;
        if closes {
            relay.send_close(1001, "relay restarting").await.unwrap();
        } else {
            drop(relay);
        }
        ends_now(send, &how).await;
        let read = async {
            match read {
                Some(read) => read.await.unwrap(),
                None => session.read_frame().await,
            }
        };
        match tokio::time::timeout(LIMIT, read).await.expect("the reader hangs") {
            Ok(f) => assert!(closes && f.opcode == OPCODE_CLOSE, "{how}: {f:?}"),
            Err(e) => assert!(!closes && matches!(e, SessionError::ClosedWithoutClose(_)), "{how}: {e:?}"),
        }
    }
}

/// A connection whose way in is silent for ever. Its way out takes each
/// byte, until it fails (1), or takes nothing (2).
struct Silent(Arc<AtomicU8>);

impl AsyncRead for Silent {
    fn poll_read(self: Pin<&mut Self>, _: &mut Context<'_>, _: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Poll::Pending
    }
}

impl AsyncWrite for Silent {
    fn poll_write(self: Pin<&mut Self>, _: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        match self.0.load(Ordering::SeqCst) {
            0 => Poll::Ready(Ok(bytes.len())),
            1 => Poll::Ready(Err(io::ErrorKind::BrokenPipe.into())),
            _ => Poll::Pending,
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

/// A way out that is dead while the way in says nothing. The write that
/// finds it wakes the senders: here a Ping, at its error or at its bound.
#[tokio::test(start_paused = true)]
async fn a_dead_way_out_ends_the_wait_though_the_way_in_is_silent() {
    for (state, after) in [(1, Duration::ZERO), (2, WRITE)] {
        let out = Arc::new(AtomicU8::new(0));
        let session = Arc::new(session(Silent(out.clone())));
        fill(&session).await;
        let send = waiting(&session).await;
        out.store(state, Ordering::SeqCst);
        let start = Instant::now();
        assert!(session.send_ping(b"there?").await.is_err(), "{state}");
        assert!(start.elapsed() >= after && start.elapsed() < after + Duration::from_secs(1), "{:?}", start.elapsed());
        ends_now(send, "a dead way out").await;
    }
}

/// The liveness watch. Its verdict wakes the senders, as a link that is
/// silent both ways wakes nobody.
#[tokio::test(start_paused = true)]
async fn the_verdict_of_the_liveness_watch_ends_the_wait() {
    let (session, relay) = full().await;
    let relay = tokio::spawn(async move {
        // It answers the first Ping, and is then silent on a live connection.
        let answers = async { while relay.read_frame().await.is_ok() {} };
        let _ = tokio::time::timeout(Duration::from_secs(15), answers).await;
        std::future::pending::<()>().await;
        drop(relay);
    });
    let watched = session.clone();
    let watch = tokio::spawn(async move { watched.watch_liveness(Duration::from_secs(10), 3).await });
    let sender = session.clone();
    let send = tokio::spawn(async move { sender.send_binary(b"one more").await });
    let dead = tokio::time::timeout(LIMIT, watch).await.expect("no verdict").unwrap();
    assert!(matches!(dead, SessionError::Dead(_)), "{dead:?}");
    ends_now(send, "the watch").await;
    relay.abort();
}

/// The reader goes while a sender waits behind it. The free socket wakes the
/// sender, which reads on itself: a count lets it go, and an end ends it.
#[tokio::test(start_paused = true)]
async fn a_reader_that_is_dropped_leaves_the_socket_to_the_sender() {
    for counts in [true, false] {
        let (session, relay) = full().await;
        let read = reading(&session).await;
        let send = waiting(&session).await;
        read.abort();
        assert!(read.await.unwrap_err().is_cancelled());
        if !counts {
            drop(relay);
            ends_now(send, "the end of the relay").await;
            continue;
        }
        relay.send_text(r#"{"type":"taken","bytes":65536}"#).await.unwrap();
        let start = Instant::now();
        tokio::time::timeout(LIMIT, send).await.expect("a hang").unwrap().expect("room for the bytes");
        assert_eq!((start.elapsed(), session.taken()), (Duration::ZERO, Some(65536)));
    }
}

/// A send that its caller drops while it waits for the window, or before a
/// byte of its frame went, is as never sent: a relay that counts it is at
/// fault, and the next message goes whole.
#[tokio::test(start_paused = true)]
async fn a_cancelled_send_counts_for_nothing() {
    let (session, relay) = full().await;
    let dropped = tokio::time::timeout(Duration::from_secs(1), session.send_binary(&[1; 1000])).await;
    assert!(dropped.is_err(), "the window is full");
    relay.send_text(&format!(r#"{{"type":"taken","bytes":{}}}"#, WINDOW + 1)).await.unwrap();
    assert!(matches!(session.read_frame().await, Err(SessionError::Protocol(_))), "a count of the dropped bytes");

    // The connection holds the first frame (its head is 8 bytes), and no
    // byte of a second one.
    let (near, far) = tokio::io::duplex(1008);
    let (session, relay) = (self::session(near), server::session(far, Vec::new(), None));
    session.send_binary(&[1; 1000]).await.unwrap();
    let dropped = tokio::time::timeout(Duration::from_secs(1), session.send_binary(&[2; 1000])).await;
    assert!(dropped.is_err(), "the connection is full");
    for payload in [vec![1; 1000], vec![3; 500]] {
        if payload[0] == 3 {
            session.send_binary(&payload).await.expect("no part of a frame is in the way");
        }
        let f = relay.read_frame().await.expect("whole frames");
        assert!(f.opcode == OPCODE_BINARY && f.payload == payload, "{} bytes", f.payload.len());
    }
    relay.send_text(r#"{"type":"taken","bytes":1501}"#).await.unwrap();
    assert!(matches!(session.read_frame().await, Err(SessionError::Protocol(_))), "1500 bytes went");
}

/// A send that its caller drops in the middle of a frame: the peer would
/// read the next frame as the rest of it, so none goes.
#[tokio::test(start_paused = true)]
async fn a_send_that_is_cut_in_its_frame_ends_the_way_out() {
    let (near, _far) = tokio::io::duplex(100);
    let session = session(near);
    let dropped = tokio::time::timeout(Duration::from_secs(1), session.send_binary(&[1; 1000])).await;
    assert!(dropped.is_err(), "the connection is full");
    let start = Instant::now();
    assert!(matches!(session.send_ping(b"p").await, Err(SessionError::WriteStalled(_))));
    assert_eq!(start.elapsed(), Duration::ZERO, "it says so at once");
}

/// A count that is wrong ends the session with 1002, for the reader and for
/// the sender that waits.
#[tokio::test(start_paused = true)]
async fn a_count_that_lies_ends_the_session_with_1002() {
    let good = r#"{"type":"taken","bytes":65536}"#;
    for lie in [r#"{"type":"taken","bytes":65535}"#, r#"{"type":"taken","bytes":3145729}"#, r#"{"type":"taken"}"#] {
        let (session, relay) = full().await;
        relay.send_text(good).await.unwrap();
        relay.send_text(r#"{"type":"later","bytes":1}"#).await.unwrap();
        relay.send_text(lie).await.unwrap();
        let read = tokio::time::timeout(LIMIT, session.read_frame()).await.expect("a hang");
        assert!(matches!(&read, Err(SessionError::Protocol(why)) if why.contains("taken")), "{lie}: {read:?}");
        assert_eq!(session.taken(), Some(65536), "{lie}: the last good count");
        assert!(session.send_binary(b"more").await.is_err(), "{lie}");
        let close = loop {
            let f = relay.read_frame().await.unwrap();
            if f.opcode == OPCODE_CLOSE {
                break close_code_and_reason(&f.payload).0;
            }
        };
        assert_eq!(close, Some(1002), "{lie}");
    }
}
