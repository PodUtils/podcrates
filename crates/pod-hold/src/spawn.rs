//! The start of a program under the filter.
//!
//! A seccomp filter is per thread unless TSYNC is used. A helper thread
//! installs the filter and forks there: the child inherits the filter, the
//! threads of the supervisor have none, and the notification descriptor
//! stays in the table of the supervisor, so no `SCM_RIGHTS` handshake is
//! needed (the child's own `sendmsg` is itself stopped). The child
//! allocates nothing between the `fork` and the `execve`.

use std::ffi::{CString, OsStr};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use pod_core::{Class, Failure};
use pod_hostprobe::sys::{self, Errno};

use crate::failure;
use crate::filter::{Calls, install};
use crate::level::Hold;
use crate::listen::receive;
use crate::reply::{id_valid, proceed, respond};

/// The search path when the caller gives none (the default of `execvp`).
pub const DEFAULT_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

/// Find `name` as `execvp` does: a name with a `/` is that path; another
/// name is looked up in the directories of `path` (the `PATH` of the
/// caller; `None` gives [`DEFAULT_PATH`]). Each is a regular file with an
/// execute bit, else a failure with the class of the errno of `execve`.
pub fn resolve(name: &str, path: Option<&OsStr>) -> Result<PathBuf, Failure> {
    if name.contains('/') {
        let what = format!("the program {name:?}");
        return match std::fs::metadata(name) {
            Ok(meta) if runnable(&meta) => Ok(PathBuf::from(name)),
            // execve gives EACCES for a file that is not regular and for a
            // file with no execute bit.
            Ok(_) => Err(failure::errno(
                exec_class(libc::EACCES),
                &format!("{what}: not a regular file with an execute bit"),
                libc::EACCES,
            )),
            Err(e) => Err(failure::caused(exec_class(e.raw_os_error().unwrap_or(0)), what, e)),
        };
    }
    let path = path.unwrap_or(OsStr::new(DEFAULT_PATH));
    for dir in std::env::split_paths(path) {
        let candidate = dir.join(name);
        if let Ok(meta) = std::fs::metadata(&candidate)
            && runnable(&meta)
        {
            return Ok(candidate);
        }
    }
    Err(failure::host(Class::NotFound, format!("the program {name:?} is not in PATH")))
}

fn runnable(meta: &std::fs::Metadata) -> bool {
    meta.is_file() && meta.permissions().mode() & 0o111 != 0
}

/// The class of an errno of `execve`. The split of a file that was found
/// and refused from one that is absent is the one of the shell (126 and
/// 127), in `Errno::exec_refused`.
fn exec_class(errno: i32) -> Class {
    if !Errno(errno).exec_refused() {
        return match errno {
            libc::ENOENT | libc::ENOTDIR | libc::ELOOP | libc::ENAMETOOLONG => Class::NotFound,
            _ => Class::Unavailable,
        };
    }
    match errno {
        libc::EACCES | libc::EPERM => Class::Permission,
        libc::E2BIG => Class::Usage,
        libc::ETXTBSY => Class::TempFail,
        // ENOEXEC, ELIBBAD, EISDIR, EINVAL: a file that this host cannot run.
        _ => Class::Unsupported,
    }
}

/// A program to start, made before the fork: its path, its arguments and
/// its environment.
#[derive(Clone, Debug)]
pub struct Program {
    path: CString,
    argv: Vec<CString>,
    env: Vec<CString>,
}

fn c_string(what: &str, bytes: &[u8]) -> Result<CString, Failure> {
    CString::new(bytes).map_err(|_| failure::host(Class::Usage, format!("{what} has a NUL byte")))
}

impl Program {
    /// The program at `path` (resolved: see [`resolve`]) with `argv` (the
    /// first is its name) and the environment `env` (`NAME=VALUE`). The
    /// caller makes the environment: the crate reads none.
    pub fn new(path: &Path, argv: &[impl AsRef<OsStr>], env: &[impl AsRef<OsStr>]) -> Result<Program, Failure> {
        let path = c_string("the program path", path.as_os_str().as_bytes())?;
        let argv = argv.iter().map(|a| c_string("an argument", a.as_ref().as_bytes())).collect::<Result<_, _>>()?;
        let env = env.iter().map(|e| c_string("a variable", e.as_ref().as_bytes())).collect::<Result<_, _>>()?;
        Ok(Program { path, argv, env })
    }

