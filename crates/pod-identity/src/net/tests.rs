//! The net's document and its signature, against the signatures of
//! OpenSSH's `ssh-keygen -Y sign` (OpenSSH_9.6p1) over `testdata/net.json`
//! (podssh's own vectors): by its owner in the namespace `podssh-net`
//! (`net.json.sig`), by another key (`by-other.sig`), and by its owner in
//! the namespace `file` (`wrong-namespace.sig`). `ssh-keygen -Y verify`
//! takes the first alone.

use serde_json::{Value, json};

use super::policy::{self, Want};
use super::{Doc, MAX_DOC, check_name, sign};

const DOC: &[u8] = include_bytes!("testdata/net.json");
const SIG: &[u8] = include_bytes!("testdata/net.json.sig");
const BY_OTHER: &[u8] = include_bytes!("testdata/by-other.sig");
const WRONG_NAMESPACE: &[u8] = include_bytes!("testdata/wrong-namespace.sig");
const OWNER: &str = include_str!("testdata/owner.pub");
const OTHER: &str = include_str!("testdata/other.pub");

/// The fingerprint of `testdata/owner.pub`, as `ssh-keygen -Y verify` said it.
const OWNER_PRINT: &str = "SHA256:zbnY6ML2GQd70sbSPxZeNAEroWGl/t+oaOhgQqrc/no";

/// A first document of the owner of `testdata/owner.pub`, as JSON.
fn first() -> Value {
    json!({
        "podssh-net": 1, "name": "home", "serial": 1, "issued": 1_793_577_600, "expires": 4_102_444_800_i64,
        "owner": OWNER.trim(), "members": [], "requires": [],
    })
}

#[test]
fn a_document_that_openssh_signed_is_read_as_its_owner_wrote_it() {
    let signed = sign::verify(DOC, SIG).expect("OpenSSH's signature holds");
    let doc = &signed.doc;
    assert_eq!((doc.name.as_str(), doc.serial, doc.issued, doc.expires), ("home", 3, 1_793_577_600, 4_102_444_800));
    assert_eq!(doc.owner, OWNER.trim());
    assert_eq!(sign::owner_fingerprint(&doc.owner), OWNER_PRINT);
    let lab = doc.member("lab").expect("lab");
    assert_eq!(lab.key.fingerprint().len(), OWNER_PRINT.len());
    assert!(lab.has_role("node") && !lab.has_role("exit"));
    let laptop = doc.member("laptop").expect("laptop");
    assert!(laptop.key.fingerprint().starts_with("SHA256:"), "a member named by its fingerprint");
    assert!(laptop.has_role("exit"));
    assert!(doc.members.iter().all(|m| m.relay.is_none()));
    assert_eq!(doc.field("requires"), Some(&json!([])));
    // The signed form is the bytes, then the armour, and reads back whole.
    let again = sign::verify_signed(&signed.to_bytes()).expect("the signed form");
    assert_eq!((again.bytes.as_slice(), again.doc.serial), (DOC, 3));
}

#[test]
fn another_key_another_namespace_and_a_changed_byte_are_refused() {
    let why = sign::verify(DOC, BY_OTHER).unwrap_err();
    assert!(why.contains("not by its owner") && why.contains(OWNER_PRINT), "{why}");
    let why = sign::verify(DOC, WRONG_NAMESPACE).unwrap_err();
    assert_eq!(why, "Couldn't verify signature: namespace does not match");
    let mut changed = DOC.to_vec();
    let at = changed.iter().position(|&b| b == b'3').expect("the serial");
    changed[at] = b'9';
    let why = sign::verify(&changed, SIG).unwrap_err();
    assert_eq!(why, "Signature verification failed: incorrect signature");
    assert!(sign::verify_signed(DOC).unwrap_err().contains("no signature after the document"));
    assert!(sign::verify(DOC, b"not armour").unwrap_err().starts_with("Couldn't parse signature: "));
    assert_ne!(OTHER.trim(), OWNER.trim());
}

#[test]
fn a_part_that_this_reader_does_not_know_is_kept_or_refused_as_it_asks() {
    let mut value = first();
    value["later"] = json!({"rules": ["a later podssh's"]});
    let doc = Doc::parse(value.to_string().as_bytes()).expect("an unknown field is kept, not refused");
    assert_eq!(doc.field("later").unwrap()["rules"][0], "a later podssh's");
    value["requires"] = json!(["later"]);
    let why = Doc::parse(value.to_string().as_bytes()).unwrap_err();
    assert!(why.contains("requires \"later\"") && why.contains("update it"), "{why}");
    // The policy is a part that this reader reads.
    value["requires"] = json!(["policy"]);
    value["policy"] = json!({"rules": []});
    assert!(Doc::parse(value.to_string().as_bytes()).unwrap().policy.is_some_and(|p| p.rules.is_empty()));
    value["requires"] = json!([]);
    value["podssh-net"] = json!(2);
    assert!(Doc::parse(value.to_string().as_bytes()).unwrap_err().contains("form 2"));
}

