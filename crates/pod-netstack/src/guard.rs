//! The guard of the host: a filter of the frames that a guest sends to a
//! user-mode network (PodUtils/podvm#796).
//!
//! A user-mode network (libslirp, passt, the stack of podnet) opens each
//! flow of the guest from the stack of the host. A packet of the guest to
//! the loopback, to the gateway or to an address of the host thus reaches
//! the services of the host, and a process with no root has no firewall to
//! stop it. [`verdict`] reads one Ethernet frame of the guest (and
//! [`verdict_ip`] one IP packet) and drops each packet whose destination is
//! the host:
//!
//! * `0.0.0.0/8`, `127.0.0.0/8`, `::/96` (with `::1`) and an IPv4 address
//!   in an IPv6 address (`::ffff:127.0.0.1`);
//! * the prefixes of the user-mode network: libslirp sends each address of
//!   its prefix that is not its resolver to the loopback of the host (with
//!   `host-loopback=on`), and its resolver to the resolver of the host on
//!   each port;
//! * an address of the host ([`HostAddrs`], from `pod_hostprobe::net`
//!   `local_addrs`; [`HostWatch`] reads them again while the guard runs);
//! * an IPv4 address of these in a NAT64 or a 6to4 address;
//! * the link-local prefixes (`169.254.0.0/16` holds the metadata server of
//!   a cloud, `fe80::/10` the host on the link), the broadcast and the
//!   multicast addresses (a multicast of the host's stack comes back to its
//!   own listeners).
//!
//! These pass: ARP, the neighbor discovery of IPv6, DHCP to the gateway, the
//! DNS to the resolver of the network on port 53 ([`Verdict::Dns`]), each
//! address and port of [`Options::allow`], and the replies of a forward of
//! the host ([`Options::forwards`]). [`Options::open_host`] passes each
//! frame. The filter keeps no state, so a fragment after the first passes
//! only to the resolver: the first fragment carries the ports.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

mod host;
mod packet;
pub mod stream;

pub use host::HostWatch;

use packet::L4;

/// The protocol of a forward or of an allowed address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proto {
    Tcp,
    Udp,
}

impl Proto {
    fn number(self) -> u8 {
        match self {
            Proto::Tcp => packet::TCP,
            Proto::Udp => packet::UDP,
        }
    }
}

/// What to do with a frame of the guest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Send the frame to the network.
    Pass,
    /// A query to the resolver of the network on port 53 (or a later
    /// fragment of one). A network that answers DNS itself (libslirp) takes
    /// it; another caller answers it.
    Dns,
    /// Drop the frame.
    Drop(Reason),
}

/// Why the guard drops a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// `127.0.0.0/8` or `::1`.
    Loopback,
    /// An address in a prefix of the user-mode network: the gateway, or an
    /// address that the network sends to the host.
    Network,
    /// An address of the host.
    HostAddress,
    /// `169.254.0.0/16` or `fe80::/10`.
    LinkLocal,
    /// `255.255.255.255`.
    Broadcast,
    /// `224.0.0.0/4` or `ff00::/8`.
    Multicast,
    /// `0.0.0.0/8`, `::` or an address of `::/96`.
    Unspecified,
    /// A frame that is not ARP, IPv4 or IPv6 (also a VLAN tag).
    EtherType,
    /// A frame or a packet that the guard cannot read, or an IPv6 routing
    /// header with segments left.
    Malformed,
}

impl Reason {
    /// The words of the reason, for a counter or a log line.
    pub fn words(self) -> &'static str {
        match self {
            Reason::Loopback => "the loopback of the host",
            Reason::Network => "an address of the user-mode network",
            Reason::HostAddress => "an address of the host",
            Reason::LinkLocal => "a link-local address",
            Reason::Broadcast => "the broadcast address",
            Reason::Multicast => "a multicast address",
            Reason::Unspecified => "an unspecified address",
            Reason::EtherType => "a frame that is not ARP or IP",
            Reason::Malformed => "a frame that the guard cannot read",
        }
    }
}

/// The addresses of the host. An IPv4 address in an IPv6 address counts as
/// its IPv4 address.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostAddrs(Vec<IpAddr>);

