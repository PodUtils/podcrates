//! One frame on its way out: its bound, and what a write that did not end
//! leaves behind.
//!
//! A caller can drop the future of a send at each wait. A frame of which no
//! byte went is then as never sent. A frame that is cut in its middle ends
//! the way out, as the peer would read the next frame as the rest of it.

use std::io::{self, IoSlice};
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncWrite, WriteHalf};

use super::RelaySession;
use crate::error::SessionError;
use crate::frame;
use crate::wire::{write_frame_as, write_frame_placed};

/// The write half of `session` for one frame.
struct Sending<'a, S> {
    half: &'a mut WriteHalf<S>,
    session: &'a RelaySession<S>,
    /// The payload that the window counts as sent.
    counted: usize,
    /// A byte of the frame went.
    began: bool,
    /// Each byte of the frame went (the flush comes after the last one), or
    /// the write ended and said how.
    whole: bool,
}

impl<S> Drop for Sending<'_, S> {
    fn drop(&mut self) {
        if self.began && !self.whole {
            self.session.cut.store(true, Ordering::SeqCst);
            self.session.no_more_counts();
        }
        if let Some(window) = self.session.window.as_ref().filter(|_| !self.began) {
            window.took_back(self.counted);
        }
    }
}

impl<S: AsyncWrite> AsyncWrite for Sending<'_, S> {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let wrote = Pin::new(&mut *this.half).poll_write(cx, bytes);
        this.began |= matches!(wrote, Poll::Ready(Ok(n)) if n > 0);
        wrote
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        parts: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let wrote = Pin::new(&mut *this.half).poll_write_vectored(cx, parts);
        this.began |= matches!(wrote, Poll::Ready(Ok(n)) if n > 0);
        wrote
    }

    fn is_write_vectored(&self) -> bool {
        self.half.is_write_vectored()
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        this.whole = true;
        Pin::new(&mut *this.half).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut *self.get_mut().half).poll_shutdown(cx)
    }
}

impl<S> RelaySession<S> {
    /// No count of the relay can come any more: a sender that waits for its
    /// window ends.
    pub(super) fn no_more_counts(&self) {
        if let Some(window) = &self.window {
            window.end();
        }
    }
}

/// The payload of a frame that goes out.
enum Payload<'a> {
    /// The caller keeps it: the mask takes a copy.
    Kept(&'a [u8]),
    /// From one place to another of a buffer that is the session's.
    Placed((&'a mut [u8], usize, usize)),
}

impl<S: AsyncRead + AsyncWrite> RelaySession<S> {
    /// Write one frame within the bound of a write. A failure of the way out
    /// ends each sender that waits for its window, as its bytes cannot go.
    pub(super) async fn write(&self, opcode: u8, payload: &[u8]) -> Result<(), SessionError> {
        self.put(opcode, payload.len(), Payload::Kept(payload)).await
    }

    /// [`RelaySession::write`] of the payload `bytes[at..end]` in its place.
    pub(super) async fn write_placed(&self, opcode: u8, place: (&mut [u8], usize, usize)) -> Result<(), SessionError> {
        self.put(opcode, place.2 - place.1, Payload::Placed(place)).await
    }

    async fn put(&self, opcode: u8, len: usize, payload: Payload<'_>) -> Result<(), SessionError> {
        let mut writer = self.writer.lock().await;
        let peer = self.peer_name;
        if self.cut.load(Ordering::SeqCst) {
            return Err(SessionError::WriteStalled(format!("a frame to {peer} was cut in its middle: no more can go")));
        }
        let counted = if opcode == frame::OPCODE_BINARY { len } else { 0 };
        // Counted before the first byte goes, so that no count of the relay
        // can be ahead of it.
        if let Some(window) = &self.window {
            window.sends(counted);
        }
        let mut sending = Sending { half: &mut *writer, session: self, counted, began: false, whole: false };
        let written = async {
            match payload {
                Payload::Kept(payload) => {
                    write_frame_as(&mut sending, self.role, self.zero_mask, opcode, payload).await
                }
                Payload::Placed(place) => {
                    write_frame_placed(&mut sending, self.role, self.zero_mask, opcode, place).await
                }
            }
        };
        let ended = tokio::time::timeout(self.write_timeout, written).await;
        let done = match ended {
            Ok(done) => {
                // Its own end, with a word of its own; only a dropped write
                // leaves a cut that nobody heard of.
                sending.whole = true;
                done
            }
            Err(_) => {
                self.cut.store(true, Ordering::SeqCst);
                let limit = self.write_timeout.as_secs();
                Err(SessionError::WriteStalled(format!("sending to {peer} stalled for {limit}s")))
            }
        };
        if done.is_err() {
            self.no_more_counts();
        }
        done
    }
}
