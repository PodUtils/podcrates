use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use super::*;

pub(super) const GUEST_MAC: [u8; 6] = [0x52, 0x54, 0, 0x12, 0x34, 0x56];
const ACK: u8 = 0x10;
const SYN: u8 = 0x02;

pub(super) fn eth(ethertype: u16, payload: &[u8]) -> Vec<u8> {
    let mut f = vec![0x52, 0x55, 10, 0, 2, 2];
    f.extend_from_slice(&GUEST_MAC);
    f.extend_from_slice(&ethertype.to_be_bytes());
    f.extend_from_slice(payload);
    f
}

fn ports(src: u16, dst: u16, tcp_flags: Option<u8>) -> Vec<u8> {
    let mut l4 = Vec::new();
    l4.extend_from_slice(&src.to_be_bytes());
    l4.extend_from_slice(&dst.to_be_bytes());
    match tcp_flags {
        Some(flags) => {
            l4.extend_from_slice(&[0; 8]);
            l4.extend_from_slice(&[0x50, flags, 0xff, 0xff, 0, 0, 0, 0]);
        }
        None => l4.extend_from_slice(&[0, 8, 0, 0]),
    }
    l4
}

/// An IPv4 packet; `offset` is the fragment offset in units of 8 bytes.
pub(super) fn ipv4(dst: Ipv4Addr, proto: u8, offset: u16, l4: &[u8]) -> Vec<u8> {
    let total = (20 + l4.len()) as u16;
    let mut p = vec![0x45, 0];
    p.extend_from_slice(&total.to_be_bytes());
    p.extend_from_slice(&[0, 1]);
    p.extend_from_slice(&offset.to_be_bytes());
    p.extend_from_slice(&[64, proto, 0, 0, 10, 0, 2, 15]);
    p.extend_from_slice(&dst.octets());
    p.extend_from_slice(l4);
    p
}

fn ipv6(dst: Ipv6Addr, next: u8, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![0x60, 0, 0, 0];
    p.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    p.extend_from_slice(&[next, 64]);
    p.extend_from_slice(&Ipv6Addr::new(0xfec0, 0, 0, 0, 0, 0, 0, 0x15).octets());
    p.extend_from_slice(&dst.octets());
    p.extend_from_slice(payload);
    p
}

pub(super) fn udp4(dst: Ipv4Addr, port: u16) -> Vec<u8> {
    eth(ETH_P_IP, &ipv4(dst, packet::UDP, 0, &ports(40000, port, None)))
}

fn tcp4(dst: Ipv4Addr, src: u16, port: u16, flags: u8) -> Vec<u8> {
    eth(ETH_P_IP, &ipv4(dst, packet::TCP, 0, &ports(src, port, Some(flags))))
}

fn udp6(dst: Ipv6Addr, port: u16) -> Vec<u8> {
    eth(ETH_P_IPV6, &ipv6(dst, packet::UDP, &ports(40000, port, None)))
}

fn tcp6(dst: Ipv6Addr, port: u16) -> Vec<u8> {
    eth(ETH_P_IPV6, &ipv6(dst, packet::TCP, &ports(40000, port, Some(SYN))))
}

fn v4(s: &str) -> Ipv4Addr {
    s.parse().unwrap()
}

fn v6(s: &str) -> Ipv6Addr {
    s.parse().unwrap()
}

pub(super) fn colab_host() -> HostAddrs {
    HostAddrs::new(["172.28.0.12".parse().unwrap(), "2001:db8::12".parse().unwrap()])
}

fn check(frame: &[u8], options: &Options) -> Verdict {
    verdict(frame, &colab_host(), options)
}

