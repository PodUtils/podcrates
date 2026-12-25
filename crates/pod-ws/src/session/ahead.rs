//! The reads of a session while nobody takes its frames: a caller that waits
//! in a write to its own target does not call `read_frame`, and learns here
//! whether the far end still sends. The bytes stay as they came, and
//! `read_frame` takes them before it reads the socket again.

use std::collections::VecDeque;
use std::future::poll_fn;
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::task::Poll;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use super::RelaySession;
use crate::frame;

/// What [`RelaySession::read_ahead`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadAhead {
    /// So many new bytes, which the session keeps.
    Bytes(usize),
    /// No byte waits in the socket.
    Nothing,
    /// The far end sends no more: its Close is in the bytes, or its stream
    /// ended.
    Ended,
    /// [`RelaySession::read_frame`] reads now.
    InUse,
}

/// The bytes that were read ahead, and where they are in the frames.
#[derive(Default)]
pub(super) struct Parts {
    parts: VecDeque<Vec<u8>>,
    /// None once `read_frame` reads the socket itself.
    walk: Option<Walk>,
}

impl Parts {
    /// The oldest part. With none, the caller reads the socket.
    pub(super) fn take(&mut self) -> Option<Vec<u8>> {
        let part = self.parts.pop_front();
        if part.is_none() {
            self.walk = None;
        }
        part
    }
}

/// A walk over the heads of the frames, which keeps no payload.
#[derive(Default)]
struct Walk {
    /// The first bytes of a frame whose length is not known.
    head: Vec<u8>,
    /// The bytes of the frame that come after its length.
    left: u64,
    /// The head of a Close came.
    closed: bool,
}

impl Walk {
    fn over(&mut self, mut bytes: &[u8]) {
        while !self.closed && !bytes.is_empty() {
            if self.left > 0 {
                let skip = usize::try_from(self.left).unwrap_or(usize::MAX).min(bytes.len());
                self.left -= skip as u64;
                bytes = &bytes[skip..];
                continue;
            }
            self.head.push(bytes[0]);
            bytes = &bytes[1..];
            if let Some(left) = after_length(&self.head) {
                self.closed = self.head[0] & 0x0f == frame::OPCODE_CLOSE;
                self.left = left;
                self.head.clear();
            }
        }
    }
}

/// The bytes of a frame after its length (the key of the mask and the
/// payload), once `head` holds the whole length.
fn after_length(head: &[u8]) -> Option<u64> {
    let second = *head.get(1)?;
    let length = match second & 0x7f {
        frame::LENGTH_16_MARKER => u64::from(u16::from_be_bytes(*head.get(2..)?.first_chunk()?)),
        frame::LENGTH_64_MARKER => u64::from_be_bytes(*head.get(2..)?.first_chunk()?),
        short => u64::from(short),
    };
    let key = if second & 0x80 != 0 { 4 } else { 0 };
    Some(length.saturating_add(key))
}

impl<S: AsyncRead + AsyncWrite> RelaySession<S> {
    /// Read what waits in the socket now, at most one read, with no wait. It
    /// is for a caller that takes no frame for a time and must know whether
    /// the far end lives: new bytes set [`RelaySession::last_heard`]. The
    /// caller bounds the bytes ([`RelaySession::ahead`]).
    pub async fn read_ahead(&self) -> ReadAhead {
        let Ok(mut guard) = self.reader.try_lock() else { return ReadAhead::InUse };
        // A plain `&mut` so the fields can be borrowed separately below.
        let reader = &mut *guard;
        let pending = &reader.pending;
        let walk = reader.ahead.walk.get_or_insert_with(|| {
            let mut walk = Walk::default();
            walk.over(pending);
            walk
        });
        if reader.close_received || walk.closed {
            return ReadAhead::Ended;
        }
        if reader.read_buf.is_empty() {
            reader.read_buf = vec![0u8; reader.read_chunk];
        }
        let mut buf = ReadBuf::new(&mut reader.read_buf);
        let half = &mut reader.half;
        // Out of the budget of the task: a spent budget is not an empty socket.
        let read = tokio::task::coop::unconstrained(poll_fn(|cx| match Pin::new(&mut *half).poll_read(cx, &mut buf) {
            Poll::Ready(read) => Poll::Ready(Some(read)),
            Poll::Pending => Poll::Ready(None),
        }))
        .await;
        match read {
            None => return ReadAhead::Nothing,
            Some(Err(_)) => return ReadAhead::Ended,
            Some(Ok(())) if buf.filled().is_empty() => return ReadAhead::Ended,
            Some(Ok(())) => {}
        }
        let part = buf.filled().to_vec();
        let bytes = part.len();
        walk.over(&part);
        reader.ahead.parts.push_back(part);
        self.ahead.fetch_add(bytes, Ordering::SeqCst);
        *self.last_heard.lock().unwrap_or_else(|e| e.into_inner()) = tokio::time::Instant::now();
        ReadAhead::Bytes(bytes)
    }

