//! The meeting point of iroh at the host of the ssh road (podssh's
//! `serve/meet_iroh.rs`, its admission by the keys of the mint; the test of
//! `relay_meet.rs` with a mint for keys): where the road mints for the keys
//! of a list, two endpoints of listed keys meet through the daemon with a
//! live `iroh` token, and an endpoint of a key off the list gets iroh's
//! denial `not authorized` after its handshake, with the same token. A key
//! added to the list counts at its next connection, with no restart.

mod common;

use common::{daemon_with, iroh_client, iroh_token, reach};
use iroh::SecretKey;
use pod_derp::server::Admission;
use pod_identity::PublicKey;
use pod_relay_serve::ssh::Mint;
use pod_relay_serve::ssh::keys::List;

/// The key of `pod-identity` of an iroh endpoint of `seed`.
fn key_of(seed: u8) -> PublicKey {
    PublicKey(*SecretKey::from_bytes(&[seed; 32]).public().as_bytes())
}

/// A list of the keys of `seeds`, one fingerprint on each line.
fn list(path: &std::path::Path, seeds: &[u8]) {
    let lines: String = seeds.iter().map(|seed| format!("{} the key {seed}\n", key_of(*seed).fingerprint())).collect();
    std::fs::write(path, lines).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn iroh_admits_the_endpoints_of_the_keys_that_the_mint_admits() {
    let dir = std::env::temp_dir().join(format!("pod-relay-serve-meet-iroh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("allow");
    list(&path, &[21, 22]);
    let running = daemon_with(Admission::Open, 64, Mint::Keys(List::File(path.clone()))).await;
    let token = iroh_token();
    let mut a = iroh_client(&running, 21, &token).await.expect("a listed key");
    let mut b = iroh_client(&running, 22, &token).await.expect("a listed key");
    let (a_id, b_id) = (SecretKey::from_bytes(&[21; 32]).public(), SecretKey::from_bytes(&[22; 32]).public());
    reach(&mut a, &mut b, b_id, a_id).await;
    let Err(refused) = iroh_client(&running, 23, &token).await else { panic!("a key off the list came in") };
    assert!(refused.contains("not authorized"), "{refused}");
    // The list is read again for each client.
    list(&path, &[21, 22, 23]);
    iroh_client(&running, 23, &token).await.expect("a key added to the list");
    let _ = std::fs::remove_dir_all(&dir);
}
