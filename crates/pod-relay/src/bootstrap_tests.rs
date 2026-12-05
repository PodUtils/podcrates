//! A bootstrap lease with a fixed clock: one use, its target, and the body
//! and the answer of `/v1/mint`.

use super::*;

/// 2026-12-05, in seconds since the epoch.
const NOW: u64 = 1_796_428_800;
const HOST: &str = "relay.example";

fn signer() -> Identity {
    Identity::from_seed(&[0x42; 32])
}

fn takes(key: &PublicKey) -> bool {
    *key == signer().public()
}

/// A bootstrap lease lets one `POST /v1/pair` in; the same lease again is
/// spent.
#[test]
fn a_bootstrap_lease_goes_once() {
    let leases = Leases::default();
    let minted = mint(&signer(), HOST, NOW, [7; 16]).unwrap();
    assert_eq!(minted.expires_ms, (NOW + lease::LIFE) * 1000);
    assert!(take(&leases, minted.lease(), HOST, takes, NOW + 1).is_ok());
    assert_eq!(take(&leases, minted.lease(), HOST, takes, NOW + 2).unwrap_err(), Refused::Spent);
    let other = mint(&signer(), HOST, NOW, [8; 16]).unwrap();
    assert!(take(&leases, other.lease(), HOST, takes, NOW + 2).is_ok(), "another nonce is another lease");
}

/// A bootstrap lease is for `/v1/pair` alone, and a lease of another path
/// makes no pair.
#[test]
fn a_bootstrap_lease_is_for_the_path_of_a_pair_alone() {
    let leases = Leases::default();
    let minted = mint(&signer(), HOST, NOW, [7; 16]).unwrap();
    let forward = leases.verify(minted.lease(), HOST, "/connect/example.org/22", takes, NOW);
    assert_eq!(forward.unwrap_err(), Refused::Target);
    let other = lease::mint(&signer(), HOST, "/v1/node/p-1", NOW, 60, [9; 16]).unwrap();
    assert_eq!(take(&leases, &other, HOST, takes, NOW).unwrap_err(), Refused::Target);
    assert_eq!(take(&leases, minted.lease(), "relay.other", takes, NOW).unwrap_err(), Refused::Audience);
    assert_eq!(take(&leases, minted.lease(), HOST, |_| false, NOW).unwrap_err(), Refused::Issuer);
    assert_eq!(take(&leases, minted.lease(), HOST, takes, NOW + 310).unwrap_err(), Refused::Expired);
}

/// The answer of `/v1/mint` reads back, and a client refuses a lease of
/// another host, another path, another scope or another end.
#[test]
fn the_answer_of_a_mint_reads_back() {
    let minted = mint(&signer(), HOST, NOW, [7; 16]).unwrap();
    let text = minted.text();
    let read = Minted::read(text.as_bytes(), HOST).unwrap();
    assert_eq!((read.lease(), read.expires_ms), (minted.lease(), minted.expires_ms));
    assert_eq!(Minted::read(text.as_bytes(), "relay.other").unwrap_err(), Refused::Audience);
    let forward = text.replace(SCOPE, FORWARD);
    assert_eq!(Minted::read(forward.as_bytes(), HOST).unwrap_err(), Refused::Form);
    let later = text.replace(&minted.expires_ms.to_string(), "1");
    assert_eq!(Minted::read(later.as_bytes(), HOST).unwrap_err(), Refused::Form);
    let node = lease::mint(&signer(), HOST, "/v1/node/p-1", NOW, 300, [9; 16]).unwrap();
    let node = format!(r#"{{"lease":"{}","expires":{},"scope":"{SCOPE}"}}"#, node.as_str(), (NOW + 300) * 1000);
    assert_eq!(Minted::read(node.as_bytes(), HOST).unwrap_err(), Refused::Target);
    assert!(!format!("{minted:?}").contains(minted.lease()), "no lease in a print");
}

/// The body of `/v1/mint`: a forward token by default, a bootstrap lease by
/// its scope, and another scope is refused.
#[test]
fn the_body_of_a_mint_names_its_scope() {
    assert_eq!(Scope::read(b""), Some(Scope::Forward));
    assert_eq!(Scope::read(b"{}"), Some(Scope::Forward));
    assert_eq!(Scope::read(br#"{"scope":"forward"}"#), Some(Scope::Forward));
    assert_eq!(Scope::read(br#"{"scope":"bootstrap-pair","later":1}"#), Some(Scope::BootstrapPair));
    for refused in [&br#"{"scope":"admin"}"#[..], br#"{"scope":1}"#, b"[]", b"{"] {
        assert_eq!(Scope::read(refused), None, "{}", String::from_utf8_lossy(refused));
    }
    for scope in [Scope::Forward, Scope::BootstrapPair] {
        assert_eq!(Scope::read(scope.body().as_bytes()), Some(scope), "{}", scope.name());
    }
}
