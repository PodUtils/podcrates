//! The tokio helpers with in-memory streams: no socket.

use std::io;
use std::pin::Pin;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use futures_util::StreamExt as _;
use pod_rdcleanpath::codec::RDCleanPathPdu;
use pod_rdcleanpath::io::{ConfirmError, Counters, Ended, exchange_x224, read_request, splice};
use pod_rdcleanpath::{AcceptError, Limits};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, ReadBuf, duplex};

const X224_REQUEST: [u8; 19] = [3, 0, 0, 19, 14, 0xE0, 0, 0, 0, 0, 0, 1, 0, 8, 0, 3, 0, 0, 0];

fn request() -> Vec<u8> {
    RDCleanPathPdu::new_request(X224_REQUEST.to_vec(), "localhost:3389".into(), "ticket".into(), None)
        .unwrap()
        .to_der()
        .unwrap()
}

#[tokio::test]
async fn a_request_in_three_messages_is_read() {
    let bytes = request();
    let (a, b) = bytes.split_at(10);
    let (b, c) = b.split_at(5);
    let mut rx = futures_util::stream::iter(vec![Ok(a.to_vec()), Ok(b.to_vec()), Ok([c, b"RDP"].concat())]);
    let r = read_request(&mut rx, Limits::default()).await.unwrap();
    assert_eq!(r.token, "ticket");
    assert_eq!(r.leftover, b"RDP");
}

#[tokio::test]
async fn a_client_that_closes_early_is_closed() {
    let mut rx = futures_util::stream::iter(vec![Ok(request()[..10].to_vec())]);
    assert_eq!(read_request(&mut rx, Limits::default()).await.unwrap_err(), AcceptError::Closed);
}

#[tokio::test(start_paused = true)]
async fn a_slow_client_is_cut_at_the_deadline() {
    let mut rx = futures_util::stream::pending::<io::Result<Vec<u8>>>();
    let limits = Limits { deadline: Duration::from_secs(3), ..Limits::default() };
    assert_eq!(read_request(&mut rx, limits).await.unwrap_err(), AcceptError::TimedOut);
}

#[tokio::test]
async fn the_confirm_of_a_local_server_is_read_whole() {
    let (mut ours, mut server) = duplex(4096);
    let srv = tokio::spawn(async move {
        let mut req = [0u8; 19];
        server.read_exact(&mut req).await.unwrap();
        let mut c = vec![3, 0, 0, 19, 14, 0xD0, 0, 0, 0, 0, 0, 2, 0, 8, 0, 2, 0, 0, 0];
        c.extend_from_slice(b"after");
        // Two writes: the reader must join them.
        server.write_all(&c[..7]).await.unwrap();
        server.write_all(&c[7..]).await.unwrap();
        server
    });
    let c = exchange_x224(&mut ours, &X224_REQUEST, Limits::default()).await.unwrap();
    assert_eq!(c.len(), 19);
    let mut after = [0u8; 5];
    ours.read_exact(&mut after).await.unwrap();
    assert_eq!(&after, b"after");
    drop(srv.await);
}

#[tokio::test(start_paused = true)]
async fn a_server_with_no_confirm_is_cut_at_the_deadline() {
    let (mut ours, _server) = duplex(4096);
    let e = exchange_x224(&mut ours, &X224_REQUEST, Limits::default()).await.unwrap_err();
    assert!(matches!(e, ConfirmError::TimedOut), "{e:?}");
}

#[tokio::test]
async fn the_splice_carries_both_ways_and_counts() {
    let (ours, mut server) = duplex(1 << 20);
    let got = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let sink_got = Arc::clone(&got);
    let tx = Box::pin(futures_util::sink::unfold((), move |(), m: Vec<u8>| {
        let got = Arc::clone(&sink_got);
        async move {
            got.lock().unwrap().push(m);
            io::Result::Ok(())
        }
    }));
    // The client sends one message and stays open.
    let rx = futures_util::stream::iter(vec![Ok(b"hello".to_vec())]).chain(futures_util::stream::pending());
    let counters = Counters::default();

    let srv = tokio::spawn(async move {
        let mut got = vec![0u8; 3 + 5];
        server.read_exact(&mut got).await.unwrap();
        assert_eq!(&got, b"RDPhello");
        server.write_all(&vec![7u8; 100_000]).await.unwrap();
        server.shutdown().await.unwrap();
    });
    let ended = splice(rx, tx, ours, b"RDP", &counters).await.unwrap();
    assert_eq!(ended, Ended::Server);
    srv.await.unwrap();
    let got = got.lock().unwrap();
    assert!(got.iter().all(|m| m.len() <= 64 * 1024));
    assert_eq!(got.iter().map(Vec::len).sum::<usize>(), 100_000);
    assert_eq!(counters.up.load(Relaxed), 8);
    assert_eq!(counters.down.load(Relaxed), 100_000);
}

