//! The first bytes of a session, which go with its `OPEN`: a round trip less
//! before the far end's application answers them. The client sends them as
//! `DATA` from offset 0 right behind the `OPEN`, in one write, and keeps them
//! in its replay buffer as each other byte. A far end reads the records
//! behind an `OPEN` once it accepted the session, so one of `v0.101.0` takes
//! them too; one that refuses drops them.
//!
//! The layer does not prove its `DATA`: a relay can open a session of its own
//! and send these bytes again, as it can send each other byte that it saw. A
//! client whose start failed can also start again with the same bytes, while
//! the far end took them the first time ([`Early::held`]). So a caller that
//! starts more than once gives bytes that do no harm twice: the first message
//! of a channel above the layer (`pod-e2e`), or the first line of SSH
//! ([`ssh_line`]).

use std::future::Future;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};

use super::Settings;
use super::handshake::Established;
use super::link::Link;
use super::record::Record;

/// The most bytes that go with an `OPEN`.
pub const EARLY_DATA: usize = 16 * 1024;
/// The longest first line of SSH (RFC 4253, section 4.2).
const SSH_LINE: usize = 255;

/// The first line of SSH in `bytes`, its end included; nothing where they do
/// not start with a whole one. It is the same for each session of a client,
/// and a server that gets it twice loses nothing.
pub fn ssh_line(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().take(SSH_LINE).position(|b| *b == b'\n');
    match end {
        Some(end) if bytes.starts_with(b"SSH-") => &bytes[..=end],
        _ => &[],
    }
}

/// An application whose first bytes are read while its session has no link
/// yet, so that they can go with the `OPEN`. A read gives the bytes held
/// first, then those of the application.
#[derive(Debug)]
pub struct Early<A> {
    app: A,
    held: Vec<u8>,
    /// The application ended its bytes: it is not read again.
    ended: bool,
    /// The error of a read, for the reader that comes.
    failed: Option<io::Error>,
}

impl<A> Early<A> {
    pub fn new(app: A) -> Early<A> {
        Early { app, held: Vec::new(), ended: false, failed: None }
    }

    /// The first bytes of the application, [`EARLY_DATA`] at most, which no
    /// reader took. They stay until [`Early::went`].
    pub fn held(&self) -> &[u8] {
        &self.held
    }

    /// The bytes held that fit one start of a session of `settings`, for a
    /// caller that starts one time.
    pub fn first(&self, settings: &Settings) -> &[u8] {
        &self.held[..self.held.len().min(most(settings))]
    }

    /// The first `n` bytes held went out: a session took them. With none
    /// left, their memory goes too.
    pub fn went(&mut self, n: usize) {
        self.held.drain(..n.min(self.held.len()));
        if self.held.is_empty() {
            self.held = Vec::new();
        }
    }
}

impl<A: AsyncRead + Unpin> Early<A> {
    /// Wait for `wait` (a dial), and read the application meanwhile.
    pub async fn beside<F: Future>(&mut self, wait: F) -> F::Output {
        tokio::pin!(wait);
        let mut buf = vec![0u8; 4096];
        loop {
            let room = (EARLY_DATA - self.held.len()).min(buf.len());
            tokio::select! {
                // The application first: what it has when the wait ends goes too.
                biased;
                read = self.app.read(&mut buf[..room]), if room > 0 && !self.ended && self.failed.is_none() => {
                    match read {
                        Ok(0) => self.ended = true,
                        Ok(n) => self.held.extend_from_slice(&buf[..n]),
                        Err(e) => self.failed = Some(e),
                    }
                }
                done = &mut wait => return done,
            }
        }
    }
}

impl<A: AsyncRead + Unpin> AsyncRead for Early<A> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        if !self.held.is_empty() {
            let n = self.held.len().min(buf.remaining());
            buf.put_slice(&self.held[..n]);
            self.went(n);
            return Poll::Ready(Ok(()));
        }
        if let Some(failed) = self.failed.take() {
            return Poll::Ready(Err(failed));
        }
        if self.ended {
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.app).poll_read(cx, buf)
    }
}

impl<A: AsyncWrite + Unpin> AsyncWrite for Early<A> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.app).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.app).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.app).poll_shutdown(cx)
    }
}

