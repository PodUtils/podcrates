//! Regression tests for relay close-reason propagation (`1009 session byte cap`)
//! and active flow cut counts (`warp.live.overflow`) in `WarpNet` and `Live`.

mod common;

use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use common::Kept;
use common::edge::{self, Edge, Route};
use pod_core::{BoxFuture, Connected, Dial, Failure, Level, Stage, Target};
use pod_testkit::stand;
use pod_warp::leg::Relay;
use pod_warp::live::{Live, LiveSettings};
use pod_warp::net::Renew;
use pod_warp::{Meter, Warp, WarpNet};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::watch;

const LIMIT: Duration = Duration::from_secs(10);
const ECHO_TCP: u16 = 80;
const CAP_REASON: &str = "the relay closed the session (1009 session byte cap) (the session passed the byte limit of the relay; open a new session)";

/// A stream wrapping TCP to the edge that simulates a relay `1009 session byte cap`
/// close on demand via a `watch` trigger (matching `pod_relay::stream::of`).
struct CappedStream {
    inner: TcpStream,
    cut: watch::Receiver<bool>,
}

impl CappedStream {
    fn cap_error() -> io::Error {
        io::Error::new(io::ErrorKind::ConnectionReset, CAP_REASON)
    }
}

impl AsyncRead for CappedStream {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        if *self.cut.borrow() {
            return Poll::Ready(Err(Self::cap_error()));
        }
        let poll = Pin::new(&mut self.inner).poll_read(cx, buf);
        if poll.is_pending() {
            let mut cut = self.cut.clone();
            let waker = cx.waker().clone();
            tokio::spawn(async move {
                let _ = cut.changed().await;
                waker.wake();
            });
        }
        poll
    }
}

impl AsyncWrite for CappedStream {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        if *self.cut.borrow() {
            return Poll::Ready(Err(Self::cap_error()));
        }
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// Dialer that gives each opened stream its own `1009` cut trigger so tests
/// can cut session 1 cleanly while letting session 2 stay open.
struct CappedDial {
    edge: SocketAddr,
    triggers: Mutex<Vec<watch::Sender<bool>>>,
}

impl CappedDial {
    fn new(edge: SocketAddr) -> Arc<Self> {
        Arc::new(Self { edge, triggers: Mutex::new(Vec::new()) })
    }

    fn cut(&self, index: usize) {
        let _ = self.triggers.lock().unwrap()[index].send(true);
    }
}

impl Dial for CappedDial {
    fn label(&self) -> String {
        "capped test relay".into()
    }

    fn dial<'a>(
        &'a self,
        _target: &'a Target,
        _deadline: tokio::time::Instant,
    ) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(async move {
            let tcp = TcpStream::connect(self.edge)
                .await
                .map_err(|e| Failure::io(Stage::Connect, "connecting capped relay", e))?;
            let (tx, rx) = watch::channel(false);
            self.triggers.lock().unwrap().push(tx);
            Ok(Connected { peer: Some(self.edge), ..Connected::new(Box::new(CappedStream { inner: tcp, cut: rx })) })
        })
    }
}

async fn open_echo_flow(net: &WarpNet) -> pod_core::BoxedIo {
    let target = Target::Addr(([198, 51, 100, 9], ECHO_TCP).into());
    let mut flow = net.dial(&target, tokio::time::Instant::now() + LIMIT).await.unwrap().io;
    flow.write_all(b"hi").await.unwrap();
    let mut buf = [0u8; 2];
    flow.read_exact(&mut buf).await.unwrap();
    assert_eq!(&buf, b"hi");
    flow
}

