//! The list of deployments that the road signs (podssh's `--deployment`):
//! `/relays.json` carries it as `signed`, which `pod-relay`'s client reads
//! and verifies by the road's key, with each deployment in order; a road
//! with no list carries none.

mod ssh_harness;

use std::sync::Arc;

use pod_identity::Identity;
use pod_relay::pool::signed::{self, Signed, Signer};
use ssh_harness::{Role, relays};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relays_json_carries_the_signed_list_that_a_client_verifies_by_the_road_s_key() {
    let identity = Identity::from_seed(&[7; 32]);
    let key = identity.public();
    let deployments = vec![
        signed::parse_deployment("backup=relay-b.test:8443,relay-c.test").unwrap(),
        signed::parse_deployment("lab=relay-d.test").unwrap(),
    ];
    let signer = Signer::new(identity, deployments.clone()).unwrap();
    let role = Role::start(move |ssh| ssh.signed = Some(Arc::new(signer))).await;
    let doc = relays(&role).await;
    let read = Signed::of_body(doc.to_string().as_bytes()).expect("a signed list").expect("its form");
    assert_eq!(read.key, key, "signed by the road's key");
    let list = signed::verified(&read).expect("its signature verifies");
    assert_eq!(list.deployments, deployments, "each deployment, in order");
    // The list of the day is signed once: the next document carries the same.
    assert_eq!(relays(&role).await["signed"], doc["signed"]);
    let plain = Role::start(|_| {}).await;
    assert!(relays(&plain).await.get("signed").is_none(), "a road with no list carries none");
}
