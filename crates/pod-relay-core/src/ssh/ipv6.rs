//! The table of the host's IPv6 routes, as the relay role reads it to know
//! whether an IPv6 target is out of reach before the upgrade: the parse of
//! the form of `/proc/net/ipv6_route` and the kernel's choice of a route.
//! The read of the file, its hold of 30 s and the dials that met no route
//! are the caller's.

use core::net::{IpAddr, Ipv6Addr, SocketAddr};

/// An address of the public internet that names no host: what a route out
/// covers, for the role's word in `/relays.json`.
pub const ANY_PUBLIC: Ipv6Addr = Ipv6Addr::new(0x2000, 0, 0, 0, 0, 0, 0, 1);
/// The flags of a route (`include/uapi/linux/ipv6_route.h`): it is up, and it
/// rejects what it takes (an `unreachable`, a `prohibit` or the null route).
const RTF_UP: u32 = 0x0001;
const RTF_REJECT: u32 = 0x0200;

/// One route of the table: its prefix, its length, and whether it carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    prefix: u128,
    bits: u32,
    usable: bool,
}

/// The routes of `table`, in the form of `/proc/net/ipv6_route`: a line for
/// each, the destination and its length in hex, the source and its length,
/// the next hop, the metric, two counts, the flags and the device. A line of
/// another form is passed over.
pub fn routes(table: &str) -> Vec<Route> {
    let route = |line: &str| {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 10 {
            return None;
        }
        let prefix = u128::from_str_radix(f[0], 16).ok()?;
        let bits = u32::from_str_radix(f[1], 16).ok().filter(|b| *b <= 128)?;
        let flags = u32::from_str_radix(f[8], 16).ok()?;
        Some(Route { prefix, bits, usable: flags & RTF_UP != 0 && flags & RTF_REJECT == 0 })
    };
    table.lines().filter_map(route).collect()
}

/// Whether `routes` carry `ip`, as the kernel picks: the longest prefix that
/// covers it, and of two as long, either that carries.
pub fn carries(routes: &[Route], ip: Ipv6Addr) -> bool {
    let ip = u128::from(ip);
    // A prefix of 0 bits covers each address; a shift by 128 would overflow.
    let covers = |r: &Route| r.bits == 0 || ip >> (128 - r.bits) == r.prefix >> (128 - r.bits);
    let Some(best) = routes.iter().filter(|r| covers(r)).map(|r| r.bits).max() else { return false };
    routes.iter().any(|r| covers(r) && r.bits == best && r.usable)
}

/// The IPv6 address of `address` that leaves this host: none for the
/// loopback, or an IPv4 address written as IPv6.
pub fn out_of_host(address: &SocketAddr) -> Option<Ipv6Addr> {
    match address.ip() {
        IpAddr::V6(ip) if !ip.is_loopback() && ip.to_ipv4_mapped().is_none() => Some(ip),
        _ => None,
    }
}

#[cfg(test)]
#[path = "ipv6_tests.rs"]
mod tests;
