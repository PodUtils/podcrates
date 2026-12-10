//! The TUN device of the netns hold: its setup inside the namespace (the
//! address, the MTU, the default route) with ioctls, not with `ip`:
//! RTNETLINK can fail inside a user namespace where the ioctls work. The
//! program end of the veth wire takes the same setup (`configure`).

use std::ffi::CString;
use std::net::Ipv4Addr;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use pod_core::{Class, Failure};

use crate::abi::TUNSETIFF;
use crate::failure;

pub const IFF_TUN: libc::c_int = 0x0001;
pub const IFF_NO_PI: libc::c_int = 0x1000;

/// The TUN of a namespace: its name, the address of the namespace side,
/// the gateway that the supervisor's stack answers for, the prefix and the
/// MTU. The program end of the veth wire takes the same values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tun {
    pub name: String,
    pub addr: Ipv4Addr,
    pub gateway: Ipv4Addr,
    pub prefix: u8,
    pub mtu: usize,
}

impl Default for Tun {
    /// podnet's TUN: `eth0`, the /31 of 10.66.255.254 (the gateway) and
    /// 10.66.255.255, the MTU 1500.
    fn default() -> Self {
        Tun {
            name: "eth0".into(),
            addr: Ipv4Addr::new(10, 66, 255, 255),
            gateway: Ipv4Addr::new(10, 66, 255, 254),
            prefix: 31,
            mtu: 1500,
        }
    }
}

impl Tun {
    /// The netmask of the prefix.
    pub fn netmask(&self) -> Ipv4Addr {
        let bits = u32::from(self.prefix.min(32));
        Ipv4Addr::from(u32::MAX.checked_shl(32 - bits).unwrap_or(0))
    }
}

/// An `ifreq` with the name `name` (cut at `IF_NAMESIZE - 1` bytes).
pub fn ifreq_for(name: &str) -> libc::ifreq {
    // SAFETY: a zeroed ifreq is valid.
    let mut ifr: libc::ifreq = unsafe { std::mem::zeroed() };
    for (i, b) in name.bytes().enumerate().take(libc::IF_NAMESIZE - 1) {
        ifr.ifr_name[i] = b as libc::c_char;
    }
    ifr
}

/// Check the name of an interface: not empty, shorter than `IF_NAMESIZE`,
/// and with no NUL byte. The kernel cuts or refuses another name, so the
/// check comes before each system call.
pub(super) fn check_name(name: &str, what: &str) -> Result<(), Failure> {
    if name.is_empty() || name.len() >= libc::IF_NAMESIZE || name.contains('\0') {
        return Err(failure::host(
            Class::Usage,
            format!("the {what} name {name:?} is empty, too long or has a NUL byte"),
        ));
    }
    Ok(())
}

/// A socket for the ioctls of the interfaces: `AF_INET` of the stream type,
/// else of the datagram type. A host can refuse one type (a filter that
/// refuses UDP sockets) and allow the other. An `AF_UNIX` socket is not
/// enough: its family has no ioctl of its own, so the kernel gives only the
/// ioctls of `dev_ioctl` (the flags, the MTU) to it, and refuses
/// `SIOCSIFADDR`, `SIOCSIFNETMASK` and `SIOCADDRT` with `ENOTTY`. The
/// `AF_INET` ioctls (`inet_ioctl`) are the same for each socket type.
pub(super) fn control() -> Result<OwnedFd, Failure> {
    let mut refused = Vec::new();
    let mut last = None;
    for (kind, word) in [(libc::SOCK_STREAM, "stream"), (libc::SOCK_DGRAM, "datagram")] {
        // SAFETY: socket with constant arguments.
        let sock = unsafe { libc::socket(libc::AF_INET, kind | libc::SOCK_CLOEXEC, 0) };
        if sock >= 0 {
            // SAFETY: a new descriptor that nothing else owns.
            return Ok(unsafe { OwnedFd::from_raw_fd(sock) });
        }
        let e = std::io::Error::last_os_error();
        refused.push(format!("{word}: {e}"));
        last = Some(e);
    }
    let e = last.unwrap_or_else(|| std::io::Error::from_raw_os_error(libc::EPERM));
    let what = format!("socket(AF_INET) for the interfaces ({})", refused.join("; "));
    Err(failure::caused(Class::of_io(e.kind()), what, e))
}

pub(super) fn set_flags(sock: &OwnedFd, name: &str, what: &str) -> Result<(), Failure> {
    let mut ifr = ifreq_for(name);
    ifr.ifr_ifru.ifru_flags = (libc::IFF_UP | libc::IFF_RUNNING) as libc::c_short;
    // SAFETY: a valid ifreq for SIOCSIFFLAGS.
    if unsafe { libc::ioctl(sock.as_raw_fd(), libc::SIOCSIFFLAGS as _, &ifr as *const _) } < 0 {
        return Err(failure::last_os(what));
    }
    Ok(())
}

