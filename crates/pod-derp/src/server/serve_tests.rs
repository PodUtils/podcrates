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

#[test]
fn a_batch_keeps_whole_frames_within_its_bound_and_gives_back_the_one_that_does_not_fit() {
    // Packets of 1300 bytes and their headers, as a TCP stream inside WireGuard sends them.
    let frame = frame::encode(kind::RECV_PACKET, &[&[0u8; 32 + 1300]]);
    let mut queue: std::collections::VecDeque<Vec<u8>> = std::iter::repeat_n(frame.clone(), 40).collect();
    let mut batch = Vec::new();
    let first = queue.pop_front().unwrap();
    let (frames, back) = fill(&mut batch, first, BATCH_WS, || queue.pop_front());
    assert!(batch.len() <= BATCH_WS, "a WebSocket message of {} bytes", batch.len());
    assert_eq!(batch.len(), frames as usize * frame.len(), "whole frames only");
    assert_eq!(frames as usize, BATCH_WS / frame.len());
    assert_eq!(back.as_deref(), Some(&frame[..]), "the frame that did not fit comes back");
    assert_eq!(queue.len(), 40 - frames as usize - 1);
    // A frame larger than the bound goes alone; an empty queue ends the batch.
    let big = frame::encode(kind::RECV_PACKET, &[&vec![0u8; MAX_PACKET]]);
    let mut asked = 0;
    let (frames, back) = fill(&mut batch, big.clone(), BATCH_WS, || {
        asked += 1;
        Some(frame.clone())
    });
    assert_eq!((frames, batch.len(), back, asked), (1, big.len(), None, 0), "a full batch takes no other frame");
    let (frames, back) = fill(&mut batch, frame.clone(), BATCH_WS, || None);
    assert_eq!((frames, back), (1, None));
    // The upgrade's form keeps derper's batch of 64 KiB.
    const { assert!(BATCH_WS < 32768 && BATCH == 64 * 1024) };
}

#[tokio::test]
async fn the_writer_loses_no_frame_when_the_queue_is_larger_than_one_batch() {
    let (ours, theirs) = tokio::io::duplex(1 << 20);
    let (reader, writer) = tokio::io::split(theirs);
    let link = Arc::new(Link::Raw { reader: tokio::sync::Mutex::new(reader), writer: tokio::sync::Mutex::new(writer) });
    let (to, waiting) = queue();
    // 100 frames of 1.3 KB: two batches of 64 KiB and a rest, each batch gives one frame back.
    let frames: Vec<Vec<u8>> = (0..100u8).map(|n| frame::encode(kind::RECV_PACKET, &[&[n; 1332]])).collect();
    for f in &frames {
        to.queued.fetch_add(f.len(), Ordering::Relaxed);
        to.tx.try_send(f.clone()).unwrap();
    }
    let counts = Arc::new(Counts::default());
    let task = tokio::spawn(write_queue(link, waiting, counts.clone(), Stop::default().socket()));
    let mut ours = ours;
    let mut got = vec![0u8; frames.concat().len()];
    ours.read_exact(&mut got).await.unwrap();
    assert_eq!(got, frames.concat(), "each frame, in order");
    drop(to);
    task.await.unwrap();
    assert_eq!(counts.dropped_write.load(Relaxed), 0);
}
