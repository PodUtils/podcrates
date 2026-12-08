//! The reverse road of `pod-relay` against `pod_relay_core::contract::ssh`:
//! the caps of a frame and the table of closes are the numbers and the words
//! of the contract.

use pod_relay::reverse::closes::{CLOSE_ROWS, Leg};
use pod_relay::reverse::framing;
use pod_relay_core::contract::ssh;

#[test]
fn the_caps_of_the_reverse_road_are_the_contract_constants() {
    assert_eq!(framing::SESSION_ID_LEN, ssh::reverse::SESSION_ID_LEN);
    assert_eq!(framing::NODE_FRAME_MAX_WIRE, ssh::reverse::NODE_FRAME_MAX);
    assert_eq!(framing::NODE_PAYLOAD_MAX, ssh::reverse::NODE_PAYLOAD_MAX);
    assert_eq!(framing::OPERATOR_PAYLOAD_MAX, ssh::reverse::OPERATOR_PAYLOAD_MAX);
    assert_eq!(framing::CONTROL_FRAME_MAX, ssh::reverse::CONTROL_FRAME_MAX);
    assert_eq!(framing::CLOSE_REASON_MAX_CHARS, ssh::reverse::CLOSE_REASON_MAX_CHARS);
    assert_eq!(framing::CLOSE_REASON_MAX_BYTES, ssh::reverse::CLOSE_REASON_MAX_BYTES);
}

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
            (r.code, r.reason.to_string(), side)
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
