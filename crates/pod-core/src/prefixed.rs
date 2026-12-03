//! A stream whose first bytes were read already: a reader that took bytes
//! to decide (the head of a request, the version line of a server) gives
//! them back, and the next reader gets them first.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// `first`, then the bytes of `inner`; writes go to `inner`.
pub struct Prefixed<S> {
    first: Vec<u8>,
    at: usize,
    inner: S,
}

impl<S> Prefixed<S> {
    pub fn new(first: Vec<u8>, inner: S) -> Prefixed<S> {
        Prefixed { first, at: 0, inner }
    }

    /// Put `bytes` before the bytes that are not read yet: the bytes after a
    /// head that a reader took belong to the next read.
    pub fn put_back(&mut self, mut bytes: Vec<u8>) {
        bytes.extend_from_slice(&self.first[self.at..]);
        self.first = bytes;
        self.at = 0;
    }

    /// The bytes given back that no read took yet.
    pub fn unread(&self) -> &[u8] {
        &self.first[self.at..]
    }

    /// The stream under the bytes given back.
    pub fn get_ref(&self) -> &S {
        &self.inner
    }

    /// The bytes given back that no read took yet, and the stream: a caller
    /// that takes the stream on (a move of its socket) carries them or
    /// refuses.
    pub fn into_parts(mut self) -> (Vec<u8>, S) {
        self.first.drain(..self.at);
        (self.first, self.inner)
    }
}

impl<S: std::fmt::Debug> std::fmt::Debug for Prefixed<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Prefixed").field("unread", &self.unread().len()).field("inner", &self.inner).finish()
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Prefixed<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = &mut *self;
        if this.at < this.first.len() {
            let n = (this.first.len() - this.at).min(buf.remaining());
            buf.put_slice(&this.first[this.at..this.at + n]);
            this.at += n;
            if this.at == this.first.len() {
                this.first = Vec::new();
                this.at = 0;
            }
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut this.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Prefixed<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.inner.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn the_bytes_given_back_come_first_then_the_stream() {
        let (near, mut far) = tokio::io::duplex(64);
        let mut io = Prefixed::new(b"SSH-2.0-x\r\n".to_vec(), near);
        far.write_all(b"after").await.unwrap();
        let mut small = [0u8; 4];
        io.read_exact(&mut small).await.unwrap();
        assert_eq!(&small, b"SSH-", "a read smaller than the bytes given back");
        assert_eq!(io.unread(), b"2.0-x\r\n");
        let mut rest = [0u8; 12];
        io.read_exact(&mut rest).await.unwrap();
        assert_eq!(&rest, b"2.0-x\r\nafter");
        assert!(io.unread().is_empty());
    }

    #[tokio::test]
    async fn put_back_goes_before_the_bytes_not_read_yet() {
        let (near, far) = tokio::io::duplex(64);
        drop(far);
        let mut io = Prefixed::new(b"abcdef".to_vec(), near);
        let mut two = [0u8; 2];
        io.read_exact(&mut two).await.unwrap();
        io.put_back(b"XY".to_vec());
        let mut all = Vec::new();
        io.read_to_end(&mut all).await.unwrap();
        assert_eq!(all, b"XYcdef", "the bytes given back, the rest, then the end of the stream");
        assert!(io.into_parts().0.is_empty());
        let (near, _far) = tokio::io::duplex(64);
        let mut io = Prefixed::new(b"abcdef".to_vec(), near);
        io.read_exact(&mut two).await.unwrap();
        assert_eq!(io.into_parts().0, b"cdef", "the parts keep the bytes that no read took");
    }

    #[tokio::test]
    async fn writes_go_to_the_stream() {
        let (near, mut far) = tokio::io::duplex(64);
        let mut io = Prefixed::new(b"first".to_vec(), near);
        io.write_all(b"to the far end").await.unwrap();
        io.shutdown().await.unwrap();
        let mut got = Vec::new();
        far.read_to_end(&mut got).await.unwrap();
        assert_eq!(got, b"to the far end");
        assert_eq!(io.unread(), b"first", "a write takes none of the bytes given back");
        assert_eq!(io.is_write_vectored(), io.get_ref().is_write_vectored());
    }
}