    /// The bytes that were read ahead and that no frame took.
    pub fn ahead(&self) -> usize {
        self.ahead.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::AsyncWriteExt as _;

    use super::*;
    use crate::frame::{OPCODE_BINARY, OPCODE_CLOSE, OPCODE_PONG, Role, encode_slice};
    use crate::server;

    fn framed(opcode: u8, payload: &[u8]) -> Vec<u8> {
        encode_slice(true, opcode, payload, Role::Client, [1, 2, 3, 4])
    }

    /// The walk finds the Close behind frames of each form of a length, for
    /// each cut of the bytes, and not in a payload that looks like one.
    #[test]
    fn the_walk_finds_a_close_and_no_payload_that_looks_like_one() {
        let mut bytes = Vec::new();
        for length in [0, 1, 125, 126, 65_535, 65_536] {
            bytes.extend(framed(OPCODE_BINARY, &vec![0x88; length]));
        }
        bytes.extend(framed(OPCODE_PONG, b"12345678"));
        let data = bytes.len();
        bytes.extend(framed(OPCODE_CLOSE, &1000u16.to_be_bytes()));
        for size in [1, 2, 3, 7, 4096, bytes.len()] {
            let mut walk = Walk::default();
            bytes[..data].chunks(size).for_each(|part| walk.over(part));
            assert!(!walk.closed && walk.left == 0 && walk.head.is_empty(), "{size}");
            bytes[data..].chunks(size).for_each(|part| walk.over(part));
            assert!(walk.closed, "{size}");
        }
    }

    /// The bytes that were read ahead come out as frames in their order, the
    /// part of a frame before them too, and the count goes back to 0.
    #[tokio::test(start_paused = true)]
    async fn frames_that_were_read_ahead_come_in_their_order() {
        let (near, mut far) = tokio::io::duplex(1 << 16);
        let first = framed(OPCODE_BINARY, b"one");
        let session = server::session(near, first[..4].to_vec(), None);
        assert_eq!(session.read_ahead().await, ReadAhead::Nothing);
        far.write_all(&first[4..]).await.unwrap();
        assert_eq!(session.read_ahead().await, ReadAhead::Bytes(first.len() - 4));
        tokio::time::sleep(Duration::from_secs(9)).await;
        far.write_all(&framed(OPCODE_BINARY, b"two")).await.unwrap();
        assert_eq!(session.read_ahead().await, ReadAhead::Bytes(9));
        assert_eq!(session.last_heard().elapsed(), Duration::ZERO);
        assert_eq!(session.ahead(), first.len() + 5);
        far.write_all(&framed(OPCODE_CLOSE, &1000u16.to_be_bytes())).await.unwrap();
        assert_eq!(session.read_ahead().await, ReadAhead::Bytes(8));
        assert_eq!(session.read_ahead().await, ReadAhead::Ended);
        for want in [&b"one"[..], b"two"] {
            assert_eq!(session.read_frame().await.unwrap().payload, want);
        }
        assert_eq!(session.read_frame().await.unwrap().opcode, OPCODE_CLOSE);
        assert_eq!(session.ahead(), 0);
    }
}
