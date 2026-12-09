//! The PID namespace of the namespace rung ([`Plan::pid_namespace`],
//! PodUtils/podvm#457).
//!
//! The entry clones its child with `CLONE_NEWPID`, and with
//! `CLONE_NEWUSER` where the rung makes a user namespace (`ns_user`): the
//! kernel makes the user namespace first, so it owns the PID namespace, and
//! the child mounts a fresh `proc` of it on the `/proc` of the image. The
//! bind of the host's `/proc` is never the fallback: that proc is not the
//! proc of the PID namespace of the child (`ns_proc_bind`).
//!
//! The child is pid 1 of the namespace and stays as its init. Just before
//! the exec it forks the payload (pid 2), gives each signal of [`FORWARDED`]
//! that a process sent to the payload (a signal of the terminal reached the
//! payload already), reaps each process that the namespace orphans, and exits
//! with the code of the payload. A process of the parent namespace can
//! send pid 1 only the signals that pid 1 handles, so the payload is not
//! pid 1: a SIGTERM of the caller reaches it. The init holds the mounts, the
//! root, the limits and the confinement of the payload. The [`crate::Child`]
//! of the caller is the host pid of the init: the end of the init ends each
//! process of the namespace.
//!
//! A join of a run in a PID namespace (`ns_join`) joins it for the children
//! of the child: the child forks the payload of the exec into it and stays
//! as its relay, with the same loop.

use pod_core::Class;
use pod_hostprobe::sys::{self, CBuf, Errno};

use crate::child::is_job_signal;
use crate::entry::NsEntry;
use crate::fgroup;
use crate::{Error, Plan, Result};

/// The step bytes of the clone with a PID namespace (in the parent: the
/// clone fails before a child exists), and of the fork of the payload under
/// its init or relay.
pub const NS_PID_STEP: u8 = 41;
pub const NS_PID_USER_STEP: u8 = 42;
pub const NS_PID_FORK_STEP: u8 = 45;

/// The signals that a process sends to tell or to stop the payload, as
/// docker's `--sig-proxy` with no tty: `sys::PROXIED_SIGNALS`, the one list
/// of `pod-hostprobe`. The waiter of [`crate::Child::wait_forwarding`] and
/// the init give each one to the payload, as the launcher and the hold of
/// `pod-supervise` do. One list for each relay: a signal that one of them
/// does not read ends that process with its default action, and the
/// payload stays.
pub const PROXIED: u64 = sys::PROXIED_SIGNALS;

/// The signals that the init or the relay gives to the payload: [`PROXIED`]
/// and SIGWINCH. A resize that a process sends to the init reaches the
/// payload; the resize of a terminal reached it already.
pub const FORWARDED: u64 = PROXIED | sys::sigbit(sys::SIGWINCH);

/// [`FORWARDED`] and SIGCHLD: the init blocks them and reads them from a
/// signalfd. A blocked signal is never discarded, also for pid 1.
const MASK: u64 = FORWARDED | sys::sigbit(sys::SIGCHLD);

/// The mask of an init or a relay of a payload with a terminal
/// (`Fds::ctty`): [`MASK`] and SIGTSTP.
const MASK_TERMINAL: u64 = MASK | sys::sigbit(sys::SIGTSTP);

/// The exit code of an init that lost its payload, which cannot happen.
const LOST: i32 = 125;

/// The name of a step byte of this module, for [`crate::ns_setup_step`].
pub(crate) fn step_name(byte: u8) -> Option<&'static str> {
    match byte {
        NS_PID_STEP => Some("clone(CLONE_NEWPID)"),
        NS_PID_USER_STEP => Some("clone(CLONE_NEWUSER | CLONE_NEWPID)"),
        NS_PID_FORK_STEP => Some("forking the payload under the init of the PID namespace"),
        _ => crate::ns_join::pid_step_name(byte),
    }
}

