//! A peer of another protocol sends its own first bytes and closes before
//! it reads: the write of the preface of this end can fail before the
//! reader takes those bytes. The link ends with the fault of the preface,
//! not with the error of the write (T-2056; PodUtils/podnet#870).

mod common;

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use pod_link::{Error, FrameError, Link, Role, Settings};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::time::timeout;

use common::limit;

/// The first bytes of a peer of another protocol.
const GREETING: &[u8] = b"POD-SESSION GREETING 1\n";

/// A carrier whose writes fail with a broken pipe at once, and whose
/// reads give `GREETING` one poll later, then the end.
struct Closed {
    polled: bool,
    left: &'static [u8],
}

impl AsyncRead for Closed {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        if !self.polled {
            // The write fails first: the reader takes the bytes after it.
            self.polled = true;
            cx.waker().wake_by_ref();
            return Poll::Pending;
        }
        let n = self.left.len().min(buf.remaining());
        buf.put_slice(&self.left[..n]);
        self.left = &self.left[n..];
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Closed {
    fn poll_write(self: Pin<&mut Self>, _: &mut Context<'_>, _: &[u8]) -> Poll<io::Result<usize>> {
        Poll::Ready(Err(io::ErrorKind::BrokenPipe.into()))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

fn is_preface_fault(e: &Error) -> bool {
    matches!(e, Error::Frame(FrameError::Preface(_)))
}

#[tokio::test]
async fn a_failed_write_of_the_preface_reports_the_bytes_of_the_peer() {
    for run in 0..100 {
        let link = Link::new(Closed { polled: false, left: GREETING }, Role::Dialer, Settings::default()).unwrap();
        let e = timeout(limit(), link.closed()).await.expect("the end of the link in time");
        assert!(is_preface_fault(&e), "run {run}: {e}");
    }
}

/// A peer that sends nothing and closes: the error of the write stays the
/// reason, not the end of the carrier.
#[tokio::test]
async fn a_failed_write_of_the_preface_with_no_bytes_of_the_peer_keeps_its_error() {
    let link = Link::new(Closed { polled: false, left: b"" }, Role::Dialer, Settings::default()).unwrap();
    let e = timeout(limit(), link.closed()).await.expect("the end of the link in time");
    assert_eq!(e.io_kind(), io::ErrorKind::BrokenPipe, "{e}");
}

/// The same over TCP on the loopback: the peer writes its greeting and
/// closes before it reads, in each of 100 runs. The reader of the link
/// takes the greeting before the first write of the link.
#[tokio::test]
async fn a_tcp_peer_that_greets_and_closes_gives_the_fault_of_the_preface() {
    pod_testkit::need_loopback!();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    for run in 0..100 {
        let (dialed, accepted) = tokio::join!(tokio::net::TcpStream::connect(addr), listener.accept());
        let (mut far, _) = accepted.unwrap();
        far.write_all(GREETING).await.unwrap();
        drop(far);
        // The greeting waits before the link starts: the link reads it
        // before its first write resets the carrier (Windows drops the
        // bytes that wait at a reset).
        let dialed = dialed.unwrap();
        timeout(limit(), dialed.readable()).await.expect("the greeting in time").unwrap();
        let link = Link::new(dialed, Role::Dialer, Settings::default()).unwrap();
        let e = timeout(limit(), link.closed()).await.expect("the end of the link in time");
        assert!(is_preface_fault(&e), "run {run}: {e}");
    }
}
