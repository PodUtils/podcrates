//! The services of the kind `irc` (PodUtils/podnet#803): the IRC servers
//! whose dates podnet's IRC roads read. The endpoint `plain` is the TCP
//! endpoint that `irc://HOST:PORT/CHANNEL` dials; each server states
//! whether the policy of its operator lets a road carry data over it.

use pod_services::Value;

#[test]
fn each_irc_server_has_a_plain_tcp_endpoint_a_network_and_its_rule_of_road_traffic() {
    let servers: Vec<_> = pod_services::of_kind("irc").collect();
    assert!(!servers.is_empty(), "no service of the kind irc");
    for service in servers {
        let id = service.id();
        let plain = service.endpoint("plain").unwrap_or_else(|| panic!("{id}: no endpoint plain"));
        assert_eq!(plain.scheme(), "tcp", "{id}");
        assert!(service.text("network").is_some_and(|n| !n.is_empty()), "{id}: no network");
        assert!(service.text("use").is_some(), "{id}: no use");
        assert!(matches!(service.fact("road-traffic").map(|f| f.value()), Some(Value::Bool(_))), "{id}");
        assert!(service.watches().iter().any(|w| w.kind() == "irc-welcome"), "{id}: no irc-welcome");
    }
}

#[test]
fn the_ergo_testnet_is_for_tests_and_carries_no_road() {
    let testnet = pod_services::get("ergo-testnet").expect("the service ergo-testnet");
    assert_eq!(testnet.bool("road-traffic"), Some(false));
    assert_eq!(testnet.bool("logs-traffic"), Some(true));
    assert_eq!(testnet.text("network"), Some("ErgoTestnet"));
    let tls = testnet.endpoint("tls").expect("the endpoint tls");
    assert_eq!((tls.scheme(), tls.port()), ("tls", 6697));
}
