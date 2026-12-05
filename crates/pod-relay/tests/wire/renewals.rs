//! `renewals.json`: the sliding renewal of a pair and the bootstrap lease,
//! through `pod_relay::sliding` and `pod_relay::bootstrap`.

use pod_identity::{Identity, PublicKey};
use pod_relay::bootstrap::{self, Minted, Scope};
use pod_relay::lease::{self, Leases};
use pod_relay::sliding::term::Term;
use pod_relay::sliding::{Answer, Ask, Expect, leg_target};
use serde_json::Value;

use crate::common::{array, name, number, of_kind, small, text, unhex};

const HOST: &str = "relay.example";

fn signer() -> Identity {
    Identity::from_seed(&[0x42; 32])
}

fn expect(v: &Value) -> Expect<'_> {
    Expect {
        name: text(v, "pair"),
        host: text(v, "host"),
        expires_ms: number(v, "expires_before"),
        legs: small(v, "legs"),
    }
}

#[test]
fn each_body_of_a_renewal_reads_as_its_vector_says() {
    for v in of_kind("renewals", "renew-ask") {
        assert_eq!(Ask::read(text(&v, "text").as_bytes()), Some(Ask { legs: small(&v, "legs") }), "{}", name(&v));
    }
    for v in of_kind("renewals", "renew-ask-refused") {
        assert_eq!(Ask::read(text(&v, "text").as_bytes()), None, "{}", name(&v));
    }
}

#[test]
fn each_answer_reads_back_and_is_the_relay_s_text() {
    let takes = |key: &PublicKey| *key == signer().public();
    for v in of_kind("renewals", "renew-answer") {
        let answer =
            Answer::read(text(&v, "text").as_bytes(), &expect(&v)).unwrap_or_else(|e| panic!("{}: {e}", name(&v)));
        assert_eq!((answer.node_token(), answer.expires_ms), (text(&v, "node_token"), number(&v, "expires")));
        assert_eq!(answer.text().as_str(), text(&v, "text"), "{}", name(&v));
        let leases = Leases::default();
        for leg in answer.leg_leases() {
            let nbf = lease::Lease::read(leg).expect("a lease").nbf;
            assert!(leases.verify(leg, HOST, &leg_target(text(&v, "pair")), takes, nbf).is_ok(), "{}", name(&v));
        }
    }
    for v in of_kind("renewals", "renew-answer-refused") {
        let got = Answer::read(text(&v, "text").as_bytes(), &expect(&v)).map(|_| ()).map_err(|e| e.name());
        assert_eq!(got, Err(text(&v, "reason")), "{}", name(&v));
    }
}

#[test]
fn each_term_runs_as_its_steps_say() {
    for v in of_kind("renewals", "term") {
        let mut term = Term::new(text(&v, "pair"), text(&v, "node_token"), number(&v, "expires"));
        for (i, step) in v["steps"].as_array().expect("steps").iter().enumerate() {
            let (token, now) = (text(step, "token"), number(step, "now"));
            let got = match text(step, "op") {
                "node" => term.node(token, now).map(|()| None),
                _ => {
                    let entropy = step["entropy"].as_str().map(unhex).unwrap_or_default();
                    let mut fill = |out: &mut [u8]| out.copy_from_slice(&entropy[..out.len()]);
                    term.renew(token, &Ask::default(), now, &signer(), HOST, &mut fill).map(Some)
                }
            };
            let then = got.as_ref().map(|_| "ok").unwrap_or_else(|e| e.name());
            assert_eq!(then, text(step, "then"), "{}: step {i}", name(&v));
            if let Ok(Some(answer)) = got {
                assert_eq!(answer.expires_ms, number(step, "expires"), "{}: step {i}", name(&v));
            }
        }
    }
}

#[test]
fn each_body_of_a_mint_names_its_scope() {
    for v in of_kind("renewals", "mint-ask") {
        let got = Scope::read(text(&v, "text").as_bytes()).map(Scope::name);
        assert_eq!(got, v["scope"].as_str(), "{}", name(&v));
    }
}

#[test]
fn each_bootstrap_lease_signs_to_its_text_and_goes_once() {
    for v in of_kind("renewals", "bootstrap") {
        let issuer = Identity::from_seed(&array(&v, "issuer_seed"));
        let (host, now) = (text(&v, "host"), number(&v, "now"));
        let minted =
            bootstrap::mint(&issuer, host, now, array(&v, "nonce")).unwrap_or_else(|e| panic!("{}: {e}", name(&v)));
        assert_eq!((minted.lease(), minted.text().as_str()), (text(&v, "lease"), text(&v, "answer")));
        let read = Minted::read(text(&v, "answer").as_bytes(), host).unwrap_or_else(|e| panic!("{}: {e}", name(&v)));
        let leases = Leases::default();
        let takes = |key: &PublicKey| *key == issuer.public();
        assert!(bootstrap::take(&leases, read.lease(), host, takes, now).is_ok(), "{}", name(&v));
        let again = bootstrap::take(&leases, read.lease(), host, takes, now + 1);
        assert_eq!(again.unwrap_err(), lease::Refused::Spent, "{}: once", name(&v));
    }
}
