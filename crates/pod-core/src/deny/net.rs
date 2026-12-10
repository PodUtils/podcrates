//! A net of addresses and a rule of names: the two kinds of entry of a
//! [`super::DenyList`].

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::host::{Host, parse_host};

/// A net of addresses: an address and the length of its prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Net {
    addr: IpAddr,
    prefix: u8,
}

impl Net {
    /// `ADDR/PREFIX`, or one address. The bits after the prefix are cleared.
    pub fn parse(text: &str) -> Result<Net, String> {
        let (addr, prefix) = match text.split_once('/') {
            Some((addr, prefix)) => (addr, Some(prefix)),
            None => (text, None),
        };
        let addr: IpAddr = addr.parse().map_err(|_| format!("{text:?} is not an address or a net"))?;
        let most = if addr.is_ipv4() { 32 } else { 128 };
        let prefix = match prefix {
            // Digits alone: the parser of `u8` takes a sign too.
            Some(p) => Some(p)
                .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|p| p.parse::<u8>().ok())
                .filter(|p| *p <= most)
                .ok_or_else(|| format!("{text:?}: a bad prefix"))?,
            None => most,
        };
        Ok(Net::new(addr, prefix))
    }

    /// The net of `addr` and `prefix` (at most 32 or 128), with the bits
    /// after the prefix cleared.
    pub(super) fn new(addr: IpAddr, prefix: u8) -> Net {
        let addr = match addr {
            IpAddr::V4(ip) => IpAddr::V4(Ipv4Addr::from(u32::from(ip) & mask32(prefix))),
            IpAddr::V6(ip) => IpAddr::V6(Ipv6Addr::from(u128::from(ip) & mask128(prefix))),
        };
        Net { addr, prefix }
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.addr, ip) {
            (IpAddr::V4(net), IpAddr::V4(ip)) => u32::from(ip) & mask32(self.prefix) == u32::from(net),
            (IpAddr::V6(net), IpAddr::V6(ip)) => u128::from(ip) & mask128(self.prefix) == u128::from(net),
            _ => false,
        }
    }
}

fn mask32(prefix: u8) -> u32 {
    if prefix == 0 { 0 } else { u32::MAX << (32 - u32::from(prefix)) }
}

fn mask128(prefix: u8) -> u128 {
    if prefix == 0 { 0 } else { u128::MAX << (128 - u32::from(prefix)) }
}

/// A name rule: one name, or each name below a suffix (`*.example.com`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameRule {
    Exact(String),
    /// The suffix with its leading dot: `.example.com`.
    Below(String),
}

impl NameRule {
    /// `NAME` or `*.NAME`, in the form of a target's host.
    pub fn parse(text: &str) -> Result<NameRule, String> {
        let (below, name) = match text.strip_prefix("*.") {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        match parse_host(name) {
            Ok(Host::Name(name)) if below => Ok(NameRule::Below(format!(".{name}"))),
            Ok(Host::Name(name)) => Ok(NameRule::Exact(name)),
            Ok(Host::Ip(_)) => Err(format!("{text:?}: an address is not a name rule")),
            Err(e) => Err(format!("{text:?}: {e}")),
        }
    }

    /// Whether the rule holds `name` (a name of [`parse_host`]), on whole
    /// labels.
    pub fn holds(&self, name: &str) -> bool {
        match self {
            NameRule::Exact(rule) => name == rule,
            NameRule::Below(suffix) => name.len() > suffix.len() && name.ends_with(suffix.as_str()),
        }
    }
}
