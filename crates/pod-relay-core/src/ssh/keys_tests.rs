use super::*;
use pod_identity::Identity;

/// The body that proves the key `identity` for `challenge`, as the client
/// sends it (`pod_relay::keyed::proof`).
fn proof(identity: &Identity, host: &str, path: &str, challenge: &str) -> Vec<u8> {
    let signature = identity.sign(&message(host, path, challenge));
    json!({
        "key": identity.public().hex(),
        "challenge": challenge,
        "signature": base64::engine::general_purpose::STANDARD.encode(signature),
    })
    .to_string()
    .into_bytes()
}

/// A list of the text of a file, or one that cannot be read.
struct Text(Option<String>);

impl Listed for Text {
    fn read(&self) -> Result<Allowlist, String> {
        self.0.as_deref().map(Allowlist::parse).ok_or_else(|| "none: no such file".to_string())
    }
}

/// A list that holds the key of the seed 1.
fn list() -> Text {
    Text(Some(format!("{} the test's key\n", Identity::from_seed(&[1; 32]).public().fingerprint())))
}

/// A relay's challenges and the ones answered.
struct Relay(Once, Answered);

fn relay(secret: u8) -> Relay {
    Relay(Once::new([secret; 32]), Answered::default())
}

impl Relay {
    fn prove(&self, whom: &Whom<'_>, sni: Option<&str>, path: &str, body: &[u8], now: u64) -> Proof {
        let prover = Prover { once: &self.0, answered: &self.1 };
        let asked = Asked { host: "relay-a.test:8443", sni, path, body };
        prover.prove(whom, &asked, now, [now as u8; 16])
    }

