//! The wire of a network namespace, tried with no helper: the TUN, else
//! a veth pair. This is the attempt that `pod-hold` makes with
//! `WireChoice::Auto` (its `open_wire`), without the setup of the device,
//! for the row `netns wire` ([`crate::probes::NETNS_WIRE`]). `pod-hold`
//! builds the `RTM_NEWLINK` request of its veth wire with
//! [`newlink_request`] and reads the answer with [`netlink_error`], so the
//! row and the hold cannot drift.

use linux_raw_sys::errno as e;

use crate::sys::{self, CBuf, Errno};

/// The MAC address of the program end of the pair.
pub const GUEST_MAC: [u8; 6] = [0x02, 0x70, 0x6e, 0, 0, 0x02];

// ── RTM_NEWLINK ─────────────────────────────────────────────────────────────

pub const RTM_NEWLINK: u16 = 16;
pub const NLMSG_ERROR: u16 = 2;
const NLM_F_REQUEST: u16 = 0x1;
const NLM_F_ACK: u16 = 0x4;
const NLM_F_EXCL: u16 = 0x200;
const NLM_F_CREATE: u16 = 0x400;
const IFLA_ADDRESS: u16 = 1;
const IFLA_IFNAME: u16 = 3;
const IFLA_MTU: u16 = 4;
const IFLA_LINKINFO: u16 = 18;
const IFLA_INFO_KIND: u16 = 1;
const IFLA_INFO_DATA: u16 = 2;
const VETH_INFO_PEER: u16 = 1;
/// The length of `struct nlmsghdr`.
const NLMSGHDR: usize = 16;
/// The length of `struct ifinfomsg`.
const IFINFOMSG: usize = 16;

/// Add one netlink attribute, with its padding to 4 bytes.
fn attr(buf: &mut Vec<u8>, kind: u16, data: &[u8]) {
    buf.extend_from_slice(&((4 + data.len()) as u16).to_ne_bytes());
    buf.extend_from_slice(&kind.to_ne_bytes());
    buf.extend_from_slice(data);
    buf.resize(buf.len().next_multiple_of(4), 0);
}

/// Add one nested netlink attribute: `inner` writes its content.
fn nested(buf: &mut Vec<u8>, kind: u16, inner: impl FnOnce(&mut Vec<u8>)) {
    let start = buf.len();
    buf.extend_from_slice(&[0; 4]);
    inner(buf);
    let len = (buf.len() - start) as u16;
    buf[start..start + 2].copy_from_slice(&len.to_ne_bytes());
    buf[start + 2..start + 4].copy_from_slice(&kind.to_ne_bytes());
}

fn name_bytes(name: &str) -> Vec<u8> {
    let mut bytes = name.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

/// The `RTM_NEWLINK` request of a veth pair `guest` (with [`GUEST_MAC`])
/// and `wire`, each with the MTU `mtu`.
pub fn newlink_request(guest: &str, wire: &str, mtu: u32) -> Vec<u8> {
    let mut msg = vec![0u8; NLMSGHDR + IFINFOMSG];
    attr(&mut msg, IFLA_IFNAME, &name_bytes(guest));
    attr(&mut msg, IFLA_ADDRESS, &GUEST_MAC);
    attr(&mut msg, IFLA_MTU, &mtu.to_ne_bytes());
    nested(&mut msg, IFLA_LINKINFO, |b| {
        attr(b, IFLA_INFO_KIND, b"veth");
        nested(b, IFLA_INFO_DATA, |b| {
            nested(b, VETH_INFO_PEER, |b| {
                b.extend_from_slice(&[0; IFINFOMSG]);
                attr(b, IFLA_IFNAME, &name_bytes(wire));
                attr(b, IFLA_MTU, &mtu.to_ne_bytes());
            });
        });
    });
    let len = msg.len() as u32;
    let flags = NLM_F_REQUEST | NLM_F_ACK | NLM_F_EXCL | NLM_F_CREATE;
    msg[0..4].copy_from_slice(&len.to_ne_bytes());
    msg[4..6].copy_from_slice(&RTM_NEWLINK.to_ne_bytes());
    msg[6..8].copy_from_slice(&flags.to_ne_bytes());
    msg[8..12].copy_from_slice(&1u32.to_ne_bytes());
    msg
}

/// The error code of a netlink acknowledgement (0 is success).
pub fn netlink_error(answer: &[u8]) -> Option<i32> {
    if answer.len() < NLMSGHDR + 4 || u16::from_ne_bytes([answer[4], answer[5]]) != NLMSG_ERROR {
        return None;
    }
    Some(i32::from_ne_bytes([answer[16], answer[17], answer[18], answer[19]]))
}

/// The kind of wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A TUN: one IP packet for each read and write.
    Tun,
    /// A veth pair: one Ethernet frame for each read and write.
    Veth,
}

impl Kind {
    /// The word of the kind: `tun` or `veth`, the words of `pod-hold`.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Tun => "tun",
            Kind::Veth => "veth",
        }
    }
}

/// What the attempt found: the wire that works, and the refusal of each
/// wire that it tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attempt {
    /// The wire that works, or none.
    pub wire: Option<Kind>,
    /// Why the TUN failed. None where the TUN works.
    pub tun: Option<Errno>,
    /// Why the veth pair failed. None where it works or was not tried.
    pub veth: Option<Errno>,
}

