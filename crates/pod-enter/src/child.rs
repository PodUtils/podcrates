//! The waits on a started payload.

use std::io::Write;

use pod_core::Class;
use pod_hostprobe::sys;

use crate::status::{exit_status, signal_name};
use crate::{Child, Result, Terminal, errno_failure, fgroup};

/// Does the waiter give the signal `signo` of the code `code` to the
/// payload? The rule of each relay (`sys::proxied_forwards`): each signal
/// of [`crate::WAIT_FORWARDED`], but SIGINT and SIGQUIT only from a process
/// (`si_code` 0 or less): a terminal sent them to the process group of the
/// payload too.
pub(crate) use sys::proxied_forwards as waiter_forwards;

/// Where the waiter gives a signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Route {
    /// Nowhere: the payload got it already, or the waiter does not give it.
    Skip,
    /// To [`Child::pid`].
    Pid,
    /// To the foreground group of the terminal of the payload.
    Group,
}

/// Is `signo` a signal of job control: the one of `^C`, of `^\` or of `^Z`?
pub(crate) fn is_job_signal(signo: u32) -> bool {
    [sys::SIGINT, sys::SIGQUIT, sys::SIGTSTP].contains(&u64::from(signo))
}

/// The signals that the waiter reads for a payload with `terminal`: the
/// list of [`crate::WAIT_FORWARDED`], and SIGTSTP with a terminal.
pub(crate) fn waiter_mask(terminal: Terminal) -> u64 {
    let stop = if terminal == Terminal::None { 0 } else { sys::sigbit(sys::SIGTSTP) };
    sys::PROXIED_SIGNALS | stop
}

/// Where the waiter gives the signal `signo` of the code `code`. With no
/// terminal, the rule of [`waiter_forwards`]. With a terminal, the payload
/// is not in the group of the caller, so a SIGINT, SIGQUIT or SIGTSTP goes
/// to the foreground group of its terminal, whoever sent it (to the init
/// or relay of a PID namespace, which finds that group). Each other signal
/// follows the rule of [`waiter_forwards`].
pub(crate) fn waiter_route(signo: u32, code: i32, terminal: Terminal) -> Route {
    match terminal {
        Terminal::Direct if is_job_signal(signo) => Route::Group,
        Terminal::Relayed if is_job_signal(signo) => Route::Pid,
        _ if waiter_forwards(signo, code) => Route::Pid,
        _ => Route::Skip,
    }
}

/// How a bounded wait ended. There are three outcomes, not two: a bound
/// that the wait reached is not a failure and not an exit status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bounded {
    /// docker's exit code for the end of the payload, as [`Child::wait`]
    /// gives it.
    Exited(i32),
    /// The wait reached its bound and killed the payload. It carries the
    /// bound and no code: the payload did not exit by itself.
    TimedOut { after_ms: i64 },
}

impl Child {
    /// Reap the payload, and give docker's exit code for its end.
    pub fn wait(&self) -> Result<i32> {
        let mut status = 0i32;
        loop {
            match sys::wait4(self.pid, &mut status) {
                Ok(_) => break,
                // A signal to the waiter is not the end of the payload.
                Err(e) if e == sys::EINTR => continue,
                Err(e) => return Err(errno_failure("wait4 on the payload failed", e)),
            }
        }
        self.reap.release();
        Ok(exit_status(status))
    }

