//! The tests of the server's answer and of the rate bound: the address of
//! each family, RFC 5769's request and Tailscale's form of it, no answer to
//! each other datagram, the bound of the size, and the buckets.

use super::super::tests::{ID, REQUEST, RESPONSE_V4, hex};
use super::super::{
    BINDING_SUCCESS, SOFTWARE, TransactionId, XOR_MAPPED_ADDRESS, binding_request, binding_success, decode,
    fingerprinted, message,
};
use super::*;

const ID7: TransactionId = [7u8; 12];

fn at(text: &str) -> SocketAddr {
    text.parse().unwrap()
}

/// Tailscale's request: SOFTWARE "tailnode", then FINGERPRINT.
fn tailscale_request(id: &TransactionId) -> Vec<u8> {
    fingerprinted(&message(BINDING_REQUEST, id, &[(SOFTWARE, b"tailnode")]))
}

/// A Binding request gets its source back in the transaction of the
/// request: IPv4, IPv4 mapped in IPv6 by its IPv4 address, and IPv6.
#[test]
fn a_binding_request_gets_its_source_in_xor_mapped_address() {
    let table = [
        ("192.0.2.1:4242", "192.0.2.1:4242"),
        ("[::ffff:192.0.2.9]:9", "192.0.2.9:9"),
        ("[2001:db8::1]:3478", "[2001:db8::1]:3478"),
    ];
    for request in [binding_request(&ID7).to_vec(), tailscale_request(&ID7)] {
        for (from, mapped) in table {
            let reply = answer(&request, at(from)).expect(from);
            let read = decode(&reply).unwrap();
            assert_eq!((read.kind, read.id), (BINDING_SUCCESS, ID7), "{from}");
            assert_eq!(read.mapped().unwrap().unwrap(), at(mapped), "{from}");
            assert_eq!(read.attributes.len(), 1, "{from}: the address alone");
        }
    }
}

/// RFC 5769's request (2.1) from the address of its response (2.2) gets the
/// response's own XOR-MAPPED-ADDRESS bytes.
#[test]
fn rfc_5769_s_request_gets_the_address_of_its_response() {
    let reply = answer(&hex(REQUEST), at("192.0.2.1:32853")).unwrap();
    let read = decode(&reply).unwrap();
    let vector = hex(RESPONSE_V4);
    let want = decode(&vector).unwrap();
    assert_eq!(read.id, ID);
    assert_eq!(read.attribute(XOR_MAPPED_ADDRESS), want.attribute(XOR_MAPPED_ADDRESS));
}

/// Each datagram that is not a well-formed Binding request gets no answer:
/// no STUN, a cut or long header, a response, another method, an
/// indication, and a FINGERPRINT that does not match.
#[test]
fn each_other_datagram_gets_no_answer() {
    let from = at("192.0.2.1:1");
    let request = binding_request(&ID7);
    let mut long = request.to_vec();
    long.extend_from_slice(&[0; 4]);
    let mut bad_print = tailscale_request(&ID7);
    let last = bad_print.len() - 1;
    bad_print[last] ^= 1;
    let mut rfc = hex(REQUEST);
    rfc[30] ^= 1;
    let others: Vec<Vec<u8>> = vec![
        Vec::new(),
        b"GET / HTTP/1.1\r\n\r\n".to_vec(),
        vec![0; 20],
        request[..19].to_vec(),
        long,
        binding_success(&ID7, from),
        message(0x0003, &ID7, &[]),
        message(0x0011, &ID7, &[]),
        bad_print,
        rfc,
    ];
    for other in &others {
        assert_eq!(answer(other, from), None, "{other:02x?}");
    }
}

/// No answer is larger than its request plus the address attribute.
#[test]
fn an_answer_is_never_larger_than_the_request_and_the_address() {
    for from in [at("192.0.2.1:1"), at("[2001:db8::1]:1")] {
        for request in [binding_request(&ID7).to_vec(), tailscale_request(&ID7), hex(REQUEST)] {
            let reply = answer(&request, from).unwrap();
            assert!(reply.len() <= request.len() + address_attribute_len(from.ip()), "{from}");
        }
        assert_eq!(answer(&binding_request(&ID7), from).unwrap().len(), HEADER + address_attribute_len(from.ip()));
    }
}

fn rates() -> Rates {
    Rates { per_source: 2, source_burst: 4, total: 100, total_burst: 100, sources: 3 }
}

/// A flood from one source is cut after its burst and gets its rate back
/// with time; another source is not cut by it.
#[test]
fn a_flood_from_one_source_is_cut_and_others_are_not() {
    let t0 = Duration::ZERO;
    let mut limit = Limit::new(rates(), t0);
    let a = at("192.0.2.1:1").ip();
    let passed = (0..100).filter(|_| limit.allow(a, t0)).count();
    assert_eq!(passed, 4, "the burst");
    assert!(limit.allow(at("192.0.2.2:1").ip(), t0), "another source");
    assert!(!limit.allow(a, t0 + Duration::from_millis(400)));
    assert!(limit.allow(a, t0 + Duration::from_millis(500)), "one token each half second");
    assert!(!limit.allow(a, t0 + Duration::from_millis(500)));
}

/// The addresses of one IPv6 /64 are one source, and an IPv4 address mapped
/// in IPv6 is its IPv4 address.
#[test]
fn an_ipv6_64_and_a_mapped_ipv4_are_one_source() {
    let t0 = Duration::ZERO;
    let mut limit = Limit::new(rates(), t0);
    let passed = (0..8u16).filter(|i| limit.allow(IpAddr::from([0x2001, 0xdb8, 0, 1, 0, 0, 0, *i]), t0)).count();
    assert_eq!(passed, 4);
    assert!(limit.allow(IpAddr::from([0x2001, 0xdb8, 0, 2, 0, 0, 0, 1]), t0), "another /64");
    for _ in 0..4 {
        assert!(limit.allow(at("192.0.2.7:1").ip(), t0));
    }
    assert!(!limit.allow(at("[::ffff:192.0.2.7]:1").ip(), t0));
}

/// The total bucket cuts many sources together.
#[test]
fn the_total_bucket_cuts_many_sources() {
    let t0 = Duration::ZERO;
    let rates = Rates { per_source: 10, source_burst: 10, total: 1, total_burst: 3, sources: 100 };
    let mut limit = Limit::new(rates, t0);
    let passed = (0..50u8).filter(|i| limit.allow(IpAddr::from([192, 0, 2, *i]), t0)).count();
    assert_eq!(passed, 3);
    assert!(limit.allow(IpAddr::from([192, 0, 2, 99]), t0 + Duration::from_secs(1)));
}

/// A full table refuses a new source until a sweep drops an idle one; a
/// sweep runs at most once each second.
#[test]
fn a_full_table_refuses_a_new_source_until_an_idle_one_is_dropped() {
    let t0 = Duration::ZERO;
    let mut limit = Limit::new(rates(), t0);
    for i in 1..=3u8 {
        assert!(limit.allow(IpAddr::from([192, 0, 2, i]), t0));
    }
    let new = IpAddr::from([192, 0, 2, 9]);
    assert!(!limit.allow(new, t0), "the table is full and no source is idle");
    assert!(!limit.allow(new, t0 + Duration::from_millis(600)), "no second sweep in the same second");
    assert!(limit.allow(new, t0 + Duration::from_secs(2)), "the idle sources are dropped");
    assert_eq!(limit.sources(), 1);
}
