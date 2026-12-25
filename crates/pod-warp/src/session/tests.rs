use bytes::BytesMut;

use super::*;
use crate::capsule::{self, CapsuleDecoder};

/// A CONNECT on `client`, for the tests of a session over an h2 server of
/// the test.
pub(crate) async fn connect_on(client: h2::client::SendRequest<Bytes>) -> MasqueSession {
    let mut client = client.ready().await.unwrap();
    let request = Request::builder().method(Method::CONNECT).uri(service::connect_uri()).body(()).unwrap();
    let (response, send) = client.send_request(request, false).unwrap();
    let response = response.await.unwrap();
    MasqueSession::from_h2(None, send, response.into_body())
}

/// The front door sends one small DATA frame for each packet (ACKs). A full
/// stream window of 59-byte frames, with a reader that waits before it
/// reads: the session must not close with ENHANCE_YOUR_CALM
/// (PodUtils/podnet issue 32: too_many_data_frames after 4 MiB).
#[tokio::test]
async fn many_small_data_frames_do_not_close_the_session() {
    let (client_io, server_io) = tokio::io::duplex(1 << 20);
    let server = tokio::spawn(async move {
        let mut conn = h2::server::handshake(server_io).await.unwrap();
        let (_request, mut respond) = conn.accept().await.unwrap().unwrap();
        let response = http::Response::builder().status(200).body(()).unwrap();
        let mut send = respond.send_response(response, false).unwrap();
        let sender = tokio::spawn(async move {
            let mut frame = BytesMut::new();
            capsule::put_capsule(&mut frame, capsule::CAPSULE_DATA, &[0x45; 57]);
            let frame = frame.freeze();
            for _ in 0..STREAM_WINDOW as usize / frame.len() {
                send.reserve_capacity(frame.len());
                while send.capacity() < frame.len() {
                    std::future::poll_fn(|cx| send.poll_capacity(cx)).await.unwrap().unwrap();
                }
                send.send_data(frame.clone(), false).unwrap();
            }
            send.send_data(Bytes::new(), true).unwrap();
        });
        while let Some(next) = conn.accept().await {
            drop(next);
        }
        sender.await.unwrap();
    });
    let (client, connection) = h2_builder().handshake(client_io).await.unwrap();
    tokio::spawn(connection);
    let session = connect_on(client).await;
    let (_tx, mut rx) = session.split();
    // A slow receive task: the frames pile up in h2 first.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut packets = 0;
    while let Some(_packet) = rx.recv_packet().await.unwrap() {
        packets += 1;
    }
    assert_eq!(packets, STREAM_WINDOW as usize / 59);
    server.abort();
}

/// A client with a PING handle, and a server that answers the request and
/// then drives its connection (`answer_pings`) or holds it still.
async fn keepalive_pair(answer_pings: bool) -> (Keepalive, tokio::task::JoinHandle<()>, Box<dyn std::any::Any + Send>) {
    let (client_io, server_io) = tokio::io::duplex(1 << 16);
    let server = tokio::spawn(async move {
        let mut conn = h2::server::Builder::new().handshake::<_, Bytes>(server_io).await.unwrap();
        let (_request, mut respond) = conn.accept().await.unwrap().unwrap();
        let response = http::Response::builder().status(200).body(()).unwrap();
        let _send = respond.send_response(response, false).unwrap();
        if answer_pings {
            while let Some(next) = conn.accept().await {
                drop(next);
            }
        } else {
            // The connection is not polled: no pong is sent.
            std::future::pending::<()>().await;
            drop(conn);
        }
    });
    let (client, mut connection) = h2::client::handshake(client_io).await.unwrap();
    let ping = connection.ping_pong().unwrap();
    tokio::spawn(connection);
    let mut client = client.ready().await.unwrap();
    let request = Request::builder().method(Method::CONNECT).uri(service::connect_uri()).body(()).unwrap();
    let (response, send) = client.send_request(request, false).unwrap();
    let response = tokio::time::timeout(Duration::from_millis(500), response).await;
    let keepalive = Keepalive::h2(ping, Default::default());
    // The client, the request stream and the response stay alive: the
    // connection closes when they are dropped.
    (keepalive, server, Box::new((client, send, response)))
}

/// PodUtils/podnet issue 104: many PINGs in a row (before, the second one
/// failed: the pong was never collected).
#[tokio::test]
async fn the_keepalive_pings_many_times() {
    let (keepalive, server, _keep) = keepalive_pair(true).await;
    let run = tokio::time::timeout(Duration::from_millis(500), keepalive.run(Duration::from_millis(20))).await;
    assert!(run.is_err(), "the keepalive ended: {run:?}");
    server.abort();
}

