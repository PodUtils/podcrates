//! `podportal connect`: one session to the node of a pair on the standard input
//! and output, as the ProxyCommand of an SSH client takes one.
//!
//! The exit codes make a promise. Each code but 0 and 74 says that no byte of
//! the standard input was read and none of the standard output was written, so
//! the caller can take another way with the same streams. After the first byte
//! moved, each failure is 74, and `cause=` in its line has the word of the cause.
//!
//! The input is read while the relay is asked, so that the first line of SSH
//! goes with the opening of the session: a round trip sooner. So most failures
//! are 74. With `--hold-stdin` no byte moves before the node took the session.
//!
//! SIGHUP, which an SSH client sends its ProxyCommand at its exit, SIGTERM and
//! SIGINT end the input, also while the session opens. So the node hears the end
//! of the session, and does not keep its place for a link that never comes.

use std::io::{self, Read as _, Write as _};
use std::os::fd::AsRawFd as _;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context as Task, Poll, Waker, ready};
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_relay::failure::quiet;
use pod_relay::pair::parse_operator_part;
use pod_relay::reverse::several::{Config, NotStarted, Place, Session, Several};
use pod_relay::reverse::{OperatorLimits, Wire};
use pod_session::client::Outcome;
use pod_session::early::Early;
use pod_session::{End, GiveUp, Settings};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc;
use zeroize::Zeroizing;

use super::road::{self, WayFlags};

/// The bytes of one read of the standard input.
const CHUNK: usize = 64 << 10;
/// How long a session that a signal ends can take for its last bytes, and then
/// for the word to the node that nobody takes the rest.
const LEAVE: Duration = Duration::from_secs(5);

/// A signal this soon after the first one is of the same stop: Ctrl-C reaches
/// this program and its SSH client, which then sends its own.
const AGAIN: Duration = Duration::from_secs(1);

/// The flags of the operator.
#[derive(clap::Args, Debug, Clone)]
pub struct ConnectFlags {
    /// The operator's part of the pair, a private file. PODPORTAL_PAIR can hold it
    /// in place of a file.
    #[arg(long, value_name = "FILE")]
    pub pair_file: Option<PathBuf>,
    /// Read nothing from the standard input before the node took the session. It
    /// costs one round trip. A failure before that has the exit code of its cause,
    /// and another way can take the same input.
    #[arg(long)]
    pub hold_stdin: bool,
    #[command(flatten)]
    pub way: WayFlags,
}

/// Whether a byte of the caller's streams moved, and whether one still may.
#[derive(Default)]
struct Gate {
    moved: bool,
    /// No byte of the input is taken.
    closed: bool,
    /// The output takes none either: the session ends at both ends.
    cut: bool,
    /// Who waits for the output.
    waits: Option<Waker>,
}

type Shared = Arc<Mutex<Gate>>;

fn lock(gate: &Shared) -> MutexGuard<'_, Gate> {
    gate.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The standard input, which a thread reads. A read that waits for bytes holds
/// none: the thread waits until there are some, and then takes them under the
/// lock of the gate. So the gate says exactly whether a byte left the pipe.
struct Input {
    parts: mpsc::Receiver<io::Result<Vec<u8>>>,
    left: Vec<u8>,
    at: usize,
}

/// The sender of the parts of an [`Input`]; an empty one is its end.
type Parts = mpsc::Sender<io::Result<Vec<u8>>>;

impl Input {
    /// The input, which reads nothing before [`Input::read`].
    fn new() -> (Input, Parts) {
        let (send, parts) = mpsc::channel(4);
        (Input { parts, left: Vec::new(), at: 0 }, send)
    }

    /// Start the thread that reads the standard input for `send`.
    fn read(send: Parts, gate: Shared) -> io::Result<()> {
        let thread = std::thread::Builder::new().name("stdin".into());
        let started = thread.spawn(move || {
            loop {
                let read = readable().and_then(|()| {
                    let mut gate = lock(&gate);
                    if gate.closed {
                        return Ok(Vec::new());
                    }
                    let mut part = vec![0; CHUNK];
                    let n = io::stdin().lock().read(&mut part)?;
                    part.truncate(n);
                    gate.moved |= n > 0;
                    Ok(part)
                });
                let last = !matches!(&read, Ok(part) if !part.is_empty());
                if send.blocking_send(read).is_err() || last {
                    return;
                }
            }
        });
        started.map(drop)
    }
}