    /// The program with the environment as C strings.
    pub fn with_env(path: &Path, argv: &[impl AsRef<OsStr>], env: Vec<CString>) -> Result<Program, Failure> {
        let mut program = Program::new(path, argv, &[] as &[&OsStr])?;
        program.env = env;
        Ok(program)
    }
}

/// A program that runs under the filter.
#[derive(Debug)]
pub struct Started {
    /// The notification descriptor ([`crate::listen::Listener::new`]).
    pub listener: OwnedFd,
    /// The pid of the program. The caller reaps it.
    pub pid: i32,
    /// The level of the hold and its proof.
    pub hold: Hold,
}

/// Start `program` under the filter of `calls`. A failed `execve` is a
/// failure with its errno and the class of the errno. A program of another
/// system call ABI that the kernel runs directly (x86_64 under an i686
/// build) is a failure of the class `Unsupported`: the filter refuses each
/// of its calls. Until the `execve`,
/// `start` answers each stopped call of the child itself: the kernel runs
/// `close`, and each other call fails with `EPERM`.
pub fn start(program: Program, calls: &Calls) -> Result<Started, Failure> {
    start_with(program, calls, |_| {}, reap)
}

/// [`start`] for a caller that has the child from its fork on. An `execve` can
/// wait with no limit, as for a loader on a file system that does not answer, and
/// this call waits with it.
///
/// * `forked` gets the pid just after the fork, on the thread of the caller. It
///   can publish the pid, so that another thread stops the child. It is not called
///   when no child came. A child that a signal ends before its `execve` gives a
///   [`Started`] like each other one: its status, which the caller reaps, says so.
/// * `reap` reaps the child whose `execve` failed: this crate then waits for no
///   child, so a caller that signals by pid keeps the reap apart from its signals.
pub fn start_with(
    program: Program,
    calls: &Calls,
    forked: impl FnOnce(i32),
    reap: impl FnOnce(i32),
) -> Result<Started, Failure> {
    launch(program, calls, None, forked, reap)
}

/// Wait for the child `pid`, whose `execve` failed: it ends now.
fn reap(pid: i32) {
    // SAFETY: waitpid of a child of this process, with no status.
    unsafe { libc::waitpid(pid, std::ptr::null_mut(), 0) };
}

/// [`start_with`] with a function that the child calls before its `execve`: a
/// test stands in for an emulator of `execve` with it. The function makes
/// only async-signal-safe calls.
fn launch(
    program: Program,
    calls: &Calls,
    before_exec: Option<fn()>,
    forked: impl FnOnce(i32),
    reap: impl FnOnce(i32),
) -> Result<Started, Failure> {
    native::check(Path::new(OsStr::from_bytes(program.path.as_bytes())))?;
    let calls = calls.clone();
    let count = calls.numbers().len();
    // A good execve closes the end of the child (FD_CLOEXEC): the parent
    // reads no byte. A failed one writes its errno. The filter of the
    // helper thread stops `close`, so this thread holds both ends.
    let (read_end, write_end) = cloexec_pipe()?;
    let child_end = write_end.as_raw_fd();
    let path = program.path.clone();
    let helper = std::thread::Builder::new()
        .name("pod-hold-filter".into())
        // The helper closes no descriptor after the filter: the listener
        // comes back to this thread also when the fork fails.
        .spawn(move || -> Result<(OwnedFd, Result<i32, Failure>), Failure> {
            let argv: Vec<*const libc::c_char> =
                program.argv.iter().map(|c| c.as_ptr()).chain(std::iter::once(std::ptr::null())).collect();
            let envp: Vec<*const libc::c_char> =
                program.env.iter().map(|c| c.as_ptr()).chain(std::iter::once(std::ptr::null())).collect();
            let listener = install(&calls)?;
            let lfd = listener.as_raw_fd() as u64;
            // SAFETY: the child calls only close_range, execve, write and
            // _exit, which are async-signal-safe; the filter stops none of
            // them.
            let pid = unsafe { libc::fork() };
            if pid < 0 {
                return Ok((listener, Err(failure::last_os("fork"))));
            }
            if pid == 0 {
                // SAFETY: the pointers live until execve; the arrays end
                // with a null pointer.
                unsafe {
                    // The copy of the listener in the child keeps the filter
                    // alive: a child whose parent dies would wait for ever
                    // in a stopped call. `close` is stopped; `close_range`
                    // is not. Before Linux 5.9 the execve closes it.
                    let _ = sys::sys(sys::SYS_CLOSE_RANGE, [lfd, lfd, 0, 0, 0, 0]);
                    if let Some(before_exec) = before_exec {
                        before_exec();
                    }
                    libc::execve(program.path.as_ptr(), argv.as_ptr(), envp.as_ptr());
                    let errno = (*libc::__errno_location()).to_ne_bytes();
                    libc::write(child_end, errno.as_ptr().cast(), errno.len());
                    libc::_exit(127)
                }
            }
            Ok((listener, Ok(pid)))
        })
        .map_err(|e| failure::host(Class::of_io(e.kind()), format!("the filter thread: {e}")))?;
    let (listener, pid) = helper.join().map_err(|_| failure::host(Class::Unavailable, "the filter thread died"))??;
    drop(write_end);
    let pid = pid?;
    // This thread has no filter: the caller makes each call that it needs.
    forked(pid);
    if let Some(errno) = exec_errno_answered(&read_end, listener.as_raw_fd()) {
        reap(pid);
        let what = format!("the program {path:?} could not be started: execve: {}", Errno(errno).name());
        return Err(failure::errno(exec_class(errno), &what, errno));
    }
    Ok(Started { listener, pid, hold: Hold::seccomp(pid, count) })
}

