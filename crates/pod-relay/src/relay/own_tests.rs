//! The tests of the session budget: the field of the settings
//! (PodUtils/podnet#821) and the cap of a trusted relay (user's own or default
//! deployment; PodUtils/podssh#381, ask 2).

use super::*;
use crate::pool::Limits;
use crate::relay::{SESSION_BYTE_BUDGET, byte_budget, byte_budget_under, default_relay_host};
use crate::settings::Settings;

const MIB: u64 = 1 << 20;

/// A context whose settings hold `field`, under a relay that published
/// `cap`, trusted when `own`.
fn context(field: Option<u64>, cap: Option<u64>, own: bool) -> Context {
    let ctx = crate::testing::context().with_settings(Settings { session_budget: field, ..Settings::default() });
    ctx.set_in_use(Limits { max_session_bytes: cap, own, ..Limits::default() });
    ctx
}

/// One table: (the field, the published cap, own, the budget). The field
/// lowers the budget to 1 MiB at least, never over the constant and never
/// over the cap of the relay; a cap above the default deployment's cap
/// raises the budget only when `own` is set (`cap.saturating_sub(margin).min(cap / 20 * 19)`);
/// `UNLIMITED` and `JS_MAX_SAFE_INTEGER` give no budget there.
#[tokio::test]
async fn the_session_budget_of_each_field_and_cap() {
    let default = SESSION_BYTE_BUDGET;
    let rows: [(Option<u64>, Option<u64>, bool, u64); 26] = [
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
        (None, Some(256 * MIB), true, 256 * MIB / 20 * 19),
        (None, Some(1024 * MIB), true, 1024 * MIB / 20 * 19),
        (None, Some(4096 * MIB), true, 4096 * MIB / 20 * 19),
        (Some(100 * MIB), Some(256 * MIB), true, 100 * MIB),
        (None, Some(JS_MAX_SAFE_INTEGER - 1), true, (JS_MAX_SAFE_INTEGER - 1) / 20 * 19),
        (None, Some(JS_MAX_SAFE_INTEGER), true, UNLIMITED),
        (None, Some(JS_MAX_SAFE_INTEGER), false, default),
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
/// budget, at a trusted relay as at another.
#[test]
fn each_budget_is_under_its_cap_and_grows_with_it() {
    for own in [false, true] {
        let mut last = 0;
        for mib in [1, 4, 16, 63, 64, 65, 80, 128, 1024, 4096] {
            let limits = Limits { max_session_bytes: Some(mib * MIB), own, ..Limits::default() };
            let budget = byte_budget_under(None, &limits);
            assert!(budget < mib * MIB, "{mib} MiB, own {own}: {budget}");
            assert!(budget >= last, "{mib} MiB, own {own}: {budget} under {last}");
            last = budget;
        }
    }
}

/// A trusted relay is either explicitly named by the user OR part of the
/// default deployment (`ajam-relay`); non-explicit third-party hosts are never
/// trusted. Caps `>= JS_MAX_SAFE_INTEGER` normalize to `UNLIMITED`.
#[test]
fn the_own_relay_is_named_or_the_default_deployment() {
    let cap = Some(256 * MIB);
    assert_eq!(own_cap(true, "relay.example.org", cap), cap);
    assert_eq!(own_cap(true, "203.0.113.7", cap), cap);
    assert_eq!(own_cap(false, "relay.example.org", cap), None, "non-explicit third-party host");
    assert_eq!(own_cap(false, default_relay_host(), cap), cap, "default host, default list");
    assert_eq!(own_cap(true, default_relay_host(), cap), cap, "default host, named");
    assert_eq!(own_cap(true, &default_relay_host().to_ascii_uppercase(), cap), cap);
    for host in crate::pool::seed() {
        assert_eq!(own_cap(false, host, cap), cap, "{host}, of the default pool");
    }
    assert_eq!(own_cap(false, "mw-lax-1.ssh.relay.ajam.dev", cap), cap, "middleware of default deployment");
    assert_eq!(own_cap(true, "tcp-any-region.ssh.relay.ajam.dev", cap), cap, "a host of the pool's domain");
    assert_eq!(own_cap(true, "relay.example.org", None), None, "no cap published");
    assert_eq!(own_cap(false, default_relay_host(), Some(JS_MAX_SAFE_INTEGER)), Some(UNLIMITED));
    assert_eq!(own_cap(true, "relay.example.org", Some(JS_MAX_SAFE_INTEGER)), Some(UNLIMITED));
    assert_eq!(own_cap(false, "relay.example.org", Some(JS_MAX_SAFE_INTEGER)), None);
}

/// `adopt` takes the cap of the kept offer of an explicit or default-deployment
/// relay, falling back to `ctx.in_use().max_session_bytes` for non-primary
/// default-deployment hosts (`mw-*`) with no standalone offer/pool file.
#[test]
fn adopt_takes_the_cap_of_explicit_and_default_deployment_relays() {
    let dir = std::env::temp_dir().join(format!("pod-relay-own-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let ctx = Context::new(crate::testing::way(), crate::cache::Cache::in_dirs(vec![dir.clone()]));
    let own = Relay { host: "relay.example.org".into(), port: 443 };
    let body = br#"{"forward":{"layer":true},"limits":{"max_session_bytes":268435456}}"#;
    crate::forward_layer::kept::keep_now(&ctx.cache, &own, &crate::forward_layer::offer::of(body, &own));
    let opened = Limits { max_session_bytes: Some(64 * MIB), ..Limits::default() };
    ctx.set_in_use(opened);
    assert_eq!(adopt(&ctx, false, &own), None, "non-explicit third-party relay");
    assert_eq!(ctx.in_use(), opened);
    assert_eq!(byte_budget(&ctx, None), SESSION_BYTE_BUDGET);

    assert_eq!(adopt(&ctx, true, &own), Some(256 * MIB));
    assert_eq!(ctx.in_use(), Limits { max_session_bytes: Some(256 * MIB), own: true, ..opened });
    assert_eq!(byte_budget(&ctx, None), 256 * MIB / 20 * 19);

    let unknown = Relay { host: "other.example.org".into(), port: 443 };
    assert_eq!(adopt(&ctx, true, &unknown), None, "no offer kept");
    assert!(!ctx.in_use().own, "a relay with no offer is not taken as the own one");
    assert_eq!(byte_budget(&ctx, None), SESSION_BYTE_BUDGET);

    // Non-primary default-deployment host (`mw-*`) with no standalone cached
    // offer or pool file falls back to `ctx.in_use().max_session_bytes`.
    let mw = Relay { host: "mw-lax-1.ssh.relay.ajam.dev".into(), port: 443 };
    ctx.set_in_use(Limits { max_session_bytes: Some(1024 * MIB), idle_timeout_ms: Some(180_000), ..Limits::default() });
    assert_eq!(adopt(&ctx, false, &mw), Some(1024 * MIB));
    assert!(ctx.in_use().own);
    assert_eq!(ctx.in_use().idle_timeout_ms, Some(180_000));
    assert_eq!(byte_budget(&ctx, None), 1024 * MIB / 20 * 19);

    // Default-deployment host advertising JS_MAX_SAFE_INTEGER gets UNLIMITED.
    let default_relay = Relay { host: default_relay_host().into(), port: 443 };
    let js_max_body = format!(r#"{{"limits":{{"max_session_bytes":{JS_MAX_SAFE_INTEGER}}}}}"#);
    crate::forward_layer::kept::keep_now(
        &ctx.cache,
        &default_relay,
        &crate::forward_layer::offer::of(js_max_body.as_bytes(), &default_relay),
    );
    assert_eq!(adopt(&ctx, false, &default_relay), Some(UNLIMITED));
    assert_eq!(byte_budget(&ctx, None), UNLIMITED);

    // Rollback eviction clears kept offer and resets in-use cap to default 60 MiB.
    evict_and_refresh_cap(ctx.clone(), default_relay.clone(), pod_ws::Trust::Default, true);
    assert!(crate::forward_layer::kept::kept_now(&ctx.cache, &default_relay).is_none());
    assert!(!ctx.in_use().own);
    assert_eq!(byte_budget(&ctx, None), SESSION_BYTE_BUDGET);

    let _ = std::fs::remove_dir_all(&dir);
}

/// The move of the reverse road by the cap that the caller knows: with no
/// knowledge, 48 MiB; at a relay with no cap, no move for bytes; under each
/// other cap, the move of the forward road at a trusted relay. From a cap of
/// 4 MiB, the move and the window of the pair's road stay under the cap.
#[test]
fn the_move_of_the_reverse_road_goes_by_the_known_cap() {
    use pod_session::resume::MOVE_BYTES;
    assert_eq!(MOVE_BYTES, 48 * MIB);
    let rows: [(Option<u64>, u64); 9] = [
        (None, MOVE_BYTES),
        (Some(0), MOVE_BYTES),
        (Some(MIB), 768 << 10),
        (Some(8 * MIB), 6 * MIB),
        (Some(64 * MIB), MOVE_BYTES),
        (Some(256 * MIB), 192 * MIB),
        (Some(4096 * MIB), 3072 * MIB),
        (Some(JS_MAX_SAFE_INTEGER), 0),
        (Some(UNLIMITED), 0),
    ];
    for (cap, moves) in rows {
        assert_eq!(reverse_move_bytes(cap), moves, "cap {cap:?}");
    }
    for cap in [4 * MIB, 8 * MIB, 64 * MIB, 256 * MIB, UNLIMITED] {
        let move_bytes = reverse_move_bytes(Some(cap));
        let settings = pod_session::Settings { move_bytes, ..pod_session::Settings::default().on_the_pair() };
        assert!(settings.under_cap(cap).is_ok(), "cap {cap}: {:?}", settings.under_cap(cap).err());
    }
}

/// The cap of the reverse road comes from its own member of the document,
/// from the kept offer or the cached pool. A document without the member
/// gives no knowledge, whatever its cap of a forward session, and the move
/// stays at 48 MiB.
#[test]
fn the_cap_of_the_reverse_road_is_its_own_member() {
    use crate::forward_layer::{kept, offer};
    use pod_session::resume::MOVE_BYTES;
    let dir = std::env::temp_dir().join(format!("pod-relay-reverse-cap-{}", std::process::id()));
    let ctx = Context::new(crate::testing::way(), crate::cache::Cache::in_dirs(vec![dir.clone()]));
    let relay = |host: &str| Relay { host: host.into(), port: 443 };
    let keep = |host: &str, limits: &str| {
        let body = format!(r#"{{"forward":{{"layer":true}},"limits":{{{limits}}}}}"#);
        kept::keep_now(&ctx.cache, &relay(host), &offer::of(body.as_bytes(), &relay(host)));
    };
    keep("none.example", r#""max_session_bytes":9007199254740991"#);
    keep("free.example", r#""max_session_bytes":67108864,"max_reverse_session_bytes":9007199254740991"#);
    keep("small.example", r#""max_session_bytes":9007199254740991,"max_reverse_session_bytes":8388608"#);
    let rows = [
        ("unread.example", None, MOVE_BYTES),
        ("none.example", None, MOVE_BYTES),
        ("free.example", Some(JS_MAX_SAFE_INTEGER), 0),
        ("small.example", Some(8 * MIB), 6 * MIB),
    ];
    let got = rows.map(|(host, ..)| reverse_cap(&ctx, &relay(host)));
    let _ = std::fs::remove_dir_all(&dir);
    for ((host, cap, moves), got) in rows.into_iter().zip(got) {
        assert_eq!((got, reverse_move_bytes(got)), (cap, moves), "{host}");
    }
}

/// What a relay holds for a receiver of the reverse road comes from its own
/// member, from the kept offer or the cached pool, and the window follows it.
/// A document without the member keeps the window of 768 KiB.
#[test]
fn the_window_of_the_reverse_road_follows_the_published_queue() {
    use crate::forward_layer::{kept, offer};
    use pod_session::replay::PAIR_WINDOW;
    let dir = std::env::temp_dir().join(format!("pod-relay-reverse-queue-{}", std::process::id()));
    let ctx = Context::new(crate::testing::way(), crate::cache::Cache::in_dirs(vec![dir.clone()]));
    let relay = |host: &str| Relay { host: host.into(), port: 443 };
    let keep = |host: &str, limits: &str| {
        let body = format!(r#"{{"forward":{{"layer":true}},"limits":{{{limits}}}}}"#);
        kept::keep_now(&ctx.cache, &relay(host), &offer::of(body.as_bytes(), &relay(host)));
    };
    keep("none.example", r#""max_reverse_session_bytes":9007199254740991"#);
    keep("large.example", r#""max_reverse_session_bytes":9007199254740991,"reverse_queue_bytes":8388608"#);
    keep("small.example", r#""max_reverse_session_bytes":8388608,"reverse_queue_bytes":8388608"#);
    let rows = [
        ("unread.example", None, PAIR_WINDOW),
        ("none.example", None, PAIR_WINDOW),
        ("large.example", Some(8 * MIB), 6 << 20),
        // An eighth of a cap of 8 MiB is less than three quarters of the queue.
        ("small.example", Some(8 * MIB), 1 << 20),
    ];
    let got = rows.map(|(host, ..)| (reverse_queue(&ctx, &relay(host)), reverse_cap(&ctx, &relay(host))));
    let _ = std::fs::remove_dir_all(&dir);
    for ((host, queue, window), (got, cap)) in rows.into_iter().zip(got) {
        assert_eq!((got, reverse_window(got, cap)), (queue, window), "{host}");
    }
}

/// A move under a known cap leaves room for the window of the same relay, and
/// the move at a relay whose cap nobody knows leaves room for the largest
/// window under 64 MiB.
#[test]
fn the_move_and_the_window_of_the_reverse_road_stay_under_the_cap() {
    let fits = |known: Option<u64>, cap: u64| {
        let window = reverse_window(Some(64 * MIB), known);
        let settings = pod_session::Settings::default().with_pair_window(window);
        pod_session::Settings { move_bytes: reverse_move_bytes(known), ..settings }.under_cap(cap)
    };
    for cap in [MIB, 4 * MIB, 8 * MIB, 64 * MIB, 256 * MIB] {
        assert!(fits(Some(cap), cap).is_ok(), "cap {cap}: {:?}", fits(Some(cap), cap).err());
    }
    assert!(fits(None, 64 * MIB).is_ok(), "{:?}", fits(None, 64 * MIB).err());
}