/// PodUtils/podnet issue 104: a peer that gives no pong and no data is a
/// dead session.
#[tokio::test]
async fn no_pong_ends_the_session() {
    let (keepalive, server, _keep) = keepalive_pair(false).await;
    let run = tokio::time::timeout(Duration::from_secs(5), keepalive.run(Duration::from_millis(20)))
        .await
        .expect("the keepalive ends");
    let err = run.unwrap_err();
    assert!(err.to_string().contains("no pong and no data"), "{err}");
    assert_eq!(err.class, Class::Timeout);
    server.abort();
}

/// Data from the peer is proof of life: no PING is needed.
#[tokio::test]
async fn incoming_data_keeps_the_session_alive() {
    let (keepalive, server, _keep) = keepalive_pair(false).await;
    let progress = keepalive.progress();
    let feeder = tokio::spawn(async move {
        loop {
            progress.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    });
    let run = tokio::time::timeout(Duration::from_millis(500), keepalive.run(Duration::from_millis(20))).await;
    assert!(run.is_err(), "the keepalive ended: {run:?}");
    feeder.abort();
    server.abort();
}

// PodUtils/podnet issue 122: ten packets of send_packets go in one DATA
// frame, and decode in order.
#[tokio::test]
async fn packets_of_one_batch_go_in_one_data_frame() {
    let (client_io, server_io) = tokio::io::duplex(1 << 20);
    let (chunks_tx, chunks_rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let mut conn = h2::server::Builder::new().handshake::<_, Bytes>(server_io).await.unwrap();
        let (request, mut respond) = conn.accept().await.unwrap().unwrap();
        let response = http::Response::builder().status(200).body(()).unwrap();
        let _send = respond.send_response(response, false).unwrap();
        tokio::spawn(async move { while conn.accept().await.is_some() {} });
        let mut body = request.into_body();
        let mut chunks = 0;
        let mut decoder = CapsuleDecoder::new();
        let mut packets = Vec::new();
        while packets.len() < 10 {
            let data = body.data().await.unwrap().unwrap();
            let _ = body.flow_control().release_capacity(data.len());
            chunks += 1;
            decoder.push(&data);
            while let Some(p) = decoder.next_packet() {
                packets.push(p[0]);
            }
        }
        let _ = chunks_tx.send((chunks, packets));
    });
    let (client, connection) = h2::client::handshake(client_io).await.unwrap();
    tokio::spawn(connection);
    let (mut tx, _rx) = connect_on(client).await.split();
    let batch: Vec<Vec<u8>> = (0..10u8).map(|i| vec![i; 1200]).collect();
    tx.send_packets(&batch).await.unwrap();
    let (chunks, packets) = chunks_rx.await.unwrap();
    assert_eq!(packets, (0..10u8).collect::<Vec<_>>());
    assert!(chunks <= 2, "{chunks} DATA chunks");
}

/// A front door that never reads the CONNECT-IP body: the stream window
/// fills, and then the sender waits (PodUtils/podnet issue 93: no packet is
/// dropped here, and h2 holds no unbounded buffer).
#[tokio::test]
async fn a_full_window_makes_the_sender_wait() {
    let (client_io, server_io) = tokio::io::duplex(1 << 20);
    let server = tokio::spawn(async move {
        let mut conn = h2::server::Builder::new()
            .initial_window_size(16 * 1024)
            .initial_connection_window_size(16 * 1024)
            .handshake::<_, Bytes>(server_io)
            .await
            .unwrap();
        let (_request, mut respond) = conn.accept().await.unwrap().unwrap();
        let response = http::Response::builder().status(200).body(()).unwrap();
        let _send = respond.send_response(response, false).unwrap();
        // Drive the connection, and never read the request body.
        while let Some(next) = conn.accept().await {
            drop(next);
        }
    });
    let (client, connection) = h2::client::handshake(client_io).await.unwrap();
    tokio::spawn(connection);
    let (mut tx, _rx) = connect_on(client).await.split();
    let packet = vec![0x45u8; 1200];
    // The first packets of a new stream go out at once (a QUIC Initial must
    // not wait for a retransmission).
    for _ in 0..8 {
        tx.send_packet(&packet).await.unwrap();
    }
    assert_eq!(tx.waits(), 0);
    // 16 KiB of window: after it, a packet waits, and no error comes.
    let mut sent = 8;
    let full = loop {
        match tokio::time::timeout(Duration::from_millis(200), tx.send_packet(&packet)).await {
            Ok(result) => {
                result.unwrap();
                sent += 1;
                assert!(sent < 2000, "the sender never waited");
            }
            Err(_) => break sent,
        }
    };
    assert!(tx.waits() > 0);
    // The window and SEND_RESERVE bound what went out.
    assert!(full * 1203 <= 16 * 1024 + SEND_RESERVE + 1203, "sent {full}");
    server.abort();
}