impl HostAddrs {
    pub fn new(addrs: impl IntoIterator<Item = IpAddr>) -> HostAddrs {
        let mut v: Vec<IpAddr> = addrs.into_iter().map(canonical).collect();
        v.sort();
        v.dedup();
        HostAddrs(v)
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        self.0.binary_search(&canonical(ip)).is_ok()
    }

    pub fn addrs(&self) -> &[IpAddr] {
        &self.0
    }
}

/// The plan of the user-mode network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// The IPv4 prefix and its length.
    pub v4: Option<(Ipv4Addr, u8)>,
    /// The IPv6 prefix and its length.
    pub v6: Option<(Ipv6Addr, u8)>,
    /// The gateways: DHCP to one of them passes.
    pub gateways: Vec<IpAddr>,
    /// The resolvers: TCP and UDP to port 53 of one of them pass.
    pub dns: Vec<IpAddr>,
}

impl Network {
    /// The defaults of QEMU's user-mode network: `10.0.2.0/24` with the
    /// gateway `10.0.2.2` and the resolver `10.0.2.3`, and `fec0::/64` with
    /// `fec0::2` and `fec0::3`.
    pub fn slirp() -> Network {
        let v6 = |last: u16| Ipv6Addr::new(0xfec0, 0, 0, 0, 0, 0, 0, last);
        Network {
            v4: Some((Ipv4Addr::new(10, 0, 2, 0), 24)),
            v6: Some((v6(0), 64)),
            gateways: vec![Ipv4Addr::new(10, 0, 2, 2).into(), v6(2).into()],
            dns: vec![Ipv4Addr::new(10, 0, 2, 3).into(), v6(3).into()],
        }
    }
}

/// A forward of the host to a port of the guest (`hostfwd`). The guest
/// sends its replies from that port to the gateway or to an address of the
/// host. A TCP segment that opens a connection (SYN with no ACK) from the
/// port still drops; a UDP datagram from the port passes to each
/// destination, so a UDP forward opens the host to that port of the guest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Forward {
    pub proto: Proto,
    pub guest_port: u16,
}

/// The settings of the guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub network: Network,
    pub forwards: Vec<Forward>,
    /// The addresses and ports that pass (a `guestfwd`).
    pub allow: Vec<(Proto, SocketAddr)>,
    /// Pass each frame: the guest reaches the host again.
    pub open_host: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { network: Network::slirp(), forwards: Vec::new(), allow: Vec::new(), open_host: false }
    }
}

const ETH_HEADER: usize = 14;
const ETH_P_IP: u16 = 0x0800;
const ETH_P_ARP: u16 = 0x0806;
const ETH_P_IPV6: u16 = 0x86dd;

/// The verdict on one Ethernet frame of the guest.
pub fn verdict(frame: &[u8], host: &HostAddrs, options: &Options) -> Verdict {
    if options.open_host {
        return Verdict::Pass;
    }
    if frame.len() < ETH_HEADER {
        return Verdict::Drop(Reason::Malformed);
    }
    let version = match u16::from_be_bytes([frame[12], frame[13]]) {
        // ARP opens no flow: the network answers it.
        ETH_P_ARP => return Verdict::Pass,
        ETH_P_IP => 4,
        ETH_P_IPV6 => 6,
        _ => return Verdict::Drop(Reason::EtherType),
    };
    // The network reads the packet as the EtherType tells, so the guard
    // reads it the same way.
    let ip = &frame[ETH_HEADER..];
    if ip.first().map(|b| b >> 4) != Some(version) {
        return Verdict::Drop(Reason::Malformed);
    }
    verdict_ip(ip, host, options)
}

