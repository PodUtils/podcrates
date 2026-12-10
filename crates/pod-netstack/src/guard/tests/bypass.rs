//! The ways around the guard that a review found, each with the frame that
//! went around it.

use std::cell::Cell;
use std::io;
use std::time::Duration;

use super::*;

/// An IPv4 packet with options. `field` holds the flags and the offset.
fn ipv4_options(dst: Ipv4Addr, proto: u8, field: u16, options: &[u8], l4: &[u8]) -> Vec<u8> {
    assert_eq!(options.len() % 4, 0);
    let ihl = 20 + options.len();
    let total = (ihl + l4.len()) as u16;
    let mut p = vec![0x40 | (ihl / 4) as u8, 0];
    p.extend_from_slice(&total.to_be_bytes());
    p.extend_from_slice(&[0, 7]);
    p.extend_from_slice(&field.to_be_bytes());
    p.extend_from_slice(&[64, proto, 0, 0, 10, 0, 2, 15]);
    p.extend_from_slice(&dst.octets());
    p.extend_from_slice(options);
    p.extend_from_slice(l4);
    p
}

#[test]
fn a_fragment_with_ip_options_drops() {
    // libslirp reads the ports of a reassembled datagram at the header
    // length of its last fragment. A first fragment with 40 bytes of
    // options and a last fragment with none put the UDP header of the
    // options (port 8888) in front of the ports that the guard reads (53):
    // the guest reaches the resolver of the host on each port.
    let o = Options::default();
    let mut options = ports(40000, 8888, None);
    options.resize(40, 1);
    let first = ipv4_options(v4("10.0.2.3"), packet::UDP, 0x2000, &options, &ports(40000, 53, None));
    assert_eq!(check(&eth(ETH_P_IP, &first), &o), Verdict::Drop(Reason::Malformed));
    let later = ipv4_options(v4("10.0.2.3"), packet::UDP, 6, &[1; 4], &[0; 16]);
    assert_eq!(check(&eth(ETH_P_IP, &later), &o), Verdict::Drop(Reason::Malformed));
    // A whole packet with options: libslirp takes the options out first.
    let whole = ipv4_options(v4("10.0.2.3"), packet::UDP, 0x4000, &[1; 4], &ports(40000, 53, None));
    assert_eq!(check(&eth(ETH_P_IP, &whole), &o), Verdict::Dns);
    // The fragments with no options still pass to the resolver.
    let first = ipv4_options(v4("10.0.2.3"), packet::UDP, 0x2000, &[], &ports(40000, 53, None));
    assert_eq!(check(&eth(ETH_P_IP, &first), &o), Verdict::Dns);
}

#[test]
fn dhcp_to_the_ipv6_gateway_drops() {
    // libslirp has no DHCP on IPv6 port 67: it sends it to `[::1]:67`.
    let o = Options::default();
    assert_eq!(check(&udp6(v6("fec0::2"), 67), &o), Verdict::Drop(Reason::Network));
    assert_eq!(check(&udp4(v4("10.0.2.2"), 67), &o), Verdict::Pass);
}

#[test]
fn a_packet_of_the_other_ip_version_drops() {
    let o = Options::default();
    let v4_in_v6 = eth(ETH_P_IPV6, &ipv4(v4("1.1.1.1"), packet::UDP, 0, &ports(1, 2, None)));
    assert_eq!(check(&v4_in_v6, &o), Verdict::Drop(Reason::Malformed));
    let v6_in_v4 = eth(ETH_P_IP, &udp6(v6("2606:4700::1111"), 443)[14..]);
    assert_eq!(check(&v6_in_v4, &o), Verdict::Drop(Reason::Malformed));
}

#[test]
fn an_ipv4_address_in_nat64_or_6to4_keeps_its_class() {
    let o = Options::default();
    let drop = Verdict::Drop;
    let table: &[(&str, Verdict)] = &[
        ("64:ff9b::127.0.0.1", drop(Reason::Loopback)),
        ("64:ff9b::172.28.0.12", drop(Reason::HostAddress)),
        ("64:ff9b::169.254.169.254", drop(Reason::LinkLocal)),
        ("2002:a9fe:a9fe::1", drop(Reason::LinkLocal)),
        ("2002:7f00:1::1", drop(Reason::Loopback)),
        ("64:ff9b::1.1.1.1", Verdict::Pass),
        ("2002:101:101::1", Verdict::Pass),
    ];
    for (dst, want) in table {
        assert_eq!(check(&tcp6(v6(dst), 80), &o), *want, "TCP to [{dst}]:80");
    }
}

#[test]
fn an_address_that_the_host_gets_later_drops() {
    let o = Options::default();
    let reads = Cell::new(0);
    let read = || -> io::Result<HostAddrs> {
        reads.set(reads.get() + 1);
        Ok(if reads.get() == 1 { HostAddrs::default() } else { colab_host() })
    };
    let mut watch = HostWatch::new(Duration::ZERO, read).unwrap();
    assert_eq!(watch.verdict(&udp4(v4("172.28.0.12"), 8080), &o), Verdict::Drop(Reason::HostAddress));
    assert_eq!(reads.get(), 2);
    let mut once = HostWatch::new(Duration::from_secs(3600), || Ok(HostAddrs::default())).unwrap();
    assert_eq!(once.verdict(&udp4(v4("172.28.0.12"), 8080), &o), Verdict::Pass);
    let failed = HostWatch::new(Duration::ZERO, || Err(io::Error::other("no /proc")));
    assert!(failed.is_err(), "a guard with no addresses of the host does not start");
}