    /// Reap the payload, and forward each signal of
    /// [`crate::WAIT_FORWARDED`] of this process to it first: SIGHUP,
    /// SIGINT, SIGQUIT, SIGUSR1, SIGUSR2, SIGTERM, SIGALRM and SIGPWR, the
    /// list that the init of [`crate::Plan::pid_namespace`] also gives.
    ///
    /// A waiter in the foreground holds the terminal and the payload holds
    /// the work: a signal that kills only the waiter leaves the payload
    /// with no parent, and the record of the caller with no writer. The
    /// signals are blocked and read from a signalfd beside the pidfd of the
    /// payload in one `ppoll`. So a signal cannot kill this process between
    /// the read and the forward, and a PID that the kernel used again never
    /// gets the signal. Each forward and an end by a signal are named on
    /// `err`; a clean exit prints nothing.
    ///
    /// SIGINT and SIGQUIT go to the payload only where a process sent them
    /// (`ssi_code` 0 or less): a terminal sends them to its whole foreground
    /// process group, so the payload got them already (call C769).
    ///
    /// A payload with a terminal ([`Child::terminal`], `Fds::ctty`) leads
    /// its own session, so a terminal signal did not reach it. Then the
    /// waiter also reads SIGTSTP, and gives each SIGINT, SIGQUIT and SIGTSTP
    /// to the foreground process group of the terminal of the payload, as a
    /// shell with job control does (`tpgid` of `/proc/PID/stat`), and to the
    /// payload where it does not know that group. A caller with other
    /// threads blocks SIGTSTP in them too.
    ///
    /// The wait has no thread, and must not get one: a thread would make
    /// the next fork of this process the fork of a process with threads.
    ///
    /// The wait blocks the list in its own thread only. Each other thread of
    /// this process must block [`crate::WAIT_FORWARDED`] too: the kernel
    /// gives a signal for the process to any thread that does not block it,
    /// and its default action then ends the whole process, the waiter too,
    /// and the payload stays (PodUtils/podvm#616). Call
    /// [`crate::block_forwarded`] at the start of each other thread, or
    /// around its spawn: a new thread takes the mask of its maker. A call
    /// before an entry of this crate is safe too: its child sets an empty
    /// mask before its `execve`. `std::process::Command` of Rust passes the
    /// mask of its thread to the program. The thread of a hold of
    /// `pod_supervise::foreground` blocks the list itself.
    ///
    /// A payload that ignores the signal is waited on, not killed: a kill
    /// is the decision of the caller. A signal is forwarded, never raised
    /// again, so the waiter stays alive to reap the payload and gives the
    /// code of the payload. A payload that dies on the default action of
    /// SIGINT still ends 130.
    pub fn wait_forwarding(&self, err: &mut dyn Write) -> Result<i32> {
        let mut old = 0u64;
        if let Err(e) = sys::sigblock(waiter_mask(self.terminal), &mut old) {
            return self.wait_unforwarded(err, &format!("the shutdown mask refused: {} ({})", e.name(), e.0));
        }
        let sfd = match sys::signalfd(waiter_mask(self.terminal)) {
            Ok(f) => f,
            Err(e) => {
                let _ = sys::sigrestore(old);
                return self.wait_unforwarded(err, &format!("signalfd refused: {} ({})", e.name(), e.0));
            }
        };
        let pidfd = match sys::pidfd_open(self.pid) {
            Ok(f) => f,
            Err(e) => {
                let _ = sys::close(sfd);
                let _ = sys::sigrestore(old);
                return self.wait_unforwarded(err, &format!("pidfd_open refused: {} ({})", e.name(), e.0));
            }
        };
        let code = self.forward_loop(pidfd, sfd, err);
        self.reap.release();
        let _ = sys::close(pidfd);
        let _ = sys::close(sfd);
        let _ = sys::sigrestore(old);
        code
    }

    /// The fallback: the forward could not start, so the wait reaps the
    /// payload with no forward, and says so.
    fn wait_unforwarded(&self, err: &mut dyn Write, why: &str) -> Result<i32> {
        let _ = writeln!(
            err,
            "waiting without shutdown forwarding ({why}); a SIGHUP, SIGINT, SIGQUIT, \
             SIGUSR1, SIGUSR2, SIGTERM, SIGALRM or SIGPWR to this process does not \
             reach the payload"
        );
        self.wait()
    }

