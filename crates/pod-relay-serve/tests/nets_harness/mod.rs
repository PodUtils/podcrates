//! The nets of a relay for the tests: lists that an OpenSSH key signs, as
//! podssh signs them; a road that keeps nets in a directory; the requests of
//! a key, raw, as a client that `pod-relay` did not shape sends them; and
//! the sockets of a node and of a member's leg.

// Each test binary uses a part of it.
#![allow(dead_code)]

#[path = "../reverse_harness/mod.rs"]
pub mod reverse_harness;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use pod_core::NoEvents;
use pod_identity::Identity;
use pod_relay_core::ssh::nets::index::{Index, Listed};
use pod_relay_core::ssh::nets::record::Put;
use pod_relay_core::ssh::nets::{Ask, Key, OwnerId, path, sshsig};
use pod_relay_serve::ssh::nets::Limits;
use pod_relay_serve::ssh::state::State;
use pod_relay_serve::ssh::{Ssh, now_ms};
use pod_ws::session::RelaySession;
use reverse_harness::{LIMIT, Role, next_text};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;

/// The close of what a key that left had opened.
pub const GONE: (Option<u16>, &str) = (Some(1008), "not a member of the net");

/// The seeds of the keys of the tests.
pub const OWNER: u8 = 0x5a;
pub const OTHER: u8 = 0x5b;
pub const LAPTOP: u8 = 1;
pub const LAB: u8 = 2;
pub const PHONE: u8 = 3;

/// The key of a machine.
pub fn machine(seed: u8) -> Identity {
    Identity::from_seed(&[seed; 32])
}

pub fn key(seed: u8) -> Key {
    machine(seed).public().0
}

pub fn owner_id(seed: u8) -> OwnerId {
    OwnerId::of(&key(seed))
}

/// The put of `index`, signed by the OpenSSH key of `seed` in `namespace`.
pub fn signed(seed: u8, index: &Index, body: Option<Vec<u8>>, namespace: &str) -> Put {
    let owner = ssh_key::PrivateKey::from(ssh_key::private::Ed25519Keypair::from_seed(&[seed; 32]));
    let index = index.to_text();
    let signature = owner.sign(namespace, ssh_key::HashAlg::Sha512, index.as_bytes()).unwrap();
    let armour = signature.to_pem(ssh_key::LineEnding::LF).unwrap();
    Put { index, signature: sshsig::unarmour(&armour).expect("the armour of OpenSSH"), body }
}

/// The list of `serial` that the owner of `seed` signs for 90 days, with the
/// machines of `members` and `body`.
pub fn list_with(seed: u8, serial: u64, members: &[u8], body: &[u8]) -> Put {
    list_at(seed, serial, members, body, now_ms() / 1000)
}

/// [`list_with`] of an owner that signed at `issued`, in seconds.
pub fn list_at(seed: u8, serial: u64, members: &[u8], body: &[u8], issued: u64) -> Put {
    let listed = Listed {
        expires: issued + 90 * 86_400,
        body: Sha256::digest(body).into(),
        size: body.len() as u64,
        members: members.iter().map(|seed| key(*seed)).collect(),
    };
    let index = Index { owner: key(seed), serial, issued, list: Some(listed) };
    signed(seed, &index, Some(body.to_vec()), sshsig::NAMESPACE)
}

pub fn list(seed: u8, serial: u64, members: &[u8]) -> Put {
    list_with(seed, serial, members, b"the document of podssh")
}

pub fn deletion(seed: u8, serial: u64) -> Put {
    let index = Index { owner: key(seed), serial, issued: now_ms() / 1000, list: None };
    signed(seed, &index, None, sshsig::NAMESPACE)
}

