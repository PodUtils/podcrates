//! The tests of the table of IPv6 routes, read in the kernel's form.

use super::*;

/// A dual-stack host's table, in the form of `/proc/net/ipv6_route`: the
/// loopback, its own prefix (of the documentation range), link-local, a
/// default route by a router's link-local address (up, gateway, default, from
/// a router's advertisement), and multicast.
const DUAL: &str = "\
00000000000000000000000000000001 80 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001       lo
20010db8000100000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001     eth0
fe800000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001     eth0
00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000400 00000001 00000000 00450003     eth0
ff000000000000000000000000000000 08 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000004 00000000 00000001     eth0
";

/// A host with link-local alone: the kernel's null route, which rejects, is
/// the one route of `::/0`.
const LINK_LOCAL: &str = "\
fe800000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001     eth0
00000000000000000000000000000001 80 00000000000000000000000000000000 00 00000000000000000000000000000000 00000000 00000002 00000000 80200001       lo
00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 ffffffff 00000001 00000000 00200200       lo
";

fn v6(text: &str) -> Ipv6Addr {
    text.parse().unwrap()
}

fn at(text: &str) -> SocketAddr {
    text.parse().unwrap()
}

#[test]
fn the_loopback_and_a_mapped_ipv4_address_do_not_leave_the_host() {
    assert_eq!(out_of_host(&at("[2001:db8::7]:22")), Some(v6("2001:db8::7")));
    assert_eq!(out_of_host(&at("[::1]:22")), None);
    assert_eq!(out_of_host(&at("[::ffff:192.0.2.1]:22")), None);
    assert_eq!(out_of_host(&at("192.0.2.1:22")), None);
}

#[test]
fn the_table_carries_what_its_longest_usable_route_covers() {
    let dual = routes(DUAL);
    assert_eq!(dual.len(), 5, "{dual:?}");
    for routed in ["2001:db8:2::5", "2606:4700::1111", "2001:db8:1::7", "fe80::9"] {
        assert!(carries(&dual, v6(routed)), "{routed}");
    }
    let alone = routes(LINK_LOCAL);
    assert!(!carries(&alone, ANY_PUBLIC), "the null route rejects");
    assert!(carries(&alone, v6("fe80::9")), "its own link");
    // An unreachable default that its owner set: up, and rejecting.
    let refused = routes(
        "00000000000000000000000000000000 00 00000000000000000000000000000000 00 \
         00000000000000000000000000000000 00000400 00000001 00000000 00000201 lo\n",
    );
    assert!(!carries(&refused, ANY_PUBLIC));
    // The null route beside a real default: the real one carries.
    let both = routes(&format!("{LINK_LOCAL}{DUAL}"));
    assert!(carries(&both, ANY_PUBLIC));
    assert!(routes("not a table\n00 zz\n").is_empty(), "a line of another form is passed over");
}
