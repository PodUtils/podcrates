//! The wait for the first data of the far end, for a server that starts its
//! work only then: a session that waits holds no message and little memory.

use tokio::io::{AsyncRead, AsyncWrite};

use super::{Message, Reader, RelaySession};
use crate::error::SessionError;
use crate::frame;

/// What ended the wait of [`RelaySession::first_data`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum First {
    /// A data message with a byte or more began. The message can be cut.
    Data,
    /// The Close of the far end came.
    Closed,
}

impl<S: AsyncRead + AsyncWrite> RelaySession<S> {
    /// Until the start of a data message that has a byte, or the Close. It
    /// takes nothing: [`RelaySession::read_frame`] gives the message, whole, or
    /// the Close. Pings are answered, and Pongs and empty data messages skipped
    /// along the way, and the idle bound of a read holds. A drop of its future
    /// loses no byte.
    pub async fn first_data(&self) -> Result<First, SessionError> {
        let mut guard = self.reader.lock().await;
        let reader = &mut *guard;
        loop {
            match reader.ahead.oldest() {
                Some(Ok(Message { opcode: frame::OPCODE_CLOSE, .. })) => return Ok(First::Closed),
                Some(Ok(message)) if message.body.is_empty() => {
                    reader.ahead.message();
                    continue;
                }
                Some(_) => return Ok(First::Data),
                None => {}
            }
            if begun(reader) {
                return Ok(First::Data);
            }
            // The front is a control frame, an empty data frame, or a part of one.
            if let Some(message) = self.buffered(reader, true).await? {
                reader.ahead.keep(Ok(message));
            } else if !begun(reader) {
                self.fill(reader).await?;
            }
        }
    }
}

/// Whether a byte of a data message is here, or the head of its frame: the
/// length is in the second byte.
fn begun<S>(reader: &Reader<S>) -> bool {
    let next = matches!(reader.pending[..], [first, length, ..] if !control(first) && length & 0x7f != 0);
    next || reader.partial.as_ref().is_some_and(|(_, whole)| !whole.is_empty())
}

/// Whether a frame with this first byte is a control frame (RFC 6455 section
/// 5.5).
fn control(first: u8) -> bool {
    first & 0x08 != 0
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::AsyncWriteExt as _;

    use super::*;
    use crate::frame::{
        OPCODE_BINARY, OPCODE_CLOSE, OPCODE_CONTINUATION, OPCODE_PING, OPCODE_PONG, Role, encode_slice,
    };
    use crate::server;

    fn framed(opcode: u8, payload: &[u8]) -> Vec<u8> {
        encode_slice(true, opcode, payload, Role::Client, [1, 2, 3, 4])
    }

    /// Control frames do not end the wait, the head of a message does, and the
    /// message comes whole afterwards.
    #[tokio::test(start_paused = true)]
    async fn one_byte_of_a_message_ends_the_wait() {
        let (near, mut far) = tokio::io::duplex(1 << 16);
        let session = server::session(near, framed(OPCODE_PONG, b"early"), None);
        far.write_all(&[framed(OPCODE_PING, b"p"), framed(OPCODE_PONG, b"q")].concat()).await.unwrap();
        let still = tokio::time::timeout(Duration::from_secs(60), session.first_data()).await;
        assert!(still.is_err(), "{still:?}");
        assert_eq!(session.pongs_received(), 2);
        let message = framed(OPCODE_BINARY, b"SSH-2.0-x");
        far.write_all(&message[..2]).await.unwrap();
        for _ in 0..2 {
            assert_eq!(session.first_data().await.unwrap(), First::Data);
        }
        far.write_all(&message[2..]).await.unwrap();
        assert_eq!(session.read_frame().await.unwrap().payload, b"SSH-2.0-x");
    }

    /// An empty message is no data, whole or in fragments, here already or in
    /// parts, and the next message comes whole.
    #[tokio::test(start_paused = true)]
    async fn an_empty_message_does_not_end_the_wait() {
        let part = |fin, opcode, payload: &[u8]| encode_slice(fin, opcode, payload, Role::Client, [1, 2, 3, 4]);
        let (near, mut far) = tokio::io::duplex(1 << 16);
        let session = server::session(near, framed(OPCODE_BINARY, b""), None);
        let empty = framed(OPCODE_BINARY, b"");
        for sent in [&empty[..1], &empty[1..3], &empty[3..], &empty, &part(false, OPCODE_BINARY, b"")] {
            far.write_all(sent).await.unwrap();
            let still = tokio::time::timeout(Duration::from_secs(1), session.first_data()).await;
            assert!(still.is_err(), "{sent:?}: {still:?}");
        }
        // The rest of the message that began with an empty fragment.
        far.write_all(&part(true, OPCODE_CONTINUATION, b"SSH")).await.unwrap();
        assert_eq!(session.first_data().await.unwrap(), First::Data);
        assert_eq!(session.read_frame().await.unwrap().payload, b"SSH");
        // Two fragments that come at one time, and no end of the message.
        far.write_all(&[part(false, OPCODE_BINARY, b""), part(false, OPCODE_CONTINUATION, b"-2")].concat())
            .await
            .unwrap();
        assert_eq!(session.first_data().await.unwrap(), First::Data);
        far.write_all(&part(true, OPCODE_CONTINUATION, b".0")).await.unwrap();
        assert_eq!(session.read_frame().await.unwrap().payload, b"-2.0");
        far.write_all(&[empty, framed(OPCODE_CLOSE, &1000u16.to_be_bytes())].concat()).await.unwrap();
        assert_eq!(session.first_data().await.unwrap(), First::Closed);
        assert_eq!(session.ahead(), 64 + 2, "the Close alone is kept");
    }

    /// Messages that are here already, whole or behind a ping, and a Close.
    #[tokio::test(start_paused = true)]
    async fn what_is_here_already_ends_the_wait_at_once() {
        let whole = [framed(OPCODE_PING, b"p"), framed(OPCODE_BINARY, b"one"), framed(OPCODE_BINARY, b"two")].concat();
        let (near, _far) = tokio::io::duplex(1 << 16);
        let session = server::session(near, whole, None);
        assert_eq!(session.first_data().await.unwrap(), First::Data);
        for want in [&b"one"[..], b"two"] {
            assert_eq!(session.read_frame().await.unwrap().payload, want);
        }
        let (near, _far) = tokio::io::duplex(1 << 16);
        let session = server::session(near, framed(OPCODE_CLOSE, &1000u16.to_be_bytes()), None);
        assert_eq!(session.first_data().await.unwrap(), First::Closed);
        assert_eq!(session.read_frame().await.unwrap().opcode, OPCODE_CLOSE);
    }
}
