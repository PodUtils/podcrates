//! The words between the supervisor of `--supervise` and its server, over a
//! stream that the server has as its standard input: descriptors and counts, and
//! no byte of a session.
//!
//! The supervisor starts the talk ([`START`]). It gives the listener that it
//! holds, or nothing at the first start: the server then makes one, or takes the
//! one of an old server. A server that serves gives the supervisor a second
//! descriptor of its listener ([`HOLDS`]), with the streams of the old servers
//! that stand by ([`super::replace`]): so none of them serves again while the
//! supervisor starts the next server.

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;

use pod_core::{Class, Failure, Stage};
use pod_hold::netns::{recv_fd, send_fd};

use super::replace::{Handing, Old};
pub use super::supervise::run;

/// The supervisor gives the listener that it holds; the number is the count of
/// the starts before this one.
const START: u8 = 1;
/// The server serves: hold these for the next one.
const HOLDS: u8 = 2;
/// The old servers end: the listener alone counts.
const RELEASED: u8 = 3;
/// The server ends, or another one has its listener: hold nothing, and start no
/// other server.
const LEFT: u8 = 4;

/// The most descriptors of one word: the listener and the streams.
const MOST: u8 = 16;

/// What the server says.
pub enum Said {
    Holds(Vec<OwnedFd>),
    Released,
    Left,
}

fn failed(what: &'static str) -> impl Fn(std::io::Error) -> Failure {
    move |e| Failure::caused(Stage::Host, Class::Internal, what, e)
}

fn send(mut to: &UnixStream, kind: u8, number: u32, fds: &[RawFd]) -> Result<(), Failure> {
    let [a, b, c, d] = number.to_be_bytes();
    to.write_all(&[kind, fds.len() as u8, a, b, c, d]).map_err(failed("a word to the other process"))?;
    fds.iter().try_for_each(|fd| send_fd(to.as_raw_fd(), *fd))
}

fn receive(mut from: &UnixStream) -> Result<(u8, u32, Vec<OwnedFd>), Failure> {
    let mut head = [0; 6];
    from.read_exact(&mut head).map_err(failed("a word of the other process"))?;
    let [kind, count, number @ ..] = head;
    let fds = (0..count.min(MOST)).map(|_| recv_fd(from.as_raw_fd())).collect::<Result<_, _>>()?;
    Ok((kind, u32::from_be_bytes(number), fds))
}

/// The first word of the supervisor.
pub fn start(to: &UnixStream, starts: u32, held: &[OwnedFd]) -> Result<(), Failure> {
    let fds: Vec<RawFd> = held.iter().map(|fd| fd.as_raw_fd()).collect();
    send(to, START, starts, &fds)
}

/// The next word of the server; none at its end.
pub fn said(from: &UnixStream) -> Option<Said> {
    match receive(from).ok()? {
        (HOLDS, _, fds) => Some(Said::Holds(fds)),
        (RELEASED, ..) => Some(Said::Released),
        (LEFT, ..) => Some(Said::Left),
        _ => None,
    }
}

/// The supervisor, as its server sees it. A supervisor that is gone hears
/// nothing, and the server goes on.
pub struct Supervisor(UnixStream);

impl Supervisor {
    /// The supervisor at the standard input, which is /dev/null from here on.
    /// The main thread calls this: it gets the name of the program in the list of
    /// the processes, which the exec of /proc/self/exe does not give.
    pub fn at_input() -> Result<Supervisor, Failure> {
        // SAFETY: prctl(2) reads a text with a NUL.
        unsafe { libc::prctl(libc::PR_SET_NAME, c"podportal".as_ptr()) };
        // SAFETY: dup(2) and fcntl(2) over the descriptor 0; the new one is owned
        // by the stream alone.
        let stream = unsafe {
            match libc::fcntl(0, libc::F_DUPFD_CLOEXEC, 3) {
                -1 => return Err(failed("the standard input")(std::io::Error::last_os_error())),
                fd => UnixStream::from(OwnedFd::from_raw_fd(fd)),
            }
        };
        stream.peer_addr().map_err(|e| {
            Failure::caused(Stage::Host, Class::Usage, "--supervised is for the server of --supervise alone", e)
        })?;
        let null = std::fs::File::open("/dev/null").map_err(failed("opening /dev/null"))?;
        // SAFETY: dup2(2) over two open descriptors.
        if unsafe { libc::dup2(null.as_raw_fd(), 0) } != 0 {
            return Err(failed("the standard input")(std::io::Error::last_os_error()));
        }
        Ok(Supervisor(stream))
    }

    /// Its process id.
    pub fn pid(&self) -> u32 {
        std::os::unix::process::parent_id()
    }

    /// The count of the starts before this one, and what the supervisor holds:
    /// the listener and the old servers that stand by.
    pub fn start(&self) -> Result<(u32, Option<(TcpListener, Old)>), Failure> {
        let (START, starts, fds) = receive(&self.0)? else {
            return Err(Failure::new(Stage::Host, Class::Protocol, "the supervisor did not start the talk"));
        };
        let mut fds = fds.into_iter();
        Ok((starts, fds.next().map(|listener| (TcpListener::from(listener), Old::from_iter(fds)))))
    }

    /// Hold what `handing` has.
    pub fn holds(&self, handing: &Handing) {
        handing.with_each(|fds| {
            let _ = send(&self.0, HOLDS, 0, fds);
        });
    }

    pub fn released(&self) {
        let _ = send(&self.0, RELEASED, 0, &[]);
    }

    pub fn left(&self) {
        let _ = send(&self.0, LEFT, 0, &[]);
    }
}
