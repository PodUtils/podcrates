//! The caller's words (PodUtils/podssh#428, ask 1), the owner's side (ask
//! 2) and the refusal of a signature made with a certificate (ask 3). Each
//! key is made from a made-up seed, so each signature is the same on each
//! run.

use base64::Engine;
use serde_json::{Value, json};
use ssh_key::certificate::{Builder, CertType};
use ssh_key::private::Ed25519Keypair;
use ssh_key::{HashAlg, LineEnding, PrivateKey, SshSig};

use super::{Doc, MAX_DOC, Member, PROGRAM, Program, member_value, sign};

/// The words of podssh, as its tests pin them.
const PODSSH: Program = Program { name: "podssh", update: "podssh update", clear: Some("podssh net policy clear") };
const ISSUED: i64 = 1_793_577_600;
const EXPIRES: i64 = 4_102_444_800;

fn key(seed: u8) -> PrivateKey {
    PrivateKey::from(Ed25519Keypair::from_seed(&[seed; 32]))
}

fn line(key: &PrivateKey) -> String {
    key.public_key().to_openssh().unwrap()
}

/// The armoured signature of `bytes` by `key` in the net's namespace.
fn signed(key: &PrivateKey, bytes: &[u8]) -> String {
    key.sign(sign::NAMESPACE, HashAlg::Sha512, bytes).unwrap().to_pem(LineEnding::LF).unwrap()
}

#[test]
fn the_refusals_of_the_form_and_of_requires_name_the_caller_s_program() {
    let owner = key(7);
    let doc = Doc::new("home", &line(&owner), ISSUED, EXPIRES, PODSSH).unwrap();
    let mut value: Value = serde_json::from_slice(&doc.to_bytes()).unwrap();
    value["requires"] = json!(["later"]);
    let bytes = format!("{value}\n").into_bytes();
    let requires =
        "the document requires \"later\", which this podssh does not read; podssh update, then take it again";
    assert_eq!(Doc::parse_as(&bytes, PODSSH).unwrap_err(), requires);
    let signature = signed(&owner, &bytes);
    assert_eq!(sign::verify_as(&bytes, signature.as_bytes(), PODSSH).unwrap_err(), requires);
    let whole = [&bytes[..], signature.as_bytes()].concat();
    assert_eq!(sign::verify_signed_as(&whole, PODSSH).unwrap_err(), requires);
    let default = "the document requires \"later\", which this program does not read; update it, then take it again";
    assert_eq!(sign::verify_signed(&whole).unwrap_err(), default);
    value["requires"] = json!([]);
    value["podssh-net"] = json!(2);
    let bytes = value.to_string().into_bytes();
    let form = "a document of the form 2, which this podssh does not read; podssh update";
    assert_eq!(Doc::parse_as(&bytes, PODSSH).unwrap_err(), form);
    let form = "a document of the form 2, which this program does not read; update it";
    assert_eq!(Doc::parse(&bytes).unwrap_err(), form);
    // The next document keeps the words of the program that read it.
    let next = doc.next_whole(ISSUED + 1, EXPIRES, |whole| {
        whole.insert("requires".into(), json!(["later"]));
    });
    assert_eq!(next.unwrap_err(), requires);
    assert_eq!((doc.program(), Doc::parse(&doc.to_bytes()).unwrap().program()), (PODSSH, PROGRAM));
}