    fn challenge(&self, whom: &Whom<'_>) -> String {
        match self.prove(whom, None, "/v1/mint", b"{}", 1_000) {
            Proof::Ask(challenge, ends) => {
                assert_eq!(ends, 1_000 + CHALLENGE_MS);
                challenge
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_key_of_the_list_that_signs_the_challenge_proves_itself_once() {
    let (c, file) = (relay(4), list());
    let whom = Whom::list(&file);
    let ours = Identity::from_seed(&[1; 32]);
    let asked = c.challenge(&whom);
    let body = proof(&ours, "relay-a.test:8443", "/v1/mint", &asked);
    assert_eq!(c.prove(&whom, Some("relay-a.test"), "/v1/mint", &body, 2_000), Proof::Key(ours.public(), None));
    let again = c.prove(&whom, None, "/v1/mint", &body, 3_000);
    assert!(matches!(&again, Proof::Refused(w) if w.contains("answered before")), "a replay: {again:?}");
}

#[test]
fn another_key_another_signature_another_relay_or_a_late_answer_is_refused() {
    let (c, file) = (relay(4), list());
    let whom = Whom::list(&file);
    let refused = |body: &[u8], sni: Option<&str>, now: u64| match c.prove(&whom, sni, "/v1/mint", body, now) {
        Proof::Refused(why) => why,
        other => panic!("{other:?}"),
    };
    let theirs = Identity::from_seed(&[2; 32]);
    let asked = c.challenge(&whom);
    assert!(
        refused(&proof(&theirs, "relay-a.test:8443", "/v1/mint", &asked), None, 2_000)
            .contains("not on this relay's list")
    );
    // The listed key, with a signature of another key's.
    let mut forged: Value = serde_json::from_slice(&proof(&theirs, "relay-a.test:8443", "/v1/mint", &asked)).unwrap();
    forged["key"] = Identity::from_seed(&[1; 32]).public().hex().into();
    assert!(refused(forged.to_string().as_bytes(), None, 2_000).contains("does not verify"));
    let ours = Identity::from_seed(&[1; 32]);
    // Signed for another path, or another relay.
    assert!(refused(&proof(&ours, "relay-a.test:8443", "/v1/pair", &asked), None, 2_000).contains("does not verify"));
    assert!(refused(&proof(&ours, "relay-b.test", "/v1/mint", &asked), None, 2_000).contains("does not verify"));
    assert!(
        refused(&proof(&ours, "relay-a.test:8443", "/v1/mint", &asked), Some("relay-b.test"), 2_000).contains("Host")
    );
    // Too late, and another relay's challenge.
    assert!(
        refused(&proof(&ours, "relay-a.test:8443", "/v1/mint", &asked), None, 1_000 + CHALLENGE_MS).contains("ended")
    );
    let other = relay(9).challenge(&whom);
    assert!(refused(&proof(&ours, "relay-a.test:8443", "/v1/mint", &other), None, 2_000).contains("not this relay's"));
}

/// A net of one member, the key of `seed`, as a binary answers for one.
struct OneMember(u8);

impl Members for OneMember {
    fn mints(&self, key: &PublicKey) -> Result<String, String> {
        match *key == Identity::from_seed(&[self.0; 32]).public() {
            true => Ok("the member lab of the net home (serial 2)".into()),
            false => Err(format!("the key {} is not a member of the net that this relay holds", key.fingerprint())),
        }
    }

    fn shown(&self) -> Result<String, String> {
        Ok("the members of the net home".into())
    }

    fn count(&self) -> usize {
        1
    }
}

#[test]
fn a_member_of_the_net_mints_and_a_stranger_hears_of_the_net_only_by_its_own_signature() {
    let (c, net) = (relay(4), OneMember(1));
    let whom = Whom { list: None, net: Some(&net) };
    let (ours, theirs) = (Identity::from_seed(&[1; 32]), Identity::from_seed(&[2; 32]));
    let asked = c.challenge(&whom);
    let body = proof(&ours, "relay-a.test:8443", "/v1/mint", &asked);
    let member = Some("the member lab of the net home (serial 2)".to_string());
    assert_eq!(c.prove(&whom, None, "/v1/mint", &body, 2_000), Proof::Key(ours.public(), member));
    // A stranger, by its own signature: the net's words, with its key.
    let asked = c.challenge(&whom);
    let refused = c.prove(&whom, None, "/v1/mint", &proof(&theirs, "relay-a.test:8443", "/v1/mint", &asked), 2_000);
    let print = theirs.public().fingerprint();
    assert!(matches!(&refused, Proof::Refused(w) if w.contains("not a member") && w.contains(&print)), "{refused:?}");
    // The member's key, with no signature of it: no word of the net.
    let mut forged: Value = serde_json::from_slice(&proof(&theirs, "relay-a.test:8443", "/v1/mint", &asked)).unwrap();
    forged["key"] = ours.public().hex().into();
    let refused = c.prove(&whom, None, "/v1/mint", forged.to_string().as_bytes(), 2_000);
    assert!(
        // Words with a space, which no fingerprint holds.
        matches!(&refused, Proof::Refused(w) if w.contains("does not verify") && !w.contains(" member")),
        "{refused:?}"
    );
}

#[test]
fn a_key_of_the_list_or_a_member_of_the_net_beside_it_mints_and_another_hears_both_refusals() {
    let (c, file, net) = (relay(4), list(), OneMember(3));
    let whom = Whom { list: Some(&file), net: Some(&net) };
    let proved = |seed: u8| {
        let asked = c.challenge(&whom);
        let key = Identity::from_seed(&[seed; 32]);
        c.prove(&whom, None, "/v1/mint", &proof(&key, "relay-a.test:8443", "/v1/mint", &asked), 2_000)
    };
    assert_eq!(proved(1), Proof::Key(Identity::from_seed(&[1; 32]).public(), None), "the list's key");
    assert!(matches!(proved(3), Proof::Key(_, Some(_))), "the net's member");
    let refused = match proved(2) {
        Proof::Refused(why) => why,
        other => panic!("{other:?}"),
    };
    assert!(refused.contains("not on this relay's list, and the key") && refused.contains("not a member"), "{refused}");
    // The keys that each one's share of the pairs counts.
    assert_eq!((whom.count(), Whom::list(&file).count()), (2, 1), "the list's key and the net's member");
    assert_eq!(Whom::list(&Text(None)).count(), 0, "a list that cannot be read");
    // A list that cannot be read names no file to the client.
    assert_eq!(Whom::list(&Text(None)).admits(&Identity::from_seed(&[1; 32]).public()), {
        Err("this relay cannot read its list of keys".to_string())
    });
}

#[test]
fn a_name_is_the_same_with_its_port_its_case_and_its_dot() {
    assert!(same_name("relay-a.test:8443", "relay-a.test"));
    assert!(same_name("Relay-A.test.", "relay-a.test"));
    assert!(same_name("[::1]:8443", "::1"));
    assert!(!same_name("relay-b.test", "relay-a.test"));
    assert!(
        ask_body("c1.x", 5).ends_with(r#""challenge":"c1.x","expires":5,"sign":"podssh relay key, version 1"}"#),
        "{}",
        ask_body("c1.x", 5)
    );
}
