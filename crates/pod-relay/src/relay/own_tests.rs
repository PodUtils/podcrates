//! The tests of the session budget: the field of the settings
//! (PodUtils/podnet#821) and the cap of the user's own relay
//! (PodUtils/podssh#381, ask 2).

use super::*;
use crate::pool::Limits;
use crate::relay::{SESSION_BYTE_BUDGET, byte_budget, byte_budget_under, default_relay_host};
use crate::settings::Settings;

const MIB: u64 = 1 << 20;

/// A context whose settings hold `field`, under a relay that published
/// `cap`, the user's own when `own`.
fn context(field: Option<u64>, cap: Option<u64>, own: bool) -> Context {
    let ctx = crate::testing::context().with_settings(Settings { session_budget: field, ..Settings::default() });
    ctx.set_in_use(Limits { max_session_bytes: cap, own, ..Limits::default() });
    ctx
}

/// One table: (the field, the published cap, own, the budget). The field
/// lowers the budget to 1 MiB at least, never over the constant and never
/// over the cap of the relay; a cap above the default deployment's cap
/// raises the budget only at the user's own relay; `UNLIMITED` gives no
/// budget there. `byte_budget` with no `env` and `RelayBudget::meter_for`
/// give the same budget (`pod-cloudflare` has the row of the edge leg).
#[tokio::test]
async fn the_session_budget_of_each_field_and_cap() {
    let default = SESSION_BYTE_BUDGET;
    let rows: [(Option<u64>, Option<u64>, bool, u64); 22] = [
        (None, None, false, default),
        (Some(10 * MIB), None, false, 10 * MIB),
        (Some(MIB), None, false, MIB),
        (Some(MIB - 1), None, false, default),
        (Some(0), None, false, default),
        (Some(1 << 40), None, false, default),
        (None, Some(32 * MIB), false, 28 * MIB),
        (Some(10 * MIB), Some(32 * MIB), false, 10 * MIB),
        (Some(40 * MIB), Some(32 * MIB), false, 28 * MIB),
        (Some(MIB), Some(MIB), false, 768 << 10),
        (None, Some(256 * MIB), false, default),
        (None, None, true, default),
        (None, Some(32 * MIB), true, 28 * MIB),
        (None, Some(64 * MIB), true, default),
        (None, Some(65 * MIB), true, 61 * MIB),
        (None, Some(256 * MIB), true, 252 * MIB),
        (None, Some(4096 * MIB), true, 4092 * MIB),
        (Some(100 * MIB), Some(256 * MIB), true, 100 * MIB),
        (None, Some(UNLIMITED), true, UNLIMITED),
        (None, Some(UNLIMITED), false, default),
        (Some(100 * MIB), Some(UNLIMITED), true, 100 * MIB),
        (Some(MIB - 1), Some(UNLIMITED), true, UNLIMITED),
    ];
    for (field, cap, own, budget) in rows {
        let row = format!("field {field:?}, cap {cap:?}, own {own}");
        let ctx = context(field, cap, own);
        assert_eq!(byte_budget(&ctx, None), budget, "byte_budget: {row}");
        let (_io, meter) = crate::RelayBudget::meter_for(&ctx, tokio::io::sink());
        assert_eq!(meter.bytes(), budget, "meter_for: {row}");
        let limits = Limits { max_session_bytes: cap, own, ..Limits::default() };
        let text = field.map(|n| n.to_string());
        assert_eq!(byte_budget_under(text.as_deref(), &limits), budget, "byte_budget_under: {row}");
    }
}

/// A value of `env` that the parse takes comes before the field; a value
/// that it does not take leaves the field.
#[test]
fn the_variable_comes_before_the_field() {
    let ctx = context(Some(5 * MIB), None, false);
    assert_eq!(byte_budget(&ctx, Some("10485760")), 10 * MIB);
    assert_eq!(byte_budget(&ctx, Some(" 2097152 ")), 2 * MIB);
    for ignored in ["", "abc", "-5", "1000", "3e6"] {
        assert_eq!(byte_budget(&ctx, Some(ignored)), 5 * MIB, "{ignored:?}");
    }
    assert_eq!(Settings::session_budget_from(" 1048576 "), Some(MIB));
    for refused in ["1048575", "0", "", "1 MiB", "-1048576", "18446744073709551616"] {
        assert_eq!(Settings::session_budget_from(refused), None, "{refused:?}");
    }
}