/// The PID namespace of one fork, decided before it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pid {
    /// The namespace flags of the clone of the child.
    pub(crate) flags: u64,
    /// The child is pid 1 of a PID namespace of its own.
    pub(crate) own: bool,
    /// The child forks the payload and stays as its init or relay.
    pub(crate) relay: bool,
    /// The relay is the child subreaper of the payload and ends each
    /// process under it with the payload ([`crate::reap`]): the entry traded
    /// its PID namespace for a bound `/proc`.
    pub(crate) reap: bool,
    /// A pidfd of the parent, for the check after `PR_SET_PDEATHSIG`:
    /// `getppid` gives 0 in a PID namespace of its own.
    pub(crate) parent: Option<i64>,
}

impl Pid {
    /// The PID namespace of a fork of `plan` on the entry `ns`. A plan
    /// with a PID namespace on an entry with no mount namespace of its own
    /// is refused: `entry` names that entry. A join follows the run, whatever
    /// the plan.
    pub(crate) fn of(plan: &Plan, ns: Option<&NsEntry<'_>>, entry: Option<&str>) -> Result<Pid> {
        match ns {
            Some(NsEntry::Join(j, _)) => Ok(Pid { relay: j.pid, ..Pid::default() }),
            // `m.pid` is the plan's flag, or false where the entry traded the
            // PID namespace for a bound `/proc` (`ns_proc_mode`).
            Some(NsEntry::Own(m)) if plan.pid_namespace && !m.pid => {
                Ok(Pid { relay: true, reap: true, ..Pid::default() })
            }
            Some(NsEntry::Own(m)) if plan.pid_namespace => {
                let user = if m.user.is_some() { sys::CLONE_NEWUSER } else { 0 };
                Ok(Pid { flags: sys::CLONE_NEWPID | user, own: true, relay: true, reap: false, parent: None })
            }
            _ if plan.pid_namespace => Err(refused(entry.unwrap_or("this entry"))),
            _ => Ok(Pid::default()),
        }
    }

    /// With a pidfd of this process where the child is pid 1 and must end
    /// with its parent: the last step before the clone, so that no early
    /// return leaves the descriptor open.
    pub(crate) fn with_parent(self, die_with_parent: bool) -> Result<Pid> {
        if !(self.own && die_with_parent) {
            return Ok(self);
        }
        let fd = sys::pidfd_open(sys::getpid())
            .map_err(|e| crate::errno_failure("pidfd_open of the entry for its PID namespace", e))?;
        Ok(Pid { parent: Some(fd), ..self })
    }

    /// The step byte of a refused clone.
    pub(crate) fn clone_step(&self) -> u8 {
        if self.flags & sys::CLONE_NEWUSER != 0 { NS_PID_USER_STEP } else { NS_PID_STEP }
    }

    /// Close the pidfd of the parent, in the parent after the fork.
    pub(crate) fn close(&self) {
        if let Some(fd) = self.parent {
            let _ = sys::close(fd);
        }
    }

    /// In the child, after `PR_SET_PDEATHSIG`: did the parent `parent` end
    /// before it? Async-signal-safe.
    pub(crate) fn parent_ended(&self, parent: i64) -> bool {
        let Some(fd) = self.parent else { return sys::getppid() != parent };
        let mut fds = [sys::PollFd { fd: fd as i32, events: sys::POLLIN, revents: 0 }];
        let ended = !matches!(sys::ppoll(&mut fds, 0), Ok(0));
        let _ = sys::close(fd);
        ended
    }

