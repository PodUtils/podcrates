//! The net namespace inside a user namespace that the caller owns already
//! (the namespace rung of podvm): the child joins that user namespace,
//! makes only the net namespace, and gives its wire to the parent. There is
//! no map step: the caller wrote the maps of its namespace.

use std::fs::File;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};

use pod_core::{Class, Failure};
use pod_hostprobe::sys;

use super::{CLONE_NEWNET, Tun, Wire, WireChoice, announce, bringup_loopback, open_wire, send_fd};
use crate::failure;

/// The user namespace to join.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsernsRef {
    /// A descriptor of the namespace (`/proc/PID/ns/user`, or a pidfd).
    Fd(RawFd),
    /// A task of the namespace.
    Pid(u32),
}

/// The path of the user namespace of the task `pid`.
pub fn userns_path(pid: u32) -> String {
    format!("/proc/{pid}/ns/user")
}

/// Join the user namespace `userns`, then make a new network namespace in
/// it. The caller has `CAP_SYS_ADMIN` in that namespace (its owner has it)
/// and is a process with one thread; it then holds the capabilities of the
/// namespace, so `unshare(CLONE_NEWNET)` works. The maps are the caller's:
/// this call writes none. After it, run `announce(sock, false)`.
///
/// A seccomp filter of a container can refuse `setns`: the error names it.
pub fn enter_in(userns: UsernsRef) -> Result<(), Failure> {
    let held: Option<File> = match userns {
        UsernsRef::Fd(_) => None,
        UsernsRef::Pid(pid) => Some(
            File::open(userns_path(pid))
                .map_err(|e| failure::caused(Class::of_io(e.kind()), format!("open {}", userns_path(pid)), e))?,
        ),
    };
    let fd = match (userns, &held) {
        (UsernsRef::Fd(fd), _) => fd,
        (_, Some(file)) => file.as_raw_fd(),
        _ => unreachable!("a pid gives a file"),
    };
    sys::setns(i64::from(fd), sys::CLONE_NEWUSER).map_err(|e| refused("setns(CLONE_NEWUSER)", e))?;
    sys::unshare(CLONE_NEWNET).map_err(|e| refused("unshare(CLONE_NEWNET) in the user namespace", e))?;
    Ok(())
}

fn refused(what: &str, e: sys::Errno) -> Failure {
    let kind = std::io::Error::from_raw_os_error(e.0).kind();
    failure::errno(Class::of_io(kind), &format!("{what} ({})", e.name()), e.0)
}

/// The whole child side for a caller that owns the user namespace: join it
/// and make the net namespace ([`enter_in`]), tell the parent that no maps
/// are due ([`announce`]), bring up `lo`, make the wire as `choice` says
/// ([`open_wire`]) and send its descriptor over `sock`. Return the wire
/// and the descriptor that the child keeps: a TUN stays open in the child;
/// the child drops the packet socket of a veth wire.
///
/// The parent runs `answer(sock, pid, ..)` (it returns false) and then
/// `recv_fd(sock)`.
pub fn wire_in(
    sock: RawFd,
    userns: UsernsRef,
    tun: &Tun,
    choice: WireChoice,
) -> Result<(Wire, Option<OwnedFd>), Failure> {
    enter_in(userns)?;
    announce(sock, false)?;
    bringup_loopback()?;
    let (fd, wire) = open_wire(tun, choice)?;
    send_fd(sock, fd.as_raw_fd())?;
    Ok((wire, (wire == Wire::Tun).then_some(fd)))
}