/// A private directory of a test, which goes with it.
pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new(name: &str) -> Dir {
        let dir = std::env::temp_dir().join(format!("pod-relay-serve-nets-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        pod_core::files::private_dir(&dir).unwrap();
        Dir(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Give `ssh` the pairs and the nets of the directory `dir`.
pub fn keep_in(ssh: &mut Ssh, dir: &Path) -> Result<(), String> {
    let state = State::open(dir, Arc::new(NoEvents))?;
    let (pairs, held) = state.read(ssh.pairs.session_bytes(), Some((Limits::default(), None)), now_ms())?;
    (ssh.pairs, ssh.nets) = (Arc::new(pairs), held);
    ssh.names = vec!["127.0.0.1".to_string()];
    Ok(())
}

/// The road that keeps nets in `dir`.
pub async fn relay(dir: &Dir) -> Role {
    Role::shaped(|ssh| keep_in(ssh, &dir.0).expect("the state")).await
}

/// `POST path` with `body`: the status and the JSON of the answer.
pub async fn post(role: &Role, path: &str, body: &Value) -> (u16, Value) {
    let (status, text) = role.http_body("POST", path, None, &body.to_string()).await;
    (status, serde_json::from_str(&text).unwrap_or(Value::String(text)))
}

/// Put `list` for the owner of `seed`.
pub async fn put(role: &Role, seed: u8, list: &Put) -> (u16, Value) {
    post(role, &path(&owner_id(seed), &Ask::Put), &list.json()).await
}

/// Put `list`, which the road takes.
pub async fn taken(role: &Role, seed: u8, list: &Put) {
    let (status, answer) = put(role, seed, list).await;
    assert_eq!((status, &answer["changed"]), (200, &json!(true)), "{answer}");
}

/// The proof of the key of `seed` for `challenge` at `path`, with the fields
/// of `extra`.
pub fn proof(seed: u8, path: &str, challenge: &str, extra: &Value) -> Value {
    let proof = pod_relay::keyed::proof(&machine(seed), "127.0.0.1", path, challenge);
    let mut body: Value = serde_json::from_slice(&proof).unwrap();
    body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    body
}

/// What the machine of `seed` asks in the net of the owner of `net`, with no
/// challenge of before.
pub async fn ask(role: &Role, net: u8, ask: Ask, seed: u8, extra: Value) -> (u16, Value) {
    let path = path(&owner_id(net), &ask);
    let (status, asked) = post(role, &path, &json!({})).await;
    assert_eq!(status, 401, "a challenge: {asked}");
    let challenge = asked["challenge"].as_str().expect("a challenge");
    post(role, &path, &proof(seed, &path, challenge, &extra)).await
}

/// The status and the code of an answer.
pub fn code(answer: &(u16, Value)) -> (u16, &str) {
    (answer.0, answer.1["code"].as_str().unwrap_or("no code"))
}

/// The node of the machine of `seed` in the net of the owner of `net`: its
/// pair, and its socket past the `hello`.
pub async fn node(role: &Role, net: u8, seed: u8) -> (Value, RelaySession<TcpStream>) {
    let (status, pair) = ask(role, net, Ask::Pair, seed, json!({})).await;
    assert_eq!(status, 200, "{pair}");
    let socket = join(role, &pair).await;
    (pair, socket)
}

/// The socket of the node of `pair`, past its `hello`, which offers no token
/// of one leg.
pub async fn join(role: &Role, pair: &Value) -> RelaySession<TcpStream> {
    let (name, token) = (pair["name"].as_str().unwrap(), pair["node_token"].as_str().unwrap());
    let node = role.socket(&format!("/v1/node/{name}"), token).await.expect("the node's socket");
    let hello = next_text(&node).await;
    assert_eq!((&hello["type"], &hello["legTokens"]), (&json!("hello"), &Value::Null), "{hello}");
    node
}

/// A leg of the machine of `seed` to the node of the machine of `to`, which
/// `node` readied: the member's socket, and the id of its session.
pub async fn leg(
    role: &Role,
    net: u8,
    seed: u8,
    to: u8,
    node: &RelaySession<TcpStream>,
) -> (RelaySession<TcpStream>, String) {
    let (status, drawn) = ask(role, net, Ask::Leg(key(to)), seed, json!({})).await;
    assert_eq!(status, 200, "{drawn}");
    let (name, token) = (drawn["name"].as_str().unwrap(), drawn["token"].as_str().unwrap());
    let member = role.socket(&format!("/v1/connect/{name}"), token).await.expect("the member's leg");
    let open = next_text(node).await;
    assert_eq!(open["type"], "open", "with no \"spent\" before it: {open}");
    let id = open["id"].as_str().expect("an id").to_string();
    node.send_text(&json!({ "type": "ready", "id": id }).to_string()).await.unwrap();
    assert_eq!(next_text(&member).await["type"], "ready");
    (member, id)
}

/// A byte string goes from `member` to `node` in the session `id`, and one
/// comes back.
pub async fn carries(member: &RelaySession<TcpStream>, node: &RelaySession<TcpStream>, id: &str) {
    member.send_binary(b"to the node").await.unwrap();
    let up = tokio::time::timeout(LIMIT, node.read_frame()).await.expect("in time").expect("a frame");
    assert_eq!(up.payload, [id.as_bytes(), b"to the node"].concat());
    node.send_binary(&[id.as_bytes(), b"to the member"].concat()).await.unwrap();
    let down = tokio::time::timeout(LIMIT, member.read_frame()).await.expect("in time").expect("a frame");
    assert_eq!(down.payload, b"to the member");
}
