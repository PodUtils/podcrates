//! A bounded pipe between session layers. An empty direction releases its
//! storage after a rest, even when neither end polls it again.

use std::io::{self, IoSlice};
use std::pin::Pin;
use std::sync::{Arc, Mutex, Weak};
use std::task::{Context, Poll, Waker, ready};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::task::coop;

use pod_ws::body::REST;

mod ring;
use ring::Ring;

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

/// Two ends, with room for `limit` bytes in each direction. A direction that
/// held more than 4 KiB starts a task that gives its storage back after a rest:
/// the runtime needs its timers, as each session of this crate does.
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
    bytes: Ring,
    closed: bool,
    reader: Option<Waker>,
    writer: Option<Waker>,
    /// Bytes moved since the last look of the task that trims.
    moved: bool,
    trimming: bool,
}

impl Buffer {
    fn close(&mut self) -> (Option<Waker>, Option<Waker>) {
        self.closed = true;
        (self.reader.take(), self.writer.take())
    }

    /// Whether the storage is much larger than the bytes that wait.
    fn spare(&self) -> bool {
        self.bytes.capacity() > SMALL && (self.bytes.len() <= SMALL || self.bytes.len() <= self.bytes.capacity() / 4)
    }

    /// The task that gives the spare storage back once nothing moved for a
    /// rest, unless it runs. No clock here: this is the path of each read.
    fn trim_after_rest(&mut self, pipe: &Arc<Mutex<Self>>) -> Option<Trim> {
        self.moved = true;
        if !self.spare() {
            return None;
        }
        if self.closed {
            self.bytes.shrink();
            return None;
        }
        if self.trimming {
            return None;
        }
        (self.trimming, self.moved) = (true, false);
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
            if buf.spare() {
                buf.bytes.shrink();
            }
        }
    }
}

impl Trim {
    fn start(self) {
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let trim = self;
                loop {
                    tokio::time::sleep(REST).await;
                    let Some(pipe) = trim.0.upgrade() else { return };
                    if !std::mem::take(&mut pipe.lock().unwrap().moved) {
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

/// Keep the waker of this task, and give the one that it replaces: the caller
/// drops that one outside the lock.
fn park(place: &mut Option<Waker>, cx: &Context<'_>) -> Option<Waker> {
    match place {
        Some(waker) if waker.will_wake(cx.waker()) => None,
        place => place.replace(cx.waker().clone()),
    }
}

impl Pipe {
    fn put<'a>(&self, cx: &mut Context<'_>, parts: impl Iterator<Item = &'a [u8]> + Clone) -> Poll<io::Result<usize>> {
        let budget = ready!(coop::poll_proceed(cx));
        let mut guard = self.output.lock().unwrap();
        let buf = &mut *guard;
        if buf.closed {
            return Poll::Ready(Err(io::ErrorKind::BrokenPipe.into()));
        }
        let room = buf.limit - buf.bytes.len();
        if room == 0 && parts.clone().any(|part| !part.is_empty()) {
            let old = park(&mut buf.writer, cx);
            drop(guard);
            drop(old);
            return Poll::Pending;
        }
        let mut written = 0;
        for part in parts {
            let n = (room - written).min(part.len());
            buf.bytes.push(&part[..n], buf.limit);
            written += n;
            if written == room {
                break;
            }
        }
        buf.moved |= written > 0;
        let reader = if written == 0 { None } else { buf.reader.take() };
        drop(guard);
        wake(reader);
        budget.made_progress();
        Poll::Ready(Ok(written))
    }
}

impl AsyncRead for Pipe {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, dst: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let budget = ready!(coop::poll_proceed(cx));
        let mut buf = self.input.lock().unwrap();
        if !buf.bytes.is_empty() && dst.remaining() > 0 {
            let count = dst.remaining().min(buf.bytes.len());
            let (a, b) = buf.bytes.front(count);
            dst.put_slice(a);
            dst.put_slice(b);
            buf.bytes.advance(count);
            let trim = buf.trim_after_rest(&self.input);
            let writer = buf.writer.take();
            drop(buf);
            wake(writer);
            if let Some(trim) = trim {
                trim.start();
            }
        } else if !buf.closed && dst.remaining() > 0 {
            let old = park(&mut buf.reader, cx);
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
        self.put(cx, std::iter::once(src))
    }

    fn is_write_vectored(&self) -> bool {
        true
    }

    fn poll_write_vectored(self: Pin<&mut Self>, cx: &mut Context<'_>, src: &[IoSlice<'_>]) -> Poll<io::Result<usize>> {
        self.put(cx, src.iter().map(|part| &**part))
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
            buf.bytes = Ring::default();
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
