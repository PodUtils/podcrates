//! Frames on a stream, as each side writes them and reads the other's
//! (RFC 6455 section 5.1): a client masks each frame with a fresh key, a
//! server masks none, and each side takes only the other's kind. A session
//! is a client's unless it is made a server's ([`crate::server`]).

use std::io::{self, IoSlice};

use bytes::{Buf, BytesMut};
use tokio::io::{AsyncWrite, AsyncWriteExt};

use crate::client::Event;
use crate::error::{SessionError, WsError};
use crate::frame::{self, Role};

/// A server's payload of this size or more goes out from its own buffer: the
/// head and the payload are two parts of one write, with no copy of the
/// payload. The bytes on the wire are the same.
const UNCOPIED: usize = 64 * 1024;

/// Decode at most one frame of `sender`'s from the front of `buf`, leaving
/// exactly the bytes not yet consumed (one read can carry several frames).
/// A Ping is an event to answer, not a frame to return.
pub fn next_event_from(buf: &mut Vec<u8>, sender: Role, cap: usize) -> Result<Option<Event>, WsError> {
    let Some((frame, used)) = frame::decode_capped(buf, sender, cap)? else {
        return Ok(None);
    };
    buf.drain(..used);
    if frame.opcode == frame::OPCODE_PING {
        return Ok(Some(Event::Pong(frame.payload)));
    }
    Ok(Some(Event::Frame(frame)))
}

/// [`next_event_from`] backed by a [`BytesMut`] buffer for O(1) prefix advance.
pub(crate) fn next_event_from_bytes(buf: &mut BytesMut, sender: Role, cap: usize) -> Result<Option<Event>, WsError> {
    let Some((frame, used)) = frame::decode_capped(buf, sender, cap)? else {
        return Ok(None);
    };
    buf.advance(used);
    if frame.opcode == frame::OPCODE_PING {
        return Ok(Some(Event::Pong(frame.payload)));
    }
    Ok(Some(Event::Frame(frame)))
}

/// Write one frame as `role` writes it: a client's masked with a fresh key
/// (RFC 6455 section 5.3 requires a new key for each frame, and a client has
/// no unmasked path), a server's with no mask (section 5.1). `zero_mask`
/// gives a client's frame a key of zero, for a peer that reads a payload
/// without its mask (wstunnel's server).
pub async fn write_frame_as<S>(
    stream: &mut S,
    role: Role,
    zero_mask: bool,
    opcode: u8,
    payload: &[u8],
) -> Result<(), SessionError>
where
    S: AsyncWrite + Unpin,
{
    if role == Role::Server && payload.len() >= UNCOPIED {
        let mut head = Vec::with_capacity(10);
        frame::push_head(&mut head, true, opcode, payload.len(), role);
        write_parts(stream, &head, payload).await.map_err(|e| SessionError::io(&e))?;
        return stream.flush().await.map_err(|e| SessionError::io(&e));
    }
    let key = match role {
        // The mask bit stays; the bytes read the same, unmasked or not.
        Role::Client if zero_mask => [0; 4],
        // No bytes for a masking key: the frame cannot be sent (RFC 6455 5.3).
        Role::Client => crate::handshake::masking_key().map_err(no_key)?,
        // `encode` writes no key for a server.
        Role::Server => [0; 4],
    };
    let bytes = frame::encode_slice(true, opcode, payload, role, key);
    stream.write_all(&bytes).await.map_err(|e| SessionError::io(&e))?;
    stream.flush().await.map_err(|e| SessionError::io(&e))
}

/// Write `head`, then `payload`, in one call where the stream takes both.
async fn write_parts<S>(stream: &mut S, head: &[u8], payload: &[u8]) -> io::Result<()>
where
    S: AsyncWrite + Unpin,
{
    let mut sent = 0;
    while sent < head.len() {
        let n = stream.write_vectored(&[IoSlice::new(&head[sent..]), IoSlice::new(payload)]).await?;
        if n == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        sent += n;
    }
    stream.write_all(&payload[sent - head.len()..]).await
}

fn no_key(e: WsError) -> SessionError {
    SessionError::Io { kind: io::ErrorKind::Other, text: e.to_string() }
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncReadExt as _;

    use super::*;

    /// A large payload of a server goes out uncopied, and the wire holds the
    /// bytes that `encode_slice` gives: also through a stream that takes a
    /// few bytes at a time, which cuts the head.
    #[tokio::test]
    async fn an_uncopied_frame_of_a_server_is_the_encoded_frame() {
        let payload: Vec<u8> = (0..UNCOPIED + 3).map(|n| (n % 251) as u8).collect();
        for room in [3, 7, 1 << 20] {
            for len in [UNCOPIED - 1, UNCOPIED, UNCOPIED + 3] {
                let (mut near, mut far) = tokio::io::duplex(room);
                let part = &payload[..len];
                let (sent, got) = tokio::join!(
                    async move {
                        write_frame_as(&mut near, Role::Server, false, frame::OPCODE_BINARY, part).await
                    },
                    async move {
                        let mut got = Vec::new();
                        far.read_to_end(&mut got).await.map(|_| got)
                    }
                );
                sent.unwrap();
                let want = frame::encode_slice(true, frame::OPCODE_BINARY, part, Role::Server, [0; 4]);
                assert!(got.unwrap() == want, "a payload of {len} bytes through {room} bytes of room");
            }
        }
    }
}