    /// One `ppoll` over the exit of the payload and the signals of
    /// [`crate::WAIT_FORWARDED`] of this process, done again at the bound:
    /// the bound only means that nothing happened.
    fn forward_loop(&self, pidfd: i64, sfd: i64, err: &mut dyn Write) -> Result<i32> {
        loop {
            // A new set for each poll: an old `revents` would reap or
            // forward two times.
            let mut fds = [
                sys::PollFd { fd: pidfd as i32, events: sys::POLLIN, revents: 0 },
                sys::PollFd { fd: sfd as i32, events: sys::POLLIN, revents: 0 },
            ];
            match sys::ppoll(&mut fds, 60_000) {
                Ok(_) => {}
                Err(e) if e == sys::EINTR => continue,
                Err(_) => return self.wait(),
            }
            if fds[1].revents & (sys::POLLIN | sys::POLLHUP) != 0 {
                let mut buf = [0u8; 128];
                // `ssi_signo` and `ssi_code` of `signalfd_siginfo`. A short
                // read is not a signal.
                if let Ok(n) = sys::read(sfd, &mut buf)
                    && n >= 12
                {
                    let signo = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]);
                    let code = i32::from_ne_bytes([buf[8], buf[9], buf[10], buf[11]]);
                    let route = waiter_route(signo, code, self.terminal);
                    if route != Route::Skip {
                        let signo = i64::from(signo);
                        let group = route == Route::Group && fgroup::to_foreground(self.pid, signo);
                        // ESRCH is not a failure: the payload exited
                        // between the read and the kill, and the pidfd
                        // half reaps it below.
                        if !group {
                            let _ = sys::kill(self.pid, signo);
                        }
                        let to = if group { "the foreground group of its terminal" } else { "the payload" };
                        let _ = writeln!(err, "forwarded {} to {to} (pid {})", signal_name(signo), self.pid);
                    }
                }
            }
            if fds[0].revents & (sys::POLLIN | sys::POLLHUP) != 0 {
                match sys::waitid_pidfd(pidfd, false) {
                    Ok(Some(x)) if x.code == sys::CLD_EXITED => return Ok(x.status),
                    Ok(Some(x)) => {
                        let code = 128 + x.status;
                        let _ = writeln!(err, "the payload died on {}: exit {code}", signal_name(i64::from(x.status)));
                        return Ok(code);
                    }
                    // A readiness with no status: poll again.
                    Ok(None) => {}
                    Err(_) => return self.wait(),
                }
            }
        }
    }

    /// Reap the payload, but never wait longer than `ms`.
    ///
    /// `ppoll` on a pidfd: a pidfd names one process, and `ppoll` waits on
    /// the condition with a bound. There is no interval to guess and no
    /// window in which a PID that the kernel used again gets the signal.
    ///
    /// At the bound the payload gets SIGKILL and is then reaped: a payload
    /// that the caller left would keep the root file system busy and hold
    /// the image lock.
    pub fn wait_bounded(&self, ms: i64) -> Result<Bounded> {
        let pidfd = sys::pidfd_open(self.pid).map_err(|e| {
            errno_failure(
                &format!("pidfd_open on pid {} failed, and the entry does not wait on a bare pid", self.pid),
                e,
            )
        })?;
        let mut fds = [sys::PollFd { fd: pidfd as i32, events: sys::POLLIN, revents: 0 }];
        let ready = loop {
            match sys::ppoll(&mut fds, ms) {
                Ok(n) => break n,
                // A signal to the waiter is not the bound.
                Err(e) if e == sys::EINTR => continue,
                Err(e) => {
                    let _ = sys::close(pidfd);
                    return Err(errno_failure("ppoll on the pidfd of the payload failed", e));
                }
            }
        };
        if ready == 0 {
            let _ = sys::kill(self.pid, 9);
        }
        let ended = sys::waitid_pidfd(pidfd, false);
        let _ = sys::close(pidfd);
        self.reap.release();
        if ready == 0 {
            return Ok(Bounded::TimedOut { after_ms: ms });
        }
        match ended {
            Ok(Some(e)) if e.code == sys::CLD_EXITED => Ok(Bounded::Exited(e.status)),
            // 128 + the signal, the rule of `exit_status` and of docker.
            Ok(Some(e)) => Ok(Bounded::Exited(128 + e.status)),
            Ok(None) => {
                Err(crate::Error::runtime(Class::Unavailable, "waitid gave no status for a pidfd that was ready"))
            }
            Err(e) => Err(errno_failure("waitid on the payload failed", e)),
        }
    }
}

#[cfg(test)]
mod terminal;
#[cfg(test)]
mod tests;
