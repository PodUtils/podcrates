//! The edges of `pod_relay_core::token` that the vectors do not hold: a
//! round trip of each scope, the bounds of the form and of the time, and
//! the words of each refusal, which never show a secret or a MAC.

use pod_relay_core::token::{self, AHEAD_MAX_MS, EXPIRY_MAX, Error, LIFE_MAX_MS, Refusal, SKEW_MS, Scope, Secret};

const NOW: u64 = 1_767_225_600_000;

fn secret(fill: u8) -> Secret {
    Secret::new(&[fill; 32]).expect("32 bytes")
}

#[test]
fn a_minted_token_of_each_scope_is_taken_by_its_relay_alone() {
    for scope in Scope::ALL {
        let t = token::mint(&secret(1), scope, NOW, 60_000).expect("a token");
        let got = token::verify(&[secret(1)], scope, &t, NOW).expect("taken");
        assert_eq!((got.scope, got.exp_ms, got.secret), (scope, NOW + 60_000, 0));
        let other = Scope::ALL.into_iter().find(|s| *s != scope).expect("another scope");
        assert_eq!(token::verify(&[secret(1)], other, &t, NOW), Err(Refusal::OtherScope));
        assert_eq!(Scope::parse(scope.name()), Some(scope));
    }
}

#[test]
fn mint_refuses_a_life_and_a_time_out_of_bounds() {
    assert!(token::mint(&secret(1), Scope::Forward, NOW, LIFE_MAX_MS).is_ok());
    assert_eq!(token::mint(&secret(1), Scope::Forward, NOW, LIFE_MAX_MS + 1), Err(Error::Life));
    assert_eq!(token::mint(&secret(1), Scope::Forward, NOW, 0), Err(Error::Life));
    assert_eq!(token::mint(&secret(1), Scope::Forward, EXPIRY_MAX, 1), Err(Error::Time));
    assert_eq!(token::mint(&secret(1), Scope::Forward, u64::MAX, 1), Err(Error::Time));
    assert_eq!(Secret::new(&[1; 31]).err(), Some(Error::ShortSecret));
}

/// A relay takes a token of a minter whose clock is up to 5 minutes ahead,
/// and refuses one ms more; a minter still gives 72 hours at most.
#[test]
fn verify_allows_five_minutes_of_skew_and_no_more() {
    assert_eq!((SKEW_MS, AHEAD_MAX_MS), (300_000, LIFE_MAX_MS + 300_000));
    let ahead = NOW + SKEW_MS;
    let t = token::mint(&secret(1), Scope::Iroh, ahead, LIFE_MAX_MS).expect("a token of 72 hours");
    let exp = ahead + LIFE_MAX_MS;
    let at = |now: u64| token::verify(&[secret(1)], Scope::Iroh, &t, now).map(|v| v.exp_ms);
    assert_eq!(at(NOW), Ok(exp), "a minter 5 minutes ahead");
    assert_eq!(at(NOW - 1), Err(Refusal::TooFar), "a minter 5 minutes and one ms ahead");
    assert_eq!(at(exp - 1), Ok(exp));
    assert_eq!(at(exp), Err(Refusal::Expired));
}

#[test]
fn verify_refuses_each_bad_form() {
    let t = token::mint(&secret(1), Scope::Forward, NOW, 60_000).expect("a token");
    let mac = t.rsplit('.').next().expect("a mac");
    let refused = |text: &str| token::verify(&[secret(1)], Scope::Forward, text, NOW).err();
    for bad in [
        String::new(),
        "ephm1".to_string(),
        format!("ephm1..forward.{mac}"),
        format!("ephm1.+1767225660000.forward.{mac}"),
        format!("ephm1.{}.forward.{mac}", EXPIRY_MAX + 1),
        format!("ephm1.1767225660000..{mac}"),
        format!("{t}{}", "0".repeat(128)),
    ] {
        assert_eq!(refused(&bad), Some(Refusal::Form), "{bad:?}");
    }
    assert_eq!(refused(&t.replace(".forward.", ".FORWARD.")), Some(Refusal::Scope));
    assert_eq!(refused(&format!("{}g", &t[..t.len() - 1])), Some(Refusal::MacForm));
}

#[test]
fn no_word_of_a_refusal_or_a_secret_shows_the_secret_or_the_mac() {
    let s = Secret::new(b"a-secret-of-the-test-0123456789abcdef").expect("a secret");
    assert_eq!(format!("{s:?}"), "Secret(..)");
    let t = token::mint(&s, Scope::Iroh, NOW, 60_000).expect("a token");
    let mac = t.rsplit('.').next().expect("a mac");
    let refusals = [
        Refusal::Form,
        Refusal::Scope,
        Refusal::OtherScope,
        Refusal::MacForm,
        Refusal::Expired,
        Refusal::TooFar,
        Refusal::Mac,
        Refusal::NoSecret,
    ];
    let mut kinds: Vec<&str> = refusals.iter().map(|r| r.kind()).collect();
    for r in refusals {
        let line = r.to_string();
        assert!(!line.contains(mac) && !line.contains("a-secret") && !line.contains('\n'), "{line}");
    }
    kinds.dedup();
    assert_eq!(kinds.len(), refusals.len(), "each refusal has its own kind");
}
