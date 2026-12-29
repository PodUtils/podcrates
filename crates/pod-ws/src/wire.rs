//! Frames on a stream, as each side writes them and reads the other's
//! (RFC 6455 section 5.1): a client masks each frame with a fresh key, a
//! server masks none, and each side takes only the other's kind. A session
//! is a client's unless it is made a server's ([`crate::server`]).

use std::io::{self, IoSlice};

use bytes::{Buf, BytesMut};
use tokio::io::{AsyncWrite, AsyncWriteExt};

use std::sync::Arc;

use crate::body::{Body, Pool};
use crate::client::Event;
use crate::error::{SessionError, WsError};
use crate::frame::{self, HeadBytes, Role};

/// A server's payload of this size or more goes out from its own buffer: the
/// head and the payload are two parts of one write, with no copy of the
/// payload. The bytes on the wire are the same.
pub(crate) const UNCOPIED: usize = 64 * 1024;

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

/// The first whole frame of `buf`, taken out of it, with its payload in a body
/// of `pool`, or in one of its own.
pub(crate) fn next_frame(
    buf: &mut BytesMut,
    sender: Role,
    cap: usize,
    pool: Option<&Arc<Pool>>,
) -> Result<Option<(bool, u8, Body)>, WsError> {
    let Some(head) = frame::decode_head(buf, sender, cap)? else { return Ok(None) };
    let mut body = pool.map_or_else(|| Body::bare(head.len), |pool| pool.take(head.len));
    head.payload(buf, &mut body);
    buf.advance(head.end());
    Ok(Some((head.fin, head.opcode, body)))
}

/// The key of a frame of `role`; a client's is fresh, or zero as
/// [`write_frame_as`] says.
fn key_of(role: Role, zero_mask: bool) -> Result<Option<[u8; 4]>, SessionError> {
    match role {
        // The mask bit stays; the bytes read the same, unmasked or not.
        Role::Client if zero_mask => Ok(Some([0; 4])),
        // No bytes for a masking key: the frame cannot be sent (RFC 6455 5.3).
        Role::Client => crate::handshake::masking_key().map(Some).map_err(no_key),
        Role::Server => Ok(None),
    }
}

/// The bytes of one frame, as [`write_frame_as`] writes them.
pub(crate) fn frame_as(role: Role, zero_mask: bool, opcode: u8, payload: &[u8]) -> Result<Vec<u8>, SessionError> {
    // `encode_slice` writes no key for a server.
    let key = key_of(role, zero_mask)?.unwrap_or_default();
    Ok(frame::encode_slice(true, opcode, payload, role, key))
}

/// Write one frame whose payload is `bytes[at..end]`, as [`write_frame_as`]
/// does, with no copy of it: the mask goes over the payload in its place, and
/// the head into the bytes before it, which are the caller's no more.
pub(crate) async fn write_frame_placed<S>(
    stream: &mut S,
    role: Role,
    zero_mask: bool,
    opcode: u8,
    (bytes, at, end): (&mut [u8], usize, usize),
) -> Result<(), SessionError>
where
    S: AsyncWrite + Unpin,
{
    let key = key_of(role, zero_mask)?;
    if let Some(key) = key {
        frame::apply_mask(&mut bytes[at..end], key);
    }
    let head = HeadBytes::of(true, opcode, end - at, role, key);
    let written = match at.checked_sub(head.len()) {
        Some(start) => {
            bytes[start..at].copy_from_slice(&head);
            stream.write_all(&bytes[start..end]).await
        }
        None => write_parts(stream, &head, &bytes[at..end]).await,
    };
    written.map_err(|e| SessionError::io(&e))?;
    stream.flush().await.map_err(|e| SessionError::io(&e))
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
    let bytes = frame_as(role, zero_mask, opcode, payload)?;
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

    /// A frame that is written in the place of its payload is the encoded one,
    /// with room for its head and with none, for each form of the length; and
    /// it reads back in a body of a pool.
    #[tokio::test]
    async fn a_frame_written_in_its_place_is_the_encoded_frame() {
        let pool = Arc::new(Pool::default());
        for len in [0, 1, 125, 126, 65_535, 65_536] {
            let payload: Vec<u8> = (0..len).map(|n| (n % 251) as u8).collect();
            for room in [0, 3, 14, 64] {
                for (role, zero_mask) in [(Role::Server, false), (Role::Client, true), (Role::Client, false)] {
                    let mut bytes = vec![0xee; room];
                    bytes.extend_from_slice(&payload);
                    let mut out = Vec::new();
                    let place = (&mut bytes[..], room, room + len);
                    write_frame_placed(&mut out, role, zero_mask, frame::OPCODE_BINARY, place).await.unwrap();
                    let (frame, used) = frame::decode_capped(&out, role, 1 << 20).unwrap().expect("a whole frame");
                    assert_eq!((used, frame.payload.len()), (out.len(), len), "{role:?} {len} {room}");
                    assert!(frame.payload == payload, "{role:?} {len} {room}");
                    if role == Role::Server || zero_mask {
                        let want = frame::encode_slice(true, frame::OPCODE_BINARY, &payload, role, [0; 4]);
                        assert!(out == want, "{role:?} {len} {room}");
                    }
                    let mut wire = BytesMut::from(&out[..]);
                    wire.extend_from_slice(b"next");
                    let (fin, opcode, body) = next_frame(&mut wire, role, 1 << 20, Some(&pool)).unwrap().unwrap();
                    assert_eq!((fin, opcode, &wire[..]), (true, frame::OPCODE_BINARY, &b"next"[..]));
                    assert!(body[..] == payload[..], "{role:?} {len} {room}");
                }
            }
        }
    }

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
                    async move { write_frame_as(&mut near, Role::Server, false, frame::OPCODE_BINARY, part).await },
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
