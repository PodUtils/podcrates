//! A bounded pipe between session layers. An empty direction releases its
//! storage after a rest, even when neither end polls it again.

use std::collections::VecDeque;
use std::io::{self, IoSlice};
use std::pin::Pin;
use std::sync::{Arc, Mutex, Weak};
use std::task::{Context, Poll, Waker, ready};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::task::coop;
use tokio::time::Instant;

use pod_ws::body::REST;

const SMALL: usize = 4 << 10;

/// One end of a two-way pipe.
pub struct Pipe {
    input: Arc<Mutex<Buffer>>,
    output: Arc<Mutex<Buffer>>,
}

impl std::fmt::Debug for Pipe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pipe(..)")
    }
}

/// Two ends, with room for `limit` bytes in each direction.
///
/// # Panics
///
/// Panics if the limit is zero.
#[track_caller]
pub fn pair(limit: usize) -> (Pipe, Pipe) {
    assert!(limit > 0, "a pipe needs positive capacity");
    let buffer = || Arc::new(Mutex::new(Buffer { limit, ..Buffer::default() }));
    let (a, b) = (buffer(), buffer());
    (Pipe { input: a.clone(), output: b.clone() }, Pipe { input: b, output: a })
}

#[derive(Default)]
struct Buffer {
    limit: usize,
    bytes: VecDeque<u8>,
    closed: bool,
    reader: Option<Waker>,
    writer: Option<Waker>,
    small_at: Option<Instant>,
    trimming: bool,
}

impl Buffer {
    fn close(&mut self) -> (Option<Waker>, Option<Waker>) {
        self.closed = true;
        (self.reader.take(), self.writer.take())
    }

    fn trim_after_rest(&mut self, pipe: &Arc<Mutex<Self>>) -> Option<Trim> {
        if self.bytes.len() > SMALL || self.bytes.capacity() <= SMALL {
            self.small_at = None;
            return None;
        }
        if self.closed {
            self.bytes.shrink_to_fit();
            return None;
        }
        self.small_at = Some(Instant::now());
        if self.trimming {
            return None;
        }
        self.trimming = true;
        Some(Trim(Arc::downgrade(pipe)))
    }
}

/// Dropping a runtime also releases the spare space of its idle pipes.
struct Trim(Weak<Mutex<Buffer>>);

impl Drop for Trim {
    fn drop(&mut self) {
        if let Some(pipe) = self.0.upgrade() {
            let mut buf = pipe.lock().unwrap();
            buf.trimming = false;
            if buf.bytes.len() <= SMALL {
                buf.bytes.shrink_to_fit();
            }
        }
    }
}

impl Trim {
    fn start(self) {
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let trim = self;
                let mut until = Instant::now() + REST;
                loop {
                    tokio::time::sleep_until(until).await;
                    let Some(pipe) = trim.0.upgrade() else { return };
                    let Some(at) = pipe.lock().unwrap().small_at else { return };
                    until = at + REST;
                    if until <= Instant::now() {
                        return;
                    }
                }
            });
        }
    }
}

fn wake(waker: Option<Waker>) {
    if let Some(waker) = waker {
        waker.wake();
    }
}

impl AsyncRead for Pipe {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, dst: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let budget = ready!(coop::poll_proceed(cx));
        let mut buf = self.input.lock().unwrap();
        if !buf.bytes.is_empty() && dst.remaining() > 0 {
            let count = dst.remaining().min(buf.bytes.len());
            let (a, b) = buf.bytes.as_slices();
            let first = count.min(a.len());
            dst.put_slice(&a[..first]);
            dst.put_slice(&b[..count - first]);
            buf.bytes.drain(..count);
            let trim = buf.trim_after_rest(&self.input);
            let writer = buf.writer.take();
            drop(buf);
            wake(writer);
            if let Some(trim) = trim {
                trim.start();
            }
        } else if !buf.closed && dst.remaining() > 0 {
            let old = buf.reader.replace(cx.waker().clone());
            drop(buf);
            drop(old);
            return Poll::Pending;
        }
        budget.made_progress();
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Pipe {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, src: &[u8]) -> Poll<io::Result<usize>> {
        self.poll_write_vectored(cx, &[IoSlice::new(src)])
    }

    fn is_write_vectored(&self) -> bool {
        true
    }

    fn poll_write_vectored(self: Pin<&mut Self>, cx: &mut Context<'_>, src: &[IoSlice<'_>]) -> Poll<io::Result<usize>> {
        let budget = ready!(coop::poll_proceed(cx));
        let mut buf = self.output.lock().unwrap();
        if buf.closed {
            return Poll::Ready(Err(io::ErrorKind::BrokenPipe.into()));
        }
        let room = buf.limit - buf.bytes.len();
        if room == 0 && src.iter().any(|part| !part.is_empty()) {
            let old = buf.writer.replace(cx.waker().clone());
            drop(buf);
            drop(old);
            return Poll::Pending;
        }
        let mut written = 0;
        for part in src {
            let n = (room - written).min(part.len());
            let used = buf.bytes.len();
            if used + n > buf.bytes.capacity() {
                let goal = (used + n).max(buf.bytes.capacity().saturating_mul(2)).min(buf.limit);
                buf.bytes.reserve_exact(goal - used);
            }
            buf.bytes.extend(&part[..n]);
            written += n;
            if written == room {
                break;
            }
        }
        if written > 0 && buf.small_at.is_some() {
            buf.small_at = (buf.bytes.len() <= SMALL).then(Instant::now);
        }
        let reader = if written == 0 { None } else { buf.reader.take() };
        drop(buf);
        wake(reader);
        budget.made_progress();
        Poll::Ready(Ok(written))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        let (reader, writer) = self.output.lock().unwrap().close();
        wake(reader);
        wake(writer);
        Poll::Ready(Ok(()))
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        let (reader, writer) = {
            let mut buf = self.input.lock().unwrap();
            buf.bytes = VecDeque::new();
            buf.close()
        };
        wake(reader);
        wake(writer);
        let (reader, writer) = self.output.lock().unwrap().close();
        wake(reader);
        wake(writer);
    }
}

#[cfg(test)]
mod tests;
