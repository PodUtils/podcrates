//! The queue of a client and the counts of the server, from podssh's
//! `serve/derp_tests.rs` (PodUtils/podssh@3d268a64).

use std::sync::atomic::Ordering::Relaxed;

use pod_core::entropy::OsEntropy;

use super::*;
use crate::frame::MAX_PACKET;

fn server() -> Arc<DerpServer> {
    let events: Arc<dyn Events> = Arc::new(|_: Event| {});
    DerpServer::new(Secret::from_bytes([7; 32]), Admission::Open, events, Box::new(OsEntropy))
}

#[test]
fn a_queue_holds_512_packets_and_256_kib_and_each_drop_is_counted() {
    let derp = server();
    let (a, b) = (Key([1; 32]), Key([2; 32]));
    let (to_b, mut b_waits) = queue();
    lock(&derp.hub).join(b, to_b);
    // To a key with no link: counted. A body that names no key: not a packet.
    derp.forward(&a, &[&[9u8; 32][..], b"wg"].concat());
    derp.forward(&a, &[1, 2, 3]);
    for _ in 0..600 {
        derp.forward(&a, &[&b.0[..], b"wg"].concat());
    }
    let c = derp.counts();
    assert_eq!(c.forwarded.load(Relaxed), 512, "a queue's worth");
    assert_eq!(c.forwarded_bytes.load(Relaxed), 2 * 512);
    assert_eq!((c.dropped_no_peer.load(Relaxed), c.dropped_queue_full.load(Relaxed)), (1, 88));
    // Taken, a queue's bytes come back; then large packets meet the bound of bytes first.
    while b_waits.try_recv().is_some() {}
    assert_eq!(b_waits.queued.load(Relaxed), 0);
    for _ in 0..10 {
        derp.forward(&a, &[&b.0[..], &vec![0u8; MAX_PACKET][..]].concat());
    }
    assert_eq!(c.forwarded.load(Relaxed), 512 + 3, "three of 64 KiB and their headers fit in 256 KiB");
    assert_eq!(c.dropped_queue_full.load(Relaxed), 88 + 7);
    // A queue whose receiver went: the peer is gone.
    drop(b_waits);
    derp.forward(&a, &[&b.0[..], b"wg"].concat());
    assert_eq!(c.dropped_no_peer.load(Relaxed), 2);
}

#[tokio::test]
async fn the_writer_sends_the_frames_that_wait_in_one_write() {
    let (ours, theirs) = tokio::io::duplex(1 << 20);
    let (reader, writer) = tokio::io::split(theirs);
    let link = Arc::new(Link::Raw { reader: tokio::sync::Mutex::new(reader), writer: tokio::sync::Mutex::new(writer) });
    let (to, waiting) = queue();
    let frames: Vec<Vec<u8>> = (0..3u8).map(|n| frame::encode(kind::RECV_PACKET, &[&[n; 40]])).collect();
    for f in &frames {
        to.queued.fetch_add(f.len(), Ordering::Relaxed);
        to.tx.try_send(f.clone()).unwrap();
    }
    let counts = Arc::new(Counts::default());
    let task = tokio::spawn(write_queue(link, waiting, counts.clone(), Stop::default().socket()));
    let mut ours = ours;
    let mut got = vec![0u8; frames.concat().len()];
    ours.read_exact(&mut got).await.unwrap();
    assert_eq!(got, frames.concat());
    assert_eq!(to.queued.load(Relaxed), 0, "each frame taken gave its bytes back");
    // The end of the queue ends the writer, which closes the link.
    drop(to);
    task.await.unwrap();
    assert_eq!(counts.dropped_write.load(Relaxed), 0);
}
