//! The frames of a held link on a local socket. Each frame is its length in
//! 4 bytes (big-endian), then that many bytes. The session carries the
//! frames as they are, so the far end reads the same frames from its side
//! of the layer.
//!
//! A local client can leave and another can come, while the session goes
//! on. [`Frames`] moves only whole frames: a part of a frame that a client
//! wrote before it left never goes to the session, so the next client
//! starts at a frame boundary. A frame of the far end whose write to a
//! client failed goes again to the next client. A frame that the socket
//! took before its client left is lost to the next client: the socket has
//! no acknowledgement, so the application acknowledges what it needs.

use std::collections::VecDeque;
use std::fmt;
use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::watch;

/// The bytes of the length before each frame.
pub const HEAD: usize = 4;
/// The largest frame by default: 1 MiB.
pub const MAX_FRAME: usize = 1 << 20;
/// The bytes of one read from either side.
const CHUNK: usize = 64 * 1024;

/// A frame that cannot be carried.
#[derive(Debug)]
pub enum FrameError {
    /// The length of a frame is more than the limit.
    TooLarge { len: usize, most: usize },
    /// The session failed.
    Io(io::Error),
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::TooLarge { len, most } => {
                write!(f, "a frame of {len} bytes is more than the limit of {most} bytes")
            }
            FrameError::Io(e) => write!(f, "the session failed: {e}"),
        }
    }
}

impl std::error::Error for FrameError {}

/// `payload` as a frame: its length, then its bytes.
pub fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEAD + payload.len());
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

/// Whole frames out of bytes that come in parts.
#[derive(Debug)]
pub struct Unframer {
    buf: Vec<u8>,
    most: usize,
}

impl Unframer {
    /// An unframer that refuses a frame of more than `most` bytes.
    pub fn new(most: usize) -> Unframer {
        Unframer { buf: Vec::new(), most }
    }

    /// The next bytes of the stream.
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// The bytes of a frame that is not whole yet.
    pub fn partial(&self) -> usize {
        self.buf.len()
    }

    /// The next whole frame, its length first; none until one is whole.
    pub fn next_frame(&mut self) -> Result<Option<Vec<u8>>, FrameError> {
        let Some(head) = self.buf.first_chunk::<HEAD>() else { return Ok(None) };
        let len = u32::from_be_bytes(*head) as usize;
        if len > self.most {
            return Err(FrameError::TooLarge { len, most: self.most });
        }
        if self.buf.len() < HEAD + len {
            return Ok(None);
        }
        let rest = self.buf.split_off(HEAD + len);
        Ok(Some(std::mem::replace(&mut self.buf, rest)))
    }
}

/// Why [`Frames::serve`] returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Left {
    /// The local client left; the session goes on for the next client.
    Client,
    /// The session ended its bytes: no client gets more.
    Session,
}

/// The frames between the application side of a session and the local
/// clients, one client at a time.
pub struct Frames<T> {
    session: T,
    down: Unframer,
    /// The far end's frames that no client took whole yet, in order.
    pending: VecDeque<Vec<u8>>,
    most: usize,
    ended: bool,
}

impl<T: AsyncRead + AsyncWrite + Unpin> Frames<T> {
    /// The frames of `session` (the application side of the held link),
    /// each of `most` bytes at most.
    pub fn new(session: T, most: usize) -> Frames<T> {
        Frames { session, down: Unframer::new(most), pending: VecDeque::new(), most, ended: false }
    }

    /// The far end's frames that wait for a client.
    pub fn waiting(&self) -> usize {
        self.pending.len()
    }

