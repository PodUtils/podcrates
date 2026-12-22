//! The time of one DNS exchange on UDP (`resolver::udp_exchange_timed`), the
//! clock of the sample of the data path: from the end of the send of the
//! question to its answer. The bind of the socket, a wait for room to send
//! and a send that would block are before the clock; a resend gives no
//! time; an answer with another id, from another address, without a whole
//! header or without the bit of a response is passed over; a short
//! question is refused. A loopback server stands in for the resolver.

use std::future::Future as _;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use pod_core::datagrams::{RecvMeta, SystemDatagrams, Transmit};
use pod_core::{BoxFuture, Class, Connected, Datagrams, Dial, Failure, Stage, Target};
use pod_warp::resolver::{question, udp_exchange_timed};

/// The wait of the bind of the socket of the exchange.
const SETUP: Duration = Duration::from_millis(300);
/// The wait for room to send.
const BLOCKED: Duration = Duration::from_millis(300);
/// The wait of the server before its answer.
const ANSWER: Duration = Duration::from_millis(25);
const LIMIT: Duration = Duration::from_secs(3);
const RESEND: Duration = Duration::from_millis(500);

/// A socket whose first send waits [`BLOCKED`] for room, then would block
/// `would_block` times.
#[derive(Debug)]
struct Slow {
    inner: SystemDatagrams,
    room: Mutex<Option<Pin<Box<tokio::time::Sleep>>>>,
    would_block: AtomicUsize,
}

impl Datagrams for Slow {
    fn poll_writable(&self, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        let mut room = self.room.lock().unwrap();
        if let Some(wait) = room.as_mut() {
            if wait.as_mut().poll(cx).is_pending() {
                return Poll::Pending;
            }
            *room = None;
        }
        self.inner.poll_writable(cx)
    }

    fn try_send(&self, transmit: &Transmit<'_>) -> std::io::Result<()> {
        if self.would_block.load(Ordering::SeqCst) > 0 {
            self.would_block.fetch_sub(1, Ordering::SeqCst);
            return Err(std::io::ErrorKind::WouldBlock.into());
        }
        self.inner.try_send(transmit)
    }

    fn poll_recv(
        &self,
        cx: &mut Context<'_>,
        bufs: &mut [std::io::IoSliceMut<'_>],
        meta: &mut [RecvMeta],
    ) -> Poll<std::io::Result<usize>> {
        self.inner.poll_recv(cx, bufs, meta)
    }

    fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.inner.local_addr()
    }
}

/// A way whose UDP socket takes [`SETUP`] to bind; with `blocked`, its
/// first send waits [`BLOCKED`] for room and would block three times.
struct Way {
    blocked: bool,
}

impl Dial for Way {
    fn label(&self) -> String {
        "a slow socket of the test".into()
    }

    fn dial<'a>(&'a self, _: &'a Target, _: tokio::time::Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(async { Err(Failure::new(Stage::Connect, Class::Usage, "no TCP in the test")) })
    }

    fn datagrams<'a>(&'a self) -> BoxFuture<'a, Result<Arc<dyn Datagrams>, Failure>> {
        Box::pin(async move {
            tokio::time::sleep(SETUP).await;
            let inner = SystemDatagrams::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
            let room = self.blocked.then(|| Box::pin(tokio::time::sleep(BLOCKED)));
            let would_block = AtomicUsize::new(if self.blocked { 3 } else { 0 });
            Ok(Arc::new(Slow { inner, room: Mutex::new(room), would_block }) as Arc<dyn Datagrams>)
        })
    }
}

/// What the stand-in resolver does with each question.
#[derive(Clone, Copy)]
enum Answer {
    /// The answer after [`ANSWER`].
    Late,
    /// No answer to the first question; the answer to the next.
    DropFirst,
    /// First an answer with another id, then the answer.
    WrongIdFirst,
    /// First the id alone (two bytes) and an answer without the bit of a
    /// response, then the answer.
    ShortFirst,
    /// First the answer from another address, then the answer.
    OtherSourceFirst,
    /// The id alone, never a whole answer.
    ShortOnly,
}

/// A resolver on the loopback that answers as `how` says; its address.
async fn resolver(how: Answer) -> SocketAddr {
    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let other = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let at = socket.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = [0u8; 512];
        let mut seen = 0;
        while let Ok((n, from)) = socket.recv_from(&mut buf).await {
            seen += 1;
            let mut answer = buf[..n].to_vec();
            answer[2] |= 0x80;
            match how {
                Answer::DropFirst if seen == 1 => continue,
                Answer::WrongIdFirst => {
                    let mut wrong = answer.clone();
                    wrong[0] ^= 0xff;
                    let _ = socket.send_to(&wrong, from).await;
                }
                Answer::ShortFirst => {
                    let _ = socket.send_to(&answer[..2], from).await;
                    let _ = socket.send_to(&buf[..n], from).await;
                }
                Answer::OtherSourceFirst => {
                    let _ = other.send_to(&answer, from).await;
                }
                Answer::ShortOnly => {
                    let _ = socket.send_to(&answer[..2], from).await;
                    continue;
                }
                _ => {}
            }
            tokio::time::sleep(ANSWER).await;
            let _ = socket.send_to(&answer, from).await;
        }
    });
    at
}

async fn exchange(how: Answer, blocked: bool) -> Result<(Vec<u8>, Option<Duration>), String> {
    let query = question("check.example", 1).unwrap();
    udp_exchange_timed(&Way { blocked }, resolver(how).await, &query, LIMIT, RESEND).await
}

/// The time starts when the send is done: the slow bind, the wait for room
/// and the sends that would block are not in it.
#[tokio::test]
async fn the_clock_runs_from_the_end_of_the_one_send_to_its_answer() {
    let started = Instant::now();
    let (_, took) = exchange(Answer::Late, true).await.unwrap();
    let took = took.expect("one send, one answer");
    assert!(took >= ANSWER, "{took:?}");
    assert!(took < BLOCKED, "the wait to send is not in the time: {took:?}");
    assert!(started.elapsed() >= SETUP + BLOCKED + ANSWER);
    let (_, took) = exchange(Answer::Late, false).await.unwrap();
    assert!(took.is_some_and(|t| t >= ANSWER && t < SETUP), "{took:?}");
}

/// A resend gives no time; an answer that is not one is passed over and
/// the time of the real answer counts.
#[tokio::test]
async fn only_a_whole_answer_to_the_one_send_counts() {
    assert_eq!(exchange(Answer::DropFirst, false).await.unwrap().1, None, "the answer came to a resend");
    for how in [Answer::WrongIdFirst, Answer::ShortFirst, Answer::OtherSourceFirst] {
        let (answer, took) = exchange(how, false).await.unwrap();
        assert!(answer.len() >= pod_warp::resolver::DNS_HEADER && answer[2] & 0x80 != 0);
        assert!(took.is_some_and(|t| t >= ANSWER), "{took:?}");
    }
}

/// A short question is refused, a reply of the id alone is no answer: no
/// panic, and no time.
#[tokio::test]
async fn short_input_and_short_replies_give_no_time() {
    let at = resolver(Answer::Late).await;
    let refused = udp_exchange_timed(&Way { blocked: false }, at, &[0x12], LIMIT, RESEND).await;
    assert!(refused.is_err(), "a question of one byte");
    let at = resolver(Answer::ShortOnly).await;
    let query = question("check.example", 1).unwrap();
    let none = udp_exchange_timed(&Way { blocked: false }, at, &query, Duration::from_millis(700), RESEND).await;
    assert!(none.is_err(), "the id alone is no answer: {none:?}");
}