#[test]
fn a_document_with_a_fault_is_refused_with_its_reason() {
    let base = first();
    let member = |name: &str, key: &str| json!({"name": name, "key": key, "roles": ["node"]});
    let cases: Vec<(&str, Value)> = vec![
        ("serial is 0", json!({"serial": 0})),
        ("ends before", json!({"expires": 1})),
        ("not a name", json!({"name": "home.example"})),
        ("two members are named", json!({"members": [member("a", &"ab".repeat(32)), member("a", &"cd".repeat(32))]})),
        ("the key of another", json!({"members": [member("a", &"ab".repeat(32)), member("b", &"ab".repeat(32))]})),
        ("not a key", json!({"members": [member("a", "nope")]})),
        ("owner's key", json!({"owner": "ssh-ed25519 nope"})),
        ("\"tickets\" is not an object", json!({"members": [{"name": "a", "key": "ab".repeat(32), "tickets": []}]})),
        ("rule 1 is not an object", json!({"policy": {"rules": [1]}})),
    ];
    for (says, change) in cases {
        let mut value = base.clone();
        for (field, v) in change.as_object().unwrap() {
            value[field] = v.clone();
        }
        let why = Doc::parse(value.to_string().as_bytes()).unwrap_err();
        assert!(why.contains(says), "{says}: {why}");
    }
    assert!(Doc::parse(b"[]").is_err() && Doc::parse(b"not json").is_err());
    assert!(Doc::parse(&vec![b' '; MAX_DOC + 1]).unwrap_err().contains("more than"));
}

#[test]
fn names_have_no_dot_and_each_refusal_says_its_cause() {
    for good in ["lab", "web-01", "a_b", "X"] {
        assert!(check_name(good).is_ok(), "{good}");
    }
    let long = "x".repeat(64);
    for (bad, says) in [
        ("", "it is empty"),
        ("-lab", "it begins with '-'"),
        ("lab.example", "'.' is not allowed"),
        ("a b", "' ' is not allowed"),
        (long.as_str(), "it has 64 characters, 63 at most"),
    ] {
        let why = check_name(bad).unwrap_err();
        assert!(why.contains("is not a name") && why.contains(says), "{bad:?}: {why}");
    }
}

#[test]
fn a_relay_s_mint_is_reached_by_star_and_relay_words_alone() {
    let mut value = first();
    value["members"] = json!([
        {"name": "lab", "key": "21".repeat(32), "roles": ["node"]},
        {"name": "laptop", "key": "31".repeat(32), "roles": ["node"]},
        {"name": "phone", "key": "41".repeat(32), "roles": ["node"]},
        {"name": "tv", "key": "51".repeat(32), "roles": ["node"]},
    ]);
    value["policy"] = json!({
        "tags": {"mobile": ["phone"]},
        "rules": [
            {"from": ["laptop"], "to": ["relay:lab", "lab", "exit:*", "10.0.0.0/8"]},
            {"from": ["tag:mobile"], "to": ["relay:*"], "note": "phones mint anywhere"},
            {"from": ["tv"], "to": ["*"], "when": "later"},
        ],
    });
    let doc = Doc::parse(value.to_string().as_bytes()).unwrap();
    let at = |name: &str, want| policy::check(&doc, doc.member(name).unwrap(), want);
    assert!(at("laptop", Want::Relay(Some("lab"))).is_ok(), "laptop at lab's relay");
    let refused = at("laptop", Want::Relay(None)).unwrap_err();
    assert_eq!(refused, "no rule of the net home's policy (serial 1) lets laptop reach relay:*");
    let phone = at("phone", Want::Relay(None)).unwrap();
    assert_eq!(phone, "rule 2 of the net home's policy (serial 1): from tag:mobile to relay:* (phones mint anywhere)");
    // A field that this reader does not read allows nothing.
    assert!(at("tv", Want::Relay(None)).is_err());
    assert!(at("lab", Want::Relay(Some("lab"))).is_err(), "no rule is from lab");
    value.as_object_mut().unwrap().remove("policy");
    let open = Doc::parse(value.to_string().as_bytes()).unwrap();
    let words = policy::check(&open, open.member("tv").unwrap(), Want::Relay(None)).unwrap();
    assert_eq!(words, "the net home has no policy, so each member reaches each");
}

#[test]
fn a_key_of_ssh_key_signs_a_document_that_reads_back() {
    let key = ssh_key::PrivateKey::from(ssh_key::private::Ed25519Keypair::from_seed(&[7; 32]));
    let mut value = first();
    value["owner"] = json!(key.public_key().to_openssh().unwrap());
    let mut bytes = value.to_string().into_bytes();
    bytes.push(b'\n');
    let signature = key.sign(sign::NAMESPACE, ssh_key::HashAlg::Sha512, &bytes).unwrap();
    let armour = signature.to_pem(ssh_key::LineEnding::LF).unwrap();
    let signed = sign::verify_signed(&[&bytes[..], armour.as_bytes()].concat()).unwrap();
    assert_eq!(signed.doc.name, "home");
    // The owner of the vectors did not sign this one.
    value["owner"] = json!(OWNER.trim());
    let why = sign::verify(value.to_string().as_bytes(), armour.as_bytes()).unwrap_err();
    assert!(why.contains(&format!("not by its owner {OWNER_PRINT}")), "{why}");
}
