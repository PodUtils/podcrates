//! `pod_relay_core::token::plain`, the form of the operator's Worker: each
//! function agrees with the typed core, cuts a long life to 72 hours, and
//! gives `None` for a short secret, a scope out of the set and each
//! refusal. The vectors of `issue` and `request` are in `tests/vectors.rs`.

use pod_relay_core::token::{self, LIFE_MAX_MS, SKEW_MS, Scope, Secret, plain};

const NOW: u64 = 1_767_225_600_000;
const KEY: &[u8] = &[7; 32];

#[test]
fn mac_hex_is_the_typed_mac_and_refuses_a_short_secret_or_another_scope() {
    let typed = token::mac(&Secret::new(KEY).expect("a secret"), NOW, Scope::Forward);
    assert_eq!(plain::mac_hex(KEY, NOW, "forward"), Some(typed));
    assert_eq!(plain::mac_hex(&KEY[..31], NOW, "forward"), None);
    assert_eq!(plain::mac_hex(KEY, NOW, "ssh"), None);
}

#[test]
fn issue_cuts_a_long_life_to_72_hours_and_verify_takes_it() {
    let (t, exp) = plain::issue(KEY, "iroh", NOW, LIFE_MAX_MS * 2).expect("a token");
    assert_eq!(exp, NOW + LIFE_MAX_MS);
    assert_eq!(plain::verify(KEY, &t, "iroh", NOW), Some(exp));
    let typed = token::mint(&Secret::new(KEY).expect("a secret"), Scope::Iroh, NOW, LIFE_MAX_MS);
    assert_eq!(typed.as_deref(), Ok(t.as_str()));
    assert_eq!(plain::issue(KEY, "iroh", NOW, 0), None);
    assert_eq!(plain::issue(&KEY[..31], "iroh", NOW, 60_000), None);
    assert_eq!(plain::issue(KEY, "IROH", NOW, 60_000), None);
    assert_eq!(plain::issue(KEY, "iroh", u64::MAX, 60_000), None);
}

#[test]
fn verify_gives_the_expiry_in_the_skew_window_and_none_for_each_refusal() {
    let (t, exp) = plain::issue(KEY, "forward", NOW, 60_000).expect("a token");
    assert_eq!(plain::verify(KEY, &t, "forward", exp - 1), Some(exp));
    assert_eq!(plain::verify(KEY, &t, "forward", exp), None, "expired");
    assert_eq!(plain::verify(KEY, &t, "forward", exp - LIFE_MAX_MS - SKEW_MS), Some(exp));
    assert_eq!(plain::verify(KEY, &t, "forward", exp - LIFE_MAX_MS - SKEW_MS - 1), None, "too far");
    assert_eq!(plain::verify(KEY, &t, "iroh", NOW), None, "another relay");
    assert_eq!(plain::verify(&[8; 32], &t, "forward", NOW), None, "another secret");
    assert_eq!(plain::verify(&KEY[..31], &t, "forward", NOW), None, "a short secret");
    assert_eq!(plain::verify(KEY, &t, "ssh", NOW), None, "a scope out of the set");
}

#[test]
fn from_request_takes_a_bearer_first_then_the_query() {
    let cases: [(Option<&str>, Option<&str>, Option<&str>); 9] = [
        (Some("Bearer a.b"), None, Some("a.b")),
        (Some("\tbEaReR \t a.b \t"), Some("c.d"), Some("a.b")),
        (Some("Basic a.b"), Some("c.d"), Some("c.d")),
        (Some("Basic a.b"), None, None),
        (Some("Bearer"), Some(" c.d "), Some("c.d")),
        (Some("Bearer    "), None, None),
        (Some("Bearera.b"), None, None),
        (None, Some(" \t "), None),
        (None, None, None),
    ];
    for (authorization, query, want) in cases {
        assert_eq!(plain::from_request(authorization, query), want, "{authorization:?} {query:?}");
    }
}