/// The budget takes a unit, as podnet's flag does (PodUtils/podnet#907),
/// and a refusal is one line that names the flag of the consumer.
#[test]
fn the_session_budget_takes_units_and_names_the_flag_of_a_refusal() {
    for (text, want) in
        [("1MiB", MIB), ("64m", 64 * MIB), (" 2g ", 2048 * MIB), ("1024KiB", MIB), ("4194304b", 4 * MIB)]
    {
        assert_eq!(Settings::session_budget_check("--relay-budget", text), Ok(want), "{text:?}");
        assert_eq!(Settings::session_budget_from(text), Some(want), "{text:?}");
    }
    let low = Settings::session_budget_check("--relay-budget", "512k").unwrap_err();
    assert!(low.starts_with("--relay-budget takes a size in bytes"), "{low}");
    assert!(low.ends_with("not \"512k\": a session needs at least 1 MiB"), "{low}");
    let bad = Settings::session_budget_check("PODNET_RELAY_SESSION_BUDGET", "ten MiB").unwrap_err();
    assert!(bad.starts_with("PODNET_RELAY_SESSION_BUDGET takes"), "{bad}");
    assert!(bad.ends_with("not \"ten MiB\""), "{bad}");
    let high = Settings::session_budget_check("--relay-budget", "99999999t").unwrap_err();
    assert!(high.contains("is too large"), "{high}");
    assert!(!bad.contains('\n') && !low.contains('\n'));
}

/// Each budget stays under its cap, and a larger cap never gets a smaller
/// budget, at the user's own relay as at another.
#[test]
fn each_budget_is_under_its_cap_and_grows_with_it() {
    for own in [false, true] {
        let mut last = 0;
        for mib in [1, 4, 16, 63, 64, 65, 128, 1024, 4096] {
            let limits = Limits { max_session_bytes: Some(mib * MIB), own, ..Limits::default() };
            let budget = byte_budget_under(None, &limits);
            assert!(budget < mib * MIB, "{mib} MiB, own {own}: {budget}");
            assert!(budget >= last, "{mib} MiB, own {own}: {budget} under {last}");
            last = budget;
        }
    }
}

/// The user's own relay is a host of a list that the user named, not of
/// the default deployment; nothing published is nothing taken.
#[test]
fn the_own_relay_is_named_and_not_the_default_deployment() {
    let cap = Some(256 * MIB);
    assert_eq!(own_cap(true, "relay.example.org", cap), cap);
    assert_eq!(own_cap(true, "203.0.113.7", cap), cap);
    assert_eq!(own_cap(false, "relay.example.org", cap), None, "the default list");
    assert_eq!(own_cap(true, default_relay_host(), cap), None, "the default host, named");
    assert_eq!(own_cap(true, &default_relay_host().to_ascii_uppercase(), cap), None);
    for host in crate::pool::seed() {
        assert_eq!(own_cap(true, host, cap), None, "{host}, of the default pool");
    }
    assert_eq!(own_cap(true, "tcp-any-region.ssh.relay.ajam.dev", cap), None, "a host of the pool's domain");
    assert_eq!(own_cap(true, "relay.example.org", None), None, "no cap published");
}

/// `adopt` takes the cap of the kept offer of the user's own relay, with
/// `own`; at another relay the run keeps the limits of the open.
#[test]
fn adopt_takes_the_cap_of_the_own_relay_alone() {
    let dir = std::env::temp_dir().join(format!("pod-relay-own-{}", std::process::id()));
    let ctx = Context::new(crate::testing::way(), crate::cache::Cache::in_dirs(vec![dir.clone()]));
    let own = Relay { host: "relay.example.org".into(), port: 443 };
    let body = br#"{"forward":{"layer":true},"limits":{"max_session_bytes":268435456}}"#;
    crate::forward_layer::kept::keep_now(&ctx.cache, &own, &crate::forward_layer::offer::of(body, &own));
    let opened = Limits { max_session_bytes: Some(64 * MIB), ..Limits::default() };
    ctx.set_in_use(opened);
    assert_eq!(adopt(&ctx, false, &own), None, "a list that the user did not name");
    assert_eq!(ctx.in_use(), opened);
    assert_eq!(byte_budget(&ctx, None), SESSION_BYTE_BUDGET);
    assert_eq!(adopt(&ctx, true, &own), Some(256 * MIB));
    assert_eq!(ctx.in_use(), Limits { max_session_bytes: Some(256 * MIB), own: true, ..opened });
    assert_eq!(byte_budget(&ctx, None), 252 * MIB);
    let unknown = Relay { host: "other.example.org".into(), port: 443 };
    assert_eq!(adopt(&ctx, true, &unknown), None, "no offer kept");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!ctx.in_use().own, "a relay with no offer is not taken as the own one");
    assert_eq!(byte_budget(&ctx, None), SESSION_BYTE_BUDGET);
}
