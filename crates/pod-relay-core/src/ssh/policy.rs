//! Which targets the relay role dials: a name is resolved first, and each
//! address is checked, so that a name that resolves into a private network
//! is refused as its address would be. Port 25 is refused, as on the
//! default relay. A relay that its owner runs in a private network, or a
//! test on the loopback, allows private addresses by asking for it. Its
//! owner can list ranges (`--routes`): an address that is not public is
//! dialed inside one of them, each address of a name checked, and a target
//! outside each gets the refusal of before, in its words.
//!
//! The resolver, the host's proxy and the host's IPv6 route are the
//! caller's: [`Policy::checked`] takes what the resolver found.

use core::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use super::ranges::Range;
use crate::contract::ssh::flow::DENIED_PORT;

/// What the relay dials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    /// Private, loopback and other non-public addresses are dialed too.
    pub private: bool,
    /// The ranges whose addresses are dialed too, though not public; none by
    /// default.
    pub ranges: Vec<Range>,
    /// Ports that are never dialed.
    pub denied_ports: Vec<u16>,
}

impl Default for Policy {
    fn default() -> Self {
        Policy { private: false, ranges: Vec::new(), denied_ports: vec![DENIED_PORT] }
    }
}

/// A target that the policy refuses: the words of a `403` that names it, as
/// the client reads a policy refusal ("not in the ALLOW list").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The policy's, in words that are the same for each target of its
    /// kind (a port): `403`.
    Policy(String),
    /// A name that the role does not dial for what its resolver found (no
    /// address, none of the family asked for, or one that is not public):
    /// `403`, in one sentence for each such cause, so that a caller cannot
    /// map the role's network by names. `why` is for the operator's log
    /// alone.
    NotDialed { target: String, why: String },
    /// The role's own fault, which another relay host may not have: `502`.
    Unreachable(String),
}

impl Refused {
    /// The status of the answer.
    pub fn status(&self) -> u16 {
        match self {
            Refused::Policy(_) | Refused::NotDialed { .. } => 403,
            Refused::Unreachable(_) => 502,
        }
    }

    /// The words that the caller gets, after `road: `: never what the
    /// resolver found for a name.
    pub fn said(&self) -> String {
        match self {
            Refused::Policy(why) | Refused::Unreachable(why) => why.clone(),
            Refused::NotDialed { target, .. } => {
                format!("{target} not in the ALLOW list: this relay dials no address of it")
            }
        }
    }

    /// The answer's words with the road's word first: `forward:` for a
    /// refusal, `relay:` for the role's own fault, as the client reads them.
    pub fn answer(&self) -> String {
        match self {
            Refused::Unreachable(_) => format!("relay: {}", self.said()),
            _ => format!("forward: {}", self.said()),
        }
    }

    /// The operator's line, which keeps the cause that the caller loses:
    /// `refused STATUS` and the words that the caller got, then the cause.
    pub fn logged(&self) -> Option<String> {
        match self {
            Refused::NotDialed { why, .. } => Some(format!("refused {} {} ({why})", self.status(), self.answer())),
            _ => None,
        }
    }
}

/// Why a name of a target was not dialed: the resolver of the role's host
/// found no address for it.
pub const NO_NAME: &str = "no address: the name does not resolve on the relay's host";

impl Policy {
    /// The policy in words, as `/relays.json` gives it: what `program`
    /// dials, as it was started.
    pub fn note(&self, program: &str) -> String {
        let targets = match (self.private, self.ranges.is_empty()) {
            (true, _) => "each TCP target, private addresses too (--allow-private)".to_string(),
            (false, true) => "public TCP targets".to_string(),
            (false, false) => format!("public TCP targets and {} range(s) of --routes", self.ranges.len()),
        };
        let ports: Vec<String> = self.denied_ports.iter().map(u16::to_string).collect();
        match ports.is_empty() {
            true => format!("{program}: {targets}"),
            false => format!("{program}: {targets}, port {} refused", ports.join(", ")),
        }
    }

    /// The address of a host that is an IP literal: what the resolver would
    /// find, with no resolver. `None` for a name.
    pub fn literal(host: &str, port: u16) -> Option<SocketAddr> {
        host.parse::<IpAddr>().ok().map(|ip| SocketAddr::new(ip, port))
    }