#[test]
fn the_table_of_the_ipv4_destinations() {
    let o = Options::default();
    let drop = |r| Verdict::Drop(r);
    let table: &[(&str, u16, Verdict)] = &[
        ("1.1.1.1", 443, Verdict::Pass),
        ("192.168.1.10", 22, Verdict::Pass),
        ("127.0.0.1", 8888, drop(Reason::Loopback)),
        ("127.1.2.3", 80, drop(Reason::Loopback)),
        ("0.0.0.0", 8888, drop(Reason::Unspecified)),
        ("10.0.2.2", 8888, drop(Reason::Network)),
        ("10.0.2.77", 8888, drop(Reason::Network)),
        ("10.0.2.3", 53, Verdict::Dns),
        ("10.0.2.3", 8888, drop(Reason::Network)),
        ("10.0.2.2", 53, drop(Reason::Network)),
        ("172.28.0.12", 8080, drop(Reason::HostAddress)),
        ("172.28.0.13", 8080, Verdict::Pass),
        ("169.254.169.254", 80, drop(Reason::LinkLocal)),
        ("255.255.255.255", 9, drop(Reason::Broadcast)),
        ("224.0.0.251", 5353, drop(Reason::Multicast)),
        ("10.0.2.2", 67, Verdict::Pass),
        ("255.255.255.255", 67, Verdict::Pass),
    ];
    for (dst, port, want) in table {
        assert_eq!(check(&udp4(v4(dst), *port), &o), *want, "UDP to {dst}:{port}");
        let tcp = if *port == 67 { drop(Reason::Network) } else { *want };
        let tcp = if *port == 67 && *dst == "255.255.255.255" { drop(Reason::Broadcast) } else { tcp };
        assert_eq!(check(&tcp4(v4(dst), 40000, *port, SYN), &o), tcp, "TCP to {dst}:{port}");
    }
}

#[test]
fn the_table_of_the_ipv6_destinations() {
    let o = Options::default();
    let drop = |r| Verdict::Drop(r);
    let table: &[(&str, u16, Verdict)] = &[
        ("2606:4700::1111", 443, Verdict::Pass),
        ("::1", 8888, drop(Reason::Loopback)),
        ("::", 8888, drop(Reason::Unspecified)),
        ("::127.0.0.1", 8888, drop(Reason::Unspecified)),
        ("::ffff:127.0.0.1", 8888, drop(Reason::Loopback)),
        ("::ffff:172.28.0.12", 8888, drop(Reason::HostAddress)),
        ("::ffff:1.1.1.1", 443, Verdict::Pass),
        ("fec0::2", 8888, drop(Reason::Network)),
        ("fec0::3", 53, Verdict::Dns),
        ("fec0::3", 8888, drop(Reason::Network)),
        ("2001:db8::12", 8888, drop(Reason::HostAddress)),
        ("fe80::1", 8888, drop(Reason::LinkLocal)),
        ("ff02::fb", 5353, drop(Reason::Multicast)),
    ];
    for (dst, port, want) in table {
        assert_eq!(check(&udp6(v6(dst), *port), &o), *want, "UDP to [{dst}]:{port}");
        assert_eq!(check(&tcp6(v6(dst), *port), &o), *want, "TCP to [{dst}]:{port}");
    }
}

#[test]
fn arp_and_the_neighbor_discovery_pass() {
    let o = Options::default();
    let arp = eth(ETH_P_ARP, &[0, 1, 8, 0, 6, 4, 0, 1, 0x52, 0x54, 0, 0x12, 0x34, 0x56, 10, 0, 2, 15]);
    assert_eq!(check(&arp, &o), Verdict::Pass);
    for (dst, kind) in [("ff02::1:ff00:2", 135u8), ("ff02::2", 133), ("fe80::2", 135), ("fec0::2", 136)] {
        let f = eth(ETH_P_IPV6, &ipv6(v6(dst), packet::ICMPV6, &[kind, 0, 0, 0, 0, 0, 0, 0]));
        assert_eq!(check(&f, &o), Verdict::Pass, "type {kind} to {dst}");
    }
    let echo = eth(ETH_P_IPV6, &ipv6(v6("fec0::2"), packet::ICMPV6, &[128, 0, 0, 0]));
    assert_eq!(check(&echo, &o), Verdict::Drop(Reason::Network));
    let echo4 = eth(ETH_P_IP, &ipv4(v4("10.0.2.2"), 1, 0, &[8, 0, 0, 0]));
    assert_eq!(check(&echo4, &o), Verdict::Drop(Reason::Network));
}

#[test]
fn the_fragments_of_ipv4_pass_only_to_the_resolver() {
    let o = Options::default();
    // A later fragment has no ports: it passes only to the resolver.
    let later = |dst| eth(ETH_P_IP, &ipv4(v4(dst), packet::UDP, 185, &[0; 16]));
    assert_eq!(check(&later("10.0.2.3"), &o), Verdict::Dns);
    assert_eq!(check(&later("127.0.0.1"), &o), Verdict::Drop(Reason::Loopback));
    assert_eq!(check(&later("1.1.1.1"), &o), Verdict::Pass);
    // A first fragment too short for its ports does not count as DNS.
    let tiny = eth(ETH_P_IP, &ipv4(v4("10.0.2.3"), packet::UDP, 0, &[0, 53]));
    assert_eq!(check(&tiny, &o), Verdict::Drop(Reason::Network));
}

