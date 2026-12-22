use std::net::{IpAddr, Ipv4Addr};

use super::*;
use crate::wire::{A, AAAA, query};

/// A name in the wire form: labels and the zero byte.
fn wire_name(name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for label in name.split('.').filter(|l| !l.is_empty()) {
        out.push(label.len() as u8);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
    out
}

/// An answer to the question of `kind` for `name`, with the records of the
/// answer and of the authority section: (owner, type, TTL, data).
fn answer(
    name: &str,
    kind: u16,
    records: &[(&str, u16, u32, Vec<u8>)],
    authority: &[(&str, u16, u32, Vec<u8>)],
) -> Vec<u8> {
    let mut msg = query(name, kind).unwrap();
    msg[2..4].copy_from_slice(&[0x81, 0x80]);
    msg[6..8].copy_from_slice(&(records.len() as u16).to_be_bytes());
    msg[8..10].copy_from_slice(&(authority.len() as u16).to_be_bytes());
    for (owner, kind, ttl, data) in records.iter().chain(authority) {
        msg.extend_from_slice(&wire_name(owner));
        msg.extend_from_slice(&kind.to_be_bytes());
        msg.extend_from_slice(&IN.to_be_bytes());
        msg.extend_from_slice(&ttl.to_be_bytes());
        msg.extend_from_slice(&(data.len() as u16).to_be_bytes());
        msg.extend_from_slice(data);
    }
    msg
}

/// The data of an SOA record with the MINIMUM field `minimum`.
fn soa(minimum: u32) -> Vec<u8> {
    let mut data = wire_name("ns.example.com");
    data.extend_from_slice(&wire_name("admin.example.com"));
    for field in [1u32, 7200, 900, 86400, minimum] {
        data.extend_from_slice(&field.to_be_bytes());
    }
    data
}

const V4: [u8; 4] = [192, 0, 2, 1];

/// The addresses of the chain end only, for the shortest TTL of the chain.
#[test]
fn only_the_chain_gives_addresses_for_its_shortest_ttl() {
    let msg = answer(
        "www.example.com",
        A,
        &[
            ("www.example.com", CNAME, 30, wire_name("web.example.net")),
            ("web.example.net", A, 3600, V4.to_vec()),
            ("other.example", A, 3600, vec![198, 51, 100, 9]),
        ],
        &[],
    );
    let (ips, ttl) = addrs_with_ttl(&msg, "WWW.example.com.", A).unwrap();
    assert_eq!(ips, vec![IpAddr::V4(Ipv4Addr::from(V4))]);
    assert_eq!(ttl, Some(30));
    // `addrs` keeps its contract: each record of the type.
    assert_eq!(crate::wire::addrs(&msg, "www.example.com", A).unwrap().len(), 2);
}

/// A CNAME with bytes after its name, a chain of nine links and a loop
/// are no answer; a chain of eight links is one.
#[test]
fn a_bad_chain_is_no_answer() {
    let mut trailing = wire_name("web.example.net");
    trailing.push(0);
    let msg = answer("a.test", A, &[("a.test", CNAME, 60, trailing), ("web.example.net", A, 60, V4.to_vec())], &[]);
    assert!(addrs_with_ttl(&msg, "a.test", A).unwrap_err().contains("not one name"));
    let chain = |links: usize| {
        let mut records: Vec<(String, u16, u32, Vec<u8>)> =
            (0..links).map(|i| (format!("n{i}.test"), CNAME, 60, wire_name(&format!("n{}.test", i + 1)))).collect();
        records.push((format!("n{links}.test"), A, 60, V4.to_vec()));
        let records: Vec<(&str, u16, u32, Vec<u8>)> =
            records.iter().map(|(o, k, t, d)| (o.as_str(), *k, *t, d.clone())).collect();
        answer("n0.test", A, &records, &[])
    };
    assert_eq!(addrs_with_ttl(&chain(MAX_CNAMES), "n0.test", A).unwrap().0.len(), 1);
    assert!(addrs_with_ttl(&chain(MAX_CNAMES + 1), "n0.test", A).unwrap_err().contains("longer"));
    let looped = answer(
        "x.test",
        A,
        &[("x.test", CNAME, 60, wire_name("y.test")), ("y.test", CNAME, 60, wire_name("x.test"))],
        &[],
    );
    assert!(addrs_with_ttl(&looped, "x.test", A).unwrap_err().contains("loop"));
}

/// An answer with no address stays for the negative TTL of its SOA record,
/// limited by the chain; with no SOA record it has no time.
#[test]
fn no_address_stays_for_the_negative_ttl() {
    let nodata = answer("v4only.test", AAAA, &[], &[("test", SOA, 900, soa(120))]);
    assert_eq!(addrs_with_ttl(&nodata, "v4only.test", AAAA).unwrap(), (vec![], Some(120)));
    let zero = answer("v4only.test", AAAA, &[], &[("test", SOA, 0, soa(120))]);
    assert_eq!(addrs_with_ttl(&zero, "v4only.test", AAAA).unwrap().1, Some(0));
    let chained = answer(
        "alias.test",
        AAAA,
        &[("alias.test", CNAME, 20, wire_name("v4only.test"))],
        &[("test", SOA, 900, soa(120))],
    );
    assert_eq!(addrs_with_ttl(&chained, "alias.test", AAAA).unwrap().1, Some(20));
    let bare = answer("v4only.test", AAAA, &[], &[]);
    assert_eq!(addrs_with_ttl(&bare, "v4only.test", AAAA).unwrap(), (vec![], None));
}

/// An answer for the cache has one question of class IN.
#[test]
fn the_answer_has_one_question_of_class_in() {
    let good = answer("a.test", A, &[("a.test", A, 60, V4.to_vec())], &[]);
    let mut none = good.clone();
    none[4..6].copy_from_slice(&[0, 0]);
    assert!(addrs_with_ttl(&none, "a.test", A).is_err(), "no question");
    let mut chaos = good.clone();
    let class_at = HEADER + wire_name("a.test").len() + 2;
    chaos[class_at..class_at + 2].copy_from_slice(&3u16.to_be_bytes());
    assert!(addrs_with_ttl(&chaos, "a.test", A).unwrap_err().contains("class 3"));
}

/// Only the SOA record of a zone that holds the end of the chain gives a
/// negative TTL; an address record of a wrong length is an error.
#[test]
fn only_the_zone_of_the_chain_end_gives_a_negative_ttl() {
    let alias = |zone: &str| {
        answer(
            "alias.test",
            AAAA,
            &[("alias.test", CNAME, 600, wire_name("host.example.net"))],
            &[(zone, SOA, 900, soa(120))],
        )
    };
    assert_eq!(addrs_with_ttl(&alias("test"), "alias.test", AAAA).unwrap().1, None, "test holds no example.net");
    assert_eq!(addrs_with_ttl(&alias("example.net"), "alias.test", AAAA).unwrap().1, Some(120));
    assert_eq!(addrs_with_ttl(&alias("ample.net"), "alias.test", AAAA).unwrap().1, None, "a zone ends at a dot");
    let short = answer("a.test", A, &[("a.test", A, 60, vec![192, 0, 2])], &[]);
    assert!(addrs_with_ttl(&short, "a.test", A).unwrap_err().contains("3 bytes"));
}

/// The question goes before the TC bit and the status: a truncated answer
/// is an error, and NXDOMAIN of another question is no NXDOMAIN.
#[test]
fn the_question_goes_first() {
    let mut truncated = answer("a.test", A, &[("a.test", A, 60, V4.to_vec())], &[]);
    truncated[2] |= 0x02;
    assert!(addrs_with_ttl(&truncated, "a.test", A).unwrap_err().contains("truncated"));
    let mut other = answer("b.test", A, &[], &[]);
    other[3] = (other[3] & 0xf0) | 3;
    assert!(addrs_with_ttl(&other, "a.test", A).unwrap_err().contains("another question"));
    // A count of records that the bytes do not hold is an error, with no
    // allocation for the count.
    let mut lying = answer("a.test", A, &[], &[]);
    lying[8..10].copy_from_slice(&u16::MAX.to_be_bytes());
    assert!(addrs_with_ttl(&lying, "a.test", A).is_err());
}
