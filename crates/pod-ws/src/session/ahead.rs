//! What a session reads while nobody takes its frames, for its two users:
//!
//! * a caller that waits in a write to its own target does not call
//!   `read_frame`, and learns by [`RelaySession::read_ahead`] whether the far
//!   end still sends. The bytes stay as they came: no Ping has its Pong and
//!   no Close its answer before the caller takes a frame again;
//! * a sender that waits for the window of an upload needs the counts of the
//!   relay ([`crate::taken`]), so it reads whole messages.
//!
//! Both keep what they read here, with one count of it
//! ([`RelaySession::ahead`]), and each gives its own bound. `read_frame`
//! takes the messages, then the bytes, before it reads the socket again.

use std::collections::VecDeque;
use std::future::poll_fn;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use super::{Message, RelaySession};
use crate::error::SessionError;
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
    /// The session keeps as much as the bound of the caller permits.
    Full,
}

/// What a kept message costs beside its payload, so that empty messages meet
/// a bound too.
const MESSAGE_COST: usize = 64;

/// What was read ahead: the messages come before the bytes that the reader
/// has not decoded, and the parts after them.
pub(super) struct Ahead {
    messages: VecDeque<Result<Message, SessionError>>,
    parts: VecDeque<Vec<u8>>,
    /// Where the end of the parts is in the frames; none once the reader
    /// reads the socket itself.
    walk: Option<Walk>,
    /// The bytes of the messages and the parts, which the session shows.
    held: Arc<AtomicUsize>,
}

impl Ahead {
    /// Nothing yet; `held` counts what comes.
    pub(super) fn counted_by(held: Arc<AtomicUsize>) -> Ahead {
        Ahead { messages: VecDeque::new(), parts: VecDeque::new(), walk: None, held }
    }

    /// The bytes that still go under the bound `most`.
    pub(super) fn room(&self, most: usize) -> usize {
        most.saturating_sub(self.held.load(Ordering::SeqCst))
    }

    /// Keep a message that a waiting sender read.
    pub(super) fn keep<M: Into<Message>>(&mut self, read: Result<M, SessionError>) {
        let read = read.map(Into::into);
        self.held.fetch_add(cost(&read), Ordering::SeqCst);
        self.messages.push_back(read);
    }

    /// The message that [`Ahead::message`] gives next.
    pub(super) fn oldest(&self) -> Option<&Result<Message, SessionError>> {
        self.messages.front()
    }

    /// The oldest message that was kept.
    pub(super) fn message(&mut self) -> Option<Result<Message, SessionError>> {
        let read = self.messages.pop_front()?;
        self.held.fetch_sub(cost(&read), Ordering::SeqCst);
        if self.messages.is_empty() {
            // The memory of a long wait goes with its last message.
            self.messages = VecDeque::new();
        }
        Some(read)
    }

    /// The oldest part. With none, the caller reads the socket.
    pub(super) fn take(&mut self) -> Option<Vec<u8>> {
        let Some(part) = self.parts.pop_front() else {
            self.walk = None;
            return None;
        };
        self.held.fetch_sub(part.len(), Ordering::SeqCst);
        Some(part)
    }
}

