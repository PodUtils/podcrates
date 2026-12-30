//! The Pong of a session on real threads, over a stream of each kind: a pipe,
//! TLS, and a stream of HTTP/2, whose writes wait in a buffer of their own.

use std::sync::Arc;
use std::time::Duration;

use pod_identity::{Identity, KeyName};
use pod_tls::peer::{self, Keys};
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream};
use tokio::task::JoinHandle;

use super::*;
use crate::client::WRITE_TIMEOUT;
use crate::h2_road::{Stream, duplex};
use crate::server;

/// What the pipe under each stream holds, each way.
const HOLDS: usize = 4096;
/// The bound of the wait for one Pong. It is well under the bound of a write, at
/// which a sender looks again: a wake that was lost would hide behind that.
const LIMIT: Duration = Duration::from_secs(25);
const _: () = assert!(LIMIT.as_secs() * 2 < WRITE_TIMEOUT.as_secs());

type End<S> = Arc<RelaySession<S>>;

fn ends<A, B>(near: A, far: B) -> (End<A>, End<B>)
where
    A: AsyncRead + AsyncWrite,
    B: AsyncRead + AsyncWrite,
{
    let client = RelaySession::new(near, Vec::new(), None, WRITE_TIMEOUT);
    (Arc::new(client), Arc::new(server::session(far, Vec::new(), None)))
}

type OverTls = (tokio_rustls::client::TlsStream<DuplexStream>, tokio_rustls::server::TlsStream<DuplexStream>);

async fn over_tls() -> OverTls {
    let ring = || Arc::new(pod_tls::crypto::ring_classical());
    let id = |n: u8| Arc::new(Identity::from_seed(&[n; 32]));
    let keys = Keys::new([KeyName::Key(id(2).public())]);
    let accepts = peer::server_config(ring(), id(1), keys, &[b"http/1.1"]).unwrap();
    let dials = peer::client_config(ring(), id(2), KeyName::Key(id(1).public()), &[b"http/1.1"]).unwrap();
    let (near, far) = tokio::io::duplex(HOLDS);
    let name = rustls_pki_types::ServerName::try_from("loop.test").unwrap();
    let (near, far) = tokio::join!(
        tokio_rustls::TlsConnector::from(dials).connect(name, near),
        tokio_rustls::TlsAcceptor::from(accepts).accept(far)
    );
    (near.unwrap(), far.unwrap())
}

async fn over_h2() -> (Stream, Stream) {
    let (near, far) = tokio::io::duplex(HOLDS);
    let accepted = tokio::spawn(async move {
        let mut connection = h2::server::handshake(far).await.unwrap();
        let (request, mut answer) = connection.accept().await.unwrap().unwrap();
        let send = answer.send_response(http::Response::new(()), false).unwrap();
        tokio::spawn(async move { while connection.accept().await.is_some() {} });
        duplex(send, request.into_body())
    });
    let (mut asks, connection) = h2::client::handshake(near).await.unwrap();
    tokio::spawn(connection);
    let request = http::Request::post("https://loop.test/").body(()).unwrap();
    let (answer, send) = asks.send_request(request, false).unwrap();
    let near = duplex(send, answer.await.unwrap().into_body());
    (near, accepted.await.unwrap())
}

/// Read `end` for as long as it goes: the bytes of its messages.
fn reads<S: AsyncRead + AsyncWrite + Send + 'static>(end: &End<S>, until: usize) -> JoinHandle<usize> {
    let end = end.clone();
    tokio::spawn(async move {
        let mut bytes = 0;
        while bytes < until {
            let message = end.read_message().await.expect("a message");
            assert!(message.body.iter().all(|byte| *byte == 7), "the bytes of a message");
            bytes += message.body.len();
        }
        bytes
    })
}

/// A frame of `writer` and a Ping of `pinger` at the same moment, then nothing
/// more: the Pong of each round comes.
async fn each_pong_comes<A, B>(writer: End<A>, pinger: End<B>)
where
    A: AsyncRead + AsyncWrite + Send + 'static,
    B: AsyncRead + AsyncWrite + Send + 'static,
{
    let readers = [reads(&writer, usize::MAX), reads(&pinger, usize::MAX)];
    for round in 0..400u32 {
        let size = [1, 100, HOLDS, 3 * HOLDS][round as usize % 4];
        let sender = writer.clone();
        let sent = tokio::spawn(async move { sender.send_binary(&vec![7; size]).await });
        pinger.send_ping(&round.to_be_bytes()).await.unwrap();
        let answered = async {
            while !pinger.take_pongs().iter().any(|(payload, _)| payload[..] == round.to_be_bytes()) {
                pinger.pong_arrived().await;
            }
        };
        let came = tokio::time::timeout(LIMIT, answered).await;
        assert!(came.is_ok(), "no Pong of round {round}");
        sent.await.unwrap().unwrap();
    }
    readers.iter().for_each(JoinHandle::abort);
}

