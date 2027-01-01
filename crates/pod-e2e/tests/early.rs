//! The operator's early data (T-4658): the first bytes of its application go
//! with its proof, before the node's verdict. None of them reaches a target
//! before the node let the operator in, and none at all when it refuses;
//! they have a bound; and what a peer sends in the place of the first
//! message, or a replay of a session, opens no target.

mod e2e_harness;

use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use e2e_harness::{Fault, LIMIT, PIPE, echo, echo_back, identity, node, run};
use pod_e2e::ends;
use pod_e2e::person::{Answer, Asker, Gate, Question};
use pod_e2e::{self as e2e, Error, HANDSHAKE_LIMIT, MAGIC, MAX_EARLY, Refusal};
use pod_session::SessionId;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream, ReadBuf};
use tokio::sync::{Notify, oneshot};

/// Bytes that differ along their length, more than the early data.
fn many() -> Vec<u8> {
    (0..8 * MAX_EARLY).map(|i| (i * 7 % 251) as u8).collect()
}

/// A node's person that says yes once `yes` is told; `asked` is told at the
/// question.
fn person(yes: Arc<Notify>, asked: Arc<Notify>) -> Arc<Gate> {
    let asker: Arc<Asker> = Arc::new(move |_: Question| -> Answer {
        let (yes, asked) = (yes.clone(), asked.clone());
        Box::pin(async move {
            asked.notify_one();
            yes.notified().await;
            Ok(())
        })
    });
    Gate::new(asker)
}

/// While the node decides, the operator's bytes of [`MAX_EARLY`] wait at the
/// node, no more of them are sent, and no target is open. After the yes the
/// target gets each byte once, in order.
#[tokio::test(start_paused = true)]
async fn early_data_has_a_bound_and_waits_for_the_verdict() {
    let (yes, asked) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let (mut node_end, lines) = node(identity(2), |_| Ok(()));
    node_end.gate = Some(person(yes.clone(), asked.clone()));
    let mut r = run(identity(1), |_| Ok(()), (node_end, lines), Fault::None, Fault::None);
    let bytes = many();
    let (mut app_r, mut app_w) = tokio::io::split(&mut r.app);
    app_w.write_all(&bytes).await.unwrap();
    tokio::time::timeout(LIMIT, asked.notified()).await.unwrap();
    // Each task that can go on has gone on when the paused clock moves.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(r.opened.load(Ordering::SeqCst), 0, "a target opened before the verdict");
    let carried = r.carried.lock().unwrap().len();
    assert!(carried >= MAX_EARLY, "no early data went: the relay carried {carried} bytes");
    assert!(carried < MAX_EARLY + 2048, "more than the bound went before the verdict: {carried} bytes");
    yes.notify_one();
    let mut back = vec![0u8; bytes.len()];
    tokio::time::timeout(LIMIT, app_r.read_exact(&mut back)).await.unwrap().unwrap();
    assert!(back == bytes, "the target's bytes are not the operator's");
    assert_eq!(r.opened.load(Ordering::SeqCst), 1);
}

