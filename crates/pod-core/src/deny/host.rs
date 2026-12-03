//! The host of a target or of a rule, read strictly: one spelling of each
//! address, and a name in lower case. A host that two readers could read
//! two ways is refused: a check reads one host, and the far end must read
//! the same.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Why a host was refused: the words of a 400.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bad(pub String);

impl fmt::Display for Bad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Bad {}

fn bad<T>(words: impl Into<String>) -> Result<T, Bad> {
    Err(Bad(words.into()))
}

/// A host: a name in lower case with no dot at its end, or an address.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Host {
    Name(String),
    Ip(IpAddr),
}

impl Host {
    /// The host as a URL or a CONNECT line writes it: an IPv6 address in
    /// brackets.
    pub fn uri_text(&self) -> String {
        match self {
            Host::Name(name) => name.clone(),
            Host::Ip(IpAddr::V6(ip)) => format!("[{ip}]"),
            Host::Ip(ip) => ip.to_string(),
        }
    }
}

impl fmt::Display for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Host::Name(name) => f.write_str(name),
            Host::Ip(ip) => write!(f, "{ip}"),
        }
    }
}

/// A host of a target or of a rule: a name, an IPv4 address in its one
/// spelling, or an IPv6 address in brackets. A name is made lower case, and
/// one dot at its end is taken away.
pub fn parse_host(text: &str) -> Result<Host, Bad> {
    if text.is_empty() {
        return bad("the host is empty");
    }
    if let Some(inner) = text.strip_prefix('[') {
        let Some(inner) = inner.strip_suffix(']') else { return bad(format!("{text:?}: '[' is not closed")) };
        return match inner.parse::<Ipv6Addr>() {
            Ok(ip) => Ok(Host::Ip(IpAddr::V6(ip))),
            Err(_) => bad(format!("{text:?}: brackets hold an IPv6 address, with no zone")),
        };
    }
    if text.contains('@') {
        return bad("a target has no user information (@)");
    }
    if text.contains('%') {
        return bad("a host in percent-encoding is ambiguous");
    }
    if text.contains(':') {
        return bad(format!("{text:?}: an IPv6 address goes in brackets"));
    }
    if !text.is_ascii() {
        return bad(format!("{text:?}: give the name in its ASCII form (xn--)"));
    }
    let lower = text.to_ascii_lowercase();
    let name = lower.strip_suffix('.').unwrap_or(&lower);
    if name.is_empty() || name.len() > 253 {
        return bad(format!("{text:?} is not a host name"));
    }
    if let Some(c) = name.chars().find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))) {
        return bad(format!("{text:?} is not a host name ({c:?} is not allowed)"));
    }
    let labels: Vec<&str> = name.split('.').collect();
    if labels.iter().any(|l| l.is_empty() || l.len() > 63) {
        return bad(format!("{text:?} has an empty or a long label"));
    }
    // A URL reader takes a host whose last label is a number as IPv4
    // (WHATWG URL), in decimal, octal or hex: one spelling only is let in.
    let last = labels[labels.len() - 1];
    if is_number(last) {
        return match name.parse::<Ipv4Addr>() {
            Ok(ip) => Ok(Host::Ip(IpAddr::V4(ip))),
            Err(_) => bad(format!("{text:?}: an IPv4 address is four decimal parts, with no leading zero")),
        };
    }
    Ok(Host::Name(name.to_string()))
}

fn is_number(label: &str) -> bool {
    let lower = label.to_ascii_lowercase();
    match lower.strip_prefix("0x") {
        Some(hex) => hex.chars().all(|c| c.is_ascii_hexdigit()),
        None => lower.chars().all(|c| c.is_ascii_digit()),
    }
}