    /// The addresses to dial for `host:port`, of `family` (4 or 6) when one
    /// is asked, each one that the policy allows. `found` is what the
    /// caller's resolver found ([`Policy::literal`] for an IP literal), or
    /// `None` where the name does not resolve. The caller asks
    /// [`Policy::port_allowed`] before it resolves a name.
    pub fn checked(
        &self,
        host: &str,
        port: u16,
        family: Option<u8>,
        found: Option<Vec<SocketAddr>>,
    ) -> Result<Vec<SocketAddr>, Refused> {
        let target = shown(host, port);
        self.port_allowed(host, port)?;
        // The resolver's own words name its library, not the fault: the
        // owner's line says that the name has no address here.
        let found = found.ok_or_else(|| Refused::NotDialed { target: target.clone(), why: NO_NAME.to_string() })?;
        let wanted: Vec<SocketAddr> = found
            .into_iter()
            .filter(|a| match family {
                Some(4) => a.is_ipv4(),
                Some(6) => a.is_ipv6(),
                _ => true,
            })
            .collect();
        if wanted.is_empty() {
            let why = format!("no address of the family asked for, IPv{}", family.unwrap_or(0));
            return Err(Refused::NotDialed { target, why });
        }
        if self.private {
            return Ok(wanted);
        }
        if let Some(inside) = self.unlisted(&wanted) {
            let routes = if self.ranges.is_empty() { "" } else { ", nor in a range of --routes" };
            let why = format!("it resolves to {inside}, which is not a public address{routes}");
            return Err(Refused::NotDialed { target, why });
        }
        Ok(wanted)
    }

    /// The first of `wanted` that is not public and in no range of the
    /// owner's. Every address is checked, not one of them: the dial takes
    /// each in turn, so a name that gives one private address among others
    /// could be steered to it.
    pub fn unlisted(&self, wanted: &[SocketAddr]) -> Option<IpAddr> {
        let listed = |ip: IpAddr| self.ranges.iter().any(|range| range.contains(ip));
        wanted.iter().map(SocketAddr::ip).find(|&ip| !public(ip) && !listed(ip))
    }

    /// The contract's refusal of a target by its form alone, before any name
    /// resolves: a port that is never dialed, an address that is not public
    /// and in no range of the owner's, a name of an internal suffix; each a
    /// bad target, `400`, as the default relay answers it. A name's address
    /// is the resolver's and stays [`Refused::NotDialed`]. With
    /// `--allow-private`, only the port; with ranges of the owner's, no
    /// suffix.
    pub fn bad_target(&self, host: &str, port: u16) -> Option<String> {
        if let Some(why) = self.blocked_port(port) {
            return Some(why);
        }
        if self.private {
            return None;
        }
        if let Some(at) = Policy::literal(host, port) {
            return self.unlisted(&[at]).map(|_| "private, loopback and link-local addresses are refused".to_string());
        }
        let name = host.trim_end_matches('.').to_ascii_lowercase();
        // A role of the owner's ranges (`--routes`) dials a name of its own
        // network by its addresses: no suffix is refused there.
        let internal =
            self.ranges.is_empty() && INTERNAL.iter().any(|suffix| name == suffix[1..] || name.ends_with(suffix));
        internal.then(|| format!("{host} is an internal-only name and is refused"))
    }

    /// The reason to reject a blocked port before resolving the target.
    pub fn blocked_port(&self, port: u16) -> Option<String> {
        self.denied_ports.contains(&port).then(|| format!("port {port} is blocked"))
    }

    /// `Err` for a port that is never dialed, before any name resolves: the
    /// role's, and a node's exit's.
    pub fn port_allowed(&self, host: &str, port: u16) -> Result<(), Refused> {
        match self.denied_ports.contains(&port) {
            true => {
                Err(Refused::Policy(format!("{} not in the ALLOW list: port {port} is refused", shown(host, port))))
            }
            false => Ok(()),
        }
    }
}

/// The suffixes of names that no public resolver answers, as the default
/// relay refuses them (its `DEFAULT_BLOCK_SUFFIXES`).
pub const INTERNAL: [&str; 8] =
    [".internal", ".local", ".localhost", ".lan", ".home.arpa", ".intranet", ".corp", ".private"];

/// `host:port`, an IPv6 literal in brackets.
pub fn shown(host: &str, port: u16) -> String {
    if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") }
}

/// Whether `ip` is an address of the public internet.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => public_v6(v6),
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, d] = ip.octets();
    let reserved = ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_multicast()
        || a == 0
        || a >= 240
        // CGNAT (RFC 6598), the IETF's assignments, benchmarking (RFC 2544).
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (b == 18 || b == 19))
        // Azure's host address (DHCP, DNS, its agent): public in form, the
        // cloud host's own in fact, as 169.254.169.254 is.
        || (a == 168 && b == 63 && c == 129 && d == 16);
    !reserved
}

fn public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return public_v4(v4);
    }
    let s = ip.segments();
    let reserved = ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        || (s[0] & 0xfe00) == 0xfc00 // unique local
        || (s[0] & 0xffc0) == 0xfe80 // link-local
        || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
        || (s[0] == 0x0064 && s[1] == 0xff9b) // NAT64, which reaches IPv4 behind it
        || s[0] == 0x2002 // 6to4, likewise
        || (s[0] == 0x2001 && s[1] == 0) // Teredo
        || (s[0] == 0x0100 && s[1..4] == [0, 0, 0]) // discard-only
        || s[0..6] == [0, 0, 0, 0, 0, 0]; // IPv4-compatible, deprecated
    !reserved
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
