//! The wait for the first data of the far end, for a server that starts its
//! work only then: a session that waits holds no message and little memory.

use tokio::io::{AsyncRead, AsyncWrite};

use super::{Message, RelaySession};
use crate::error::SessionError;
use crate::frame;

/// What ended the wait of [`RelaySession::first_data`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum First {
    /// The first byte of a data message came. The message can be cut.
    Data,
    /// The Close of the far end came.
    Closed,
}

impl<S: AsyncRead + AsyncWrite> RelaySession<S> {
    /// Until the first byte of a data message, or the Close. It takes nothing:
    /// [`RelaySession::read_frame`] gives the message, whole, or the Close.
    /// Pings are answered and Pongs skipped along the way, and the idle bound
    /// of a read holds. A drop of its future loses no byte.
    pub async fn first_data(&self) -> Result<First, SessionError> {
        let mut guard = self.reader.lock().await;
        let reader = &mut *guard;
        loop {
            if let Some(kept) = reader.ahead.oldest() {
                let closed = matches!(kept, Ok(Message { opcode: frame::OPCODE_CLOSE, .. }));
                return Ok(if closed { First::Closed } else { First::Data });
            }
            if reader.partial.is_some() || reader.pending.first().is_some_and(|first| !control(*first)) {
                return Ok(First::Data);
            }
            // The front is a control frame, or nothing.
            if let Some(message) = self.buffered(reader, true).await? {
                reader.ahead.keep(Ok(message));
            } else if reader.partial.is_none() && reader.pending.first().is_none_or(|first| control(*first)) {
                self.fill(reader).await?;
            }
        }
    }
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
    use crate::frame::{OPCODE_BINARY, OPCODE_CLOSE, OPCODE_PING, OPCODE_PONG, Role, encode_slice};
    use crate::server;

    fn framed(opcode: u8, payload: &[u8]) -> Vec<u8> {
        encode_slice(true, opcode, payload, Role::Client, [1, 2, 3, 4])
    }

    /// Control frames do not end the wait, one byte of a message does, and
    /// the message comes whole afterwards.
    #[tokio::test(start_paused = true)]
    async fn one_byte_of_a_message_ends_the_wait() {
        let (near, mut far) = tokio::io::duplex(1 << 16);
        let session = server::session(near, framed(OPCODE_PONG, b"early"), None);
        far.write_all(&[framed(OPCODE_PING, b"p"), framed(OPCODE_PONG, b"q")].concat()).await.unwrap();
        let still = tokio::time::timeout(Duration::from_secs(60), session.first_data()).await;
        assert!(still.is_err(), "{still:?}");
        assert_eq!(session.pongs_received(), 2);
        let message = framed(OPCODE_BINARY, b"SSH-2.0-x");
        far.write_all(&message[..1]).await.unwrap();
        for _ in 0..2 {
            assert_eq!(session.first_data().await.unwrap(), First::Data);
        }
        far.write_all(&message[1..]).await.unwrap();
        assert_eq!(session.read_frame().await.unwrap().payload, b"SSH-2.0-x");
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