#[test]
fn the_fragments_and_the_extensions_of_ipv6() {
    let o = Options::default();
    let frag = |next: u8, offset: u16, rest: &[u8]| {
        let mut h = vec![next, 0];
        h.extend_from_slice(&(offset << 3).to_be_bytes());
        h.extend_from_slice(&[0, 0, 0, 1]);
        h.extend_from_slice(rest);
        h
    };
    let first = frag(packet::UDP, 0, &ports(40000, 53, None));
    assert_eq!(check(&eth(ETH_P_IPV6, &ipv6(v6("fec0::3"), 44, &first)), &o), Verdict::Dns);
    let first = frag(packet::UDP, 0, &ports(40000, 8888, None));
    assert_eq!(check(&eth(ETH_P_IPV6, &ipv6(v6("::1"), 44, &first)), &o), Verdict::Drop(Reason::Loopback));
    let later = frag(packet::UDP, 100, &[0; 16]);
    assert_eq!(check(&eth(ETH_P_IPV6, &ipv6(v6("fec0::3"), 44, &later)), &o), Verdict::Dns);
    assert_eq!(check(&eth(ETH_P_IPV6, &ipv6(v6("fec0::2"), 44, &later)), &o), Verdict::Drop(Reason::Network));
    // Destination options, then TCP to the host: the walk finds the ports.
    let mut opts = vec![packet::TCP, 0, 1, 4, 0, 0, 0, 0];
    opts.extend_from_slice(&ports(40000, 22, Some(SYN)));
    let f = eth(ETH_P_IPV6, &ipv6(v6("2001:db8::12"), 60, &opts));
    assert_eq!(check(&f, &o), Verdict::Drop(Reason::HostAddress));
    // A routing header with segments left: the destination is not known.
    let routing = [packet::TCP, 0, 4, 1, 0, 0, 0, 0];
    let f = eth(ETH_P_IPV6, &ipv6(v6("2606:4700::1111"), 43, &routing));
    assert_eq!(check(&f, &o), Verdict::Drop(Reason::Malformed));
}

#[test]
fn a_malformed_frame_and_another_ethertype_drop() {
    let o = Options::default();
    assert_eq!(check(&[0; 10], &o), Verdict::Drop(Reason::Malformed));
    assert_eq!(check(&eth(0x8100, &[0; 40]), &o), Verdict::Drop(Reason::EtherType));
    let mut short = ipv4(v4("1.1.1.1"), packet::UDP, 0, &ports(1, 2, None));
    short[3] = 200; // the total length is larger than the frame
    assert_eq!(check(&eth(ETH_P_IP, &short), &o), Verdict::Drop(Reason::Malformed));
    assert_eq!(check(&eth(ETH_P_IPV6, &[0x60; 20]), &o), Verdict::Drop(Reason::Malformed));
    assert_eq!(check(&eth(ETH_P_IP, &[0x45; 10]), &o), Verdict::Drop(Reason::Malformed));
}

#[test]
fn the_option_opens_the_host() {
    let o = Options { open_host: true, ..Options::default() };
    for f in [udp4(v4("127.0.0.1"), 8888), udp4(v4("172.28.0.12"), 8080), tcp6(v6("::1"), 22), vec![0; 3]] {
        assert_eq!(check(&f, &o), Verdict::Pass);
        assert_eq!(verdict_ip(f.get(14..).unwrap_or_default(), &colab_host(), &o), Verdict::Pass);
    }
}

