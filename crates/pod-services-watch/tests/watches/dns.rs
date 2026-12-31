//! `dns-srv`, `dns-addresses` and `doh-answer` against a stand-in of DNS
//! over HTTPS (the JSON form), and `stun-binding` against a UDP stand-in.

use std::net::IpAddr;
use std::sync::Arc;

use pod_core::{BoxFuture, Connected, Dial, Failure, Target};
use tokio::time::Instant;

use pod_dns::Doh;
use pod_proxy::stun;
use pod_services_watch::Finding;
use pod_testkit::stand::{self, Answer, Request};

use crate::common::{NAME, endpoint, fact, file, https, net, one, one_in, text};

/// The JSON answers of the stand-in: an SRV of two targets, and A records.
fn answer(request: &Request) -> Answer {
    let target = &request.target;
    let body = if target.contains("type=SRV") {
        r#"{"Status":0,"Answer":[{"type":33,"TTL":60,"data":"1 1 7844 region1.edge.test."},
            {"type":33,"TTL":60,"data":"1 1 7844 region2.edge.test."}]}"#
    } else if target.contains("name=none.test") || target.contains("type=AAAA") {
        r#"{"Status":0,"Answer":[]}"#
    } else {
        r#"{"Status":0,"Answer":[{"type":1,"TTL":60,"data":"192.0.2.7"},{"type":1,"TTL":60,"data":"192.0.2.8"}]}"#
    };
    Answer::new(200, body).header("Content-Type", "application/dns-json")
}

/// A dial whose far end resolves names, so that a resolver is asked by its
/// name, which the test certificate holds, and not by its address.
struct ByName(Arc<dyn Dial>);

impl Dial for ByName {
    fn label(&self) -> String {
        "by name".into()
    }

    fn dial<'a>(&'a self, target: &'a Target, deadline: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        self.0.dial(target, deadline)
    }

    fn names_inside(&self) -> bool {
        true
    }
}

/// A way out that asks the resolvers by name.
fn by_name() -> pod_services_watch::Net {
    let mut net = net();
    net.dial = Arc::new(ByName(net.dial.clone()));
    net
}

/// A way out whose resolver of DNS over HTTPS is the stand-in.
fn net_with(port: u16) -> pod_services_watch::Net {
    let mut net = by_name();
    net.dns.resolvers = vec![Doh::new(IpAddr::from([127, 0, 0, 1]), NAME).port(port).json("/dns-query")];
    net
}

fn edges() -> String {
    endpoint("r1", "tls", "region1.edge.test", 7844, "role = \"h2\"")
        + &endpoint("r2", "tls", "region2.edge.test", 7844, "role = \"h2\"")
}

#[tokio::test]
async fn dns_srv_names_the_hosts_and_the_port_of_the_role() {
    pod_testkit::need_loopback!();
    let stand = https(answer);
    let w = "[[watch]]\nkind = \"dns-srv\"\nfact = \"srv\"\nrole = \"h2\"\n";
    let good = edges() + &fact("srv", "\"_edge._tcp.edge.test\"") + w;
    assert!(one_in(&mut net_with(stand.port()), &file("d1", &good)).await.holds());
    let bad = edges()
        + &endpoint("r3", "tls", "region3.edge.test", 7844, "role = \"h2\"")
        + &fact("srv", "\"_edge._tcp.edge.test\"")
        + w;
    let report = one_in(&mut net_with(stand.port()), &file("d2", &bad)).await;
    assert!(matches!(&report.outcome.findings[..], [Finding::Moved { .. }]), "{}", text(&report));
}

