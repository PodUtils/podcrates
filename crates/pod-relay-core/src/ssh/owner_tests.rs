use super::*;
use crate::token::{self, Scope};

const NOW: u64 = 1_700_000_000_000;
const ONE: Owner = Owner([0x11; 16]);

fn secret(text: &str) -> Secret {
    Secret::new(format!("test-owner-secret-0123456789abcdef-{text}").as_bytes()).unwrap()
}

/// A token opens until its end, and says whose it is.
#[test]
fn a_token_says_its_owner_until_its_end() {
    let (token, end) = mint(&secret("a"), &ONE, NOW, LIFE_MS).unwrap();
    assert_eq!((end, token.len()), (NOW + LIFE_MS, 130));
    let owned = Owned { owner: ONE, issued_ms: NOW, expires_ms: end };
    assert_eq!(verify(&[secret("a")], &token, NOW), Ok(owned));
    assert_eq!(verify(&[secret("a")], &token, end - 1), Ok(owned));
    assert_eq!(verify(&[secret("a")], &token, end), Err(Refused::Expired));
}

/// The old secret behind the new one takes a token of before; the new one
/// alone does not.
#[test]
fn a_rotated_secret_keeps_a_token_and_a_replaced_one_does_not() {
    let (token, end) = mint(&secret("old"), &ONE, NOW, LIFE_MS).unwrap();
    assert!(verify(&[secret("new"), secret("old")], &token, NOW).is_ok());
    assert_eq!(verify(&[secret("new")], &token, NOW), Err(Refused::Forbidden));
    assert_eq!(verify(&[], &token, NOW), Err(Refused::Forbidden));
    // A MAC of another secret learns nothing of the time.
    assert_eq!(verify(&[secret("new")], &token, end), Err(Refused::Forbidden));
}

/// Each field is under the MAC, and has one form.
#[test]
fn a_changed_field_and_another_form_are_forbidden() {
    let (token, end) = mint(&secret("a"), &ONE, NOW, LIFE_MS).unwrap();
    let mac = token.rsplit('.').next().unwrap();
    let (one, two) = (ONE.hex(), Owner([0x12; 16]).hex());
    for bad in [
        String::new(),
        format!("own1.{two}.{NOW}.{end}.{mac}"),
        format!("own1.{one}.{}.{end}.{mac}", NOW + 1),
        format!("own1.{one}.{NOW}.{}.{mac}", end + 1),
        format!("own1.{one}.0{NOW}.{end}.{mac}"),
        format!("own1.{one}.+{NOW}.{end}.{mac}"),
        format!("own1.{one}.{NOW}.{end}.{}", mac.to_uppercase()),
        format!("own2.{one}.{NOW}.{end}.{mac}"),
        format!("{token}.x"),
        format!("{token}{}", "0".repeat(64)),
    ] {
        assert_eq!(verify(&[secret("a")], &bad, NOW), Err(Refused::Forbidden), "{bad}");
    }
}

/// A token of the forward road under the same secret is none of an owner, and
/// the other way round.
#[test]
fn a_token_of_another_domain_is_no_owners() {
    let forward = token::mint(&secret("a"), Scope::Forward, NOW, LIFE_LEAST_MS).unwrap();
    assert_eq!(verify(&[secret("a")], &forward, NOW), Err(Refused::Forbidden));
    let (own, _) = mint(&secret("a"), &ONE, NOW, LIFE_LEAST_MS).unwrap();
    assert!(token::verify(&[secret("a")], Scope::Forward, &own, NOW).is_err());
}

#[test]
fn a_life_past_the_most_is_not_minted_and_a_token_of_the_future_is_forbidden() {
    assert_eq!(mint(&secret("a"), &ONE, NOW, LIFE_MOST_MS + 1), Err(Error::Life));
    assert_eq!(mint(&secret("a"), &ONE, NOW, 0), Err(Error::Life));
    let (token, _) = mint(&secret("a"), &ONE, NOW + SKEW_MS + 1, LIFE_MS).unwrap();
    assert_eq!(verify(&[secret("a")], &token, NOW), Err(Refused::Forbidden));
    assert!(verify(&[secret("a")], &token, NOW + 1).is_ok());
}

#[test]
fn the_owner_of_a_key_is_the_same_each_time_and_an_id_has_one_form() {
    assert_eq!(Owner::of_key("SHA256:a"), Owner::of_key("SHA256:a"));
    assert_ne!(Owner::of_key("SHA256:a"), Owner::of_key("SHA256:b"));
    assert_eq!(Owner::parse(&ONE.hex()), Some(ONE));
    for bad in ["", "11", &"1".repeat(33), &"g".repeat(32), &"A".repeat(32)] {
        assert_eq!(Owner::parse(bad), None, "{bad}");
    }
}