    /// Move frames between the session and `client` until the client leaves
    /// or the session ends. A frame of more than the limit from the client
    /// ends this client with [`FrameError::TooLarge`], and the session goes
    /// on with none of its bytes; one from the far end ends the session.
    pub async fn serve<S: AsyncRead + AsyncWrite + Unpin>(&mut self, client: S) -> Result<Left, FrameError> {
        if self.ended && self.pending.is_empty() {
            return Ok(Left::Session);
        }
        let Frames { session, down, pending, most, ended } = self;
        let (mut from_session, mut to_session) = tokio::io::split(session);
        let (mut from_client, mut to_client) = tokio::io::split(client);
        // Set when either direction stops; the other stops at its next
        // frame boundary, never inside a frame.
        let (stop, stopped) = watch::channel(false);
        let up = async {
            let mut stopped = stopped.clone();
            let mut unframer = Unframer::new(*most);
            let mut buf = vec![0u8; CHUNK];
            let left = loop {
                match unframer.next_frame() {
                    Err(e) => break Err(e),
                    Ok(Some(f)) => {
                        if let Err(e) = to_session.write_all(&f).await {
                            break Err(FrameError::Io(e));
                        }
                        continue;
                    }
                    Ok(None) => {}
                }
                if let Err(e) = to_session.flush().await {
                    break Err(FrameError::Io(e));
                }
                let read = tokio::select! {
                    read = from_client.read(&mut buf) => read,
                    _ = stopped.wait_for(|s| *s) => break Ok(Left::Client),
                };
                match read {
                    Ok(0) | Err(_) => break Ok(Left::Client),
                    Ok(n) => unframer.push(&buf[..n]),
                }
            };
            let _ = stop.send(true);
            left
        };
        let down = async {
            let mut stopped = stopped.clone();
            let mut buf = vec![0u8; CHUNK];
            let left = loop {
                if let Some(f) = pending.front() {
                    if to_client.write_all(f).await.is_err() || to_client.flush().await.is_err() {
                        break Ok(Left::Client);
                    }
                    pending.pop_front();
                    continue;
                }
                if *ended {
                    let _ = to_client.shutdown().await;
                    break Ok(Left::Session);
                }
                let read = tokio::select! {
                    read = from_session.read(&mut buf) => read,
                    _ = stopped.wait_for(|s| *s) => break Ok(Left::Client),
                };
                match read {
                    Ok(0) => *ended = true,
                    Ok(n) => {
                        down.push(&buf[..n]);
                        let whole = loop {
                            match down.next_frame() {
                                Ok(Some(f)) => pending.push_back(f),
                                Ok(None) => break Ok(()),
                                Err(e) => break Err(e),
                            }
                        };
                        if let Err(e) = whole {
                            break Err(e);
                        }
                    }
                    Err(e) => break Err(FrameError::Io(e)),
                }
            };
            let _ = stop.send(true);
            left
        };
        let (up, down) = tokio::join!(up, down);
        match (up, down) {
            (_, Ok(Left::Session)) | (Ok(Left::Session), _) => Ok(Left::Session),
            (Err(e), _) | (_, Err(e)) => Err(e),
            _ => Ok(Left::Client),
        }
    }

    /// The application side of the session, back.
    pub fn into_inner(self) -> T {
        self.session
    }
}

impl<T> fmt::Debug for Frames<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Frames")
            .field("waiting", &self.pending.len())
            .field("partial", &self.down.partial())
            .field("ended", &self.ended)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_in_parts_come_out_whole_and_a_large_one_is_refused() {
        let mut unframer = Unframer::new(8);
        let mut stream = frame(b"one");
        stream.extend(frame(b""));
        stream.extend(frame(b"three"));
        for byte in &stream {
            unframer.push(std::slice::from_ref(byte));
        }
        let mut got = Vec::new();
        while let Some(f) = unframer.next_frame().unwrap() {
            got.push(f[HEAD..].to_vec());
        }
        assert_eq!(got, vec![b"one".to_vec(), Vec::new(), b"three".to_vec()]);
        unframer.push(&frame(b"too long!"));
        assert!(matches!(unframer.next_frame(), Err(FrameError::TooLarge { len: 9, most: 8 })));
    }
}
