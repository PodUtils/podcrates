//! The budget of the edge leg through a relay follows the session budget of
//! the relay's settings (PodUtils/podnet#821), with no change of its caller.

use super::*;

const MIB: u64 = 1 << 20;

/// One table of (the field, the published cap, own, the budget), each row
/// for the edge leg (`Budget::relay`), `pod_relay::relay::byte_budget` and
/// `RelayBudget::meter_for` on the same context.
#[tokio::test]
async fn the_edge_leg_takes_the_session_budget_of_the_relay() {
    let default = pod_relay::relay::SESSION_BYTE_BUDGET;
    let rows: [(Option<u64>, Option<u64>, bool, u64); 6] = [
        (None, None, false, default),
        (Some(10 * MIB), None, false, 10 * MIB),
        (Some(MIB - 1), None, false, default),
        (Some(40 * MIB), Some(32 * MIB), false, 28 * MIB),
        (None, Some(256 * MIB), true, 256 * MIB / 20 * 19),
        (Some(100 * MIB), Some(256 * MIB), true, 100 * MIB),
    ];
    let relay = crate::testing::relay(crate::testing::dial());
    for (field, cap, own, budget) in rows {
        let row = format!("field {field:?}, cap {cap:?}, own {own}");
        let settings = pod_relay::Settings { session_budget: field, ..pod_relay::Settings::default() };
        let context = (*relay.context).clone().with_settings(settings);
        let limits = pod_relay::pool::Limits { max_session_bytes: cap, own, ..Default::default() };
        context.set_in_use(limits);
        let (_, _, bytes) = Budget::relay(&context);
        assert_eq!(bytes, budget, "the edge leg: {row}");
        assert_eq!(pod_relay::relay::byte_budget(&context, None), budget, "byte_budget: {row}");
        let (_io, meter) = pod_relay::RelayBudget::meter_for(&context, tokio::io::sink());
        assert_eq!(meter.bytes(), budget, "meter_for: {row}");
    }
}