#[tokio::test]
async fn dns_addresses_hold_each_address_of_the_facts() {
    pod_testkit::need_loopback!();
    let stand = https(answer);
    let w = "[[watch]]\nkind = \"dns-addresses\"\nrole = \"h2\"\nfacts = [\"fixed\", \"probe\"]\n";
    let good = edges() + &fact("fixed", "[\"192.0.2.7\", \"192.0.2.8\"]") + &fact("probe", "\"192.0.2.7\"") + w;
    assert!(one_in(&mut net_with(stand.port()), &file("d3", &good)).await.holds());
    let bad = edges() + &fact("fixed", "[\"192.0.2.7\", \"192.0.2.9\"]") + &fact("probe", "\"192.0.2.7\"") + w;
    let report = one_in(&mut net_with(stand.port()), &file("d4", &bad)).await;
    assert!(
        matches!(&report.outcome.findings[..], [Finding::Moved { was, .. }] if was == "192.0.2.9"),
        "{}",
        text(&report)
    );
}

#[tokio::test]
async fn doh_answer_asks_each_resolver_of_the_service() {
    pod_testkit::need_loopback!();
    let stand = https(answer);
    let ep = endpoint("v4-1", "https", NAME, stand.port(), "role = \"v4\"\naddresses = [\"127.0.0.1\"]");
    let good = ep.clone()
        + &fact("json-path", "\"/dns-query\"")
        + "[[watch]]\nkind = \"doh-answer\"\nform = \"json\"\nname = \"example.test\"\ntype = \"A\"\n";
    assert!(one_in(&mut by_name(), &file("d5", &good)).await.holds());
    let bad = ep
        + &fact("json-path", "\"/dns-query\"")
        + "[[watch]]\nkind = \"doh-answer\"\nform = \"json\"\nname = \"none.test\"\ntype = \"A\"\n";
    let report = one_in(&mut by_name(), &file("d6", &bad)).await;
    assert!(!report.holds() && text(&report).contains("127.0.0.1"), "{}", text(&report));
}

/// The stand-in answers with the transaction of the request, or with
/// another one when `wrong`.
fn stun_stand(wrong: bool) -> stand::Stand {
    stand::udp(move |datagram| {
        let request = stun::parse(datagram).ok()?;
        let mut id = request.id;
        if wrong {
            id[0] ^= 0xff;
        }
        Some(stun::binding_success(&id, "198.51.100.4:4000".parse().unwrap()))
    })
    .expect("a UDP stand-in")
}

/// The network of a run is the address that the first STUN server that
/// answers maps; a server that answers wrong is passed, and none is a
/// failure with each why.
#[tokio::test]
async fn the_network_of_a_run_is_the_address_that_a_stun_server_maps() {
    pod_testkit::need_loopback!();
    let (bad, good) = (stun_stand(true), stun_stand(false));
    let stun = |id: &str, port: u16| {
        let text = format!("id = \"{id}\"\nkind = \"stun\"\nparty = \"a test\"\nabout = \"a stand-in\"\n\n")
            + &endpoint("udp", "stun", "127.0.0.1", port, "")
            + "[[watch]]\nkind = \"stun-binding\"\nendpoint = \"udp\"\n";
        let mut services = pod_services::Catalog::new();
        services.lay("stun.toml", &text).expect("a valid file");
        services.get(id).expect("the service").clone()
    };
    let (wrong, right) = (stun("wrong-stun", bad.port()), stun("right-stun", good.port()));
    let (address, by) = pod_services_watch::public_address([&wrong, &right], &net()).await.unwrap();
    assert_eq!((address.to_string().as_str(), by.as_str()), ("198.51.100.4", "right-stun"));
    let why = pod_services_watch::public_address([&wrong], &net()).await.unwrap_err();
    assert!(why.starts_with("wrong-stun: "), "{why}");
    let none = pod_services_watch::public_address(std::iter::empty(), &net()).await.unwrap_err();
    assert_eq!(none, "no STUN server in the services");
}

#[tokio::test]
async fn stun_binding_wants_a_success_of_the_same_transaction() {
    pod_testkit::need_loopback!();
    let w = "[[watch]]\nkind = \"stun-binding\"\nendpoint = \"udp\"\n";
    let good = stun_stand(false);
    let report = one(&file("u1", &(endpoint("udp", "stun", "127.0.0.1", good.port(), "") + w))).await;
    assert!(report.holds() && text(&report).contains("198.51.100.4:4000"), "{}", text(&report));
    let bad = stun_stand(true);
    let report = one(&file("u2", &(endpoint("udp", "stun", "127.0.0.1", bad.port(), "") + w))).await;
    assert!(text(&report).contains("did not answer"), "{}", text(&report));
}

