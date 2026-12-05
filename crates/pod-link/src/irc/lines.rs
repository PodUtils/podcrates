//! The reader of IRC lines with a limit on the length of each line. The
//! client and the stand-in read with it, so that a peer that sends no line
//! end cannot fill the memory.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt};

/// The lines of a byte stream, each at most `max` bytes with its line end.
pub struct Lines<R> {
    io: R,
    buf: Vec<u8>,
    max: usize,
}

impl<R: AsyncRead + Unpin> Lines<R> {
    pub fn new(io: R, max: usize) -> Lines<R> {
        Lines { io, buf: Vec::new(), max }
    }

    /// The next line with no CR and LF, or none at a clean end. A line of
    /// more than `max` bytes, and an end in a line, are errors. Cancel safe:
    /// the bytes that came stay in the buffer.
    pub async fn next(&mut self) -> io::Result<Option<String>> {
        let mut chunk = [0u8; 4096];
        loop {
            if let Some(end) = self.buf.iter().position(|b| *b == b'\n') {
                if end + 1 > self.max {
                    return Err(too_long(end + 1, self.max));
                }
                let text = String::from_utf8_lossy(&self.buf[..end]).trim_end_matches('\r').to_string();
                self.buf.drain(..=end);
                return Ok(Some(text));
            }
            if self.buf.len() > self.max {
                return Err(too_long(self.buf.len(), self.max));
            }
            let n = self.io.read(&mut chunk).await?;
            if n == 0 {
                if self.buf.is_empty() {
                    return Ok(None);
                }
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the peer ended the stream in a line"));
            }
            self.buf.extend_from_slice(&chunk[..n]);
        }
    }
}

fn too_long(len: usize, max: usize) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("an IRC line of {len} bytes or more, more than {max}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn each_line_comes_with_no_line_end() {
        let mut lines = Lines::new(&b"PING :a\r\n:x 001 n :hi\nlast\r\n"[..], 64);
        assert_eq!(lines.next().await.unwrap().as_deref(), Some("PING :a"));
        assert_eq!(lines.next().await.unwrap().as_deref(), Some(":x 001 n :hi"));
        assert_eq!(lines.next().await.unwrap().as_deref(), Some("last"));
        assert_eq!(lines.next().await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_line_over_the_limit_is_an_error() {
        // A line of exactly the limit passes; one byte more fails.
        let exact = [vec![b'a'; 14], b"\r\n".to_vec()].concat();
        assert_eq!(Lines::new(&exact[..], 16).next().await.unwrap().map(|l| l.len()), Some(14));
        let long = [vec![b'a'; 15], b"\r\n".to_vec()].concat();
        let err = Lines::new(&long[..], 16).next().await.unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        // A peer that sends no line end fails at the limit, not at its end.
        let endless = vec![b'a'; 1 << 20];
        let err = Lines::new(&endless[..], 16).next().await.unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[tokio::test]
    async fn an_end_in_a_line_is_an_error() {
        let err = Lines::new(&b"PING :a"[..], 64).next().await.unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
    }
}
