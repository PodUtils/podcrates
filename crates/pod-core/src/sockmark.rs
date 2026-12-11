//! The carrier mark of a process: an fwmark (`SO_MARK`) and a device
//! (`SO_BINDTODEVICE`) that each outbound socket of the dial crates takes.
//!
//! A tunnel client (`podnet warp tun`) that is also the router of its host
//! has its carrier (the TCP and UDP sockets that carry the tunnel) and the
//! traffic of the tunnel in one routing table. A rule that sends each packet
//! into the tunnel also sends the carrier there: the tunnel loops into itself
//! and dies. With a mark on each carrier socket, a rule `fwmark N lookup
//! main` before the rules of the tunnel keeps the carrier on the host's own
//! route; with a device, the socket leaves by that device only.
//!
//! [`set`] and [`set_device`] apply to the whole process: call them once, at
//! the start, before the first dial. [`apply`] sets them on a socket before
//! its connect or its first send; it is a no-op when none is set. The sites
//! that use it: the TCP dial of `pod-proxy` (direct and Multipath TCP), the
//! UDP socket of [`crate::datagrams::SystemDatagrams`] and the UDP socket of
//! a `pod-quic` endpoint. A socket that the system resolver opens
//! (`getaddrinfo`) does not take it: give the resolver a local stub (for
//! example `systemd-resolved` on 127.0.0.53), or route its server apart.
//!
//! Linux only: on another system `set` and `set_device` refuse, and `apply`
//! does nothing. `SO_MARK` and `SO_BINDTODEVICE` need `CAP_NET_ADMIN` (or
//! `CAP_NET_RAW` for the device on kernels before 5.7).

use std::io;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

static MARK: AtomicU32 = AtomicU32::new(0);
static DEVICE: OnceLock<Vec<u8>> = OnceLock::new();

/// The longest name of a device (`IFNAMSIZ` less its NUL).
pub const MAX_DEVICE: usize = 15;

/// Give each outbound socket the fwmark `mark` (1 or more). A second call
/// changes the mark of the sockets that open after it.
pub fn set(mark: u32) -> io::Result<()> {
    if mark == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the carrier mark is 1 or more"));
    }
    if !cfg!(target_os = "linux") {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "a carrier mark needs Linux"));
    }
    MARK.store(mark, Ordering::Relaxed);
    Ok(())
}

/// The carrier mark, when [`set`] gave one.
pub fn mark() -> Option<u32> {
    match MARK.load(Ordering::Relaxed) {
        0 => None,
        m => Some(m),
    }
}

/// Bind each outbound socket to the device `name` (one time per process).
pub fn set_device(name: &str) -> io::Result<()> {
    if name.is_empty()
        || name.len() > MAX_DEVICE
        || name.bytes().any(|b| b == 0 || b == b'/' || b.is_ascii_whitespace())
    {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("{name:?} is not a device name")));
    }
    if !cfg!(target_os = "linux") {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "a carrier device needs Linux"));
    }
    match DEVICE.set(name.as_bytes().to_vec()) {
        Ok(()) => Ok(()),
        Err(_) if device() == Some(name.to_string()) => Ok(()),
        Err(_) => Err(io::Error::new(io::ErrorKind::AlreadyExists, "the carrier device is set already")),
    }
}

/// The carrier device, when [`set_device`] gave one.
pub fn device() -> Option<String> {
    DEVICE.get().map(|d| String::from_utf8_lossy(d).into_owned())
}

/// Set the carrier mark and device on the socket `fd`. Nothing to set is no
/// error. The error names the option that the kernel refused.
#[cfg(target_os = "linux")]
pub fn apply<S: std::os::fd::AsRawFd>(socket: &S) -> io::Result<()> {
    let fd = socket.as_raw_fd();
    if let Some(mark) = mark() {
        // SAFETY: setsockopt with a u32 that lives for the call.
        let rc = unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_MARK,
                std::ptr::from_ref(&mark).cast(),
                std::mem::size_of::<u32>() as libc::socklen_t,
            )
        };
        if rc != 0 {
            let e = io::Error::last_os_error();
            return Err(io::Error::new(e.kind(), format!("SO_MARK {mark}: {e}")));
        }
    }
    if let Some(name) = DEVICE.get() {
        // SAFETY: the name lives for the call; the length is its own.
        let rc = unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_BINDTODEVICE,
                name.as_ptr().cast(),
                name.len() as libc::socklen_t,
            )
        };
        if rc != 0 {
            let e = io::Error::last_os_error();
            return Err(io::Error::new(e.kind(), format!("SO_BINDTODEVICE {}: {e}", String::from_utf8_lossy(name))));
        }
    }
    Ok(())
}

/// No carrier mark on this system.
#[cfg(not(target_os = "linux"))]
pub fn apply<S>(_socket: &S) -> io::Result<()> {
    Ok(())
}

/// A TCP connection to `addr` with the carrier mark and device. With none
/// set, this is `TcpStream::connect`.
#[cfg(feature = "async")]
pub async fn tcp_connect(addr: std::net::SocketAddr) -> io::Result<tokio::net::TcpStream> {
    if mark().is_none() && DEVICE.get().is_none() {
        return tokio::net::TcpStream::connect(addr).await;
    }
    let socket = if addr.is_ipv6() { tokio::net::TcpSocket::new_v6()? } else { tokio::net::TcpSocket::new_v4()? };
    apply(&socket)?;
    socket.connect(addr).await
}

#[cfg(test)]
#[path = "sockmark_tests.rs"]
mod tests;
