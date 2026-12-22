//! The ICMPv4 packets that a router sends back on the wire of its guest: the
//! echo reply of its own address ([`echo_reply`]), and the destination
//! unreachable error for a datagram that it does not carry
//! ([`unreachable()`]). A connected UDP socket of a Linux guest then fails
//! with `ECONNREFUSED` (code 3) or `EHOSTUNREACH` (code 13) at once.
//!
//! The functions build packets and decide nothing: the consumer chooses
//! when to answer, and limits the rate. Each packet is atomic: ID 0 with
//! DF set, and its size is that of the request (an echo reply) or at most
//! 96 bytes (an error).

use std::net::Ipv4Addr;

use crate::packet::ipv4_checksum;

/// The code of an error for a port with no service.
pub const PORT_UNREACHABLE: u8 = 3;
/// The code of an error for a packet that a policy refuses.
pub const ADMIN_PROHIBITED: u8 = 13;

const ICMP: u8 = 1;
const ECHO_REQUEST: u8 = 8;
const ECHO_REPLY: u8 = 0;
const DEST_UNREACHABLE: u8 = 3;
/// The bytes of the transport header that an error quotes after the IPv4
/// header of the packet (RFC 792).
const QUOTE_TRANSPORT: usize = 8;

/// The IPv4 header of `pkt`: its length and its total length. `None` for a
/// packet that is not IPv4, a header under 20 bytes, or a total length that
/// is not in the packet.
fn header(pkt: &[u8]) -> Option<(usize, usize)> {
    if pkt.len() < 20 || pkt[0] >> 4 != 4 {
        return None;
    }
    let ihl = usize::from(pkt[0] & 0x0f) * 4;
    let total = usize::from(u16::from_be_bytes([pkt[2], pkt[3]]));
    (ihl >= 20 && total >= ihl && total <= pkt.len()).then_some((ihl, total))
}

fn source(pkt: &[u8]) -> Ipv4Addr {
    Ipv4Addr::new(pkt[12], pkt[13], pkt[14], pkt[15])
}

fn destination(pkt: &[u8]) -> Ipv4Addr {
    Ipv4Addr::new(pkt[16], pkt[17], pkt[18], pkt[19])
}

/// The IPv4 header of a packet of ICMP from `from` to `to` with `total`
/// bytes: no options, ID 0 with DF set (the packet is atomic: it is never
/// cut into fragments), TTL 64, and its checksum.
fn ipv4_header(out: &mut Vec<u8>, from: Ipv4Addr, to: Ipv4Addr, total: usize) {
    let total = u16::try_from(total).unwrap_or(u16::MAX);
    let at = out.len();
    out.extend_from_slice(&[0x45, 0]);
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(&[0, 0, 0x40, 0, 64, ICMP, 0, 0]);
    out.extend_from_slice(&from.octets());
    out.extend_from_slice(&to.octets());
    let checksum = ipv4_checksum(&out[at..at + 20]);
    out[at + 10..at + 12].copy_from_slice(&checksum.to_be_bytes());
}

/// True for an address that never gets an ICMP error (RFC 1812, 4.3.2.7):
/// the unspecified address, a multicast address, the broadcast address and
/// the loopback net.
fn silent(ip: Ipv4Addr) -> bool {
    ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast() || ip.is_loopback()
}

/// The bytes of the IPv4 packet `pkt` that an error about it quotes: its
/// header with its options and the first 8 bytes of its transport header,
/// so that the guest finds its socket. `None` for a packet that gets no
/// error: not IPv4, a header checksum that is wrong, fewer than 8 transport
/// bytes, a fragment (the first one too), an ICMP packet, or a source or a
/// destination that is not unicast. The transport checksum is not checked:
/// a sender can leave it to an offload, and UDP can send none.
pub fn quote(pkt: &[u8]) -> Option<&[u8]> {
    let (ihl, total) = header(pkt)?;
    let fragment = u16::from_be_bytes([pkt[6], pkt[7]]) & 0x3fff;
    let (src, dst) = (source(pkt), destination(pkt));
    if fragment != 0 || total < ihl + QUOTE_TRANSPORT || pkt[9] == ICMP || silent(src) || silent(dst) {
        return None;
    }
    if ipv4_checksum(&pkt[..ihl]) != 0 {
        return None;
    }
    Some(&pkt[..ihl + QUOTE_TRANSPORT])
}

