//! The reading half of a session: its buffers, and the fragments of a
//! message until the message is whole.

use std::time::Duration;

use bytes::{BufMut, BytesMut};
use tokio::io::{AsyncRead, AsyncReadExt, ReadHalf};

use super::ahead::Ahead;
use crate::body::Body;
use crate::frame::{self, Frame};

/// One message of the far end: data, or its Close. [`RelaySession::read_message`]
/// gives it, with its payload in a buffer that the session uses again.
///
/// [`RelaySession::read_message`]: super::RelaySession::read_message
#[derive(Debug)]
pub struct Message {
    pub opcode: u8,
    pub body: Body,
}

impl From<Message> for Frame {
    fn from(message: Message) -> Frame {
        Frame { fin: true, opcode: message.opcode, payload: message.body.into_vec() }
    }
}

impl From<Frame> for Message {
    fn from(frame: Frame) -> Message {
        Message { opcode: frame.opcode, body: frame.payload.into() }
    }
}

/// The bytes of a read that waits with nothing before it: an idle session keeps
/// no more for it.
const FIRST_READ: usize = 2 << 10;

pub(super) struct Reader<S> {
    pub(super) half: ReadHalf<S>,
    /// Bytes read off the socket and not yet decoded (the first may have
    /// arrived with the upgrade response).
    pub(super) pending: BytesMut,
    /// What was read while nobody took a frame: the messages before
    /// `pending`, and the bytes after it.
    pub(super) ahead: Ahead,
    /// The buffer of the reads ahead ([`super::ReadAhead`]), made at the first
    /// one: the other reads go into `pending`.
    pub(super) read_buf: Vec<u8>,
    /// The most bytes of one read ([`super::RelaySession::with_read_chunk`]).
    pub(super) read_chunk: usize,
    /// The largest socket read since the last rest. Short frames need little space.
    pub(super) largest_read: usize,
    pub(super) close_received: bool,
    /// A fragmented message being reassembled: its opcode and payload so far.
    pub(super) partial: Option<(u8, Body)>,
    /// How long a read may wait for the next frame. The relay sends a
    /// keepalive every 25 s, so anything above that only fires on a dead link.
    pub(super) idle: Option<Duration>,
}

impl<S: AsyncRead> Reader<S> {
    /// One read of the socket into `pending`: the count of its bytes, 0 at the
    /// end. A drop of the future loses no byte.
    pub(super) async fn read(&mut self) -> std::io::Result<usize> {
        let most = if self.largest_read.max(self.pending.len()) >= FIRST_READ {
            self.read_chunk
        } else {
            self.read_chunk.min(FIRST_READ)
        };
        self.pending.reserve(most);
        let read = self.half.read_buf(&mut (&mut self.pending).limit(most)).await?;
        self.largest_read = self.largest_read.max(read);
        Ok(read)
    }
}

impl<S> Reader<S> {
    /// Nothing came for a time: the buffers go, but for a part of a frame.
    pub(super) fn rest(&mut self) {
        self.largest_read = 0;
        self.read_buf = Vec::new();
        if self.pending.is_empty() {
            self.pending = BytesMut::new();
        }
    }

    /// Feed one data or continuation frame; returns a whole message when one
    /// is complete. An error carries the close code that it fails the
    /// connection with: 1002 for a protocol error, 1009 for a message too big.
    pub(super) fn assemble(
        &mut self,
        (fin, opcode, body): (bool, u8, Body),
        peer: &str,
        max: usize,
    ) -> Result<Option<Message>, (u16, String)> {
        match (opcode, self.partial.take()) {
            (frame::OPCODE_CONTINUATION, None) => {
                Err((1002, format!("{peer} sent a continuation frame with no message to continue")))
            }
            (frame::OPCODE_CONTINUATION, Some((opcode, mut whole))) => {
                if whole.len() + body.len() > max {
                    return Err((1009, format!("a fragmented message exceeded {max} bytes")));
                }
                whole.append(&body);
                if fin {
                    Ok(Some(Message { opcode, body: whole }))
                } else {
                    self.partial = Some((opcode, whole));
                    Ok(None)
                }
            }
            (_, Some(_)) => Err((1002, format!("{peer} started a new message inside a fragmented one"))),
            (opcode, None) if !fin => {
                self.partial = Some((opcode, body));
                Ok(None)
            }
            (opcode, None) => Ok(Some(Message { opcode, body })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::RelaySession;
    use tokio::io::AsyncWriteExt;

    #[tokio::test]
    async fn short_frames_keep_socket_reads_small() {
        let (socket, mut peer) = tokio::io::duplex(8192);
        let session = RelaySession::new(socket, Vec::new(), None, Duration::from_secs(1));
        let mut reader = session.reader.lock().await;
        for _ in 0..3 {
            peer.write_all(b"key").await.unwrap();
            assert_eq!(reader.read().await.unwrap(), 3);
            assert!(reader.pending.capacity() <= FIRST_READ * 2);
            reader.pending.clear();
        }
    }
}
