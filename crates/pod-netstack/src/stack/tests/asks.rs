//! What the app asks of the reactor is never lost (T-4574): an abort and a
//! close behind many other asks, and the wake of a write that finds the channel
//! full.

use std::cell::RefCell;
use std::rc::Rc;
use std::task::{Wake, Waker};

use smoltcp::wire::TcpControl;

use super::super::socket::AT_A_FULL_CHANNEL;
use super::closed::accepted;
use super::peer::{PEER, Peer, Segment};
use super::storm::Lab;
use super::*;

/// An app that changes Nagle many times before the reactor looks, and then
/// aborts or closes: the peer gets the RST, or the FIN.
#[tokio::test]
async fn an_abort_and_a_close_behind_many_asks_are_not_lost() {
    for (want, end) in [
        (TcpControl::Rst, TcpStream::abort as fn(&TcpStream)),
        (TcpControl::Fin, TcpStream::shutdown),
    ] {
        let (mut net, peer, mut stream) = accepted(StackConfig::default()).await;
        // No await: the reactor has no turn.
        (0..100).for_each(|n| stream.set_nodelay(n % 2 == 0));
        end(&stream);
        let segment = tokio::time::timeout(Duration::from_secs(5), peer.out.recv()).await;
        let segment = Segment::parse(&segment.unwrap_or_else(|_| panic!("the {want:?} is lost")));
        assert_eq!(segment.control, want);
        net.shutdown().await;
    }
}

/// The last ask of the two about Nagle stays.
#[test]
fn the_last_ask_about_nagle_stays() {
    let held = Held::default();
    assert_eq!(asked_nodelay(held.asks()), None);
    for last in [true, false] {
        held.ask_nodelay(!last);
        held.ask(ASK_CLOSE);
        held.ask_nodelay(last);
        let asks = held.asks();
        assert_eq!((asked_nodelay(asks), asks & ASK_CLOSE), (Some(last), ASK_CLOSE));
        assert_eq!(held.asks(), 0, "an ask comes two times");
    }
}

/// A waker that tells whether something woke it.
#[derive(Default)]
struct Woken(AtomicBool);

impl Wake for Woken {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Release);
    }
}

/// A write finds the channel to the reactor full. The reactor, on another
/// thread, empties the channel before the write left its waker: it wakes
/// nobody, and nothing wakes the write later. The write must look again.
#[test]
fn a_write_does_not_wait_for_a_channel_that_is_empty() {
    let config = StackConfig { nodelay: true, ..StackConfig::default() };
    let device = link_device(&config, false);
    let mut lab = Lab::over(config, device);
    let (reply, mut stream) = oneshot::channel();
    lab.core.handle(Command::Connect { remote: PEER, local_port: 0, reply });
    let mut stream = stream.try_recv().unwrap().unwrap();
    lab.pass(0);
    let mut peer = Peer::new(lab.into.clone(), lab.out.clone(), stream.local_addr());
    peer.ack = Some(Segment::parse(&lab.out.pop().expect("no SYN")).seq + 1);
    peer.send(TcpControl::Syn, &[]);
    lab.pass(0);
    let lab = Rc::new(RefCell::new(lab));
    let woken = Arc::new(Woken::default());
    let waker = Waker::from(woken.clone());
    let mut cx = Context::from_waker(&waker);
    let mut write = || Pin::new(&mut stream).poll_write(&mut cx, &[7; 10]);
    // The channel holds 64 writes.
    for n in 0..64 {
        assert!(write().is_ready(), "write {n}");
    }
    let reactor = lab.clone();
    AT_A_FULL_CHANNEL.set(Some(Box::new(move || reactor.borrow_mut().pass(0))));
    let ready = write().is_ready();
    assert!(AT_A_FULL_CHANNEL.take().is_none(), "the channel was not full");
    lab.borrow_mut().pass(0);
    assert!(ready || woken.0.load(Ordering::Acquire), "the write waits for a channel that is empty");
}