/// The destination unreachable error with `code` from `from` about the
/// packet whose [`quote`] is `quote`, to the source of that packet. `None`
/// for bytes that are not such a quote.
pub fn unreachable_of_quote(quote: &[u8], code: u8, from: Ipv4Addr) -> Option<Vec<u8>> {
    if quote.len() < 20 + QUOTE_TRANSPORT || quote.len() > 60 + QUOTE_TRANSPORT {
        return None;
    }
    let total = 20 + 8 + quote.len();
    let mut out = Vec::with_capacity(total);
    ipv4_header(&mut out, from, source(quote), total);
    out.extend_from_slice(&[DEST_UNREACHABLE, code, 0, 0, 0, 0, 0, 0]);
    out.extend_from_slice(quote);
    let checksum = ipv4_checksum(&out[20..]);
    out[22..24].copy_from_slice(&checksum.to_be_bytes());
    Some(out)
}

/// The destination unreachable error with `code` from `from` for the IPv4
/// packet `pkt` ([`quote`] and [`unreachable_of_quote`]).
pub fn unreachable(pkt: &[u8], code: u8, from: Ipv4Addr) -> Option<Vec<u8>> {
    unreachable_of_quote(quote(pkt)?, code, from)
}

/// True when `pkt` is a whole IPv4 echo request with correct checksums,
/// from a unicast source: [`echo_reply`] answers it. A caller checks this
/// before it takes a token of its budget.
pub fn is_echo_request(pkt: &[u8]) -> bool {
    let Some((ihl, total)) = header(pkt) else {
        return false;
    };
    let fragment = u16::from_be_bytes([pkt[6], pkt[7]]) & 0x3fff;
    if pkt[9] != ICMP || fragment != 0 || total < ihl + 8 || silent(source(pkt)) {
        return false;
    }
    let icmp = &pkt[ihl..total];
    icmp[0] == ECHO_REQUEST && icmp[1] == 0 && ipv4_checksum(&pkt[..ihl]) == 0 && ipv4_checksum(icmp) == 0
}

/// The echo reply to the IPv4 echo request `pkt`: from the destination of
/// the request, with its identifier, its sequence number and its data, in
/// one copy. The checksum of the message changes for the new type alone
/// (RFC 1624). `None` for each other packet ([`is_echo_request`]).
pub fn echo_reply(pkt: &[u8]) -> Option<Vec<u8>> {
    if !is_echo_request(pkt) {
        return None;
    }
    let (ihl, total) = header(pkt)?;
    let icmp = &pkt[ihl..total];
    let mut out = Vec::with_capacity(20 + icmp.len());
    ipv4_header(&mut out, destination(pkt), source(pkt), 20 + icmp.len());
    out.extend_from_slice(icmp);
    out[20] = ECHO_REPLY;
    let old = u16::from_be_bytes([icmp[2], icmp[3]]);
    let new = adjust(old, u16::from(ECHO_REQUEST) << 8, u16::from(ECHO_REPLY) << 8);
    out[22..24].copy_from_slice(&new.to_be_bytes());
    Some(out)
}

/// The checksum `check` after a 16-bit word of the data changed from `old`
/// to `new`: HC' = ~(~HC + ~m + m') (RFC 1624, equation 3).
fn adjust(check: u16, old: u16, new: u16) -> u16 {
    let mut sum = u32::from(!check) + u32::from(!old) + u32::from(new);
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

#[cfg(test)]
mod tests;