    /// In the child, just before the exec: fork the payload and stay as its
    /// init or relay. `terminal`: the plan has `Fds::ctty`, so the payload
    /// leads its own session and the relay gives a job signal to the
    /// foreground group of its terminal ([`relay`]). Returns in the
    /// payload, or where the fork has no place. Async-signal-safe.
    ///
    /// The init and the relay never exec, so they would keep each
    /// descriptor of the caller, also each one with close-on-exec: a pipe
    /// whose end of file a caller waits for (the ready pipe of
    /// `pod-supervise`, PodUtils/podvm#460), a lock, a socket. They close
    /// each one, the standard ones too: they read and write none.
    pub(crate) fn split(&self, terminal: bool, children: Option<&CBuf>) -> std::result::Result<(), (u8, Errno)> {
        if !self.relay {
            return Ok(());
        }
        // Each orphan of the payload comes to the relay, not to init.
        if self.reap
            && let Err(e) = sys::set_child_subreaper()
        {
            return Err((NS_PID_FORK_STEP, e));
        }
        match unsafe { sys::clone_fork(sys::SIGCHLD) } {
            Ok(0) => {
                // The payload ends with its relay: a relay of a join is
                // not pid 1, and a signal before its mask can end it.
                let _ = sys::set_pdeathsig(9);
                Ok(())
            }
            Ok(payload) => {
                let _ = sys::close_from(0);
                relay(payload, terminal, children.filter(|_| self.reap))
            }
            Err(e) => Err((NS_PID_FORK_STEP, e)),
        }
    }
}

/// The refusal of a plan with a PID namespace on `entry`.
pub(crate) fn refused(entry: &str) -> Error {
    Error::runtime(Class::Unsupported, format!("the PID namespace needs the namespace rung; {entry} has none"))
}

/// `si_code` of a signal of the kernel: a terminal sends SIGINT, SIGQUIT
/// and SIGWINCH so to each process of its foreground group.
const SI_KERNEL: i32 = 0x80;

/// Does the init give the signal `signo` of the code `code` to the
/// payload? Not SIGCHLD, and not a signal of the terminal: the payload is
/// in the same foreground group and got it already.
pub(crate) fn forwards(signo: u32, code: i32) -> bool {
    u64::from(signo) != sys::SIGCHLD && code != SI_KERNEL
}

/// The end of the relay: with `children`, it ends each process that the
/// payload left under it first ([`crate::reap::sweep`]). Async-signal-safe.
fn finish(status: i32, children: Option<&CBuf>) -> ! {
    let code = crate::exit_status(status);
    if let Some(c) = children {
        crate::reap::sweep(c);
    }
    sys::exit_group(code)
}

/// The loop of the init or the relay of `payload`: give each signal of
/// [`FORWARDED`] to it, reap each child, and exit with the code of the
/// payload. With no signalfd it reaps with no forward. With a `terminal`,
/// it reads SIGTSTP too, and gives SIGINT, SIGQUIT and SIGTSTP to the
/// foreground process group of the terminal of the payload, as a shell
/// with job control does, and to the payload where it does not know that
/// group (`fgroup`). Async-signal-safe.
fn relay(payload: i64, terminal: bool, children: Option<&CBuf>) -> ! {
    let mut old = 0u64;
    let mut status = 0i32;
    let mask = if terminal { MASK_TERMINAL } else { MASK };
    if let Ok(fd) = sys::sigblock(mask, &mut old).and_then(|_| sys::signalfd(mask)) {
        loop {
            // Each ended child first: a SIGCHLD before the mask is gone.
            loop {
                match sys::reap_any(&mut status) {
                    Ok(Some(p)) if p == payload => finish(status, children),
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(e) if e == sys::EINTR => {}
                    Err(_) => sys::exit_group(LOST),
                }
            }
            let mut buf = [0u8; 128];
            match sys::read(fd, &mut buf) {
                Ok(n) if n >= 12 => {
                    // `ssi_signo` and `ssi_code` of `signalfd_siginfo`.
                    let signo = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]);
                    let code = i32::from_ne_bytes([buf[8], buf[9], buf[10], buf[11]]);
                    if forwards(signo, code) {
                        let signo = i64::from(signo);
                        let group = terminal && is_job_signal(signo as u32) && fgroup::to_foreground(payload, signo);
                        if !group {
                            let _ = sys::kill(payload, signo);
                        }
                    }
                }
                Err(e) if e != sys::EINTR => break,
                _ => {}
            }
        }
    }
    loop {
        match sys::wait4(-1, &mut status) {
            Ok(p) if p == payload => finish(status, children),
            Ok(_) => {}
            Err(e) if e == sys::EINTR => {}
            Err(_) => sys::exit_group(LOST),
        }
    }
}

#[cfg(test)]
mod tests;