fn cost(read: &Result<Message, SessionError>) -> usize {
    MESSAGE_COST + read.as_ref().map_or(0, |message| message.body.len())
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
    /// session keeps `most` bytes at the most ([`RelaySession::ahead`]).
    pub async fn read_ahead(&self, most: usize) -> ReadAhead {
        let Ok(mut guard) = self.reader.try_lock() else { return ReadAhead::InUse };
        // A plain `&mut` so the fields can be borrowed separately below.
        let reader = &mut *guard;
        let room = reader.ahead.room(most);
        let pending = &reader.pending;
        let walk = reader.ahead.walk.get_or_insert_with(|| {
            let mut walk = Walk::default();
            walk.over(pending);
            walk
        });
        if reader.close_received || walk.closed {
            return ReadAhead::Ended;
        }
        if room == 0 {
            return ReadAhead::Full;
        }
        if reader.read_buf.is_empty() {
            reader.read_buf = vec![0u8; reader.read_chunk];
        }
        let size = room.min(reader.read_buf.len());
        let mut buf = ReadBuf::new(&mut reader.read_buf[..size]);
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

    /// The bytes that were read ahead and that no frame took, by either user.
    /// A whole message counts 64 bytes more than its payload.
    pub fn ahead(&self) -> usize {
        self.ahead.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::AsyncWriteExt as _;

    use super::*;
    use crate::frame::{Frame, OPCODE_BINARY, OPCODE_CLOSE, OPCODE_PONG, Role, encode_slice};
    use crate::server;

    const MOST: usize = 1 << 20;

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
        assert_eq!(session.read_ahead(MOST).await, ReadAhead::Nothing);
        far.write_all(&first[4..]).await.unwrap();
        assert_eq!(session.read_ahead(MOST).await, ReadAhead::Bytes(first.len() - 4));
        tokio::time::sleep(Duration::from_secs(9)).await;
        far.write_all(&framed(OPCODE_BINARY, b"two")).await.unwrap();
        assert_eq!(session.read_ahead(MOST).await, ReadAhead::Bytes(9));
        assert_eq!(session.last_heard().elapsed(), Duration::ZERO);
        assert_eq!(session.ahead(), first.len() + 5);
        far.write_all(&framed(OPCODE_CLOSE, &1000u16.to_be_bytes())).await.unwrap();
        assert_eq!(session.read_ahead(MOST).await, ReadAhead::Bytes(8));
        assert_eq!(session.read_ahead(MOST).await, ReadAhead::Ended);
        for want in [&b"one"[..], b"two"] {
            assert_eq!(session.read_frame().await.unwrap().payload, want);
        }
        assert_eq!(session.read_frame().await.unwrap().opcode, OPCODE_CLOSE);
        assert_eq!(session.ahead(), 0);
    }
    /// Each read stops at the bound of its caller, and goes on once a frame
    /// took the bytes.
    #[tokio::test(start_paused = true)]
    async fn the_bound_of_the_caller_holds_to_the_byte() {
        let (near, mut far) = tokio::io::duplex(1 << 16);
        let session = server::session(near, Vec::new(), None);
        far.write_all(&framed(OPCODE_BINARY, &[7; 100])).await.unwrap();
        assert_eq!(session.read_ahead(60).await, ReadAhead::Bytes(60));
        assert_eq!((session.read_ahead(60).await, session.ahead()), (ReadAhead::Full, 60));
        assert_eq!(session.read_ahead(MOST).await, ReadAhead::Bytes(46));
        assert_eq!(session.read_frame().await.unwrap().payload, [7; 100]);
        assert_eq!((session.read_ahead(1).await, session.ahead()), (ReadAhead::Nothing, 0));
    }

    /// The two users on one session: the messages come before the bytes, and
    /// one count holds both. An empty message has a cost too.
    #[tokio::test(start_paused = true)]
    async fn messages_and_bytes_share_one_count_and_keep_their_order() {
        let (near, mut far) = tokio::io::duplex(1 << 16);
        let session = server::session(near, Vec::new(), None);
        let message = |payload: &[u8]| Frame { fin: true, opcode: OPCODE_BINARY, payload: payload.to_vec() };
        {
            let mut reader = session.reader.lock().await;
            reader.ahead.keep(Ok(message(b"one")));
            reader.ahead.keep(Ok(message(b"")));
            assert_eq!(reader.ahead.room(2 * MESSAGE_COST + 3), 0);
        }
        assert_eq!(session.read_ahead(2 * MESSAGE_COST + 3).await, ReadAhead::Full);
        far.write_all(&framed(OPCODE_BINARY, b"two")).await.unwrap();
        assert_eq!(session.read_ahead(MOST).await, ReadAhead::Bytes(9));
        assert_eq!(session.ahead(), 2 * MESSAGE_COST + 3 + 9);
        for want in [&b"one"[..], b"", b"two"] {
            assert_eq!(session.read_frame().await.unwrap().payload, want);
        }
        assert_eq!(session.ahead(), 0);
    }
}