/// An h2 server of the test that answers one CONNECT with a stream window
/// of `window` bytes, sends the body to `body_tx`, and keeps the connection.
async fn door_with_window(
    server_io: tokio::io::DuplexStream,
    window: u32,
    body_tx: tokio::sync::oneshot::Sender<h2::RecvStream>,
) {
    let mut conn = h2::server::Builder::new()
        .initial_window_size(window)
        .initial_connection_window_size(1 << 20)
        .handshake::<_, Bytes>(server_io)
        .await
        .unwrap();
    let (request, mut respond) = conn.accept().await.unwrap().unwrap();
    let response = http::Response::builder().status(200).body(()).unwrap();
    let send = respond.send_response(response, false).unwrap();
    let _ = body_tx.send(request.into_body());
    let _keep = send;
    while conn.accept().await.is_some() {}
}

/// A sender over an h2 server of the test with a stream window of `window`.
async fn tx_with_window(window: u32) -> (MasqueTx, h2::RecvStream) {
    let (client_io, server_io) = tokio::io::duplex(1 << 20);
    let (body_tx, body_rx) = tokio::sync::oneshot::channel();
    tokio::spawn(door_with_window(server_io, window, body_tx));
    let (client, connection) = h2::client::handshake(client_io).await.unwrap();
    tokio::spawn(connection);
    let (tx, _rx) = connect_on(client).await.split();
    (tx, body_rx.await.unwrap())
}

fn test_packet(n: u8, len: usize) -> Vec<u8> {
    (0..len).map(|i| n.wrapping_mul(31).wrapping_add(i as u8)).collect()
}

/// A batch larger than the credit of the peer goes out in parts. The peer
/// gets a part of the first capsule, and then the caller drops the send.
/// No byte is lost: the next send sends the rest first, and the wire holds
/// each capsule once, in order, with its bytes. Before, a dropped send lost
/// the rest of a capsule, and the next capsule header went into the value
/// of the last one.
#[tokio::test]
async fn a_dropped_send_keeps_the_capsules_whole() {
    let (mut tx, mut body) = tx_with_window(1000).await;
    let first: Vec<Vec<u8>> = (1..=3).map(|n| test_packet(n, 1200)).collect();
    // The peer has a part of the first capsule (1000 of its 1204 bytes);
    // then the caller drops the send while it waits for credit.
    let prefix = {
        let send = tx.send_packets(&first);
        tokio::pin!(send);
        let got = async {
            tokio::select! {
                got = body.data() => got.unwrap().unwrap(),
                sent = &mut send => panic!("the send ended with no credit: {sent:?}"),
            }
        };
        let prefix = tokio::time::timeout(Duration::from_secs(10), got).await.expect("a part of the batch went out");
        let _ = tokio::time::timeout(Duration::from_millis(50), &mut send).await;
        prefix
    };
    assert!(!prefix.is_empty() && prefix.len() < 1204, "{}", prefix.len());
    assert!(tx.pending_bytes() > 0);
    let mut wire = prefix.to_vec();
    let _ = body.flow_control().release_capacity(wire.len());
    let reader = tokio::spawn(async move {
        while let Some(data) = body.data().await {
            let data = data.unwrap();
            let _ = body.flow_control().release_capacity(data.len());
            wire.extend_from_slice(&data);
        }
        wire
    });
    let second: Vec<Vec<u8>> = vec![test_packet(4, 60), test_packet(5, 1280)];
    tokio::time::timeout(Duration::from_secs(10), tx.send_packets(&second)).await.unwrap().unwrap();
    assert_eq!(tx.pending_bytes(), 0);
    tx.close().unwrap();
    let wire = tokio::time::timeout(Duration::from_secs(10), reader).await.unwrap().unwrap();
    let mut want = BytesMut::new();
    for packet in first.iter().chain(&second) {
        capsule::put_capsule(&mut want, capsule::CAPSULE_DATA, packet);
    }
    assert!(wire == want[..], "the wire holds each capsule once, in order");
}

/// A close while a part of a batch did not go out resets the stream: the
/// peer does not take a clean end of the body inside a capsule.
#[tokio::test]
async fn a_close_with_a_part_of_a_capsule_out_resets_the_stream() {
    let (mut tx, mut body) = tx_with_window(1000).await;
    let packet = test_packet(1, 1200);
    {
        let send = tx.send_packet(&packet);
        tokio::pin!(send);
        tokio::select! {
            got = body.data() => assert!(!got.unwrap().unwrap().is_empty()),
            sent = &mut send => panic!("the send ended with no credit: {sent:?}"),
        }
    }
    assert!(tx.pending_bytes() > 0);
    tx.close().unwrap();
    let end = tokio::time::timeout(Duration::from_secs(10), body.data()).await.unwrap();
    let reason = end.expect("a reset, not a clean end").unwrap_err().reason();
    assert_eq!(reason, Some(h2::Reason::CANCEL));
    assert!(tx.send_packet(&packet).await.is_err(), "a closed session sends nothing");
}

