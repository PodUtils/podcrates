#![doc = include_str!("held_stdin/README.md")]

use crate::Class;
use std::fs::File;
use std::future::Future;
use std::io::{self, Read, Seek};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;
use tokio::io::{AsyncRead, ReadBuf};
use tokio::time::{Instant, Sleep};

mod plain;
#[cfg(unix)]
mod ready;
#[cfg_attr(unix, path = "held_stdin/unix.rs")]
#[cfg_attr(windows, path = "held_stdin/windows.rs")]
mod system;
#[cfg(test)]
mod tests;

/// Limits stop further preview until the verdict. Zero disables preview.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub limit: usize,
    pub time: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Self { limit: 16 * 1024, time: Duration::from_secs(30) }
    }
}

/// The preview this reader can use. A disabled preview waits for yes.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Capability {
    Pipe,
    Socket,
    SeekBack,
    Empty,
    WaitForYes,
}

/// Input delivered early, input consumed and output actually written.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Movement {
    pub seen: bool,
    pub taken: bool,
    pub written: bool,
}

impl Movement {
    fn exit_class(self, cause: Class) -> Class {
        if self.taken || self.written { Class::IoErr } else { cause }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Held,
    Yes,
    End,
}

/// One reader and its verdict. Select between reading and the peer's reply.
pub struct HeldStdin {
    file: Arc<File>,
    look: Option<system::Look>,
    capability: Capability,
    settings: Settings,
    state: State,
    movement: Movement,
    origin: Option<u64>,
    prefix: Vec<u8>,
    delivered: usize,
    available: usize,
    started: Option<Instant>,
    timer: Option<Pin<Box<Sleep>>>,
    wakes: u64,
    plain: plain::Reader,
}

impl HeldStdin {
    /// Run a session on stdin. Only an accepted session can return success.
    pub async fn run<T>(
        settings: Settings,
        session: impl AsyncFnOnce(&mut Self) -> Result<T, Class>,
    ) -> Result<T, Class> {
        Self::open(settings).map_err(|e| Class::of_io(e.kind()))?.finish(session).await
    }

    /// Run a session on an exclusive input file or stream.
    pub async fn run_file<T>(
        file: File,
        settings: Settings,
        session: impl AsyncFnOnce(&mut Self) -> Result<T, Class>,
    ) -> Result<T, Class> {
        Self::from_file(file, settings).map_err(|e| Class::of_io(e.kind()))?.finish(session).await
    }

    async fn finish<T>(mut self, session: impl AsyncFnOnce(&mut Self) -> Result<T, Class>) -> Result<T, Class> {
        let result = session(&mut self).await;
        let cause = match result {
            Ok(value) if self.state == State::Yes => {
                self.plain.settle(&mut self.movement).await;
                return Ok(value);
            }
            Ok(_) => Class::Protocol,
            Err(cause) => cause,
        };
        if self.state == State::Held
            && let Err(error) = self.said_no()
        {
            return Err(self.exit_class(Class::of_io(error.kind())).await);
        }
        Err(self.exit_class(cause).await)
    }

    /// Duplicate stdin. A closed descriptor returns an error without moving a byte.
    fn open(settings: Settings) -> io::Result<Self> {
        Self::from_file(system::stdin()?, settings)
    }

    /// Use this open file description. Its reader and cursor must be exclusive.
    fn from_file(mut file: File, settings: Settings) -> io::Result<Self> {
        let (capability, look) = if settings.limit == 0 || settings.time.is_zero() {
            // A strict hold must also work when a sandbox kills a tee probe.
            (Capability::WaitForYes, None)
        } else {
            system::classify(&file, settings.limit)?
        };
        let origin = if capability == Capability::SeekBack { Some(file.stream_position()?) } else { None };
        Ok(Self {
            file: Arc::new(file),
            look,
            capability,
            settings,
            state: State::Held,
            movement: Movement::default(),
            origin,
            prefix: Vec::new(),
            delivered: 0,
            available: 0,
            started: None,
            timer: None,
            wakes: 0,
            plain: plain::Reader::default(),
        })
    }

    pub fn capability(&self) -> Capability {
        self.capability
    }
    /// Snapshot of completed reads and reported writes. The runner settles an outstanding read on return.
    pub fn movement(&self) -> Movement {
        self.movement
    }
    /// Count completed waits for another look.
    pub fn preview_wakeups(&self) -> u64 {
        self.wakes
    }
    /// Pass the count returned by a successful stdout write.
    pub fn wrote(&mut self, n: usize) {
        self.movement.written |= n != 0;
    }

