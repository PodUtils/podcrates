//! The warm record path must make no blocking system call.

use std::time::Instant;

use pod_e2e::record::{Opened, Settings, Suite};
use pod_e2e::{self as e2e};
use pod_identity::Identity;

const RECORDS: u64 = 1000;

/// A seal and an open block on nothing (T-838, VF-3): 1000 of each make no
/// blocking call on the test thread.
#[test]
fn a_seal_and_an_open_block_on_nothing() {
    pod_testkit::switches::assert_computes(warmed_records);
}

fn warmed_records() -> impl FnOnce() -> bool {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (mut mine, mut theirs) = runtime.block_on(async {
        let (a, b) = tokio::io::duplex(64 * 1024);
        let operator = tokio::spawn(async move {
            let me = Identity::from_seed(&[1; 32]);
            e2e::initiate(a, &me).await?.accept(None).await
        });
        let node = Identity::from_seed(&[2; 32]);
        let node = e2e::respond(b, &node).await.unwrap().admit().await.unwrap();
        let operator = operator.await.unwrap().unwrap();
        let (now, suite) = (Instant::now(), Suite::ChaCha20Poly1305);
        let mine = operator.exporter().unwrap().records(suite, Settings::DEFAULT, now).unwrap();
        let theirs = node.exporter().unwrap().records(suite, Settings::DEFAULT, now).unwrap();
        (mine, theirs)
    });
    let (now, payload) = (Instant::now(), vec![7u8; 1200]);
    // A warm-up round: the first use of the cipher (the detection of the CPU
    // features) and the first growth of the allocator happen before the check.
    for i in 0..64u32 {
        let sealed = mine.seal(now, 1, 0, RECORDS as u32 + i, &payload).unwrap();
        assert!(matches!(theirs.open(now, &sealed), Ok(Opened::Record(_))));
    }
    move || {
        (0..RECORDS as u32)
            .filter(|i| {
                let sealed = mine.seal(now, 1, 0, *i, &payload).unwrap();
                matches!(theirs.open(now, &sealed), Ok(Opened::Record(_)))
            })
            .count()
            == RECORDS as usize
    }
}
