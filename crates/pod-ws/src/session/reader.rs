//! The reading half of a session: its buffers, and the fragments of a
//! message until the message is whole.

use std::time::Duration;

use bytes::BytesMut;
use tokio::io::ReadHalf;

use super::ahead::Ahead;
use crate::frame::{self, Frame};

pub(super) struct Reader<S> {
    pub(super) half: ReadHalf<S>,
    /// Bytes read off the socket and not yet decoded (the first may have
    /// arrived with the upgrade response).
    pub(super) pending: BytesMut,
    /// What was read while nobody took a frame: the messages before
    /// `pending`, and the bytes after it.
    pub(super) ahead: Ahead,
    /// The buffer of the reads of the socket: one for the session, made at
    /// the first read, so that an idle session holds none.
    pub(super) read_buf: Vec<u8>,
    /// The size of `read_buf` ([`super::RelaySession::with_read_chunk`]).
    pub(super) read_chunk: usize,
    pub(super) close_received: bool,
    /// A fragmented message being reassembled: its opcode and payload so far.
    pub(super) partial: Option<(u8, Vec<u8>)>,
    /// How long a read may wait for the next frame. The relay sends a
    /// keepalive every 25 s, so anything above that only fires on a dead link.
    pub(super) idle: Option<Duration>,
}

impl<S> Reader<S> {
    /// Feed one data or continuation frame; returns a whole message when one
    /// is complete. An error carries the close code that it fails the
    /// connection with: 1002 for a protocol error, 1009 for a message too big.
    pub(super) fn assemble(&mut self, f: Frame, peer: &str, max: usize) -> Result<Option<Frame>, (u16, String)> {
        match (f.opcode, self.partial.take()) {
            (frame::OPCODE_CONTINUATION, None) => {
                Err((1002, format!("{peer} sent a continuation frame with no message to continue")))
            }
            (frame::OPCODE_CONTINUATION, Some((opcode, mut payload))) => {
                if payload.len() + f.payload.len() > max {
                    return Err((1009, format!("a fragmented message exceeded {max} bytes")));
                }
                payload.extend_from_slice(&f.payload);
                if f.fin {
                    Ok(Some(Frame { fin: true, opcode, payload }))
                } else {
                    self.partial = Some((opcode, payload));
                    Ok(None)
                }
            }
            (_, Some(_)) => Err((1002, format!("{peer} started a new message inside a fragmented one"))),
            (opcode, None) if !f.fin => {
                self.partial = Some((opcode, f.payload));
                Ok(None)
            }
            (_, None) => Ok(Some(f)),
        }
    }
}
