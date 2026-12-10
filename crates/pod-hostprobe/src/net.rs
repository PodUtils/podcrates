//! The networks of a host, read from the texts of its files: the resolver
//! of `/etc/resolv.conf`, the routes of `/proc/net/route` and
//! `/proc/net/ipv6_route`, the addresses of the host ([`local_addrs`],
//! [`local_v4`], [`local_v6`]), and the cloud that the DMI files name
//! ([`cloud`]). Each parser takes a text and reads no file, so a test gives
//! it the text of any host. A line that the parser cannot read is passed
//! over; the other lines still count.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub mod cloud;
pub mod listen;
mod local;

pub use cloud::{Cloud, Dmi};
pub use local::{Address6, FIB_TRIE, IF_INET6, local_addrs, local_v4, local_v6};

/// The file of the resolver.
pub const RESOLV_CONF: &str = "/etc/resolv.conf";
/// The file of the IPv4 routes of the main table.
pub const ROUTES_V4: &str = "/proc/net/route";
/// The file of the IPv6 routes.
pub const ROUTES_V6: &str = "/proc/net/ipv6_route";

/// The nameservers that the resolver of glibc and of musl asks (`MAXNS`).
/// A text can have more lines; the resolver ignores each line after these.
pub const MAXNS: usize = 3;

/// The flags of a route (`include/uapi/linux/route.h`, `ipv6_route.h`).
pub const RTF_UP: u32 = 0x0001;
pub const RTF_GATEWAY: u32 = 0x0002;
pub const RTF_REJECT: u32 = 0x0200;
pub const RTF_CACHE: u32 = 0x0100_0000;
pub const RTF_LOCAL: u32 = 0x8000_0000;

/// One `nameserver` line: the address, and the zone of a link-local IPv6
/// address (`fe80::1%eth0`), if the line gives one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nameserver {
    pub ip: IpAddr,
    pub zone: Option<String>,
}

impl std::fmt::Display for Nameserver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.zone {
            Some(zone) => write!(f, "{}%{zone}", self.ip),
            None => write!(f, "{}", self.ip),
        }
    }
}

/// What a text of `resolv.conf` sets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolv {
    /// Each `nameserver` address, in the order of the text. All lines are
    /// here, also those past [`MAXNS`]: [`Resolv::used`] gives the first.
    pub nameservers: Vec<Nameserver>,
    /// The names of the last `search` or `domain` line: as in the resolver,
    /// the last of these lines sets the list.
    pub search: Vec<String>,
    /// The words of each `options` line, in order.
    pub options: Vec<String>,
    /// The `nameserver` lines with no address that parses.
    pub invalid: usize,
}

impl Resolv {
    /// The nameservers that the resolver asks.
    pub fn used(&self) -> &[Nameserver] {
        &self.nameservers[..self.nameservers.len().min(MAXNS)]
    }
}

/// The resolver of a text of `/etc/resolv.conf`. A line that starts with
/// `#` or `;` is a comment; an unknown keyword is passed over. A word after
/// the address of a `nameserver` line is ignored, as the resolver does.
pub fn resolv(text: &str) -> Resolv {
    let mut out = Resolv::default();
    for line in text.lines() {
        let line = line.trim_start();
        if line.starts_with(['#', ';']) {
            continue;
        }
        let mut words = line.split_whitespace();
        match words.next() {
            Some("nameserver") => match words.next().and_then(nameserver) {
                Some(n) => out.nameservers.push(n),
                None => out.invalid += 1,
            },
            // A comment can follow the names on the same line.
            Some("search" | "domain") => {
                out.search = words.take_while(|w| !w.starts_with(['#', ';'])).map(str::to_string).collect();
            }
            Some("options") => out.options.extend(words.map(str::to_string)),
            _ => {}
        }
    }
    out
}

fn nameserver(word: &str) -> Option<Nameserver> {
    let (addr, zone) = match word.split_once('%') {
        Some((a, z)) if !z.is_empty() => (a, Some(z.to_string())),
        Some(_) => return None,
        None => (word, None),
    };
    let ip: IpAddr = addr.parse().ok()?;
    // A zone names a link of IPv6; on an IPv4 address it is an error.
    (zone.is_none() || ip.is_ipv6()).then_some(Nameserver { ip, zone })
}