/// The verdict on one IP packet of the guest (a TUN, or the payload of a
/// frame).
pub fn verdict_ip(ip: &[u8], host: &HostAddrs, options: &Options) -> Verdict {
    if options.open_host {
        return Verdict::Pass;
    }
    let Some(p) = packet::parse(ip) else {
        return Verdict::Drop(Reason::Malformed);
    };
    if p.is_neighbor_discovery() {
        return Verdict::Pass;
    }
    let dst = canonical(p.dst);
    let net = &options.network;
    if net.dns.iter().any(|d| canonical(*d) == dst) && matches!(p.proto, packet::TCP | packet::UDP) {
        match p.l4 {
            L4::Later => return Verdict::Dns,
            L4::Ports { dst: 53, .. } => return Verdict::Dns,
            _ => {}
        }
    }
    let Some(reason) = class(dst, host, net) else {
        return Verdict::Pass;
    };
    let L4::Ports { src, dst: port, syn_only } = p.l4 else {
        return Verdict::Drop(reason);
    };
    // DHCP is IPv4: libslirp sends UDP port 67 of its IPv6 gateway to the
    // loopback of the host.
    let dhcp = p.proto == packet::UDP
        && port == 67
        && dst.is_ipv4()
        && (dst == IpAddr::V4(Ipv4Addr::BROADCAST) || net.gateways.iter().any(|g| canonical(*g) == dst));
    let allowed = options
        .allow
        .iter()
        .any(|(proto, a)| proto.number() == p.proto && canonical(a.ip()) == dst && a.port() == port);
    let reply = options.forwards.iter().any(|f| f.proto.number() == p.proto && f.guest_port == src) && !syn_only;
    if dhcp || allowed || reply { Verdict::Pass } else { Verdict::Drop(reason) }
}

/// The address itself: an IPv4 address in an IPv6 address (`::ffff:a.b.c.d`)
/// is the IPv4 address, as the stack of the host sends it.
fn canonical(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        v4 => v4,
    }
}

/// The class of a destination that is the host, or None. An address of
/// NAT64 (`64:ff9b::/96`) or 6to4 (`2002::/16`) has the class of the IPv4
/// address in it: a translator can send it back to the host.
fn class(ip: IpAddr, host: &HostAddrs, net: &Network) -> Option<Reason> {
    if let IpAddr::V6(a) = ip {
        let bits = u128::from(a);
        let inner = if bits >> 32 == 0x0064_ff9b_0000_0000_0000_0000 {
            Some(Ipv4Addr::from(bits as u32))
        } else if bits >> 112 == 0x2002 {
            Some(Ipv4Addr::from((bits >> 80) as u32))
        } else {
            None
        };
        if let Some(reason) = inner.and_then(|v4| class(IpAddr::V4(v4), host, net)) {
            return Some(reason);
        }
    }
    let in_net = match ip {
        IpAddr::V4(a) => net.v4.is_some_and(|(p, len)| prefix_v4(a, p, len)),
        IpAddr::V6(a) => net.v6.is_some_and(|(p, len)| prefix_v6(a, p, len)),
    };
    let reason = match ip {
        IpAddr::V4(a) if a.octets()[0] == 0 => Reason::Unspecified,
        IpAddr::V4(a) if a.is_loopback() => Reason::Loopback,
        IpAddr::V6(a) if a.is_loopback() => Reason::Loopback,
        IpAddr::V6(a) if a.segments()[..6] == [0; 6] => Reason::Unspecified,
        _ if in_net => Reason::Network,
        _ if host.contains(ip) => Reason::HostAddress,
        IpAddr::V4(a) if a.is_broadcast() => Reason::Broadcast,
        IpAddr::V4(a) if a.is_link_local() => Reason::LinkLocal,
        IpAddr::V4(a) if a.is_multicast() => Reason::Multicast,
        IpAddr::V6(a) if a.is_unicast_link_local() => Reason::LinkLocal,
        IpAddr::V6(a) if a.is_multicast() => Reason::Multicast,
        _ => return None,
    };
    Some(reason)
}

fn prefix_v4(a: Ipv4Addr, p: Ipv4Addr, len: u8) -> bool {
    let mask = if len == 0 { 0 } else { u32::MAX << (32 - u32::from(len.min(32))) };
    u32::from(a) & mask == u32::from(p) & mask
}

fn prefix_v6(a: Ipv6Addr, p: Ipv6Addr, len: u8) -> bool {
    let mask = if len == 0 { 0 } else { u128::MAX << (128 - u32::from(len.min(128))) };
    u128::from(a) & mask == u128::from(p) & mask
}

#[cfg(test)]
mod tests;
