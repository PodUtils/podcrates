//! The mint for the members of a net (podssh's `serve_net`, `--mint net`):
//! the road mints, and makes pairs, for the members of the net's document
//! of its file, each by its key's signature of the road's challenge. The
//! owner signs the net with its OpenSSH key, and the road reads it for each
//! request: a member mints and pairs; a stranger gets `403` that names its
//! key and not the net; the owner removes the member, and the next
//! document's serial refuses it.

mod reverse_harness;

use std::path::PathBuf;
use std::sync::Arc;

use pod_identity::Identity;
use pod_relay_serve::ssh::Mint;
use pod_relay_serve::ssh::keys::{Members, NetFile};
use reverse_harness::Role;
use reverse_harness::ssh_harness;
use serde_json::json;

/// The owner's key, as `ssh-keygen -t ed25519` makes one.
fn owner() -> ssh_key::PrivateKey {
    ssh_key::PrivateKey::from(ssh_key::private::Ed25519Keypair::from_seed(&[0x5a; 32]))
}

/// The signed form of the net home of `serial`, with the members of `keys`
/// (a name and a seed), as `podssh net` writes and signs it.
fn signed(serial: u64, keys: &[(&str, u8)]) -> Vec<u8> {
    let owner = owner();
    let members: Vec<_> = keys
        .iter()
        .map(|(name, seed)| json!({"name": name, "key": Identity::from_seed(&[*seed; 32]).public().hex(), "roles": ["node"], "tickets": {}}))
        .collect();
    let doc = json!({
        "podssh-net": 1, "name": "home", "serial": serial, "issued": 1_793_577_600, "expires": 4_102_444_800_i64,
        "owner": owner.public_key().to_openssh().unwrap(), "members": members, "requires": [],
    });
    let mut bytes = doc.to_string().into_bytes();
    bytes.push(b'\n');
    let signature = owner.sign("podssh-net", ssh_key::HashAlg::Sha512, &bytes).unwrap();
    [bytes, signature.to_pem(ssh_key::LineEnding::LF).unwrap().into_bytes()].concat()
}

/// The net's file in a private scratch directory that goes when the test
/// ends, pass or fail.
struct Held {
    dir: PathBuf,
    path: PathBuf,
}

impl Held {
    fn new(name: &str) -> Held {
        let dir = std::env::temp_dir().join(format!("pod-relay-serve-{name}-{}", std::process::id()));
        pod_core::files::private_dir(&dir).unwrap();
        let path = dir.join("net.doc");
        Held { dir, path }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `POST path` by the key of `seed`, as `pod-relay`'s client sends it: the
/// contract's `{}`, then the key's proof of the road's challenge.
async fn by_key(role: &Role, path: &str, seed: u8) -> (u16, String) {
    let (status, body) = role.http_body("POST", path, None, "{}").await;
    assert_eq!(status, 401, "a challenge: {body}");
    let asked: serde_json::Value = serde_json::from_str(&body).expect("the challenge's JSON");
    let challenge = asked["challenge"].as_str().expect("a challenge");
    let proof = pod_relay::keyed::proof(&Identity::from_seed(&[seed; 32]), "127.0.0.1", path, challenge);
    role.http_body("POST", path, None, &String::from_utf8(proof).unwrap()).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_relay_that_mints_for_the_net_takes_its_members_and_a_member_removed_is_refused() {
    let held = Held::new("serve-net");
    std::fs::write(&held.path, signed(2, &[("laptop", 0x61)])).unwrap();
    let net = Arc::new(NetFile::new(&held.path, None));
    let started = net.shown().unwrap();
    assert!(started.starts_with("the members of the net home (serial 2, 1 member"), "{started}");
    let role = Role::shaped(|ssh| {
        ssh.mint = Mint::Net(net, None);
        ssh.forward = vec![ssh_harness::secret()];
    })
    .await;
    let (member, stranger) = (Identity::from_seed(&[0x61; 32]), Identity::from_seed(&[0x62; 32]));

    // The member mints, and makes a pair.
    let (status, body) = by_key(&role, "/v1/mint", 0x61).await;
    assert_eq!(status, 200, "{body}");
    let (status, body) = by_key(&role, "/v1/pair", 0x61).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("node_token"), "{body}");
    // A stranger: 403, which names its key and the serial, never the net.
    let (status, text) = by_key(&role, "/v1/mint", 0x62).await;
    assert_eq!(status, 403, "a stranger minted: {text}");
    assert!(text.contains(&stranger.public().fingerprint()) && text.contains("not a member"), "{text}");
    // Words with a space, which no fingerprint holds.
    assert!(text.contains("(serial 2)") && !text.contains(" home") && !text.contains(" laptop"), "{text}");

    // The owner removes the member: from the next serial on, it mints no more.
    std::fs::write(&held.path, signed(3, &[])).unwrap();
    let (status, text) = by_key(&role, "/v1/mint", 0x61).await;
    assert_eq!(status, 403, "a member removed: {text}");
    assert!(text.contains("not a member") && text.contains("(serial 3)"), "{text}");
    let print = member.public().fingerprint();
    assert!(
        role.said(&format!("/v1/mint: the key {print}, the member laptop of the net home (serial 2)")),
        "{:?}",
        role.events.lock().unwrap()
    );
    assert!(role.said(&format!("/v1/pair: the key {print}, the member laptop")), "{:?}", role.events.lock().unwrap());
}
