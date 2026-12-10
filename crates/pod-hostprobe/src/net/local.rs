//! The addresses of the host itself, read from the texts of
//! `/proc/net/fib_trie` (IPv4) and `/proc/net/if_inet6` (IPv6). A guard of a
//! user-mode network drops the packets of a guest to these addresses
//! (`pod_netstack::guard`). Each parser takes a text and reads no file.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// The file of the IPv4 routing tries: each local address has a leaf with
/// the line `/32 host LOCAL`.
pub const FIB_TRIE: &str = "/proc/net/fib_trie";
/// The file of the IPv6 addresses of each device.
pub const IF_INET6: &str = "/proc/net/if_inet6";

/// The local IPv4 addresses of a text of `/proc/net/fib_trie`, each one
/// time, in the order of the text. The loopback addresses are in it.
pub fn local_v4(text: &str) -> Vec<Ipv4Addr> {
    let mut out = Vec::new();
    let mut leaf = None;
    for line in text.lines() {
        let line = line.trim_start_matches([' ', '|', '+', '-']).trim();
        if let Ok(ip) = line.parse::<Ipv4Addr>() {
            leaf = Some(ip);
        } else if line.split_whitespace().collect::<Vec<_>>() == ["/32", "host", "LOCAL"]
            && let Some(ip) = leaf
            && !out.contains(&ip)
        {
            out.push(ip);
        }
    }
    out
}

/// The addresses of the host from the texts of `FIB_TRIE` and `IF_INET6`:
/// the addresses of [`local_v4`], then those of [`local_v6`].
pub fn local_addrs(fib_trie: &str, if_inet6: &str) -> Vec<IpAddr> {
    let v4 = local_v4(fib_trie).into_iter().map(IpAddr::V4);
    v4.chain(local_v6(if_inet6).into_iter().map(|a| IpAddr::V6(a.ip))).collect()
}

/// One line of `/proc/net/if_inet6`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address6 {
    pub ip: Ipv6Addr,
    pub prefix: u8,
    pub device: String,
}

/// The IPv6 addresses of a text of `/proc/net/if_inet6`: the address in
/// hex, the index of the device, the prefix, the scope and the flags in hex,
/// and the device. A line that does not parse is passed over.
pub fn local_v6(text: &str) -> Vec<Address6> {
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() < 6 || f[0].len() != 32 {
                return None;
            }
            let ip = Ipv6Addr::from(u128::from_str_radix(f[0], 16).ok()?);
            let prefix = u8::from_str_radix(f[2], 16).ok().filter(|p| *p <= 128)?;
            Some(Address6 { ip, prefix, device: f[5].to_string() })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIB: &str = "Main:
  +-- 0.0.0.0/0 3 0 5
     |-- 0.0.0.0
        /0 universe UNICAST
     +-- 127.0.0.0/8 2 0 2
        +-- 127.0.0.0/31 1 0 0
           |-- 127.0.0.0
              /8 host LOCAL
           |-- 127.0.0.1
              /32 host LOCAL
        |-- 127.255.255.255
           /32 link BROADCAST
     +-- 172.28.0.0/16 2 0 2
           |-- 172.28.0.0
              /16 link UNICAST
           |-- 172.28.0.12
              /32 host LOCAL
Local:
  +-- 0.0.0.0/0 3 0 5
           |-- 127.0.0.1
              /32 host LOCAL
           |-- 172.28.0.12
              /32 host LOCAL
";

    #[test]
    fn the_local_ipv4_addresses_of_a_fib_trie() {
        let want: Vec<Ipv4Addr> = vec!["127.0.0.1".parse().unwrap(), "172.28.0.12".parse().unwrap()];
        assert_eq!(local_v4(FIB), want);
        assert!(local_v4("").is_empty());
    }

    #[test]
    fn the_ipv6_addresses_of_if_inet6() {
        let text = "00000000000000000000000000000001 01 80 10 80       lo
fe800000000000000000000000000001 02 40 20 80     eth0
bad line
20010db8000000000000000000000012 02 ff 00 80     eth0
";
        let got = local_v6(text);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], Address6 { ip: Ipv6Addr::LOCALHOST, prefix: 128, device: "lo".into() });
        assert_eq!(got[1].ip, "fe80::1".parse::<Ipv6Addr>().unwrap());
        assert_eq!(got[1].prefix, 64);
        let all = local_addrs(FIB, text);
        assert_eq!(all.len(), 4);
        assert_eq!(all[1], "172.28.0.12".parse::<IpAddr>().unwrap());
        assert_eq!(all[2], IpAddr::V6(Ipv6Addr::LOCALHOST));
    }
}