/// A stream that keeps each write until a flush, as a TLS stream does when
/// its socket is full.
struct Held {
    inner: tokio::io::DuplexStream,
    held: Vec<u8>,
}

impl AsyncRead for Held {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for Held {
    fn poll_write(mut self: Pin<&mut Self>, _: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        self.held.extend_from_slice(buf);
        Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = &mut *self;
        while !this.held.is_empty() {
            let n = std::task::ready!(Pin::new(&mut this.inner).poll_write(cx, &this.held))?;
            this.held.drain(..n);
        }
        Pin::new(&mut this.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        std::task::ready!(self.as_mut().poll_flush(cx))?;
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[tokio::test(start_paused = true)]
async fn the_splice_flushes_each_message_to_the_server() {
    let (ours, mut server) = duplex(4096);
    let ours = Held { inner: ours, held: Vec::new() };
    let tx = Box::pin(futures_util::sink::unfold((), |(), _: Vec<u8>| async { io::Result::Ok(()) }));
    // The client sends one message and stays open, so no shutdown flushes.
    let rx = futures_util::stream::iter(vec![Ok(b"hello".to_vec())]).chain(futures_util::stream::pending());
    let counters = Counters::default();
    let read = async move {
        let mut got = [0u8; 8];
        for part in [0..3, 3..8] {
            let read = tokio::time::timeout(Duration::from_secs(5), server.read_exact(&mut got[part])).await;
            read.expect("a message stays in the stream").unwrap();
        }
        got
    };
    let (ended, got) = tokio::join!(splice(rx, tx, ours, b"RDP", &counters), read);
    assert_eq!((ended.unwrap(), &got), (Ended::Server, b"RDPhello"));
}

#[tokio::test(start_paused = true)]
async fn serve_own_gives_the_pipe_a_deadline() {
    use pod_rdcleanpath::flow::{FlowError, serve_own};
    let tx = Box::pin(futures_util::sink::unfold((), |(), _: Vec<u8>| async { io::Result::Ok(()) }));
    let rx = futures_util::stream::iter(vec![Ok(request())]);
    let e = serve_own(
        rx,
        tx,
        Limits::default(),
        |_| Ok(()),
        std::future::pending::<io::Result<tokio::io::DuplexStream>>,
        vec![],
        "127.0.0.1:3389",
        &Counters::default(),
    )
    .await
    .unwrap_err();
    assert!(matches!(&e, FlowError::Connect(e) if e.kind() == io::ErrorKind::TimedOut), "{e:?}");
}

/// A client that reads nothing: its sink takes no message.
struct Blocked;

impl futures_util::Sink<Vec<u8>> for Blocked {
    type Error = io::Error;

    fn poll_ready(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Pending
    }

    fn start_send(self: Pin<&mut Self>, _: Vec<u8>) -> io::Result<()> {
        unreachable!("the sink is never ready")
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Pending
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Pending
    }
}

#[tokio::test(start_paused = true)]
async fn a_client_that_reads_nothing_is_cut_at_the_deadline() {
    use pod_rdcleanpath::flow::{FlowError, serve_own};
    for status in [None, Some(401)] {
        let (ours, mut server) = duplex(4096);
        // The confirm waits in the pipe: only the answer can block.
        server.write_all(&[3, 0, 0, 19, 14, 0xD0, 0, 0, 0, 0, 0, 2, 0, 8, 0, 1, 0, 0, 0]).await.unwrap();
        let rx = futures_util::stream::iter(vec![Ok(request())]);
        let (limits, counters) = (Limits::default(), Counters::default());
        let run = serve_own(
            rx,
            Blocked,
            limits,
            |_| status.map_or(Ok(()), Err),
            || async move { Ok(ours) },
            vec![],
            "127.0.0.1:3389",
            &counters,
        );
        let ended = tokio::time::timeout(limits.deadline * 2, run).await;
        let e = ended.expect("the answer waits with no limit").unwrap_err();
        match status {
            None => assert!(matches!(&e, FlowError::Io(e) if e.kind() == io::ErrorKind::TimedOut), "{e:?}"),
            Some(_) => assert!(matches!(e, FlowError::Token(401)), "{e:?}"),
        }
    }
}

#[tokio::test]
async fn a_message_over_the_bound_is_refused_with_413() {
    use pod_rdcleanpath::flow::{FlowError, serve_own};
    let sent = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let sink_sent = Arc::clone(&sent);
    let tx = Box::pin(futures_util::sink::unfold((), move |(), m: Vec<u8>| {
        sink_sent.lock().unwrap().push(m);
        async { io::Result::Ok(()) }
    }));
    let limits = Limits::default();
    let rx = futures_util::stream::iter(vec![Ok([request(), vec![0; limits.max_message()]].concat())]);
    let e = serve_own(
        rx,
        tx,
        limits,
        |_| unreachable!("the check of the token"),
        || async { Err::<tokio::io::DuplexStream, _>(io::Error::other("the pipe must not open")) },
        vec![],
        "127.0.0.1:3389",
        &Counters::default(),
    )
    .await
    .unwrap_err();
    assert!(matches!(e, FlowError::Accept(AcceptError::TooLarge { .. })), "{e:?}");
    let err = RDCleanPathPdu::from_der(&sent.lock().unwrap()[0]).unwrap().error.unwrap();
    assert_eq!(err.http_status_code, Some(413));
}

#[tokio::test]
async fn serve_own_runs_a_whole_connection_into_a_local_server() {
    use pod_rdcleanpath::flow::serve_own;
    let (ours, mut server) = duplex(1 << 16);
    let srv = tokio::spawn(async move {
        let mut req = [0u8; 19];
        server.read_exact(&mut req).await.unwrap();
        assert_eq!(req, X224_REQUEST);
        server.write_all(&[3, 0, 0, 19, 14, 0xD0, 0, 0, 0, 0, 0, 2, 0, 8, 0, 1, 0, 0, 0]).await.unwrap();
        let mut rdp = [0u8; 3];
        server.read_exact(&mut rdp).await.unwrap();
        assert_eq!(&rdp, b"RDP");
    });
    let sent = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let sink_sent = Arc::clone(&sent);
    let tx = Box::pin(futures_util::sink::unfold((), move |(), m: Vec<u8>| {
        let sent = Arc::clone(&sink_sent);
        async move {
            sent.lock().unwrap().push(m);
            io::Result::Ok(())
        }
    }));
    let rx = futures_util::stream::iter(vec![Ok([request(), b"RDP".to_vec()].concat())]);
    let mut pipe = Some(ours);
    let (req, ended) = serve_own(
        rx,
        tx,
        Limits::default(),
        |r| if r.token == "ticket" { Ok(()) } else { Err(403) },
        || async move { Ok(pipe.take().unwrap()) },
        vec![b"own certificate".to_vec()],
        "127.0.0.1:3389",
        &Counters::default(),
    )
    .await
    .unwrap();
    srv.await.unwrap();
    assert_eq!(req.destination, "localhost:3389");
    assert!(matches!(ended, Ended::Client | Ended::Server));
    let sent = sent.lock().unwrap();
    let resp = RDCleanPathPdu::from_der(&sent[0]).unwrap();
    assert_eq!(resp.server_cert_chain.unwrap()[0].as_bytes(), b"own certificate");
}

#[tokio::test]
async fn serve_own_refuses_a_bad_token_before_the_pipe_opens() {
    use pod_rdcleanpath::flow::{FlowError, serve_own};
    let sent = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let sink_sent = Arc::clone(&sent);
    let tx = Box::pin(futures_util::sink::unfold((), move |(), m: Vec<u8>| {
        let sent = Arc::clone(&sink_sent);
        async move {
            sent.lock().unwrap().push(m);
            io::Result::Ok(())
        }
    }));
    let rx = futures_util::stream::iter(vec![Ok(request())]);
    let e = serve_own(
        rx,
        tx,
        Limits::default(),
        |_| Err(401),
        || async { Err::<tokio::io::DuplexStream, _>(io::Error::other("the pipe must not open")) },
        vec![],
        "127.0.0.1:3389",
        &Counters::default(),
    )
    .await
    .unwrap_err();
    assert!(matches!(e, FlowError::Token(401)), "{e:?}");
    let err = RDCleanPathPdu::from_der(&sent.lock().unwrap()[0]).unwrap().error.unwrap();
    assert_eq!(err.http_status_code, Some(401));
}