async fn wait_for_overflow(kept: &Kept) -> String {
    tokio::time::timeout(LIMIT, async {
        loop {
            if let Some(ev) = kept.events.lock().unwrap().iter().find(|e| e.kind == "warp.live.overflow") {
                assert_eq!(ev.level, Level::Warn);
                return ev.text.clone();
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("warp.live.overflow event")
}

/// When a capped relay closes a current session with `1009 session byte cap`
/// while 2 flows are active, `WarpNet` propagates the 1009 close reason,
/// snapshots `cut_flows() == 2`, and `Live` emits a `warp.live.overflow`
/// warning naming both the close reason and the cut flow count.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn capped_relay_close_propagates_reason_and_counts_cut_flows() {
    pod_testkit::need_loopback!();
    let echo = edge::echo_server().await;
    let api = stand::warp::Api::new("", "192.0.2.1", "2001:db8::1");
    let edge = Edge::start(api.clone(), vec![Route { port: ECHO_TCP, outside: echo }]).await;
    api.serve_key(&edge.pem());
    let served = stand::http(api.handler()).unwrap();

    let capped = CappedDial::new(edge.addr);
    let (settings, kept) = common::settings(&format!("http://{}", served.addr()), capped.clone());
    let warp = Arc::new(Warp::register(settings).await.unwrap());
    let live_settings = LiveSettings {
        base: Duration::from_millis(50),
        probe: None,
        report: warp.settings().report.clone(),
        ..LiveSettings::default()
    };
    let live: Arc<Live<WarpNet>> = warp.connect_live(&live_settings).await.unwrap();
    let first = live.get().await.unwrap();

    let _flow1 = open_echo_flow(&first).await;
    let _flow2 = open_echo_flow(&first).await;
    assert_eq!(first.open_flows(), 2);

    capped.cut(0);

    let warn = wait_for_overflow(&kept).await;
    assert!(first.is_closed());
    let reason = first.close_reason().expect("close reason recorded");
    assert!(reason.contains("1009") && reason.contains("session byte cap"), "{reason}");
    assert_eq!(first.cut_flows(), 2, "two active flows were cut");
    assert!(warn.contains("2 open flows") && warn.contains("1009") && warn.contains("session byte cap"), "{warn}");

    // Dropping the dead flows brings open_flows back to 0 while cut_flows stays 2.
    drop(_flow1);
    drop(_flow2);
    assert_eq!(first.open_flows(), 0);
    assert_eq!(first.cut_flows(), 2);
}

/// When a renewed session is draining and hits `1009 session byte cap` with an
/// active flow still open, `Live` immediately logs a `warp.live.overflow`
/// warning naming the draining session, cut flow count, and close reason.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn draining_session_hitting_byte_cap_emits_overflow_warning() {
    pod_testkit::need_loopback!();
    let echo = edge::echo_server().await;
    let api = stand::warp::Api::new("", "192.0.2.1", "2001:db8::1");
    let edge = Edge::start(api.clone(), vec![Route { port: ECHO_TCP, outside: echo }]).await;
    api.serve_key(&edge.pem());
    let served = stand::http(api.handler()).unwrap();

    let capped = CappedDial::new(edge.addr);
    let spent = Arc::new(AtomicBool::new(false));
    let flag = spent.clone();
    let meter: Meter = Arc::new(move |io| {
        let flag = flag.clone();
        let renew: Renew = Arc::new(move || flag.load(Ordering::SeqCst));
        (io, renew)
    });
    let mut relay = Relay::new(capped.clone(), "https://relay.example");
    relay.delay = Duration::from_millis(20);
    relay.meter = Some(meter);

    let (mut settings, kept) = common::settings(
        &format!("http://{}", served.addr()),
        common::Moved::new(vec![(edge::door_v4(), common::dead()), (edge::door_v6(), common::dead())]),
    );
    settings.relay = Some(relay);
    let warp = Arc::new(Warp::register(settings).await.unwrap());
    let live_settings = LiveSettings {
        base: Duration::from_millis(50),
        probe: None,
        report: warp.settings().report.clone(),
        ..LiveSettings::default()
    };
    let live: Arc<Live<WarpNet>> = warp.connect_live(&live_settings).await.unwrap();
    let first = live.get().await.unwrap();
    let _flow = open_echo_flow(&first).await;
    assert_eq!(first.open_flows(), 1);

    // Flip budget spent so Live renews into session 2 while session 1 drains.
    spent.store(true, Ordering::SeqCst);
    tokio::time::timeout(LIMIT, async {
        while live.reconnects() == 0 {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("session renewed");
    spent.store(false, Ordering::SeqCst);
    assert!(!first.is_closed(), "draining session stays open while under hard cap");

    // Now the relay enforces its hard 1009 cap on the draining session 1.
    capped.cut(0);

    let warn = wait_for_overflow(&kept).await;
    assert_eq!(first.cut_flows(), 1);
    assert!(
        warn.contains("draining WARP session")
            && warn.contains("1 open flow")
            && warn.contains("1009")
            && warn.contains("session byte cap"),
        "{warn}"
    );
}
