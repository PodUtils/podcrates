//! The sliding renewal with a fixed clock and fixed entropy: the slide of
//! the end, the rotation of the node token, the leg leases, the refusals of
//! the relay and of the node.

use super::term::{Refusal, Term};
use super::*;
use crate::lease::{Leases, Refused as LeaseRefused};
use pod_identity::{Identity, PublicKey};

/// 2026-12-05, in milliseconds since the epoch.
const NOW: u64 = 1_796_428_800_000;
const HOST: &str = "relay.example";
const NAME: &str = "p-7f3a";
const HOUR: u64 = 3_600_000;

fn signer() -> Identity {
    Identity::from_seed(&[0x42; 32])
}

/// Entropy of a counter: each byte the next value.
fn counter() -> impl FnMut(&mut [u8]) {
    let mut next = 0u8;
    move |out: &mut [u8]| {
        for b in out {
            next = next.wrapping_add(1);
            *b = next;
        }
    }
}

fn renew(term: &mut Term, token: &str, legs: u8, now: u64, fill: &mut dyn FnMut(&mut [u8])) -> Result<Answer, Refusal> {
    term.renew(token, &Ask { legs }, now, &signer(), HOST, fill)
}

fn expect(expires_ms: u64, legs: u8) -> Expect<'static> {
    Expect { name: NAME, host: HOST, expires_ms, legs }
}

/// The end slides to 72 h from each renewal, and never goes back.
#[test]
fn the_end_slides_to_72_h_from_each_renewal_and_never_back() {
    let mut fill = counter();
    let mut term = Term::new(NAME, "node-token-1", NOW + 10 * HOUR);
    let first = renew(&mut term, "node-token-1", 0, NOW, &mut fill).unwrap();
    assert_eq!(first.expires_ms, NOW + LIFE_MS);
    let second = renew(&mut term, first.node_token(), 0, NOW + 48 * HOUR, &mut fill).unwrap();
    assert_eq!(second.expires_ms, NOW + 48 * HOUR + LIFE_MS, "it slides");
    assert_eq!(term.expires_ms(), second.expires_ms);
    let mut long = Term::new(NAME, "node-token-1", NOW + LIFE_MS + HOUR);
    let kept = renew(&mut long, "node-token-1", 0, NOW, &mut fill).unwrap();
    assert_eq!(kept.expires_ms, NOW + LIFE_MS + HOUR, "an end later than the slide stays");
}

/// The first use of the new token makes it the pair's, and the old one is
/// refused from then; the old one stays good until that use.
#[test]
fn the_new_node_token_replaces_the_old_at_its_first_use() {
    let mut fill = counter();
    let mut term = Term::new(NAME, "node-token-1", NOW + HOUR);
    let answer = renew(&mut term, "node-token-1", 0, NOW, &mut fill).unwrap();
    assert_ne!(answer.node_token(), "node-token-1");
    assert_eq!(term.node("node-token-1", NOW + 1), Ok(()), "the old one until the new one is used");
    assert_eq!(term.node(answer.node_token(), NOW + 2), Ok(()));
    assert_eq!(term.node("node-token-1", NOW + 3), Err(Refusal::Forbidden), "the old one after");
    assert_eq!(renew(&mut term, "node-token-1", 0, NOW + 4, &mut fill).unwrap_err(), Refusal::Forbidden);
}

/// A renewal with the old token while the new one is unused (its answer was
/// lost) draws another token, and the unused one is refused from then.
#[test]
fn a_lost_answer_is_renewed_again_with_the_old_token() {
    let mut fill = counter();
    let mut term = Term::new(NAME, "node-token-1", NOW + HOUR);
    let lost = renew(&mut term, "node-token-1", 0, NOW, &mut fill).unwrap();
    let again = renew(&mut term, "node-token-1", 0, NOW + 30_000, &mut fill).unwrap();
    assert_ne!(lost.node_token(), again.node_token());
    assert_eq!(term.node(lost.node_token(), NOW + 31_000), Err(Refusal::Forbidden));
    assert_eq!(renew(&mut term, again.node_token(), 0, NOW + 32_000, &mut fill).map(|_| ()), Ok(()));
    assert_eq!(term.node("node-token-1", NOW + 33_000), Err(Refusal::Forbidden));
}

/// The connect token and any other token renew nothing, and an ended pair
/// is not renewed; each is the contract's `403`.
#[test]
fn only_a_node_token_of_a_live_pair_renews() {
    let mut fill = counter();
    let mut term = Term::new(NAME, "node-token-1", NOW + HOUR);
    assert_eq!(renew(&mut term, "connect-token", 0, NOW, &mut fill).unwrap_err(), Refusal::Forbidden);
    assert_eq!(term.expires_ms(), NOW + HOUR, "a refusal changes nothing");
    let ended = renew(&mut term, "node-token-1", 0, NOW + HOUR, &mut fill).unwrap_err();
    assert_eq!((ended, ended.status()), (Refusal::Ended, 403));
    assert_eq!(term.node("node-token-1", NOW + HOUR), Err(Refusal::Ended));
    assert_eq!(Refusal::Forbidden.status(), 403);
}