/// The most first bytes of a session of `settings`: its replay buffer keeps
/// them.
fn most(settings: &Settings) -> usize {
    EARLY_DATA.min(settings.replay_capacity)
}

/// The bytes of `open` and of `first` behind it, for one write. Only a new
/// session has first bytes, and they fit its replay buffer.
pub(crate) fn flight(open: &Record, first: &[u8], settings: &Settings) -> io::Result<Vec<u8>> {
    let mut out = open.to_bytes().map_err(io::Error::other)?;
    if first.is_empty() {
        return Ok(out);
    }
    let new = matches!(open, Record::Open { opening: super::record::Opening::New { .. }, .. });
    let most = most(settings);
    if !new || first.len() > most {
        let why = format!("{} first bytes, where a new session takes {most} with its opening", first.len());
        return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
    }
    Record::Data { offset: 0, bytes: first.to_vec() }.encode(&mut out).map_err(io::Error::other)?;
    Ok(out)
}

/// The state of the session of `established`, whose `first` bytes went with
/// its `OPEN`: they are kept until the far end acknowledges them, as those
/// that the link's own writer sends.
pub(crate) fn link(settings: &Settings, established: &Established, first: &[u8]) -> Link {
    let mut link = settings.link(established);
    if let Err(e) = link.send(first, &mut Vec::new()) {
        link.fail(e);
    }
    link
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    #[test]
    fn only_a_whole_first_line_of_ssh_is_one() {
        let rows: [(&[u8], &[u8]); 6] = [
            (b"SSH-2.0-OpenSSH_9.9\r\nmore", b"SSH-2.0-OpenSSH_9.9\r\n"),
            (b"SSH-2.0-OpenSSH_9.9", b""),
            (b"GET / HTTP/1.1\r\n", b""),
            (b"\nSSH-2.0-x\n", b""),
            (b"", b""),
            (&[b'S'; 300], b""),
        ];
        for (bytes, line) in rows {
            assert_eq!(ssh_line(bytes), line, "{:?}", String::from_utf8_lossy(bytes));
        }
        let long = [&b"SSH-2.0-"[..], &[b'x'; 300], b"\n"].concat();
        assert_eq!(ssh_line(&long), b"");
    }

    /// The bytes that came while a dial ran are held up to the bound, given
    /// first to a reader, and only once; an end that came then is an end.
    #[tokio::test(start_paused = true)]
    async fn an_application_is_read_while_a_dial_runs() {
        let (mut user, app) = tokio::io::duplex(4 * EARLY_DATA);
        let mut early = Early::new(app);
        user.write_all(b"SSH-2.0-a\r\n").await.unwrap();
        let dial = tokio::time::sleep(std::time::Duration::from_secs(1));
        early.beside(dial).await;
        assert_eq!(early.held(), b"SSH-2.0-a\r\n");
        early.went(ssh_line(early.held()).len());
        assert_eq!(early.held(), b"");
        user.write_all(&[7; 2 * EARLY_DATA]).await.unwrap();
        user.shutdown().await.unwrap();
        early.beside(tokio::time::sleep(std::time::Duration::from_secs(1))).await;
        assert_eq!(early.held().len(), EARLY_DATA, "no more than the bound");
        let small = Settings { replay_capacity: 100, ..Settings::default() };
        assert_eq!((early.first(&small).len(), early.first(&Settings::default()).len()), (100, EARLY_DATA));
        let mut all = Vec::new();
        early.read_to_end(&mut all).await.unwrap();
        assert_eq!(all, [7; 2 * EARLY_DATA]);
        early.beside(std::future::ready(())).await;
        assert_eq!(early.read(&mut [0; 9]).await.unwrap(), 0, "the end stays the end");
    }

    /// A session that took each byte held leaves no memory of them.
    #[tokio::test(start_paused = true)]
    async fn the_bytes_that_went_leave_no_memory() {
        let mut early = Early::new(&[7u8; EARLY_DATA][..]);
        early.beside(tokio::time::sleep(std::time::Duration::from_secs(1))).await;
        early.went(EARLY_DATA);
        assert_eq!(early.held.capacity(), 0);
    }
}