/// One route of a table of the kernel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    /// The first address of the destination net.
    pub dest: IpAddr,
    /// The length of the prefix of the destination.
    pub prefix: u8,
    /// The next hop; `None` when the address is zero (a connected net).
    pub gateway: Option<IpAddr>,
    /// The name of the device.
    pub device: String,
    /// The `RTF_*` flags.
    pub flags: u32,
    pub metric: u32,
}

impl Route {
    pub fn is_up(&self) -> bool {
        self.flags & RTF_UP != 0
    }

    /// A default route that can carry a packet: prefix 0, up, and no reject
    /// route (the "unreachable" entry on `lo` of a net with no default).
    pub fn is_default(&self) -> bool {
        self.prefix == 0 && self.is_up() && self.flags & RTF_REJECT == 0
    }

    /// A net on a link of this host: up, with no next hop, no reject, no
    /// cache or local entry, and not on the loopback. The default route is
    /// not a connected net.
    pub fn is_connected(&self) -> bool {
        let off = RTF_GATEWAY | RTF_REJECT | RTF_CACHE | RTF_LOCAL;
        self.prefix > 0 && self.is_up() && self.flags & off == 0 && self.gateway.is_none() && self.device != "lo"
    }
}

impl std::fmt::Display for Route {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{} dev {}", self.dest, self.prefix, self.device)?;
        match self.gateway {
            Some(g) => write!(f, " via {g}"),
            None => Ok(()),
        }
    }
}

/// The routes of a text of `/proc/net/route`: a header, then `Iface
/// Destination Gateway Flags RefCnt Use Metric Mask ...`. The kernel prints
/// each address as the integer of its bytes in network order, read on this
/// host: the text belongs to the host that reads it. A mask with a one
/// after a zero names no prefix: its line is passed over.
pub fn routes_v4(text: &str) -> Vec<Route> {
    text.lines().skip(1).filter_map(route_v4).collect()
}

fn route_v4(line: &str) -> Option<Route> {
    let f: Vec<&str> = line.split_whitespace().collect();
    if f.len() < 8 {
        return None;
    }
    let addr = |hex: &str| -> Option<Ipv4Addr> {
        (hex.len() == 8).then_some(())?;
        Some(Ipv4Addr::from(u32::from_str_radix(hex, 16).ok()?.to_ne_bytes()))
    };
    let (dest, gateway, mask) = (addr(f[1])?, addr(f[2])?, u32::from(addr(f[7])?));
    let prefix = mask.leading_ones();
    (mask.count_ones() == prefix).then_some(())?;
    Some(Route {
        dest: IpAddr::V4(dest),
        prefix: prefix as u8,
        gateway: (!gateway.is_unspecified()).then_some(IpAddr::V4(gateway)),
        device: f[0].to_string(),
        flags: u32::from_str_radix(f[3], 16).ok()?,
        metric: f[6].parse().ok()?,
    })
}

/// The routes of a text of `/proc/net/ipv6_route`: the destination and its
/// prefix in hex, the source and its prefix, the next hop, the metric, two
/// counts, the flags and the device. It has no header.
pub fn routes_v6(text: &str) -> Vec<Route> {
    text.lines().filter_map(route_v6).collect()
}

fn route_v6(line: &str) -> Option<Route> {
    let f: Vec<&str> = line.split_whitespace().collect();
    if f.len() < 10 {
        return None;
    }
    let addr = |hex: &str| -> Option<Ipv6Addr> {
        (hex.len() == 32).then_some(())?;
        Some(Ipv6Addr::from(u128::from_str_radix(hex, 16).ok()?))
    };
    let (dest, hop) = (addr(f[0])?, addr(f[4])?);
    let prefix = u8::from_str_radix(f[1], 16).ok().filter(|&p| p <= 128)?;
    Some(Route {
        dest: IpAddr::V6(dest),
        prefix,
        gateway: (!hop.is_unspecified()).then_some(IpAddr::V6(hop)),
        device: f[9].to_string(),
        flags: u32::from_str_radix(f[8], 16).ok()?,
        metric: u32::from_str_radix(f[5], 16).ok()?,
    })
}

/// The connected nets of the routes, in their order.
pub fn connected(routes: &[Route]) -> Vec<Route> {
    routes.iter().filter(|r| r.is_connected()).cloned().collect()
}

#[cfg(test)]
mod tests;
