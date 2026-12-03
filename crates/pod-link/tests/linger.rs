//! The bounded delay of the writer (`Settings::linger`, T-1966,
//! PodUtils/podnet#827): small `DATA` writes inside the delay share one
//! write to the carrier; the end of a stream, a writer that waits for
//! credit and the bound send at once; a delay of 0 adds no wait.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use pod_link::{Link, Role, Settings, SettingsError};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream, ReadBuf};
use tokio::time::{Instant, sleep, timeout};

/// A carrier that counts the writes that took bytes.
struct Counted {
    io: DuplexStream,
    writes: Arc<AtomicUsize>,
}

impl AsyncRead for Counted {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_read(cx, buf)
    }
}

impl AsyncWrite for Counted {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        let r = Pin::new(&mut self.io).poll_write(cx, bytes);
        if matches!(r, Poll::Ready(Ok(n)) if n > 0) {
            self.writes.fetch_add(1, Ordering::SeqCst);
        }
        r
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}

/// A dialer with `linger` over a counted carrier, and a listener with the
/// default settings.
fn pair(linger: Duration) -> (Link, Link, Arc<AtomicUsize>) {
    let (near, far) = tokio::io::duplex(4 << 20);
    let writes = Arc::new(AtomicUsize::new(0));
    let settings = Settings { linger, ..Settings::default() };
    let dialer = Link::new(Counted { io: near, writes: writes.clone() }, Role::Dialer, settings).unwrap();
    let listener = Link::new(far, Role::Listener, Settings::default()).unwrap();
    (dialer, listener, writes)
}

/// The bytes of the first stream that `listener` accepts, to its end.
fn drain(listener: Link) -> tokio::task::JoinHandle<Vec<u8>> {
    tokio::spawn(async move {
        let mut stream = listener.accept().await.unwrap();
        let mut got = Vec::new();
        stream.read_to_end(&mut got).await.unwrap();
        drop(listener);
        got
    })
}

/// The writes to the carrier for `count` writes of 16 bytes, each one
/// followed by `pause`, on one stream.
async fn writes_to_the_carrier(linger: Duration, pause: Duration, count: usize) -> usize {
    let (dialer, listener, writes) = pair(linger);
    let reader = drain(listener);
    let mut stream = dialer.open().unwrap();
    for i in 0..count {
        stream.write_all(&[i as u8; 16]).await.unwrap();
        sleep(pause).await;
    }
    stream.shutdown().await.unwrap();
    let got = timeout(Duration::from_secs(60), reader).await.expect("in time").unwrap();
    assert_eq!(got.len(), count * 16);
    assert!(got.chunks(16).enumerate().all(|(i, c)| c.iter().all(|b| *b == i as u8)), "the bytes in order");
    writes.load(Ordering::SeqCst)
}

/// The rows of podnet's `the_records_of_a_thousand_small_writes`: (linger,
/// pause, the fewest and the most writes to the carrier). The preface, the
/// window of the link and the end of the stream take a few writes of their
/// own.
#[tokio::test(start_paused = true)]
async fn a_linger_puts_small_writes_into_one_write_of_the_carrier() {
    let rows = [
        (Duration::ZERO, Duration::from_millis(1), 1000, 1004),
        (Duration::from_millis(20), Duration::from_millis(1), 45, 100),
        (Duration::from_millis(20), Duration::ZERO, 1, 4),
    ];
    for (linger, pause, fewest, most) in rows {
        let writes = writes_to_the_carrier(linger, pause, 1000).await;
        assert!((fewest..=most).contains(&writes), "linger {linger:?}, pause {pause:?}: {writes} writes");
    }
}

/// The time on the paused clock from a write of `len` bytes (then the end
/// of the stream when `close`) on an open stream, until the peer has the
/// first `want` of them.
async fn delivered_after(linger: Duration, len: usize, want: usize, close: bool) -> Duration {
    let (dialer, listener, _) = pair(linger);
    let (accepted, opened) = tokio::sync::oneshot::channel();
    let reader = tokio::spawn(async move {
        let mut stream = listener.accept().await.unwrap();
        accepted.send(()).unwrap();
        let mut got = vec![0; want];
        stream.read_exact(&mut got).await.unwrap();
        let at = Instant::now();
        drop(listener);
        at
    });
    let mut stream = dialer.open().unwrap();
    opened.await.unwrap();
    let start = Instant::now();
    let writer = tokio::spawn(async move {
        let _ = stream.write_all(&vec![5; len]).await;
        if close {
            let _ = stream.shutdown().await;
        }
        stream
    });
    let at = timeout(Duration::from_secs(60), reader).await.expect("in time").unwrap();
    writer.abort();
    drop(dialer);
    at - start
}

/// With a delay of 0 the bytes go at once; with a delay, a lone write goes
/// at the bound; the end of a stream and a writer that waits for the
/// credit of the peer send at once.
#[tokio::test(start_paused = true)]
async fn a_linger_ends_at_the_bound_at_the_end_of_a_stream_and_when_a_writer_waits() {
    let second = Duration::from_secs(1);
    let zero = Duration::ZERO;
    assert_eq!(delivered_after(zero, 16, 16, false).await, zero, "no delay when it is off");
    assert_eq!(delivered_after(second, 16, 16, false).await, second, "a lone write goes at the bound");
    assert_eq!(delivered_after(second, 16, 16, true).await, zero, "the end of the stream sends at once");
    let credit = pod_link::INITIAL_WINDOW as usize;
    assert_eq!(delivered_after(second, credit + 16, credit, false).await, zero, "a writer that waits for credit");
}

#[test]
fn a_linger_over_one_second_is_a_settings_error() {
    let d = Settings::default();
    assert_eq!(d.linger, Duration::ZERO, "the default is off");
    assert_eq!(Settings { linger: pod_link::MAX_LINGER, ..d }.check(), Ok(()));
    let over = pod_link::MAX_LINGER + Duration::from_millis(1);
    let e = Settings { linger: over, ..d }.check().unwrap_err();
    assert_eq!(e, SettingsError::Linger(over));
    assert!(e.to_string().contains("give 0 to 1s"), "{e}");
}