/// Bulk both ways with a Ping behind every few messages: each byte comes.
async fn bulk_goes_both_ways<A, B>(client: End<A>, server: End<B>)
where
    A: AsyncRead + AsyncWrite + Send + 'static,
    B: AsyncRead + AsyncWrite + Send + 'static,
{
    const MESSAGES: usize = 200;
    const SIZE: usize = 5 * HOLDS;
    fn writes<S: AsyncRead + AsyncWrite + Send + 'static>(end: &End<S>) -> JoinHandle<()> {
        let end = end.clone();
        tokio::spawn(async move {
            for n in 0..MESSAGES {
                if n % 4 == 0 {
                    end.send_ping(&n.to_be_bytes()).await.unwrap();
                }
                end.send_binary(&vec![7; SIZE]).await.unwrap();
            }
        })
    }
    let writers = [writes(&client), writes(&server)];
    let readers = [reads(&client, MESSAGES * SIZE), reads(&server, MESSAGES * SIZE)];
    for reader in readers {
        let limit = pod_testkit::host::scaled(LIMIT);
        let read = tokio::time::timeout(limit, reader).await.expect("neither end stands still");
        assert_eq!(read.unwrap(), MESSAGES * SIZE);
    }
    for writer in writers {
        writer.await.unwrap();
    }
}

/// A send is dropped in its middle just before a Ping takes the way out: the
/// Ping does not go as the rest of that frame.
#[tokio::test(start_paused = true)]
async fn a_ping_behind_a_send_that_is_cut_at_that_moment_does_not_go() {
    let (near, mut far) = tokio::io::duplex(HOLDS);
    let client = Arc::new(RelaySession::new(near, Vec::new(), None, WRITE_TIMEOUT));
    let sender = client.clone();
    let mut held = Box::pin(async move { sender.send_binary(&[7; 2 * HOLDS]).await });
    assert!(poll_fn(|cx| Poll::Ready(held.as_mut().poll(cx).is_pending())).await);
    // Room for a Ping.
    let mut start = vec![0u8; HOLDS];
    tokio::io::AsyncReadExt::read_exact(&mut far, &mut start).await.unwrap();
    *client.owed.gap.lock().unwrap() = Some(Box::new(move || drop(held)));
    let sent = client.send_ping(b"late").await;
    assert!(matches!(sent, Err(SessionError::WriteStalled(_))), "{sent:?}");
    drop(client);
    let mut rest = Vec::new();
    tokio::io::AsyncReadExt::read_to_end(&mut far, &mut rest).await.unwrap();
    assert!(rest.is_empty(), "{} bytes went after the cut", rest.len());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn each_ping_that_meets_a_frame_has_its_pong_on_each_stream() {
    let pipe = || tokio::io::duplex(HOLDS);
    for turn in [false, true] {
        let ((a, b), tls, h2) = (pipe(), over_tls().await, over_h2().await);
        let (a, tls, h2) = (ends(a, b), ends(tls.0, tls.1), ends(h2.0, h2.1));
        if turn {
            tokio::join!(each_pong_comes(a.0, a.1), each_pong_comes(tls.0, tls.1), each_pong_comes(h2.0, h2.1));
        } else {
            tokio::join!(each_pong_comes(a.1, a.0), each_pong_comes(tls.1, tls.0), each_pong_comes(h2.1, h2.0));
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bulk_with_pings_goes_both_ways_on_each_stream() {
    let ((a, b), tls, h2) = (tokio::io::duplex(HOLDS), over_tls().await, over_h2().await);
    let (a, tls, h2) = (ends(a, b), ends(tls.0, tls.1), ends(h2.0, h2.1));
    tokio::join!(bulk_goes_both_ways(a.0, a.1), bulk_goes_both_ways(tls.0, tls.1), bulk_goes_both_ways(h2.0, h2.1));
}

#[test]
fn failure_clears_a_partial_frame_and_a_waiting_pong() {
    let mut state = State {
        going: Some(Going { frame: vec![0; 7], sent: 1, ping: Some(1) }),
        pong: Some(vec![5]),
        asked: 1,
        ..State::default()
    };
    state.fail(SessionError::WriteStalled("full".into()));
    assert!(state.failed.is_some());
    assert_eq!(state.lost.as_ref().map(|(number, _)| *number), Some(1));
    assert_eq!(state.going.map_or(0, |frame| frame.frame.len() - frame.sent), 0);
    assert!(state.pong.is_none());
}