/// With no credit, the stall limit counts from the first wait: a caller
/// that drops a send and sends again does not start the time again, and
/// the new batches do not pile up behind the rest of the first one.
#[tokio::test(start_paused = true)]
async fn the_stall_limit_holds_across_dropped_sends() {
    let (mut tx, _body) = tx_with_window(100).await;
    let start = tokio::time::Instant::now();
    for n in 0..5u8 {
        let batch = [test_packet(n, 1200)];
        let send = tx.send_packets(&batch);
        assert!(tokio::time::timeout(Duration::from_secs(5), send).await.is_err());
        assert!(tx.pending_bytes() <= 1204, "one batch at most: {}", tx.pending_bytes());
    }
    let failure = tx.send_packet(&test_packet(9, 60)).await.unwrap_err();
    assert_eq!(failure.class, Class::Timeout, "{}", failure.chain());
    let took = start.elapsed();
    assert!(took >= SEND_STALL && took < SEND_STALL + Duration::from_secs(1), "{took:?}");
    assert_eq!(tx.pending_bytes(), 0, "a failed session keeps no bytes");
}

/// A reset of the peer ends the session: a send fails, and each later one
/// too.
#[tokio::test]
async fn a_reset_of_the_peer_ends_the_session() {
    let (client_io, server_io) = tokio::io::duplex(1 << 20);
    tokio::spawn(async move {
        let mut conn = h2::server::Builder::new().handshake::<_, Bytes>(server_io).await.unwrap();
        let (request, mut respond) = conn.accept().await.unwrap().unwrap();
        let response = http::Response::builder().status(200).body(()).unwrap();
        let mut send = respond.send_response(response, false).unwrap();
        tokio::spawn(async move { while conn.accept().await.is_some() {} });
        // The reset comes after the first packet of the client.
        let _ = request.into_body().data().await;
        send.send_reset(h2::Reason::REFUSED_STREAM);
        std::future::pending::<()>().await;
    });
    let (client, connection) = h2::client::handshake(client_io).await.unwrap();
    tokio::spawn(connection);
    let (mut tx, _rx) = connect_on(client).await.split();
    let limit = tokio::time::Instant::now() + Duration::from_secs(10);
    while tx.send_packet(&[0x45; 1200]).await.is_ok() {
        assert!(tokio::time::Instant::now() < limit, "the reset never reached the sender");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(tx.send_packet(&[0x45; 60]).await.is_err(), "a failed session sends nothing");
}

/// Credit that comes before the stall limit is progress: the next wait has
/// the full limit again.
#[tokio::test(start_paused = true)]
async fn credit_before_the_stall_limit_starts_the_time_again() {
    let (mut tx, mut body) = tx_with_window(1000).await;
    let batch = [test_packet(1, 1200), test_packet(2, 1200)];
    let start = tokio::time::Instant::now();
    {
        let send = tx.send_packets(&batch);
        tokio::pin!(send);
        assert!(tokio::time::timeout(SEND_STALL - Duration::from_secs(1), &mut send).await.is_err());
        let _ = body.data().await;
        let _ = body.flow_control().release_capacity(1000);
        // The credit moves 1000 bytes; then no credit again.
        let failure = send.await.unwrap_err();
        assert_eq!(failure.class, Class::Timeout);
    }
    let took = start.elapsed();
    assert!(took >= 2 * SEND_STALL - Duration::from_secs(1), "a full limit after the progress: {took:?}");
}

/// Credit that comes first after the stall limit, while the caller did not
/// poll, does not undo the timeout: the next call fails, and the session
/// keeps no bytes.
#[tokio::test(start_paused = true)]
async fn credit_after_the_stall_limit_does_not_undo_it() {
    let (mut tx, mut body) = tx_with_window(1000).await;
    let batch = [test_packet(1, 1200)];
    assert!(tokio::time::timeout(Duration::from_secs(1), tx.send_packets(&batch)).await.is_err());
    tokio::time::advance(SEND_STALL + Duration::from_secs(1)).await;
    let _ = body.data().await;
    let _ = body.flow_control().release_capacity(1000);
    tokio::task::yield_now().await;
    let failure = tx.send_packet(&test_packet(2, 60)).await.unwrap_err();
    assert_eq!(failure.class, Class::Timeout, "{}", failure.chain());
    assert_eq!(tx.pending_bytes(), 0);
}