/// Each leg lease is a lease of the relay's key for the pair's operator
/// upgrade, of one use, and the node reads the answer back.
#[test]
fn each_leg_lease_lets_one_operator_in() {
    let mut fill = counter();
    let mut term = Term::new(NAME, "node-token-1", NOW + HOUR);
    let answer = renew(&mut term, "node-token-1", 2, NOW, &mut fill).unwrap();
    let read = Answer::read(answer.text().as_bytes(), &expect(NOW + HOUR, 2)).unwrap();
    assert_eq!((read.node_token(), read.expires_ms), (answer.node_token(), NOW + LIFE_MS));
    let legs: Vec<&str> = read.leg_leases().collect();
    assert_eq!(legs.len(), 2);
    assert_ne!(legs[0], legs[1], "each nonce is fresh");
    let leases = Leases::default();
    let takes = |key: &PublicKey| *key == signer().public();
    let target = leg_target(NAME);
    assert!(leases.verify(legs[0], HOST, &target, takes, NOW / 1000 + 1).is_ok());
    assert_eq!(leases.verify(legs[0], HOST, &target, takes, NOW / 1000 + 2), Err(LeaseRefused::Spent));
    assert_eq!(leases.verify(legs[1], HOST, "/v1/node/p-7f3a", takes, NOW / 1000), Err(LeaseRefused::Target));
    let bad_host = term.renew(read.node_token(), &Ask { legs: 1 }, NOW, &signer(), "a host", &mut fill);
    assert_eq!(bad_host.unwrap_err().status(), 500);
}

/// The node refuses an answer of another pair, a token of no token's shape,
/// an earlier end, more legs than it asked, and a leg of another pair.
#[test]
fn the_node_refuses_each_wrong_answer() {
    let mut fill = counter();
    let mut term = Term::new(NAME, "node-token-1", NOW + HOUR);
    let answer = renew(&mut term, "node-token-1", 1, NOW, &mut fill).unwrap();
    let text = answer.text();
    let read =
        |body: &str, expect: Expect<'_>| Answer::read(body.as_bytes(), &expect).map(|_| ()).map_err(Refused::name);
    assert_eq!(read(&text, expect(NOW + HOUR, 1)), Ok(()));
    assert_eq!(read("[]", expect(NOW, 1)), Err("form"));
    assert_eq!(read(&text, Expect { name: "p-other", ..expect(NOW, 1) }), Err("name"));
    let short = text.replace(answer.node_token(), "short");
    assert_eq!(read(&short, expect(NOW, 1)), Err("token"));
    assert_eq!(read(&text, expect(NOW + LIFE_MS + 1, 1)), Err("expires"));
    assert_eq!(read(&text, expect(NOW, 0)), Err("legs"));
    assert_eq!(read(&text, Expect { host: "relay.other", ..expect(NOW, 1) }), Err("leg"));
    let no_legs = format!(r#"{{"name":"{NAME}","node_token":"{}","expires":{NOW}}}"#, answer.node_token());
    assert_eq!(read(&no_legs, expect(NOW, 0)), Ok(()), "no member is no leg");
    assert!(!format!("{answer:?}").contains(answer.node_token()), "no token in a print");
}

/// The body: empty, `{}`, or `legs` from 0 to 8.
#[test]
fn the_body_asks_for_0_to_8_legs() {
    assert_eq!(Ask::read(b""), Some(Ask { legs: 0 }));
    assert_eq!(Ask::read(b"{}"), Some(Ask { legs: 0 }));
    assert_eq!(Ask::read(br#"{"legs":8,"later":1}"#), Some(Ask { legs: 8 }));
    for refused in [&br#"{"legs":9}"#[..], br#"{"legs":-1}"#, br#"{"legs":"1"}"#, br#"{"legs":1.5}"#, b"[]", b"{"] {
        assert_eq!(Ask::read(refused), None, "{}", String::from_utf8_lossy(refused));
    }
    assert_eq!(Ask::read(Ask { legs: 3 }.body().as_bytes()), Some(Ask { legs: 3 }));
    assert_eq!(Ask::default().body(), "{}");
}

/// The path names the pair, and a name that could change the path has none.
#[test]
fn the_path_names_the_pair() {
    assert_eq!(path(NAME).as_deref(), Some("/v1/pair/p-7f3a/renew"));
    assert_eq!(path("../x"), None);
    assert_eq!(name_in("/v1/pair/p-7f3a/renew"), Some(NAME));
    assert_eq!(name_in("/v1/pair/a/b/renew"), None);
    assert_eq!(name_in("/v1/pair//renew"), None);
    assert!(due(NOW + RENEW_LEFT_MS, NOW) && !due(NOW + RENEW_LEFT_MS + 1, NOW) && due(NOW, NOW + 1));
}
