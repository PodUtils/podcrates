use super::*;
use crate::token::{self, Secret};

/// The nonce of the `n`th draw of a test.
fn nonce(n: u8) -> [u8; 16] {
    [n; 16]
}

#[test]
fn a_challenge_is_this_relays_until_its_end_and_no_token() {
    let once = Once::new([1; 32]);
    let (challenge, ends) = once.challenge(1_000, 60_000, nonce(1));
    assert_eq!(ends, 61_000);
    assert_eq!(once.check_challenge(&challenge, 60_999), Some(61_000));
    assert_eq!(once.check_challenge(&challenge, 61_000), None, "ended");
    assert_eq!(Once::new([2; 32]).check_challenge(&challenge, 1_000), None, "another relay's");
    assert!(!once.is_once(&challenge, 1_000), "a challenge is no token");
    let secret = Secret::new(&[1; 32]).unwrap();
    let token = token::mint(&secret, Scope::Forward, 1_000, 60_000).unwrap();
    assert_eq!(once.check_challenge(&token, 1_000), None, "a token is no challenge");
    let later = challenge.replacen("c1.61000", "c1.99000", 1);
    assert_eq!(once.check_challenge(&later, 1_000), None, "a later end under the old MAC");
    assert_ne!(once.challenge(1_000, 60_000, nonce(2)).0, challenge, "each is drawn");
}

/// A token of one session is taken once, also by a second use at once;
/// until its end alone, by its relay alone; it is no challenge.
#[test]
fn a_token_of_one_session_is_taken_once_and_no_other_is_one() {
    let once = Once::new([1; 32]);
    let (token, expiry) = once.mint(1_000, nonce(1));
    assert_eq!(expiry, 1_000 + ONCE_LIFETIME_MS);
    assert!(token.starts_with(&format!("once1.{expiry}.")), "{token}");
    assert!(once.is_once(&token, 2_000));
    assert_eq!(once.check_challenge(&token, 2_000), None, "no challenge");
    assert!(!Once::new([2; 32]).is_once(&token, 2_000), "another relay's secret");
    assert!(!once.is_once(&token, expiry), "ended");
    assert!(once.take(&token, 2_000), "the first upgrade");
    assert!(!once.take(&token, 2_001) && !once.is_once(&token, 2_001), "a second use");
    assert_ne!(once.mint(1_000, nonce(2)).0, token, "each is drawn");
    let later = token.replacen(&format!("once1.{expiry}"), &format!("once1.{}", expiry + 1), 1);
    assert!(!once.is_once(&later, 2_000), "a later end under the old MAC");
    let secret = Secret::new(&[1; 32]).unwrap();
    let forward = token::mint(&secret, Scope::Forward, 1_000, 60_000).unwrap();
    assert!(
        !once.is_once(&forward, 2_000) && !once.take(&forward, 2_000),
        "a token of 72 h is no token of one session"
    );
}

/// The spent tokens of one session are kept until their end, then
/// forgotten; past [`SPENT_MAX`] one more is refused, not taken twice.
#[test]
fn the_spent_tokens_are_kept_until_their_end_and_bounded() {
    let once = Once::new([1; 32]);
    let (first, expiry) = once.mint(1_000, nonce(1));
    assert!(once.take(&first, 1_001));
    let (second, _) = once.mint(expiry, nonce(2));
    assert!(once.take(&second, expiry + 1), "the first is forgotten at its end");
    assert_eq!(once.spent.lock().unwrap().len(), 1);
    let full: BTreeMap<String, u64> = (0..SPENT_MAX).map(|i| (format!("n{i}"), u64::MAX)).collect();
    *once.spent.lock().unwrap() = full;
    let (third, _) = once.mint(expiry, nonce(3));
    assert!(!once.take(&third, expiry + 2), "refused when the record of spent tokens is full");
}

/// The scope of a mint follows the name asked for: `iroh` for a name with
/// that label where the role mints it, else `forward`.
#[test]
fn a_mint_at_a_name_of_the_iroh_relay_mints_iroh_where_the_role_does() {
    let table = [
        (Some("mw-lax-1.iroh.relay.example"), true, Scope::Iroh),
        (Some("MW-LAX-1.IROH.relay.example:443"), true, Scope::Iroh),
        (Some("mw-lax-1.iroh.relay.example"), false, Scope::Forward),
        (Some("mw-lax-1.ssh.relay.example"), true, Scope::Forward),
        (Some("irohx.example"), true, Scope::Forward),
        (Some("[::1]:443"), true, Scope::Forward),
        (None, true, Scope::Forward),
    ];
    for (host, iroh, want) in table {
        assert_eq!(scope_of_host(host, iroh), want, "{host:?} {iroh}");
    }
}
