//! The relays of the owner (PodUtils/podssh#404, ask 4): the iroh relays in
//! order, and a middleware before the Worker of the DERP relay.

use pod_services::Party;

#[test]
fn the_iroh_relays_of_the_owner_come_in_order_before_n0s() {
    let iroh = pod_services::get("ajam-iroh-relay").expect("the iroh relays of the owner");
    assert_eq!(iroh.kind(), "iroh-relay");
    assert_eq!(iroh.of_party(), Party::Own);
    let urls: Vec<String> = iroh.endpoints_of("relay").map(|e| e.url()).collect();
    assert_eq!(urls, ["https://mw-lax-1.iroh.relay.ajam.dev", "https://iroh.relay.ajam.dev"]);
    let kinds: Vec<&str> = pod_services::of_kind("iroh-relay").map(|s| s.id()).collect();
    assert_eq!(kinds, ["ajam-iroh-relay", "n0-iroh-relay"], "the owner's relays first");
}

#[test]
fn the_middleware_of_the_ts_relay_comes_before_the_worker() {
    let ts = pod_services::get("ajam-ts-relay").unwrap();
    let names: Vec<&str> = ts.endpoints().iter().map(|e| e.name()).collect();
    assert_eq!(names, ["mw-lax-1", "default", "contract"]);
    let middleware = ts.endpoint("mw-lax-1").unwrap();
    assert_eq!(middleware.role(), Some("middleware"));
    assert_eq!(middleware.authority(), "mw-lax-1.ts.relay.ajam.dev:443");
    assert_eq!(ts.endpoint("default").unwrap().host(), "tcp.ts.relay.ajam.dev", "the default stays the Worker");
}