#[test]
fn the_replies_of_a_forward_pass_and_a_new_connection_from_its_port_drops() {
    let o = Options { forwards: vec![Forward { proto: Proto::Tcp, guest_port: 22 }], ..Options::default() };
    assert_eq!(check(&tcp4(v4("10.0.2.2"), 22, 51000, ACK | SYN), &o), Verdict::Pass);
    assert_eq!(check(&tcp4(v4("172.28.0.12"), 22, 51000, ACK), &o), Verdict::Pass);
    assert_eq!(check(&tcp4(v4("10.0.2.2"), 22, 8888, SYN), &o), Verdict::Drop(Reason::Network));
    assert_eq!(check(&tcp4(v4("10.0.2.2"), 23, 51000, ACK), &o), Verdict::Drop(Reason::Network));
    // A UDP datagram from port 22 is not the TCP forward.
    let mut udp = ipv4(v4("10.0.2.2"), packet::UDP, 0, &ports(22, 51000, None));
    assert_eq!(check(&eth(ETH_P_IP, &udp), &o), Verdict::Drop(Reason::Network));
    let o = Options { forwards: vec![Forward { proto: Proto::Udp, guest_port: 22 }], ..o };
    assert_eq!(check(&eth(ETH_P_IP, &udp), &o), Verdict::Pass);
    udp[20..22].copy_from_slice(&23u16.to_be_bytes());
    assert_eq!(check(&eth(ETH_P_IP, &udp), &o), Verdict::Drop(Reason::Network));
}

#[test]
fn an_allowed_address_passes_on_its_port_and_protocol_only() {
    let a: SocketAddr = "10.0.2.100:4321".parse().unwrap();
    let o = Options { allow: vec![(Proto::Tcp, a)], ..Options::default() };
    assert_eq!(check(&tcp4(v4("10.0.2.100"), 40000, 4321, SYN), &o), Verdict::Pass);
    assert_eq!(check(&tcp4(v4("10.0.2.100"), 40000, 4322, SYN), &o), Verdict::Drop(Reason::Network));
    assert_eq!(check(&udp4(v4("10.0.2.100"), 4321), &o), Verdict::Drop(Reason::Network));
}

#[test]
fn another_network_plan_and_a_tun_packet() {
    let net = Network {
        v4: Some((v4("10.66.0.0"), 24)),
        v6: None,
        gateways: vec![IpAddr::V4(v4("10.66.0.1"))],
        dns: vec![IpAddr::V4(v4("10.66.0.1"))],
    };
    let o = Options { network: net, ..Options::default() };
    let host = colab_host();
    let ip = |dst, port| ipv4(v4(dst), packet::UDP, 0, &ports(40000, port, None));
    assert_eq!(verdict_ip(&ip("10.66.0.1", 53), &host, &o), Verdict::Dns);
    assert_eq!(verdict_ip(&ip("10.66.0.1", 80), &host, &o), Verdict::Drop(Reason::Network));
    assert_eq!(verdict_ip(&ip("10.0.2.2", 80), &host, &o), Verdict::Pass);
    assert_eq!(verdict_ip(&ip("10.66.0.1", 67), &host, &o), Verdict::Pass);
}

#[test]
fn the_host_addresses_of_this_machine_drop() {
    // The addresses of the host that runs the test, as a caller reads them.
    let fib = std::fs::read_to_string(pod_hostprobe::net::FIB_TRIE).unwrap_or_default();
    let if6 = std::fs::read_to_string(pod_hostprobe::net::IF_INET6).unwrap_or_default();
    let mut addrs: Vec<IpAddr> = pod_hostprobe::net::local_v4(&fib).into_iter().map(IpAddr::V4).collect();
    addrs.extend(pod_hostprobe::net::local_v6(&if6).into_iter().map(|a| IpAddr::V6(a.ip)));
    let host = HostAddrs::new(addrs.clone());
    let o = Options::default();
    for ip in addrs {
        let f = match ip {
            IpAddr::V4(a) => udp4(a, 8888),
            IpAddr::V6(a) => udp6(a, 8888),
        };
        assert!(matches!(verdict(&f, &host, &o), Verdict::Drop(_)), "{ip} passes");
    }
}

#[test]
fn host_addrs_count_a_mapped_address_as_its_ipv4_address() {
    let h = HostAddrs::new(["::ffff:172.28.0.12".parse().unwrap(), "172.28.0.12".parse().unwrap()]);
    assert_eq!(h.addrs(), &["172.28.0.12".parse::<IpAddr>().unwrap()]);
    assert!(h.contains("::ffff:172.28.0.12".parse().unwrap()));
    assert!(!h.contains("172.28.0.1".parse().unwrap()));
    assert_eq!(Reason::HostAddress.words(), "an address of the host");
}
