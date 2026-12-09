//! The mint for keys at the road, as podssh's tests of its relay role run
//! it: a mint or a pair of the contract's `{}` gets `401` and a challenge;
//! the key's proof of it, as `pod-relay`'s client signs it, gets the token or
//! the pair, once; a key off the list gets `403` with its own words; and a
//! key past its share of the table of pairs hears its own count and share,
//! while each other key still pairs.

mod reverse_harness;

use std::path::PathBuf;
use std::sync::Arc;

use pod_identity::Identity;
use pod_relay_serve::ssh::{Mint, reverse};
use reverse_harness::Role;
use ssh_harness::{greeting, next};

#[path = "ssh_harness/mod.rs"]
mod ssh_harness;

/// A list of the keys of `seeds`, in a private scratch file that goes when
/// the test ends, pass or fail.
struct Keys {
    dir: PathBuf,
    path: PathBuf,
}

impl Keys {
    fn of(seeds: &[u8], name: &str) -> Keys {
        let dir = std::env::temp_dir().join(format!("pod-relay-serve-{name}-{}", std::process::id()));
        pod_core::files::private_dir(&dir).unwrap();
        let path = dir.join("allow");
        let print = |seed: u8| Identity::from_seed(&[seed; 32]).public().fingerprint();
        let lines: String = seeds.iter().map(|&seed| format!("{} the key of seed {seed}\n", print(seed))).collect();
        std::fs::write(&path, lines).unwrap();
        Keys { dir, path }
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `POST path` by the key of `seed`, as `pod-relay`'s client sends it to a
/// road that mints for keys: the contract's `{}`, then the key's proof of
/// the road's challenge, signed for the `Host` that it sends. The status and
/// the body of the proof's answer, and the proof.
async fn by_key(role: &Role, path: &str, seed: u8) -> (u16, String, String) {
    let (status, body) = role.http_body("POST", path, None, "{}").await;
    assert_eq!(status, 401, "a challenge: {body}");
    let asked: serde_json::Value = serde_json::from_str(&body).expect("the challenge's JSON");
    assert_eq!(asked["sign"], "podssh relay key, version 1", "{body}");
    let challenge = asked["challenge"].as_str().expect("a challenge");
    let proof = pod_relay::keyed::proof(&Identity::from_seed(&[seed; 32]), "127.0.0.1", path, challenge);
    let proof = String::from_utf8(proof).unwrap();
    let (status, body) = role.http_body("POST", path, None, &proof).await;
    (status, body, proof)
}

/// `POST /v1/pair` by the key of `seed`: the status and the body.
async fn pair_by_key(role: &Role, seed: u8) -> (u16, String) {
    let (status, body, _) = by_key(role, "/v1/pair", seed).await;
    (status, body)
}

/// A road that mints for three keys, with a table of 6 places, keeps one
/// for each: the first key pairs past its own, then meets its share in
/// words that name its own count and share and no other key; each other key
/// still pairs; then the table is full, in the table's own words.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_key_past_its_share_hears_its_own_words_and_each_other_key_still_pairs() {
    let list = Keys::of(&[1, 2, 3], "share");
    let role = Role::shaped(|ssh| {
        ssh.mint = Mint::Keys(list.path.clone().into());
        ssh.pairs = Arc::new(reverse::Pairs::in_memory().with_room(6));
    })
    .await;
    let mut made = 0;
    let (status, body) = loop {
        let (status, body) = pair_by_key(&role, 1).await;
        if status != 200 {
            break (status, body);
        }
        made += 1;
        assert!(made <= 6, "the table's bound held nothing back");
    };
    assert_eq!((status, made), (429, 4), "{body}");
    assert_eq!(body.trim_end(), "/v1/pair: this key holds 4 pairs, past its share of 1 while others wait");
    for seed in [2, 3] {
        let print = Identity::from_seed(&[seed; 32]).public().fingerprint();
        assert!(!body.contains(&print), "another key's name: {body}");
    }
    assert!(role.said("/v1/pair: a key past its share of 1 pairs"), "{:?}", role.events.lock().unwrap());
    for seed in [2, 3] {
        let (status, body) = pair_by_key(&role, seed).await;
        assert_eq!(status, 200, "the reserve of the key of seed {seed}: {body}");
    }
    let (status, body) = pair_by_key(&role, 3).await;
    assert_eq!((status, body.trim_end()), (429, "/v1/pair: this relay keeps 6 pairs already"));
}

/// A key of the list mints a token that opens the forward road, and its
/// proof is taken once; a key off the list hears why in its own words, and
/// a pair of a body that is no object is `400`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_key_of_the_list_mints_once_by_its_proof_and_another_key_is_refused() {
    const LINE: &str = "SSH-2.0-keyed\r\n";
    let target = greeting(LINE).await;
    let list = Keys::of(&[1], "mint");
    let role = Role::shaped(|ssh| {
        ssh.mint = Mint::Keys(list.path.clone().into());
        ssh.policy.private = true;
        ssh.forward = vec![ssh_harness::secret()];
    })
    .await;
    let (status, body, proof) = by_key(&role, "/v1/mint", 1).await;
    assert_eq!(status, 200, "{body}");
    let doc: serde_json::Value = serde_json::from_str(&body).unwrap();
    let token = doc["token"].as_str().expect("a token");
    let session = role.socket(&format!("/connect/127.0.0.1/{target}"), token).await.expect("the key's token");
    assert_eq!(next(&session).await, Some((pod_ws::frame::OPCODE_BINARY, LINE.as_bytes().to_vec())));
    let print = Identity::from_seed(&[1; 32]).public().fingerprint();
    assert!(role.said(&format!("/v1/mint: the key {print}")), "{:?}", role.events.lock().unwrap());
    // The same proof again: its challenge was taken.
    let (status, body) = role.http_body("POST", "/v1/mint", None, &proof).await;
    assert_eq!((status, body.trim_end()), (403, "/v1/mint: this challenge was answered before; ask again"));
    // A key off the list.
    let (status, body, _) = by_key(&role, "/v1/mint", 2).await;
    let theirs = Identity::from_seed(&[2; 32]).public().fingerprint();
    assert_eq!(
        (status, body.trim_end()),
        (403, format!("/v1/mint: the key {theirs} is not on this relay's list").as_str())
    );
    // A pair of a body that is no object.
    let (status, body) = role.http_body("POST", "/v1/pair", None, "[]").await;
    assert_eq!((status, body.trim_end()), (400, "/v1/pair: the body is {} or nothing"));
}