/// Wait until the standard input has bytes or its end.
fn readable() -> io::Result<()> {
    let mut fd = libc::pollfd { fd: io::stdin().as_raw_fd(), events: libc::POLLIN, revents: 0 };
    loop {
        // SAFETY: one descriptor of this process in a value of this frame.
        match unsafe { libc::poll(&mut fd, 1, -1) } {
            n if n >= 0 => return Ok(()),
            _ => match io::Error::last_os_error() {
                e if e.kind() == io::ErrorKind::Interrupted => {}
                e => return Err(e),
            },
        }
    }
}

impl AsyncRead for Input {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Task<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        if self.at == self.left.len() {
            match ready!(self.parts.poll_recv(cx)) {
                Some(part) => (self.left, self.at) = (part?, 0),
                None => return Poll::Ready(Ok(())),
            }
        }
        let n = buf.remaining().min(self.left.len() - self.at);
        buf.put_slice(&self.left[self.at..self.at + n]);
        self.at += n;
        Poll::Ready(Ok(()))
    }
}

/// The standard output. The gate hears of a write before it.
struct Output {
    out: tokio::io::Stdout,
    gate: Shared,
}

impl Output {
    /// Whether the output takes bytes still, for a caller that `cx` wakes.
    fn goes(&self, cx: &Task<'_>, moves: bool) -> io::Result<()> {
        let mut gate = lock(&self.gate);
        if gate.cut {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        gate.moved |= moves;
        gate.waits = Some(cx.waker().clone());
        Ok(())
    }
}

impl AsyncWrite for Output {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Task<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        self.goes(cx, !bytes.is_empty())?;
        Pin::new(&mut self.out).poll_write(cx, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Task<'_>) -> Poll<io::Result<()>> {
        self.goes(cx, false)?;
        Pin::new(&mut self.out).poll_flush(cx)
    }

    /// The end of the node's bytes: the reader of the output hears it now, and
    /// the input can go on.
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Task<'_>) -> Poll<io::Result<()>> {
        ready!(self.as_mut().poll_flush(cx))?;
        // Another file in its place, and not none: the next socket would take a
        // number that is free.
        let null = std::fs::OpenOptions::new().write(true).open("/dev/null")?;
        // SAFETY: two descriptors of this process, which writes nothing more there.
        unsafe { libc::dup2(null.as_raw_fd(), 1) };
        Poll::Ready(Ok(()))
    }
}