/// Bring up `lo` of the namespace: the one call of `pod-hostprobe`, which
/// the child of an entry of `pod-enter` also makes.
pub fn bringup_loopback() -> Result<(), Failure> {
    pod_hostprobe::wire::loopback_up().map_err(|e| {
        let class = Class::of_io(std::io::Error::from_raw_os_error(e.0).kind());
        failure::errno(class, "ioctl SIOCSIFFLAGS lo", e.0)
    })
}

/// Create and configure the TUN `tun` inside the namespace: its address,
/// its MTU, up, and the default route through its gateway. Return its fd.
pub fn create_tun(tun: &Tun) -> Result<OwnedFd, Failure> {
    check_name(&tun.name, "TUN")?;
    // SAFETY: a valid path; the flags are constants.
    let fd = unsafe { libc::open(c"/dev/net/tun".as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(failure::last_os("open /dev/net/tun"));
    }
    // SAFETY: a new descriptor that nothing else owns.
    let owned = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut ifr = ifreq_for(&tun.name);
    ifr.ifr_ifru.ifru_flags = (IFF_TUN | IFF_NO_PI) as libc::c_short;
    // SAFETY: a valid ifreq for TUNSETIFF.
    if unsafe { libc::ioctl(owned.as_raw_fd(), TUNSETIFF as _, &mut ifr as *mut libc::ifreq) } < 0 {
        return Err(failure::last_os("ioctl TUNSETIFF"));
    }
    configure(&control()?, tun)?;
    Ok(owned)
}

/// Configure the interface `tun.name` as the end of the namespace: its MTU,
/// its address, up, and the default route through the gateway that the
/// supervisor's stack answers for.
pub(super) fn configure(sock: &OwnedFd, tun: &Tun) -> Result<(), Failure> {
    let name = tun.name.as_str();
    let set_addr = |cmd: libc::c_ulong, addr: Ipv4Addr, what: &str| -> Result<(), Failure> {
        let mut ifr = ifreq_for(name);
        // SAFETY: ifru_addr has the room of a sockaddr_in.
        let r = unsafe {
            let sin = &mut ifr.ifr_ifru.ifru_addr as *mut libc::sockaddr as *mut libc::sockaddr_in;
            (*sin).sin_family = libc::AF_INET as libc::sa_family_t;
            (*sin).sin_addr.s_addr = u32::from_ne_bytes(addr.octets());
            libc::ioctl(sock.as_raw_fd(), cmd as _, &ifr as *const _)
        };
        if r < 0 {
            return Err(failure::last_os(what));
        }
        Ok(())
    };
    let mut mtu = ifreq_for(name);
    mtu.ifr_ifru.ifru_mtu = tun.mtu as libc::c_int;
    // SAFETY: a valid ifreq for SIOCSIFMTU.
    if unsafe { libc::ioctl(sock.as_raw_fd(), libc::SIOCSIFMTU as _, &mtu as *const _) } < 0 {
        return Err(failure::last_os("ioctl SIOCSIFMTU"));
    }
    set_addr(libc::SIOCSIFADDR as _, tun.addr, "ioctl SIOCSIFADDR")?;
    set_addr(libc::SIOCSIFNETMASK as _, tun.netmask(), "ioctl SIOCSIFNETMASK")?;
    set_flags(sock, name, "ioctl SIOCSIFFLAGS up")?;
    // The default route through the gateway that the supervisor's stack
    // answers for.
    // SAFETY: a zeroed rtentry is valid.
    let mut route: libc::rtentry = unsafe { std::mem::zeroed() };
    let dst = &mut route.rt_dst as *mut libc::sockaddr as *mut libc::sockaddr_in;
    let gw = &mut route.rt_gateway as *mut libc::sockaddr as *mut libc::sockaddr_in;
    let mask = &mut route.rt_genmask as *mut libc::sockaddr as *mut libc::sockaddr_in;
    // SAFETY: each field has the room of a sockaddr_in.
    unsafe {
        (*dst).sin_family = libc::AF_INET as libc::sa_family_t;
        (*gw).sin_family = libc::AF_INET as libc::sa_family_t;
        (*gw).sin_addr.s_addr = u32::from_ne_bytes(tun.gateway.octets());
        (*mask).sin_family = libc::AF_INET as libc::sa_family_t;
    }
    route.rt_flags = libc::RTF_UP | libc::RTF_GATEWAY;
    let name_c = CString::new(name).map_err(|_| failure::host(Class::Usage, "the interface name has a NUL byte"))?;
    route.rt_dev = name_c.as_ptr() as *mut libc::c_char;
    // SAFETY: a valid rtentry; `name_c` lives for the call.
    if unsafe { libc::ioctl(sock.as_raw_fd(), libc::SIOCADDRT as _, &route as *const _) } < 0 {
        return Err(failure::last_os("ioctl SIOCADDRT"));
    }
    Ok(())
}