/// The attributes of an answer: each type with its value.
type Attributes = Vec<(u16, Vec<u8>)>;

/// A stand-in that answers with the attributes that `attributes` makes for
/// the transaction of the request.
fn stun_stand_of(attributes: fn(&stun::TransactionId) -> Attributes) -> stand::Stand {
    stand::udp(move |datagram| {
        let request = stun::parse(datagram).ok()?;
        let values = attributes(&request.id);
        let refs: Vec<(u16, &[u8])> = values.iter().map(|(kind, value)| (*kind, value.as_slice())).collect();
        Some(stun::message(stun::BINDING_SUCCESS, &request.id, &refs))
    })
    .expect("a UDP stand-in")
}

#[tokio::test]
async fn stun_binding_takes_xor_mapped_address_before_a_plain_one_that_comes_first() {
    pod_testkit::need_loopback!();
    let w = "[[watch]]\nkind = \"stun-binding\"\nendpoint = \"udp\"\n";
    // A box on the path (an ALG) rewrites the plain address; the XOR form holds.
    let rewritten = stun_stand_of(|id| {
        vec![
            (stun::MAPPED_ADDRESS, stun::write_address("10.9.8.7:1".parse().unwrap(), None)),
            (stun::XOR_MAPPED_ADDRESS, stun::write_address("198.51.100.4:4000".parse().unwrap(), Some(id))),
        ]
    });
    let report = one(&file("u3", &(endpoint("udp", "stun", "127.0.0.1", rewritten.port(), "") + w))).await;
    let said = text(&report);
    assert!(report.holds() && said.contains("198.51.100.4:4000") && !said.contains("10.9.8.7"), "{said}");
    // An older server gives the XOR form at 0x8020 alone.
    let older = stun_stand_of(|id| {
        vec![(stun::XOR_MAPPED_ADDRESS_ALT, stun::write_address("198.51.100.5:4001".parse().unwrap(), Some(id)))]
    });
    let report = one(&file("u4", &(endpoint("udp", "stun", "127.0.0.1", older.port(), "") + w))).await;
    assert!(report.holds() && text(&report).contains("198.51.100.5:4001"), "{}", text(&report));
}

/// A STUN server that says nothing gave no answer (call C153).
#[tokio::test]
async fn a_silent_stun_server_is_no_answer() {
    pod_testkit::need_loopback!();
    let silent = stand::udp(|_| None).expect("a UDP stand-in");
    let w = "[[watch]]\nkind = \"stun-binding\"\nendpoint = \"udp\"\n";
    let report = one(&file("u5", &(endpoint("udp", "stun", "127.0.0.1", silent.port(), "") + w))).await;
    assert!(report.outcome.no_answer(), "{}", text(&report));
}

/// A dial that never connects.
struct Never;

impl Dial for Never {
    fn label(&self) -> String {
        "never".into()
    }

    fn dial<'a>(&'a self, _: &'a Target, _: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(std::future::pending())
    }
}

/// A resolver whose connect meets its limit gave no answer (call C153).
#[tokio::test]
async fn a_resolver_with_no_connection_is_no_answer() {
    let mut net = net();
    net.dial = Arc::new(Never);
    let ep = endpoint("v4-1", "https", NAME, 443, "role = \"v4\"\naddresses = [\"127.0.0.1\"]");
    let w = "[[watch]]\nkind = \"doh-answer\"\nform = \"json\"\nname = \"example.test\"\ntype = \"A\"\n";
    let report = one_in(&mut net, &file("d7", &(ep + &fact("json-path", "\"/dns-query\"") + w))).await;
    assert!(report.outcome.no_answer(), "{}", text(&report));
}
