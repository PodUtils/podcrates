//! The PROXY protocol's header, as a TCP balancer of the owner's (haproxy,
//! nginx's stream module) writes it before the client's first byte: version
//! 1, a line of text, and version 2, binary (haproxy's `proxy-protocol.txt`).
//! Behind such a balancer each connection comes from the balancer, so the
//! brake, the slots and the log would count each client as one address.
//! `--proxy-protocol RANGES` names the balancers: a connection from one of
//! them must begin with the header, whose source is then the client; one
//! from elsewhere that begins with a header is closed, as anyone could write
//! one and pass for any address.
//!
//! The caller reads the header byte by byte up to its end, never past it,
//! so the client's first bytes stay in the socket for the peeks of the
//! listener: [`wanted`] says how many bytes it needs, [`begins`] whether
//! peeked bytes begin a header.

use core::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::ranges::Range;

/// The signature of version 2.
pub const V2_SIGNATURE: [u8; 12] = *b"\r\n\r\n\0\r\nQUIT\n";
/// The longest line of version 1, its CRLF counted (the specification's
/// 107 bytes).
pub const V1_MAX: usize = 107;
/// The longest address block of version 2 read: the addresses of a UNIX
/// socket are 216 bytes; TLVs past them are read and dropped, up to this.
pub const V2_MAX: usize = 1024;

/// What a header said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    /// The client's address.
    Client(IpAddr),
    /// The balancer's own connection (`LOCAL`, `UNKNOWN`, or a family that
    /// is no IP): the peer stays the address.
    Own,
}

/// The balancers that the owner named.
#[derive(Debug, Clone, Default)]
pub struct Trusted(Vec<Range>);

impl Trusted {
    /// `RANGES` of `--proxy-protocol`: `ADDR/BITS` or an address, separated
    /// by commas, read as each flag of ranges is.
    pub fn parse(text: &str) -> Result<Trusted, String> {
        let ranges = super::ranges::list(text)?.into_iter().map(|(_, range)| range).collect::<Vec<_>>();
        if ranges.is_empty() {
            return Err("--proxy-protocol names no range".into());
        }
        Ok(Trusted(ranges))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether `peer` is a balancer that the owner named.
    pub fn holds(&self, peer: IpAddr) -> bool {
        let peer = peer.to_canonical();
        self.0.iter().any(|range| range.contains(peer))
    }
}

/// Whether `seen`, the first bytes that a peek gave, begin a header of
/// either version: a TLS record begins 0x16, an HTTP request with its
/// method, and an SSH client with `SSH-`, none of which can.
pub fn begins(seen: &[u8]) -> bool {
    !seen.is_empty() && (b"PROXY ".starts_with(seen) || V2_SIGNATURE.starts_with(seen))
}

/// What the bytes read so far of a header say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read {
    /// Read this many bytes more, then ask again.
    More(usize),
    /// The header ends here: what it said.
    Done(Said),
}

/// The header of `read`, the bytes read so far from the start of a
/// trusted balancer's connection: how many more to read, never past the
/// header's end, or what it said. `Err` says why the connection is closed.
pub fn wanted(read: &[u8]) -> Result<Read, String> {
    match read.first() {
        None => Ok(Read::More(1)),
        Some(b'P') => {
            if read.ends_with(b"\r\n") {
                return parse_v1(&read[..read.len() - 2]).map(Read::Done);
            }
            if read.len() >= V1_MAX {
                return Err(format!("a PROXY line longer than {V1_MAX} bytes"));
            }
            Ok(Read::More(1))
        }
        Some(b'\r') if read.len() < 16 => Ok(Read::More(16 - read.len())),
        Some(b'\r') => {
            if read[1..12] != V2_SIGNATURE[1..] {
                return Err("a header that begins as PROXY's version 2 and is not".into());
            }
            let length = usize::from(u16::from_be_bytes([read[14], read[15]]));
            if length > V2_MAX {
                return Err(format!("a PROXY header of {length} bytes of addresses, past {V2_MAX}"));
            }
            match (16 + length).checked_sub(read.len()) {
                Some(0) => parse_v2(read[12], read[13], &read[16..]).map(Read::Done),
                Some(more) => Ok(Read::More(more)),
                None => Err("bytes read past the PROXY header".into()),
            }
        }
        Some(_) => Err("a trusted balancer's connection begins with no PROXY header".into()),
    }
}

/// The words of a line of version 1, its CRLF taken off.
pub fn parse_v1(line: &[u8]) -> Result<Said, String> {
    let text = core::str::from_utf8(line).map_err(|_| "a PROXY line that is not text".to_string())?;
    let words: Vec<&str> = text.split(' ').collect();
    match words.as_slice() {
        ["PROXY", "UNKNOWN", ..] => Ok(Said::Own),
        ["PROXY", family @ ("TCP4" | "TCP6"), source, destination, sport, dport] => {
            let parsed = |word: &str| word.parse::<IpAddr>().ok().filter(|ip| ip.is_ipv4() == (*family == "TCP4"));
            let ports =
                [sport, dport].iter().all(|p| p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok());
            match (parsed(source), parsed(destination)) {
                (Some(client), Some(_)) if ports => Ok(Said::Client(client)),
                _ => Err(format!("a PROXY line of addresses that are not {family}'s: {text:?}")),
            }
        }
        _ => Err(format!("not a PROXY line: {text:?}")),
    }
}

/// A header of version 2 by its command byte, its family byte, and its
/// address block.
pub fn parse_v2(command: u8, family: u8, block: &[u8]) -> Result<Said, String> {
    if command >> 4 != 2 {
        return Err(format!("a PROXY header of version {}, not 2", command >> 4));
    }
    match command & 0x0f {
        0 => return Ok(Said::Own),
        1 => {}
        other => return Err(format!("a PROXY header of command {other}")),
    }
    match family >> 4 {
        // AF_INET: two addresses of 4 bytes, then two ports.
        1 if block.len() >= 12 => Ok(Said::Client(IpAddr::V4(Ipv4Addr::new(block[0], block[1], block[2], block[3])))),
        // AF_INET6: two of 16 bytes, then two ports.
        2 if block.len() >= 36 => {
            let mut source = [0u8; 16];
            source.copy_from_slice(&block[..16]);
            Ok(Said::Client(IpAddr::V6(Ipv6Addr::from(source))))
        }
        1 | 2 => Err("a PROXY header too short for its addresses".into()),
        // AF_UNSPEC and AF_UNIX: no address of a client on the internet.
        _ => Ok(Said::Own),
    }
}

#[cfg(test)]
#[path = "proxy_header_tests.rs"]
mod tests;
