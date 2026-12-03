//! The denies of a way out: the fixed denies that no policy lifts, the
//! nets that carry an IPv4 address in an IPv6 address, the addresses of
//! the host, a deny file and the extra denies of a caller. An address is
//! checked as it is and in its plain form: an IPv4 address inside an IPv6
//! address (mapped `::ffff:a.b.c.d`, compatible `::a.b.c.d`, NAT64
//! `64:ff9b::/96`, 6to4 `2002::/16`) is checked as IPv4 too.
//!
//! The module has no broker and no tokio: `pod-broker`, a dialer of
//! `pod-proxy` and a router of a consumer take the same list.

mod host;
mod net;

use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;

use crate::{Class, Failure, Stage};

pub use host::{Bad, Host, parse_host};
pub use net::{NameRule, Net};

/// The fixed denies of an address: each net and the name of its rule
/// (`fixed:NAME`). The first net that holds an address names the rule, so a
/// metadata address comes before its wider range.
pub const FIXED_NETS: &[(&str, &str)] = &[
    ("169.254.169.254/32", "metadata"),
    ("169.254.170.2/32", "metadata"),
    ("168.63.129.16/32", "metadata"),
    ("100.100.100.200/32", "metadata"),
    ("fd00:ec2::254/128", "metadata"),
    ("0.0.0.0/8", "unspecified"),
    ("10.0.0.0/8", "private"),
    ("100.64.0.0/10", "cgnat"),
    ("127.0.0.0/8", "loopback"),
    ("169.254.0.0/16", "link-local"),
    ("172.16.0.0/12", "private"),
    ("192.0.0.0/24", "special"),
    ("192.168.0.0/16", "private"),
    ("224.0.0.0/4", "multicast"),
    ("240.0.0.0/4", "reserved"),
    ("::/128", "unspecified"),
    ("::1/128", "loopback"),
    ("fc00::/7", "private"),
    ("fe80::/10", "link-local"),
    ("fec0::/10", "site-local"),
    ("ff00::/8", "multicast"),
];

/// The IPv6 nets that carry an IPv4 address to an IPv4 host
/// ([`DenyList::embedded_v4`]): IPv4-mapped (RFC 4291) and the NAT64 nets
/// (RFC 6052, RFC 8215). A router that has no IPv4 path of its own denies
/// them whole, so that no IPv4 host is reached through IPv6.
pub const EMBEDDED_V4_NETS: &[(&str, &str)] =
    &[("::ffff:0:0/96", "mapped"), ("64:ff9b::/96", "nat64"), ("64:ff9b:1::/48", "nat64")];

/// The fixed denies of a name: the names of the metadata services and of
/// loopback. A `*.` rule holds each name below it.
pub const FIXED_NAMES: &[(&str, &str)] = &[
    ("metadata.google.internal", "metadata"),
    ("metadata.goog", "metadata"),
    ("metadata", "metadata"),
    ("instance-data", "metadata"),
    ("instance-data.ec2.internal", "metadata"),
    ("localhost", "loopback"),
    ("*.localhost", "loopback"),
];

/// The fixed denies of a port: SMTP.
pub const FIXED_PORTS: &[(u16, &str)] = &[(25, "smtp")];

/// A list of denies: nets and names, each with the name of its rule.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DenyList {
    nets: Vec<(Net, String)>,
    names: Vec<(NameRule, String)>,
}

impl DenyList {
    pub fn new() -> DenyList {
        DenyList::default()
    }

    /// The fixed denies.
    pub fn fixed() -> DenyList {
        let mut list = DenyList::fixed_nets(FIXED_NETS);
        for (name, why) in FIXED_NAMES {
            list.names.push((NameRule::parse(name).expect("a fixed name"), format!("fixed:{why}")));
        }
        list
    }

    /// The IPv6 nets that carry an IPv4 address, each denied whole: the
    /// rules `fixed:mapped` (`::ffff:0:0/96`) and `fixed:nat64`
    /// (`64:ff9b::/96`, `64:ff9b:1::/48`). Put it after [`DenyList::fixed`]
    /// (`list.extend(&DenyList::embedded_v4())`): an address of a fixed net
    /// inside one of these nets keeps the rule of its fixed net.
    pub fn embedded_v4() -> DenyList {
        DenyList::fixed_nets(EMBEDDED_V4_NETS)
    }

    fn fixed_nets(nets: &[(&str, &str)]) -> DenyList {
        let mut list = DenyList::new();
        for (net, why) in nets {
            list.nets.push((Net::parse(net).expect("a fixed net"), format!("fixed:{why}")));
        }
        list
    }

