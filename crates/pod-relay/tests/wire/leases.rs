//! `leases.json`: leases of one use, as `pod-relay`'s `lease::mint` signs
//! them and `lease::Leases` checks them. Ed25519 signs deterministically, so
//! a seed and the fields give the text.

use pod_identity::Identity;
use pod_relay::lease::{self, Lease, Leases};

use crate::common::{array, name, number, of_kind, text};

#[test]
fn each_lease_signs_to_its_text_and_reads_back_whole() {
    for v in of_kind("leases", "lease") {
        let issuer = Identity::from_seed(&array(&v, "issuer_seed"));
        assert_eq!(issuer.public().hex(), text(&v, "issuer"), "{}", name(&v));
        let (nbf, exp) = (number(&v, "nbf"), number(&v, "exp"));
        let minted =
            lease::mint(&issuer, text(&v, "audience"), text(&v, "target"), nbf, exp - nbf, array(&v, "nonce"))
                .unwrap_or_else(|e| panic!("{}: {e}", name(&v)));
        assert_eq!(minted.as_str(), text(&v, "text"), "{}", name(&v));
        let read = Lease::read(text(&v, "text")).unwrap_or_else(|e| panic!("{}: {e}", name(&v)));
        assert_eq!((read.audience.as_str(), read.target.as_str()), (text(&v, "audience"), text(&v, "target")));
        assert_eq!((read.nbf, read.exp, read.issuer), (nbf, exp, issuer.public()), "{}", name(&v));
        let leases = Leases::default();
        let take = |key: &pod_identity::PublicKey| *key == issuer.public();
        let check = |leases: &Leases| leases.verify(text(&v, "text"), &read.audience, &read.target, take, nbf);
        assert!(check(&leases).is_ok(), "{}", name(&v));
        assert_eq!(check(&leases), Err(lease::Refused::Spent), "{}: once", name(&v));
    }
}

#[test]
fn each_refused_lease_fails_the_check_that_it_names() {
    let issuer = Identity::from_seed(&[0x42; 32]).public();
    for v in of_kind("leases", "lease-refused") {
        let got = Leases::default().verify(
            text(&v, "text"),
            text(&v, "audience"),
            text(&v, "target"),
            |key| *key == issuer,
            number(&v, "now"),
        );
        assert_eq!(got.map_err(|e| e.name()), Err(text(&v, "reason")), "{}", name(&v));
    }
}
