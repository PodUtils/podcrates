//! The pure part of the probes: the query of go-httpbin, the parts of a
//! body, the turns, and the limits that `/relays.json` names. The bytes at
//! their moments are `pod-relay-serve`'s tests.

use super::*;

#[test]
fn a_drip_takes_go_httpbin_s_query_and_its_defaults() {
    let d = drip_of("/v1/probe/drip").unwrap();
    assert_eq!(d, Drip { duration: Duration::from_secs(2), delay: Duration::from_secs(2), bytes: 10, code: 200 });
    let d = drip_of("/v1/probe/drip?duration=1.5&numbytes=4&delay=500ms&code=504").unwrap();
    assert_eq!((d.duration, d.delay), (Duration::from_millis(1500), Duration::from_millis(500)));
    assert_eq!((d.bytes, d.code), (4, 504));
    for bad in ["numbytes=0", "numbytes=65537", "duration=-1", "duration=x", "code=99", "duration=590&delay=11"] {
        assert!(drip_of(&format!("/v1/probe/drip?{bad}")).is_err(), "{bad}");
    }
    assert_eq!(parse_duration("1m30s"), Some(Duration::from_secs(90)));
    assert_eq!(parse_duration("250ms"), Some(Duration::from_millis(250)));
    assert_eq!(parse_duration("2"), Some(Duration::from_secs(2)));
    for bad in ["", "s", "2x", "NaN", "inf", "1e300", "-2s"] {
        assert_eq!(parse_duration(bad), None, "{bad}");
    }
    // go-httpbin's pause: the duration over the gaps, rounded up.
    assert_eq!(pause_of(Duration::from_secs(2), 5), Duration::from_millis(500));
    assert_eq!(pause_of(Duration::from_secs(1), 4), Duration::from_nanos(333_333_334));
    assert_eq!(pause_of(Duration::from_secs(3), 1), Duration::from_secs(3));
}

/// Reads that come together are one part; past the parts shown, each later
/// read joins the last.
#[test]
fn reads_close_together_are_one_part() {
    let mut parts = Parts::default();
    parts.add(Duration::ZERO, 10);
    parts.add(Duration::from_millis(30), 10);
    parts.add(Duration::from_millis(70), 10);
    parts.add(Duration::from_millis(500), 5);
    let want = [
        Part { from: Duration::ZERO, to: Duration::from_millis(70), bytes: 30 },
        Part { from: Duration::from_millis(500), to: Duration::from_millis(500), bytes: 5 },
    ];
    assert_eq!(parts.parts(), want);
    let mut many = Parts::default();
    for n in 0..100u64 {
        many.add(Duration::from_secs(n), 1);
    }
    assert_eq!(many.parts().len(), PARTS_SHOWN);
    assert_eq!(many.parts().last().unwrap().bytes, 100 - PARTS_SHOWN as u64 + 1);
}

/// At most so many probes at once, each turn given back when it ends.
#[test]
fn a_turn_is_given_back_when_its_probe_ends() {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let held: Vec<Turn> = (0..3).map_while(|_| Turn::take(&COUNT, 3)).collect();
    assert_eq!(held.len(), 3);
    assert!(Turn::take(&COUNT, 3).is_none(), "a fourth");
    drop(held);
    assert!(Turn::take(&COUNT, 3).is_some(), "each turn came back");
}

#[test]
fn the_limits_name_what_the_role_does_itself() {
    let own = limits();
    assert_eq!((&own["body"], &own["body_max_bytes"]), (&json!("streamed"), &json!(BODY_MAX)));
    assert_eq!(own["quiet_max_ms"], 600_000);
    assert!(own.get("behind").is_none(), "{own}");
}

/// The method of each probe, and the one to use in place of a wrong one.
#[test]
fn each_probe_takes_its_method_and_names_it_in_a_refusal() {
    assert_eq!(asked("GET", DRIP), Asked::Drip);
    assert_eq!((asked("POST", ANYTHING), asked("PUT", ANYTHING)), (Asked::Anything, Asked::Anything));
    assert_eq!(asked("GET", ANYTHING), Asked::Wrong { allow: "POST" });
    assert_eq!(asked("POST", DRIP), Asked::Wrong { allow: "GET" });
    assert!(crate::ssh::routes::probe_serves(DRIP) && crate::ssh::routes::probe_serves(ANYTHING));
}

/// A body with no length is `411`, one past the cap `413`.
#[test]
fn a_body_past_the_cap_or_with_no_length_is_refused() {
    assert_eq!(body_length(Some("4096"), false), Ok(4096));
    assert_eq!(body_length(None, false).map_err(|e| e.0), Err(411));
    assert_eq!(body_length(Some("1"), true).map_err(|e| e.0), Err(411));
    assert_eq!(body_length(Some(&(BODY_MAX + 1).to_string()), false).map_err(|e| e.0), Err(413));
}