    /// Wait for any outstanding accepted read before classifying a failure.
    async fn exit_class(&mut self, cause: Class) -> Class {
        self.plain.settle(&mut self.movement).await;
        self.movement.exit_class(cause)
    }

    /// End preview. A failed commit ends this reader.
    pub fn said_yes(&mut self) -> io::Result<()> {
        if self.state != State::Held {
            return Err(io::Error::other("stdin verdict already set"));
        }
        self.timer = None;
        self.state = State::End;
        if self.delivered != 0 {
            if let Some(origin) = self.origin {
                self.check_position(origin)?;
            } else if let Some(look) = &self.look {
                look.commit(&self.file, &self.prefix[..self.delivered], &mut self.movement)?;
            }
        }
        self.origin = None;
        self.prefix = Vec::new();
        self.look = None;
        self.state = State::Yes;
        Ok(())
    }

    fn check_position(&self, origin: u64) -> io::Result<()> {
        if self.file.as_ref().stream_position()? != origin + self.delivered as u64 {
            return Err(changed());
        }
        Ok(())
    }

    /// Restore a file cursor. A failed rewind keeps the input marked as taken.
    fn said_no(&mut self) -> io::Result<()> {
        if self.state != State::Held {
            return Err(io::Error::other("stdin verdict already set"));
        }
        self.state = State::End;
        self.timer = None;
        if let Some(origin) = self.origin.take().filter(|_| self.delivered != 0) {
            self.check_position(origin)?;
            self.file.as_ref().seek(io::SeekFrom::Start(origin))?;
            self.movement.taken = false;
        }
        self.prefix = Vec::new();
        self.look = None;
        Ok(())
    }

    fn preview(&mut self, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        if self.capability == Capability::Empty {
            return Poll::Ready(Ok(()));
        }
        let remaining = self.settings.limit - self.delivered;
        if remaining == 0 || self.capability == Capability::WaitForYes {
            return Poll::Pending;
        }
        let started = *self.started.get_or_insert_with(Instant::now);
        if let Some(timer) = self.timer.as_mut() {
            ready!(timer.as_mut().poll(cx));
            self.timer = None;
            self.wakes += 1;
        }
        let left = self.settings.time.saturating_sub(started.elapsed());
        if left.is_zero() {
            return Poll::Pending;
        }
        if let Some(origin) = self.origin {
            self.check_position(origin)?;
            let n = remaining.min(buf.remaining());
            let n = self.file.as_ref().read(buf.initialize_unfilled_to(n))?;
            buf.advance(n);
            self.movement.seen |= n != 0;
            self.movement.taken |= n != 0;
            self.delivered += n;
            return Poll::Ready(Ok(()));
        }

        if self.available == self.delivered {
            let look = self.look.as_ref().expect("stream preview");
            let len = self.delivered.saturating_add(64 * 1024).min(self.settings.limit);
            let mut fresh = vec![0; len];
            let (n, eof) = look.peek(&self.file, &mut fresh)?;
            if !fresh[..n].starts_with(&self.prefix[..self.delivered]) {
                return Poll::Ready(Err(changed()));
            }
            self.prefix = fresh;
            self.available = n;
            if n == self.delivered {
                if eof {
                    return Poll::Ready(Ok(()));
                }
                let next = Instant::now() + left.min(Duration::from_millis(10));
                let mut timer = Box::pin(tokio::time::sleep_until(next));
                let poll = timer.as_mut().poll(cx);
                self.timer = Some(timer);
                if poll.is_ready() {
                    cx.waker().wake_by_ref();
                }
                return Poll::Pending;
            }
        }
        let n = buf.remaining().min(self.available - self.delivered);
        buf.put_slice(&self.prefix[self.delivered..self.delivered + n]);
        self.delivered += n;
        self.movement.seen = true;
        Poll::Ready(Ok(()))
    }
}

fn changed() -> io::Error {
    io::Error::other("stdin changed during preview")
}

impl Drop for HeldStdin {
    fn drop(&mut self) {
        if self.state == State::Held {
            let _ = self.said_no();
        }
    }
}

impl AsyncRead for HeldStdin {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if buf.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        match this.state {
            State::Held => this.preview(cx, buf),
            State::End => Poll::Ready(Ok(())),
            State::Yes => this.plain.poll(&this.file, &mut this.movement, cx, buf),
        }
    }
}