/// `TUNSETIFF`: `_IOW('T', 202, int)`. The direction bits depend on the
/// architecture: three bits at 29 on mips, powerpc and sparc, two bits at 30
/// on the others.
#[cfg(any(
    target_arch = "mips",
    target_arch = "mips64",
    target_arch = "powerpc",
    target_arch = "powerpc64",
    target_arch = "sparc",
    target_arch = "sparc64"
))]
pub const TUNSETIFF: u64 = (4 << 29) | (4 << 16) | ((b'T' as u64) << 8) | 202;
#[cfg(not(any(
    target_arch = "mips",
    target_arch = "mips64",
    target_arch = "powerpc",
    target_arch = "powerpc64",
    target_arch = "sparc",
    target_arch = "sparc64"
)))]
pub const TUNSETIFF: u64 = (1 << 30) | (4 << 16) | ((b'T' as u64) << 8) | 202;

const IFF_TUN: u16 = 0x0001;
const IFF_NO_PI: u16 = 0x1000;
/// The size of `struct ifreq`.
const IFREQ: usize = 40;
const IF_NAMESIZE: usize = 16;
/// The names of the test devices. They live in the namespace of the child.
const TUN_NAME: &str = "pwprobe0";
const VETH_NAMES: (&str, &str) = ("pwprobe1", "pwprobe2");
const NETLINK_ROUTE: u64 = 0;

fn close(fd: i64) {
    let _ = sys::close(fd);
}

/// `open(/dev/net/tun)` and `TUNSETIFF`, as `create_tun` does.
fn try_tun() -> Result<(), Errno> {
    let path = CBuf::new("/dev/net/tun").ok_or(Errno(e::EINVAL as i32))?;
    let fd = sys::open(&path, sys::O_RDWR | sys::O_CLOEXEC, 0)?;
    let mut ifr = [0u8; IFREQ];
    ifr[..TUN_NAME.len()].copy_from_slice(TUN_NAME.as_bytes());
    debug_assert!(TUN_NAME.len() < IF_NAMESIZE);
    ifr[IF_NAMESIZE..IF_NAMESIZE + 2].copy_from_slice(&(IFF_TUN | IFF_NO_PI).to_ne_bytes());
    let made = sys::ioctl(fd, TUNSETIFF, &mut ifr);
    close(fd);
    made.map(|_| ())
}

/// One `RTM_NEWLINK` request for a veth pair, and its acknowledgement.
fn try_veth() -> Result<(), Errno> {
    let sock = sys::socket(sys::AF_NETLINK, sys::SOCK_RAW | sys::SOCK_CLOEXEC, NETLINK_ROUTE)?;
    let made = new_link(sock);
    close(sock);
    made
}

fn new_link(sock: i64) -> Result<(), Errno> {
    // `struct sockaddr_nl` of the kernel: family, padding, pid 0, no groups.
    let mut kernel = [0u8; 12];
    kernel[..2].copy_from_slice(&(sys::AF_NETLINK as u16).to_ne_bytes());
    sys::connect(sock, &kernel)?;
    let (guest, wire) = VETH_NAMES;
    sys::write(sock, &newlink_request(guest, wire, 1500))?;
    let mut answer = [0u8; 1024];
    let n = sys::read(sock, &mut answer)?;
    match netlink_error(&answer[..usize::try_from(n).unwrap_or(0)]) {
        Some(0) => Ok(()),
        Some(code) => Err(Errno(code.saturating_abs())),
        None => Err(Errno(e::EPROTO as i32)),
    }
}

/// `SIOCGIFFLAGS` and `SIOCSIFFLAGS` of `linux/sockios.h`: the same
/// numbers on each architecture.
const SIOCGIFFLAGS: u64 = 0x8913;
const SIOCSIFFLAGS: u64 = 0x8914;
/// `IFF_UP` and `IFF_RUNNING` of `linux/if.h`.
const IFF_UP_RUNNING: u16 = 0x1 | 0x40;
/// The offset of the flags in `struct ifreq`.
const IFR_FLAGS: usize = IF_NAMESIZE;

/// Bring `lo` of the network namespace of the caller up, with each flag
/// that it has kept: a new network namespace has `lo` down, and the
/// payload then has no `127.0.0.1`. The caller holds `CAP_NET_ADMIN` over
/// the namespace. A datagram socket first, then a stream socket, as a
/// filter of the host can refuse one type. No allocation: the child of an
/// entry calls it between its fork and its exec.
pub fn loopback_up() -> Result<(), Errno> {
    let sock = sys::socket(sys::AF_INET, sys::SOCK_DGRAM | sys::SOCK_CLOEXEC, 0)
        .or_else(|_| sys::socket(sys::AF_INET, sys::SOCK_STREAM | sys::SOCK_CLOEXEC, 0))?;
    let mut ifr = [0u8; IFREQ];
    ifr[..2].copy_from_slice(b"lo");
    let up = sys::ioctl(sock, SIOCGIFFLAGS, &mut ifr).and_then(|_| {
        let flags = u16::from_ne_bytes([ifr[IFR_FLAGS], ifr[IFR_FLAGS + 1]]) | IFF_UP_RUNNING;
        ifr[IFR_FLAGS..IFR_FLAGS + 2].copy_from_slice(&flags.to_ne_bytes());
        sys::ioctl(sock, SIOCSIFFLAGS, &mut ifr)
    });
    close(sock);
    up.map(drop)
}

/// Try the wire in the network namespace that the caller is in: the TUN,
/// else the veth pair. The caller has a namespace of its own with the
/// capabilities for it; the devices go with the namespace.
pub fn try_wire() -> Attempt {
    match try_tun() {
        Ok(()) => Attempt { wire: Some(Kind::Tun), tun: None, veth: None },
        Err(tun) => match try_veth() {
            Ok(()) => Attempt { wire: Some(Kind::Veth), tun: Some(tun), veth: None },
            Err(veth) => Attempt { wire: None, tun: Some(tun), veth: Some(veth) },
        },
    }
}

#[cfg(test)]
mod tests;
