//! The hosts of an own relay in the order of its Worker (feature `relays`),
//! from made-up facts: a `preferred` middleware before the Worker, a `slow`
//! one after it, a `down` one and one with no state out, and a probe of the
//! caller over the fact.

use pod_services::Catalog;
use pod_services::relays::{Relay, State, Table, in_order_of};

const RELAY: &str = r#"
id = "made-up-relay"
kind = "iroh-relay"
party = "The user"
about = "A made-up relay with four middlewares"

[[endpoint]]
name = "mw-slow"
role = "relay"
scheme = "https"
host = "mw-slow.relay.example"
port = 443
source = { ruling = "a test", read = 2026-12-10 }

[[endpoint]]
name = "mw-fast"
role = "relay"
scheme = "https"
host = "mw-fast.relay.example"
port = 443
source = { ruling = "a test", read = 2026-12-10 }

[[endpoint]]
name = "mw-down"
role = "relay"
scheme = "https"
host = "mw-down.relay.example"
port = 443
source = { ruling = "a test", read = 2026-12-10 }

[[endpoint]]
name = "mw-stale"
role = "relay"
scheme = "https"
host = "mw-stale.relay.example"
port = 443
source = { ruling = "a test", read = 2026-12-10 }

[[endpoint]]
name = "worker"
role = "relay"
scheme = "https"
host = "relay.example"
port = 443
source = { ruling = "a test", read = 2026-12-10 }

[[endpoint]]
name = "contract"
role = "contract"
scheme = "https"
host = "relay.example"
port = 443
path = "/llms-full.txt"
source = { ruling = "a test", read = 2026-12-10 }

[[fact]]
name = "mw-slow-colo"
value = "LAX"
source = { ruling = "a test", read = 2026-12-10 }

[[fact]]
name = "mw-slow-state"
value = "slow"
source = { ruling = "a test", read = 2026-12-10 }

[[fact]]
name = "mw-fast-colo"
value = "FRA"
source = { ruling = "a test", read = 2026-12-10 }

[[fact]]
name = "mw-fast-state"
value = "preferred"
source = { ruling = "a test", read = 2026-12-10 }

[[fact]]
name = "mw-down-colo"
value = "SIN"
source = { ruling = "a test", read = 2026-12-10 }

[[fact]]
name = "mw-down-state"
value = "down"
source = { ruling = "a test", read = 2026-12-10 }

[[fact]]
name = "mw-stale-colo"
value = "NRT"
source = { ruling = "a test", read = 2026-12-10 }

[[watch]]
kind = "tls-name"
endpoint = "mw-fast"
"#;

fn hosts(probed: &Table) -> Vec<String> {
    let catalog = Catalog::with_overlay([("made-up-relay.toml", RELAY)]).expect("the made-up file");
    let service = catalog.get("made-up-relay").unwrap();
    in_order_of(service, Relay::Iroh, probed).iter().map(|e| e.host().to_string()).collect()
}

#[test]
fn a_preferred_middleware_comes_first_and_a_slow_one_last() {
    // mw-down is down and mw-stale has no state: both are out of the order.
    assert_eq!(hosts(&Table::default()), ["mw-fast.relay.example", "relay.example", "mw-slow.relay.example"]);
}

#[test]
fn a_probe_of_the_caller_replaces_the_state_of_the_fact() {
    let mut probed = Table::default();
    probed.records.entry("mw-fast".into()).or_default().state = State::Down;
    probed.records.entry("mw-stale".into()).or_default().state = State::Preferred;
    assert_eq!(hosts(&probed), ["mw-stale.relay.example", "relay.example", "mw-slow.relay.example"]);
}