    /// The addresses of the host, under the rule `host:address`.
    pub fn host_addresses(addrs: &[IpAddr]) -> DenyList {
        let mut list = DenyList::new();
        for ip in addrs {
            let ip = plain(*ip);
            let prefix = if ip.is_ipv4() { 32 } else { 128 };
            list.nets.push((Net::new(ip, prefix), "host:address".into()));
        }
        list
    }

    /// One entry: a net, an address, a name or `*.NAME`, under `rule`.
    pub fn add(&mut self, entry: &str, rule: impl Into<String>) -> Result<(), String> {
        let rule = rule.into();
        let entry = entry.trim();
        if entry.contains('/') || entry.parse::<IpAddr>().is_ok() {
            self.nets.push((Net::parse(entry)?, rule));
        } else {
            self.names.push((NameRule::parse(entry)?, rule));
        }
        Ok(())
    }

    /// A deny file: one net, address or name on each line; `#` starts a
    /// comment. Each entry is the rule `PREFIX:LINE` (`file:12`).
    pub fn parse(text: &str, prefix: &str) -> Result<DenyList, Failure> {
        let mut list = DenyList::new();
        for (n, line) in text.lines().enumerate() {
            let entry = line.split('#').next().unwrap_or("").trim();
            if entry.is_empty() {
                continue;
            }
            list.add(entry, format!("{prefix}:{}", n + 1))
                .map_err(|e| Failure::new(Stage::Proxy, Class::Usage, format!("the deny list, line {}: {e}", n + 1)))?;
        }
        Ok(list)
    }

    /// Read the deny file at `path` (at most 4 MiB), with the rules
    /// `file:LINE`.
    pub fn read(path: &Path) -> Result<DenyList, Failure> {
        const MOST: u64 = 4 << 20;
        let size = std::fs::metadata(path)
            .map_err(|e| Failure::io(Stage::Host, format!("reading {}", path.display()), e))?
            .len();
        if size > MOST {
            return Err(Failure::new(Stage::Host, Class::Usage, format!("{}: larger than 4 MiB", path.display())));
        }
        let text = std::fs::read_to_string(path)
            .map_err(|e| Failure::io(Stage::Host, format!("reading {}", path.display()), e))?;
        DenyList::parse(&text, "file")
    }

    /// Each entry of `other` after the entries of this list.
    pub fn extend(&mut self, other: &DenyList) {
        self.nets.extend(other.nets.iter().cloned());
        self.names.extend(other.names.iter().cloned());
    }

    pub fn len(&self) -> usize {
        self.nets.len() + self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The rule that denies `ip`, as it is, in its plain form and as each
    /// IPv4 address that it holds. The first net that holds a form names
    /// the rule.
    pub fn check_ip(&self, ip: IpAddr) -> Option<&str> {
        let forms = forms(ip);
        self.nets
            .iter()
            .find(|(net, _)| forms.iter().flatten().any(|ip| net.contains(*ip)))
            .map(|(_, rule)| rule.as_str())
    }

    /// The rule that denies the name `name` (a name of [`parse_host`]).
    pub fn check_name(&self, name: &str) -> Option<&str> {
        self.names.iter().find(|(rule, _)| rule.holds(name)).map(|(_, rule)| rule.as_str())
    }

    /// The rule that denies `host`.
    pub fn check_host(&self, host: &Host) -> Option<&str> {
        match host {
            Host::Name(name) => self.check_name(name),
            Host::Ip(ip) => self.check_ip(*ip),
        }
    }
}

/// The rule that denies `port`: `fixed:smtp` for 25.
pub fn check_port(port: u16) -> Option<String> {
    FIXED_PORTS.iter().find(|(p, _)| *p == port).map(|(_, why)| format!("fixed:{why}"))
}

/// `ip` with an IPv4-mapped address made IPv4.
pub fn plain(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        v4 => v4,
    }
}

/// `ip` as it is (a net of IPv4-mapped addresses holds it), its plain
/// form, and the IPv4 address that an IPv6 address holds (compatible,
/// NAT64, 6to4), when it holds one.
fn forms(ip: IpAddr) -> [Option<IpAddr>; 3] {
    let as_is = Some(ip).filter(|ip| plain(*ip) != *ip);
    let ip = plain(ip);
    let IpAddr::V6(v6) = ip else { return [as_is, Some(ip), None] };
    let bits = u128::from(v6);
    let low = Ipv4Addr::from(bits as u32);
    let compatible = bits >> 32 == 0 && bits > 1;
    let nat64 = bits >> 32 == 0x0064_ff9b_0000_0000_0000_0000;
    let inner = if compatible || nat64 {
        Some(low)
    } else if bits >> 112 == 0x2002 {
        Some(Ipv4Addr::from((bits >> 80) as u32))
    } else {
        None
    };
    [as_is, Some(ip), inner.map(IpAddr::V4)]
}

#[cfg(test)]
mod tests;