/// A pipe whose two ends have `FD_CLOEXEC`.
fn cloexec_pipe() -> Result<(OwnedFd, OwnedFd), Failure> {
    let mut fds = [0; 2];
    // SAFETY: pipe2 writes two descriptors into the array.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(failure::last_os("pipe2"));
    }
    // SAFETY: two new descriptors that nothing else owns.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

/// The errno that the child wrote, or `None` at the end of the pipe (a good
/// `execve`). The filter stops calls of the child also before its `execve`
/// (an emulator of `execve`, as podvm's handler of Syscall User Dispatch,
/// closes a descriptor first), and the caller reads the listener only after
/// [`start`]: this wait answers each of them ([`answer_before_exec`]).
fn exec_errno_answered(read_end: &OwnedFd, lfd: RawFd) -> Option<i32> {
    let mut fds = [
        libc::pollfd { fd: read_end.as_raw_fd(), events: libc::POLLIN, revents: 0 },
        libc::pollfd { fd: lfd, events: libc::POLLIN, revents: 0 },
    ];
    loop {
        // SAFETY: two pollfd of this frame; no time limit.
        let r = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) };
        if r < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return exec_errno(read_end);
        }
        // The pipe first: it ends at the execve, and each call after it is
        // a call of the program, for the caller. A stopped child cannot
        // reach its execve, so a pending call with an open pipe comes
        // before the execve.
        if fds[0].revents != 0 {
            return exec_errno(read_end);
        }
        if fds[1].revents & libc::POLLIN != 0 {
            if !answer_before_exec(lfd) {
                fds[1].fd = -1;
            }
        } else if fds[1].revents != 0 {
            // POLLHUP, POLLERR or POLLNVAL: no more calls to answer.
            fds[1].fd = -1;
        }
    }
}

/// Answer one stopped call of the child before its `execve`: the kernel
/// runs `close`; each other call fails with `EPERM`, so no socket gets past
/// the hold before the program runs. False when the listener fails.
fn answer_before_exec(lfd: RawFd) -> bool {
    let req = match receive(lfd) {
        Ok(req) => req,
        // ENOENT: the task left the call before it was read.
        Err(libc::EAGAIN | libc::EINTR | libc::ENOENT) => return true,
        Err(_) => return false,
    };
    if !id_valid(lfd, req.id) {
        return true;
    }
    // A failed answer leaves no other step: the child stays in its call.
    let _ = if libc::c_long::from(req.data.nr) == libc::SYS_close {
        proceed(lfd, req.id)
    } else {
        respond(lfd, req.id, -1, libc::EPERM)
    };
    true
}

/// The errno that the child wrote, or `None` at the end of the pipe (a good
/// `execve`).
fn exec_errno(read_end: &OwnedFd) -> Option<i32> {
    let mut bytes = [0u8; 4];
    let mut got = 0;
    while got < bytes.len() {
        // SAFETY: a read into the rest of a buffer of this frame.
        let n = unsafe { libc::read(read_end.as_raw_fd(), bytes[got..].as_mut_ptr().cast(), bytes.len() - got) };
        match n {
            0 => return None,
            n if n > 0 => got += n as usize,
            _ if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted => {}
            _ => return None,
        }
    }
    Some(i32::from_ne_bytes(bytes))
}

mod native;

#[cfg(test)]
mod tests;
