//! The fields of an IP packet that the guard reads: the destination, the
//! protocol of the payload and its ports. The parser checks each length
//! that it reads and gives None for a packet that it cannot read.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub(crate) const TCP: u8 = 6;
pub(crate) const UDP: u8 = 17;
pub(crate) const ICMPV6: u8 = 58;

const HOP_BY_HOP: u8 = 0;
const ROUTING: u8 = 43;
const FRAGMENT: u8 = 44;
const AUTH: u8 = 51;
const NO_NEXT: u8 = 59;
const DEST_OPTIONS: u8 = 60;
/// The most IPv6 extension headers that the parser walks.
const MOST_EXTENSIONS: usize = 8;
const MORE_FRAGMENTS: u16 = 0x2000;
const TCP_SYN: u8 = 0x02;
const TCP_ACK: u8 = 0x10;

/// The start of the payload of a packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum L4 {
    /// TCP or UDP with its ports. `syn_only`: a TCP segment that opens a
    /// connection (SYN with no ACK).
    Ports { src: u16, dst: u16, syn_only: bool },
    /// ICMPv6 with its type.
    Icmp6(u8),
    /// A fragment after the first: it has no header of the payload.
    Later,
    /// Another protocol, or a first fragment too short for its ports.
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Packet {
    pub dst: IpAddr,
    pub proto: u8,
    pub l4: L4,
}

impl Packet {
    /// A message of the neighbor discovery of IPv6 (router and neighbor
    /// solicitation and advertisement, redirect: types 133 to 137). The
    /// network answers it; it opens no flow.
    pub(crate) fn is_neighbor_discovery(&self) -> bool {
        matches!(self.l4, L4::Icmp6(133..=137))
    }
}

/// The packet of `ip`, an IPv4 or an IPv6 packet.
pub(crate) fn parse(ip: &[u8]) -> Option<Packet> {
    match ip.first()? >> 4 {
        4 => parse_v4(ip),
        6 => parse_v6(ip),
        _ => None,
    }
}

fn parse_v4(ip: &[u8]) -> Option<Packet> {
    let ihl = usize::from(ip.first()? & 0x0f) * 4;
    let total = usize::from(u16::from_be_bytes([*ip.get(2)?, *ip.get(3)?]));
    if ihl < 20 || total < ihl || total > ip.len() {
        return None;
    }
    let field = u16::from_be_bytes([ip[6], ip[7]]);
    let offset = field & 0x1fff;
    // libslirp reads the transport header of a reassembled datagram at the
    // header length of its last fragment, not of its first: a fragment with
    // options could put other ports in front of the ports that the guard
    // reads.
    if field & (MORE_FRAGMENTS | 0x1fff) != 0 && ihl != 20 {
        return None;
    }
    let proto = ip[9];
    let dst = IpAddr::V4(Ipv4Addr::new(ip[16], ip[17], ip[18], ip[19]));
    let l4 = if offset != 0 { L4::Later } else { l4(proto, &ip[ihl..total]) };
    Some(Packet { dst, proto, l4 })
}

fn parse_v6(ip: &[u8]) -> Option<Packet> {
    if ip.len() < 40 {
        return None;
    }
    let len = usize::from(u16::from_be_bytes([ip[4], ip[5]]));
    // A jumbogram (length 0) does not cross a link of a guest.
    if len == 0 || 40 + len > ip.len() {
        return None;
    }
    let dst = IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(&ip[24..40]).ok()?));
    let mut next = ip[6];
    let mut rest = &ip[40..40 + len];
    for _ in 0..MOST_EXTENSIONS {
        let size = match next {
            HOP_BY_HOP | DEST_OPTIONS => (usize::from(*rest.get(1)?) + 1) * 8,
            // A routing header with segments left sends the packet to an
            // address that the header holds, not to `dst`.
            ROUTING if *rest.get(3)? != 0 => return None,
            ROUTING => (usize::from(*rest.get(1)?) + 1) * 8,
            AUTH => (usize::from(*rest.get(1)?) + 2) * 4,
            FRAGMENT => {
                let field = u16::from_be_bytes([*rest.get(2)?, *rest.get(3)?]);
                if field >> 3 != 0 {
                    return Some(Packet { dst, proto: *rest.first()?, l4: L4::Later });
                }
                8
            }
            NO_NEXT => return Some(Packet { dst, proto: next, l4: L4::Other }),
            proto => return Some(Packet { dst, proto, l4: l4(proto, rest) }),
        };
        if size > rest.len() {
            return None;
        }
        next = rest[0];
        rest = &rest[size..];
    }
    None
}

/// The start of the payload of a first fragment or of a whole packet.
fn l4(proto: u8, payload: &[u8]) -> L4 {
    match proto {
        TCP | UDP if payload.len() >= 4 => {
            let src = u16::from_be_bytes([payload[0], payload[1]]);
            let dst = u16::from_be_bytes([payload[2], payload[3]]);
            // With no flags in the fragment, count the segment as one that
            // opens a connection: a reply then needs the whole header.
            let syn_only = proto == TCP && payload.get(13).is_none_or(|f| f & (TCP_SYN | TCP_ACK) == TCP_SYN);
            L4::Ports { src, dst, syn_only }
        }
        ICMPV6 if !payload.is_empty() => L4::Icmp6(payload[0]),
        _ => L4::Other,
    }
}