/// An application that gives one byte at a time: the head of each message
/// counts, so the bytes on the stream have the same bound, which fits the pipe
/// under the channel.
#[tokio::test(start_paused = true)]
async fn early_data_of_single_bytes_has_the_same_bound() {
    let (yes, asked) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let (mut node_end, lines) = node(identity(2), |_| Ok(()));
    node_end.gate = Some(person(yes.clone(), asked.clone()));
    let mut r = run(identity(1), |_| Ok(()), (node_end, lines), Fault::None, Fault::None);
    tokio::time::timeout(LIMIT, asked.notified()).await.unwrap();
    let bytes = &many()[..2000];
    for byte in bytes {
        r.app.write_all(&[*byte]).await.unwrap();
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let carried = r.carried.lock().unwrap().len();
    assert!(carried < MAX_EARLY + 2048, "{carried} bytes went before the verdict");
    yes.notify_one();
    let mut back = vec![0u8; bytes.len()];
    tokio::time::timeout(LIMIT, r.app.read_exact(&mut back)).await.unwrap().unwrap();
    assert!(back == bytes, "the target's bytes are not the operator's");
}

/// An application that ended its bytes before the verdict: the target gets
/// them and their end.
#[tokio::test(start_paused = true)]
async fn an_early_end_reaches_the_target_after_the_early_data() {
    let mut r = run(identity(1), |_| Ok(()), node(identity(2), |_| Ok(())), Fault::None, Fault::None);
    r.app.write_all(b"the last words").await.unwrap();
    r.app.shutdown().await.unwrap();
    let mut back = Vec::new();
    tokio::time::timeout(LIMIT, r.app.read_to_end(&mut back)).await.unwrap().unwrap();
    assert_eq!(back, b"the last words");
    assert!(tokio::time::timeout(LIMIT, r.session).await.unwrap().unwrap().is_ok());
}

/// A node that refuses the operator while its early data waits, or while
/// more of it comes: no target opens, and the operator hears the refusal,
/// not a cut.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_operator_s_early_data_reaches_no_target() {
    for _ in 0..50 {
        let refusing = node(identity(2), |_| Err("not in the test's list".into()));
        let mut r = run(identity(1), |_| Ok(()), refusing, Fault::None, Fault::None);
        let _ = r.app.write_all(&many()).await;
        let outcome = tokio::time::timeout(LIMIT, r.session).await.unwrap().unwrap();
        assert!(matches!(&outcome, Err(Error::Refused(Refusal::NotAllowed))), "{outcome:?}");
        tokio::time::timeout(LIMIT, r.node_task).await.unwrap().unwrap();
        assert_eq!(r.opened.load(Ordering::SeqCst), 0, "a refused operator opened the target");
    }
}

/// A node that refused still takes what comes, so that the layer under it
/// has no write that fails before the refusal is out. A peer that sends on
/// for ever holds it for a short time only, and reaches no target.
#[tokio::test(start_paused = true)]
async fn a_refused_peer_that_sends_on_holds_the_node_for_a_short_time() {
    let (node_end, _lines) = node(identity(2), |_| Err("not in the test's list".into()));
    let (link, node_link) = tokio::io::duplex(PIPE);
    let opened = Arc::new(AtomicUsize::new(0));
    let open = echo(opened.clone());
    let served = tokio::spawn(async move { ends::serve_node(node_link, &node_end, open).await });
    let (link_r, mut link_w) = tokio::io::split(link);
    let (ours, theirs) = tokio::io::duplex(PIPE);
    let (told, proven) = oneshot::channel();
    tokio::spawn(async move {
        let me = identity(1);
        let offered = e2e::initiate(theirs, &me).await.unwrap();
        let _ = offered.accept(None).await;
        let _ = told.send(());
    });
    let (mut ours_r, mut ours_w) = tokio::io::split(ours);
    let down = tokio::spawn(async move {
        let mut link_r = link_r;
        let _ = tokio::io::copy(&mut link_r, &mut ours_w).await;
        link_r
    });
    let start = tokio::time::Instant::now();
    let send = async {
        let _ = tokio::time::timeout(Duration::from_secs(1), tokio::io::copy(&mut ours_r, &mut link_w)).await;
        // It never ends its bytes, and never stops for long.
        let mut taken = 0;
        while link_w.write_all(&[0; 100]).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(100)).await;
            taken += 1;
        }
        taken
    };
    let ended = tokio::time::timeout(LIMIT, async { tokio::join!(send, served) }).await;
    let (taken, served) = ended.expect("the node let go");
    served.unwrap();
    assert!(taken >= 10, "the node took {taken} writes after its refusal");
    assert!(start.elapsed() <= Duration::from_secs(8), "the node was held for {:?}", start.elapsed());
    assert_eq!(opened.load(Ordering::SeqCst), 0);
    proven.await.unwrap();
    down.abort();
}