#[test]
fn the_owner_writes_the_next_document_and_keeps_each_field_it_does_not_know() {
    let owner = key(7);
    let first = Doc::new("home", &line(&owner), ISSUED, EXPIRES, PODSSH).unwrap();
    let want = format!(
        "{{\"expires\":{EXPIRES},\"issued\":{ISSUED},\"members\":[],\"name\":\"home\",\"owner\":\"{}\",\
         \"podssh-net\":1,\"requires\":[],\"serial\":1}}\n",
        line(&owner)
    );
    assert_eq!(String::from_utf8(first.to_bytes()).unwrap(), want);
    assert!(Doc::new("home.example", &line(&owner), ISSUED, EXPIRES, PODSSH).unwrap_err().contains("is not a name"));
    // A field that this reader does not know stays in each next document.
    let later = first.next_whole(ISSUED + 1, EXPIRES, |whole| {
        whole.insert("later".into(), json!({"a later program's": 1}));
    });
    let later = later.unwrap();
    let lab = Member {
        name: "lab".into(),
        key: crate::KeyName::parse(&"21".repeat(32)).unwrap(),
        roles: vec!["node".into(), "exit".into()],
        tickets: [("iroh".to_string(), "made-up-ticket".to_string())].into(),
        routes: vec!["10.4.0.0/16".into()],
        relay: Some("relay.example".into()),
        shares: vec!["docs".into()],
        tunnel: Some("lab-tunnel".into()),
    };
    let bare = Member { name: "tv".into(), key: crate::KeyName::parse(&"31".repeat(32)).unwrap(), ..lab.clone() };
    let bare = Member { roles: vec!["node".into()], routes: vec![], relay: None, shares: vec![], tunnel: None, ..bare };
    let next = later.next(ISSUED + 2, EXPIRES, |list| list.extend([member_value(&lab), member_value(&bare)]));
    let next = next.unwrap();
    assert_eq!((next.serial, next.issued, next.members.len()), (3, ISSUED + 2, 2));
    assert_eq!((next.member("lab"), next.member("tv")), (Some(&lab), Some(&bare)));
    assert_eq!(next.field("later"), Some(&json!({"a later program's": 1})));
    let tv = member_value(&bare);
    assert_eq!(tv.as_object().unwrap().keys().collect::<Vec<_>>(), ["key", "name", "roles", "tickets"]);
    // The signed bytes read back as the same document, in the same words.
    let bytes = next.to_bytes();
    let signature = signed(&owner, &bytes);
    assert_eq!(signature, signed(&owner, &bytes), "an Ed25519 signature is the same on each run");
    let read = sign::verify_as(&bytes, signature.as_bytes(), PODSSH).unwrap();
    assert_eq!(read.doc, next);
    // A next document that is too large is refused, and the old one stays.
    let big = "x".repeat(MAX_DOC);
    let why = next.next_whole(ISSUED + 3, EXPIRES, |whole| {
        whole.insert("later".into(), json!(big));
    });
    assert!(why.unwrap_err().starts_with("the document would have "), "too large");
}

/// The SSHSIG of `bytes` by `owner`, with the certificate that `ca` gave
/// `owner` in place of the plain key, as `ssh-keygen -Y sign -f CERT` makes
/// it.
fn signed_with_certificate(owner: &PrivateKey, ca: &PrivateKey, bytes: &[u8]) -> String {
    let mut builder = Builder::new([1u8; 32], owner.public_key().key_data().clone(), 0, u64::MAX).unwrap();
    builder.cert_type(CertType::User).unwrap().key_id("owner").unwrap().all_principals_valid().unwrap();
    let cert = builder.sign(ca).unwrap();
    let plain: SshSig = owner.sign(sign::NAMESPACE, HashAlg::Sha512, bytes).unwrap();
    let blob = ssh_key::encoding::Encode::encode_vec(&plain).unwrap();
    // The magic and the version, the key's blob with its length, the rest.
    let key_len = u32::from_be_bytes(blob[10..14].try_into().unwrap()) as usize;
    let cert = ssh_key::encoding::Encode::encode_vec(&cert).unwrap();
    let length = u32::try_from(cert.len()).unwrap().to_be_bytes();
    let blob = [&blob[..10], &length[..], &cert[..], &blob[14 + key_len..]].concat();
    let body = base64::engine::general_purpose::STANDARD.encode(blob);
    let lines: Vec<&str> = body.as_bytes().chunks(70).map(|c| std::str::from_utf8(c).unwrap()).collect();
    format!("-----BEGIN SSH SIGNATURE-----\n{}\n-----END SSH SIGNATURE-----\n", lines.join("\n"))
}

#[test]
fn a_signature_made_with_a_certificate_is_refused_with_its_own_cause() {
    let (owner, ca) = (key(7), key(9));
    let doc = Doc::new("home", &line(&owner), ISSUED, EXPIRES, PODSSH).unwrap();
    let bytes = doc.to_bytes();
    let armour = signed_with_certificate(&owner, &ca, &bytes);
    assert_eq!(armour, signed_with_certificate(&owner, &ca, &bytes), "the same bytes on each run");
    let why = sign::verify(&bytes, armour.as_bytes()).unwrap_err();
    assert_eq!(why, "the document is signed with a certificate; a net's owner signs with a plain key");
    let why = sign::check_owner(&bytes, armour.as_bytes(), &line(&owner), sign::NAMESPACE, "the token").unwrap_err();
    assert_eq!(why, "the token is signed with a certificate; a net's owner signs with a plain key");
    // The plain key's own signature of the same bytes holds.
    assert!(sign::verify(&bytes, signed(&owner, &bytes).as_bytes()).is_ok());
}
