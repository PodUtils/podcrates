//! The count of the audit rules, from the audit netlink.
//!
//! The request `AUDIT_LIST_RULES` needs `CAP_AUDIT_CONTROL` in the initial
//! user namespace. Without it the kernel answers `EPERM`, and a container
//! that has no audit gives an error or no answer. Each such case is a
//! reason, never a count. [`feed`] is pure: the tests give it made-up
//! buffers.

use crate::sys::{self, Errno, PollFd};
use crate::wire::{NLMSG_ERROR, netlink_error};

const NETLINK_AUDIT: u64 = 9;
const AUDIT_LIST_RULES: u16 = 1013;
const NLMSG_DONE: u16 = 3;
const NLM_F_REQUEST: u16 = 1;
const NLMSGHDR: usize = 16;
/// Wait for each reply this long.
const WAIT_MS: i64 = 1000;
/// Read at most this many datagrams: a bound on a kernel that never ends.
const MAX_READS: usize = 4096;
const BUFFER: usize = 32 * 1024;
const EPROTO: i32 = 71;

/// Why the count is absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The kernel answered with this errno (`EPERM` without the capability).
    Errno(Errno),
    /// A reply was cut or its header was wrong.
    Malformed,
    /// No reply in time, or no `NLMSG_DONE` in the bound.
    NoAnswer,
}

impl Refusal {
    /// The reason as text, for the source of a row.
    pub fn text(self) -> String {
        match self {
            Refusal::Errno(e) => e.name(),
            Refusal::Malformed => "malformed reply".into(),
            Refusal::NoAnswer => "no answer".into(),
        }
    }
}

/// The request `AUDIT_LIST_RULES`: a header with no body.
pub fn request() -> [u8; NLMSGHDR] {
    let mut m = [0u8; NLMSGHDR];
    m[0..4].copy_from_slice(&(NLMSGHDR as u32).to_ne_bytes());
    m[4..6].copy_from_slice(&AUDIT_LIST_RULES.to_ne_bytes());
    m[6..8].copy_from_slice(&NLM_F_REQUEST.to_ne_bytes());
    m[8..12].copy_from_slice(&1u32.to_ne_bytes());
    m
}

/// Count the records of one datagram into `count`. `Ok(true)`: the
/// datagram has `NLMSG_DONE`, the list is complete. `NLMSG_ERROR` is an
/// error with its errno (a code of 0 is an acknowledgement and is skipped).
pub fn feed(buf: &[u8], count: &mut usize) -> Result<bool, Refusal> {
    let mut at = 0;
    while at < buf.len() {
        let head = buf.get(at..at + NLMSGHDR).ok_or(Refusal::Malformed)?;
        let len = u32::from_ne_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = u16::from_ne_bytes([head[4], head[5]]);
        let msg = at.checked_add(len).and_then(|end| buf.get(at..end)).filter(|_| len >= NLMSGHDR);
        let msg = msg.ok_or(Refusal::Malformed)?;
        match kind {
            NLMSG_DONE => return Ok(true),
            NLMSG_ERROR => match netlink_error(msg) {
                Some(0) => {}
                Some(code) => return Err(Refusal::Errno(Errno(code.saturating_abs()))),
                None => return Err(Refusal::Malformed),
            },
            AUDIT_LIST_RULES => *count += 1,
            _ => {}
        }
        at += (len + 3) & !3;
    }
    Ok(false)
}

/// The count of the audit rules of this host, or the reason it is absent.
pub fn rules() -> Result<usize, Refusal> {
    let sock =
        sys::socket(sys::AF_NETLINK, sys::SOCK_RAW | sys::SOCK_CLOEXEC, NETLINK_AUDIT).map_err(Refusal::Errno)?;
    let out = exchange(sock);
    let _ = sys::close(sock);
    out
}

fn exchange(sock: i64) -> Result<usize, Refusal> {
    // `struct sockaddr_nl`: the family, then zeros (the kernel has pid 0).
    let mut kernel = [0u8; 12];
    kernel[..2].copy_from_slice(&(sys::AF_NETLINK as u16).to_ne_bytes());
    sys::connect(sock, &kernel).map_err(Refusal::Errno)?;
    sys::write(sock, &request()).map_err(Refusal::Errno)?;
    let (mut count, mut buf) = (0, vec![0u8; BUFFER]);
    for _ in 0..MAX_READS {
        let mut p = [PollFd { fd: sock as i32, events: sys::POLLIN, revents: 0 }];
        if sys::ppoll(&mut p, WAIT_MS).map_err(Refusal::Errno)? == 0 {
            return Err(Refusal::NoAnswer);
        }
        let n = sys::read(sock, &mut buf).map_err(Refusal::Errno)?;
        let n = usize::try_from(n).map_err(|_| Refusal::Errno(Errno(EPROTO)))?;
        if feed(&buf[..n], &mut count)? {
            return Ok(count);
        }
    }
    Err(Refusal::NoAnswer)
}