/// Carry one session; the exit code.
pub fn run(flags: &ConnectFlags, given: Option<Zeroizing<String>>) -> Result<i32, Failure> {
    let text = road::pair(flags.pair_file.as_deref(), given, false)?;
    let part = parse_operator_part(&text).map_err(|why| road::config(format!("the pair cannot be used: {why}")))?;
    drop(text);
    let (ctx, trust) = flags.way.open(&|name| std::env::var_os(name))?;
    let internal = |e| Failure::caused(Stage::Host, Class::Internal, "starting the threads of the session", e);
    let runtime = pod_alloc::runtime(tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all());
    let runtime = runtime.map_err(internal)?;
    let gate = Shared::default();
    let config = Config {
        places: vec![Place::from(part)],
        trust,
        ctx,
        timeout: road::CONNECT,
        limits: OperatorLimits::default(),
        wire: Wire::Tls,
    };
    let several = Several::new(config).map_err(road::config)?;
    let ended = runtime.block_on(async {
        let settings = Settings { require_layer: true, half_close: true, ..Settings::default() };
        let (input, parts) = Input::new();
        let end = parts.clone();
        let whole = async {
            let read = || Input::read(parts, gate.clone()).map_err(internal);
            let mut app = Early::new(tokio::io::join(input, Output { out: tokio::io::stdout(), gate: gate.clone() }));
            let session = if flags.hold_stdin {
                let session = several.start(settings).await.map_err(|e| missed(&e))?;
                read()?;
                session
            } else {
                read()?;
                several.start_beside(settings, &mut app).await.map_err(|e| missed(&e))?
            };
            carried(session, app).await
        };
        tokio::pin!(whole);
        tokio::select! {
            ended = &mut whole => return ended,
            () = stopped() => {}
        }
        // No byte is taken from here on. The end waits for room behind those that
        // were, so the session goes on beside it.
        lock(&gate).closed = true;
        let last = async {
            let (ended, _) = tokio::join!(whole, end.send(Ok(Vec::new())));
            ended
        };
        tokio::pin!(last);
        let late = || Failure::new(Stage::Session, Class::Unavailable, "the session did not end after the signal");
        let leaves = async {
            if let Ok(ended) = tokio::time::timeout(LEAVE, &mut last).await {
                return ended;
            }
            // A target that sends on, or an output that nobody reads.
            let waits = {
                let mut gate = lock(&gate);
                gate.cut = true;
                gate.waits.take()
            };
            waits.into_iter().for_each(Waker::wake);
            let _ = tokio::time::timeout(LEAVE, &mut last).await;
            Err(late())
        };
        tokio::select! {
            ended = leaves => ended,
            // A later signal waits for nothing.
            () = async { tokio::time::sleep(AGAIN).await; stopped().await } => Err(late()),
        }
    });
    // The thread of the input can wait for bytes that nobody wants: from here it
    // takes none.
    let moved = {
        let mut gate = lock(&gate);
        gate.closed = true;
        gate.moved
    };
    // A write that nobody reads holds the output: only a whole session waits.
    if ended.is_ok() {
        let _ = io::stdout().flush();
    }
    runtime.shutdown_background();
    match ended {
        Ok(()) => Ok(super::manual::EXIT_OK),
        Err(failure) if moved => Err(Failure::caused(
            Stage::Session,
            Class::IoErr,
            format!(
                "cause={}; a byte of the input or the output moved, and a part of them can have arrived",
                failure.class.name()
            ),
            failure,
        )),
        Err(failure) => Err(failure),
    }
}

/// Until a signal to stop.
async fn stopped() {
    let signals = [SignalKind::hangup(), SignalKind::terminate(), SignalKind::interrupt()].map(signal);
    let [Ok(mut hangup), Ok(mut terminate), Ok(mut interrupt)] = signals else {
        return std::future::pending().await;
    };
    tokio::select! {
        _ = hangup.recv() => {}
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }
}

async fn carried<IO>(session: Session, io: IO) -> Result<(), Failure>
where
    IO: AsyncRead + AsyncWrite + Unpin + Send,
{
    let failed = |class, why: &str| Err(Failure::new(Stage::Session, class, why));
    match session.carry(io, |_| {}).await {
        Outcome::Layer(ended) => match ended.end {
            End::LocalEnd => Ok(()),
            // The words of the node: a refusal of its target names no path.
            End::Closed(why) if why.is_empty() => Ok(()),
            End::Closed(why) => failed(Class::Unavailable, &format!("the node ended the session: {why}")),
            // `Stopped`: no relay holds the pair any more.
            End::GaveUp(gave) if matches!(gave.cause, GiveUp::Stopped | GiveUp::Refused) => {
                failed(Class::Refused, "the pair of the session is over, or the node refused it")
            }
            End::GaveUp(gave) if gave.cause == GiveUp::WindowEnded => {
                failed(Class::Timeout, "no new link carried the session on in time")
            }
            _ => failed(Class::Unavailable, "no new link carried the session on"),
        },
        _ => failed(Class::Protocol, "the node has no resumable session"),
    }
}

/// Why no session started, with no word of the relay's host.
fn missed(e: &NotStarted) -> Failure {
    let (stage, class) = e.stage_and_class();
    Failure::new(stage, class, quiet(stage, class))
}
