//! The reverse road of `pod-relay` against `pod_relay_core::contract::ssh`:
//! the table of closes takes its codes and words from the contract; the side
//! of each row and the limits of the default deployment stay tied by test.
#![cfg(feature = "pair")]

use pod_relay::reverse::closes::{CLOSE_ROWS, Leg};
use pod_relay_core::contract::ssh;

#[test]
fn the_table_of_closes_is_the_contract_table() {
    let rows: Vec<(u16, String, &str)> = CLOSE_ROWS
        .iter()
        .map(|r| {
            let side = match r.observed_by {
                Leg::Either => "either",
                Leg::Node => "node",
                Leg::Operator => "operator",
            };
            (r.code, r.reason.to_lowercase(), side)
        })
        .collect();
    let contract: Vec<(u16, String, &str)> =
        ssh::REVERSE_CLOSES.iter().map(|c| (c.code, c.reason.to_lowercase(), c.side)).collect();
    assert_eq!(rows, contract);
}

#[test]
fn the_limits_of_the_default_deployment_are_the_contract_limits() {
    assert_eq!(pod_relay::relay::relay_idle_secs() * 1000, ssh::LIMITS.idle_timeout_ms);
    assert_eq!(pod_relay::relay::connect_timeout().as_millis(), u128::from(ssh::LIMITS.connect_timeout_ms));
}
