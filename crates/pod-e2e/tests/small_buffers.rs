//! The handshake and a short exchange stay below the large allocation limit.

mod common;

use pod_testkit::alloc::{Counting, large_blocks};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[global_allocator]
static ALLOC: Counting = Counting;

#[tokio::test]
async fn a_short_exchange_needs_no_large_buffer() {
    let before = large_blocks().unwrap();
    let (operator, node) = common::pair().await;
    assert_eq!(large_blocks().unwrap(), before, "large blocks for a short handshake");
    let (app, mut user) = tokio::io::duplex(128);
    let (target, mut service) = tokio::io::duplex(128);
    let exchange = async {
        user.write_all(b"a").await.unwrap();
        assert_eq!(service.read_u8().await.unwrap(), b'a');
        service.write_all(b"b").await.unwrap();
        assert_eq!(user.read_u8().await.unwrap(), b'b');
        user.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    };
    let (sent, received, ()) = tokio::join!(operator.carry(app), node.carry(target), exchange);
    sent.unwrap();
    received.unwrap();
    assert_eq!(large_blocks().unwrap(), before, "large blocks for a short exchange");
}