/// A stream whose writes fail once the far end is gone, and whose reads still
/// give what came before.
struct Gone {
    inner: DuplexStream,
    /// The writes that still go out.
    writes: usize,
    gone: oneshot::Receiver<()>,
}

impl AsyncRead for Gone {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for Gone {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        if self.writes == 0 {
            let _ = ready!(Pin::new(&mut self.gone).poll(cx));
            return Poll::Ready(Err(io::ErrorKind::BrokenPipe.into()));
        }
        self.writes -= 1;
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// A node that refused and went, as one of an older release does, while the
/// operator writes its early data: the operator hears the refusal, not the
/// write that failed.
#[tokio::test(start_paused = true)]
async fn a_write_that_fails_does_not_hide_the_refusal() {
    let (near, far) = tokio::io::duplex(PIPE);
    let (left, gone) = oneshot::channel();
    tokio::spawn(async move {
        let asked = e2e::respond(far, &identity(2)).await.unwrap();
        let refused = asked.refuse(Refusal::NotAllowed);
        let _ = tokio::time::timeout(Duration::from_secs(1), refused).await;
        let _ = left.send(());
    });
    let first = e2e::First::new(&identity(1), None).unwrap();
    // The first message and the proof go out.
    let mut link = Gone { inner: near, writes: 2, gone };
    link.write_all(first.bytes()).await.unwrap();
    let offered = first.answered(link).await.unwrap();
    let outcome = offered.accept_early(None, None, &mut &b"the first line"[..], e2e::MAX_DATA).await.map(drop);
    assert!(matches!(&outcome, Err(Error::Refused(Refusal::NotAllowed))), "{outcome:?}");
}

/// A handover of the node does not wait for a session that the node refused
/// and whose peer stays.
#[tokio::test(start_paused = true)]
async fn a_handover_does_not_wait_for_a_refused_session() {
    let (node_end, _lines) = node(identity(2), |_| Err("not in the test's list".into()));
    let (holds, id) = (node_end.holds.clone(), SessionId([1; 16]));
    let (mut link, node_link) = pod_session::pipe::pair(PIPE);
    let opened = Arc::new(AtomicUsize::new(0));
    let open = echo(opened.clone());
    let task = async move { ends::serve_node(node_link, &node_end, open).await };
    pod_session::handover::scope(id, async { drop(tokio::spawn(holds.holding(task))) }).await;
    let offered = e2e::initiate(&mut link, &identity(1)).await.unwrap();
    let outcome = offered.accept(None).await.map(drop);
    assert!(matches!(&outcome, Err(Error::Refused(Refusal::NotAllowed))), "{outcome:?}");
    let start = tokio::time::Instant::now();
    let moved = tokio::time::timeout(LIMIT, holds.move_out(link, id)).await.unwrap();
    assert!(moved.is_err(), "a refused session moved");
    assert!(start.elapsed() < Duration::from_secs(1), "the handover waited {:?}", start.elapsed());
    assert_eq!(opened.load(Ordering::SeqCst), 0);
}

/// What one node does with `bytes` from a peer that then waits: how long it
/// is held, how often its target opens, its lines, and what it sent.
async fn node_gets(bytes: &[u8]) -> (Duration, usize, Vec<String>, Vec<u8>) {
    let (node_end, lines) = node(identity(2), |_| Ok(()));
    let (mut link, node_link) = tokio::io::duplex(PIPE);
    let opened = Arc::new(AtomicUsize::new(0));
    let open = echo(opened.clone());
    let start = tokio::time::Instant::now();
    let served = tokio::spawn(async move { ends::serve_node(node_link, &node_end, open).await });
    link.write_all(bytes).await.unwrap();
    tokio::time::timeout(2 * HANDSHAKE_LIMIT, served).await.expect("the node let go").unwrap();
    let held = start.elapsed();
    let mut sent = Vec::new();
    link.read_to_end(&mut sent).await.unwrap();
    let lines = lines.lock().unwrap().clone();
    (held, opened.load(Ordering::SeqCst), lines, sent)
}

/// A frame of the channel around `message`.
fn frame(message: &[u8]) -> Vec<u8> {
    [&(message.len() as u16).to_be_bytes()[..], message].concat()
}

/// What is no first message ends the session with no answer to it, and what
/// is only a key ends at the proof; no target opens.
#[tokio::test(start_paused = true)]
async fn garbage_in_the_place_of_the_first_message_opens_no_target() {
    let magic = &MAGIC[..];
    let key = frame(&[9; 32]);
    // The bytes, and whether the node answers them with its own message.
    let rows: [(&str, Vec<u8>, bool); 6] = [
        ("another protocol", b"SSH-2.0-a client\r\n".to_vec(), false),
        ("an empty frame", [magic, &[0, 0]].concat(), false),
        ("a short key", [magic, &frame(&[9; 31])].concat(), false),
        ("a frame cut short", [magic, &[0, 32, 9, 9]].concat(), false),
        ("a key, then garbage", [magic, &key, &frame(&[7; 200])].concat(), true),
        ("a key, then data of no proof", [magic, &key, &frame(&vec![7; 60_000])].concat(), true),
    ];
    for (what, bytes, answered) in rows {
        let (held, opened, lines, sent) = node_gets(&bytes).await;
        assert_eq!(opened, 0, "{what}: the target opened");
        assert!(held <= HANDSHAKE_LIMIT + Duration::from_secs(1), "{what}: held for {held:?}");
        assert_eq!(sent.len() > MAGIC.len(), answered, "{what}: the node sent {} bytes", sent.len());
        assert!(lines[0].starts_with("a session ended in the channel's handshake"), "{what}: {lines:?}");
    }
}

/// Each byte that an operator sent, early data too, sent again to the node:
/// the node answers the first message with a key of its own, the old proof
/// fails, and no target opens.
#[tokio::test(start_paused = true)]
async fn a_replayed_session_opens_no_target() {
    let (node_end, _lines) = node(identity(2), |_| Ok(()));
    let (mut app, app_end) = tokio::io::duplex(PIPE);
    let (cipher, session) = ends::operator(app_end, identity(1), |_| Ok(()));
    let (node_link, relay_end) = tokio::io::duplex(PIPE);
    let opened = Arc::new(AtomicUsize::new(0));
    let open = echo(opened.clone());
    tokio::spawn(async move { ends::serve_node(node_link, &node_end, open).await });
    tokio::spawn(session);
    let (mut from_operator, mut to_operator) = tokio::io::split(cipher);
    let (mut from_node, mut to_node) = tokio::io::split(relay_end);
    let kept: Arc<Mutex<Vec<u8>>> = Arc::default();
    let keeps = kept.clone();
    tokio::spawn(async move { tokio::io::copy(&mut from_node, &mut to_operator).await });
    tokio::spawn(async move {
        let mut buf = vec![0u8; 4096];
        while let Ok(n) = from_operator.read(&mut buf).await {
            keeps.lock().unwrap().extend_from_slice(&buf[..n]);
            if n == 0 || to_node.write_all(&buf[..n]).await.is_err() {
                break;
            }
        }
    });
    assert_eq!(echo_back(&mut app, b"the first words").await.unwrap(), b"the first words");
    assert_eq!(opened.load(Ordering::SeqCst), 1, "the session itself reached its target");
    let kept = kept.lock().unwrap().clone();
    let first = MAGIC.len() + 2 + 32;
    for (what, bytes) in [("the first message", &kept[..first]), ("the whole session", &kept[..])] {
        let (held, opened, lines, sent) = node_gets(bytes).await;
        assert_eq!(opened, 0, "{what}: a replay opened the target");
        assert!(held <= HANDSHAKE_LIMIT + Duration::from_secs(1), "{what}: held for {held:?}");
        assert!(sent.len() > MAGIC.len(), "{what}: the node answers a first message");
        assert!(lines[0].starts_with("a session ended in the channel's handshake"), "{what}: {lines:?}");
    }
}
