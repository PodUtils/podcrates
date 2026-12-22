//! The time of the first answer of the check at the open of a session
//! (`WarpNet::first_answer`), against the stand-in API and the stand-in edge
//! on the loopback. podnet keeps it as a sample of the data path of the
//! relay host that carries the session: it is the time of one question and
//! its answer alone, never the time of the open, of a resend, of a later
//! check, of an answer that the check refused or of a session with no check.

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use common::dead;
use common::edge::{self, Edge};
use pod_core::{BoxFuture, Connected, Dial, Failure, Target};
use pod_testkit::stand;
use pod_warp::{DataPathCheck, Warp};

/// The wait of the open: each dial of a front door waits this long first.
const SETUP: Duration = Duration::from_millis(500);
/// The wait of the edge before its answer to the first question.
const FIRST: Duration = Duration::from_millis(25);
/// The wait of the edge before its answer to a later check.
const LATER: Duration = Duration::from_millis(200);

/// A dial that waits [`SETUP`] before each dial of `0`: the open of a
/// session is slow, its data path is not.
struct Slow(Arc<dyn Dial>);

impl Dial for Slow {
    fn label(&self) -> String {
        "a slow dial of the test".into()
    }

    fn dial<'a>(
        &'a self,
        target: &'a Target,
        deadline: tokio::time::Instant,
    ) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(async move {
            tokio::time::sleep(SETUP).await;
            self.0.dial(target, deadline).await
        })
    }
}

/// The check of the tests: one server on UDP, short bounds.
fn check() -> DataPathCheck {
    let servers = pod_warp::resolver::parse_resolvers(&["1.1.1.1:53".into()]).unwrap();
    DataPathCheck {
        servers,
        limit: Duration::from_millis(1500),
        resend: Duration::from_millis(600),
        ..DataPathCheck::default()
    }
}

/// The stand-in API and edge; the IPv4 door refuses, the IPv6 door is the
/// edge, each dial through [`Slow`].
async fn world() -> (Warp, stand::Stand, Edge, Arc<rustls::ClientConfig>) {
    let (dot, tls) = common::dot::dot_server().await;
    let api = stand::warp::Api::new("", "192.0.2.1", "2001:db8::1");
    let edge = Edge::start(api.clone(), vec![edge::Route { port: 853, outside: dot }]).await;
    api.serve_key(&edge.pem());
    let served = stand::http(api.handler()).unwrap();
    let moved = common::Moved::new(vec![(edge::door_v4(), dead()), (edge::door_v6(), edge.addr)]);
    let slow: Arc<dyn Dial> = Arc::new(Slow(moved));
    let (settings, _) = common::settings(&format!("http://{}", served.addr()), slow);
    let warp = Warp::register(settings).await.unwrap();
    (warp, served, edge, tls)
}

/// A session of `warp` with the check `check`.
fn with_check(warp: &Warp, check: Option<DataPathCheck>) -> Warp {
    let mut settings = warp.settings().clone();
    settings.net.check = check;
    Warp::from_parts(settings, warp.device().clone(), warp.identity().clone())
}

/// One sample of [`FIRST`]: not the open of [`SETUP`], not the later check
/// of [`LATER`]. No sample with the check off, with an answer that the
/// check refuses, or with an answer to a resend alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn first_response_timing() {
    pod_testkit::need_loopback!();
    let (warp, _served, edge, tls) = world().await;
    let checked = with_check(&warp, Some(check()));
    edge.watch.dns_delay_ms.store(FIRST.as_millis() as u64, Ordering::SeqCst);
    let net = checked.connect().await.unwrap();
    let first = net.first_answer().expect("a sample of the first answer");
    assert!(first >= FIRST, "{first:?}");
    assert!(first < SETUP, "the open is not in the sample: {first:?}");
    edge.watch.dns_delay_ms.store(LATER.as_millis() as u64, Ordering::SeqCst);
    let later = net.check_data_path(&check()).await.unwrap();
    assert!(later >= LATER, "{later:?}");
    assert_eq!(net.first_answer(), Some(first), "a later check changes no sample");
    edge.watch.dns_delay_ms.store(0, Ordering::SeqCst);

    let off = with_check(&warp, None).connect().await.unwrap();
    assert_eq!(off.first_answer(), None, "the check off");

    edge.watch.dns_drop.store(1, Ordering::SeqCst);
    let resent = checked.connect().await.unwrap();
    assert!(resent.checked().is_some(), "the resend passed the check");
    assert_eq!(resent.first_answer(), None, "an answer to a resend alone");

    // Each question to the first server is lost: the second server answers
    // the check, and its time is no sample.
    let two = pod_warp::resolver::parse_resolvers(&["1.1.1.1:53,1.0.0.1:53".into()]).unwrap();
    let both = with_check(&warp, Some(DataPathCheck { servers: two, ..check() }));
    edge.watch.dns_drop.store(3, Ordering::SeqCst);
    let second = both.connect().await.unwrap();
    assert!(second.checked().is_some(), "the second server passed the check");
    assert_eq!(second.first_answer(), None, "an answer of the second server");
    edge.watch.dns_drop.store(0, Ordering::SeqCst);

    // DNS over TLS: the exchange of the check has a handshake in it.
    let dot = pod_warp::resolver::parse_resolvers(&["tls://1.1.1.1".into()]).unwrap();
    let over_tls = with_check(&warp, Some(DataPathCheck { servers: dot, tls: Some(tls), ..check() }));
    let tls_net = over_tls.connect().await.unwrap();
    assert!(tls_net.checked().is_some(), "the check over TLS passed");
    assert_eq!(tls_net.first_answer(), None, "an answer over TLS");

    edge.watch.dns_wrong_id.store(true, Ordering::SeqCst);
    let refused = checked.connect().await;
    assert!(refused.is_err(), "an answer with another id passes no check");
    edge.watch.dns_wrong_id.store(false, Ordering::SeqCst);
}

/// The note of the way goes with the stream of each dial into the session
/// over it: a dial that fails (the IPv4 door refuses) gives no note, and
/// each session has the note of its own stream.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_session_keeps_the_note_of_its_own_stream() {
    pod_testkit::need_loopback!();
    let (warp, _served, _edge, _) = world().await;
    let made = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut settings = warp.settings().clone();
    let count = made.clone();
    settings.way.note = Some(Arc::new(move |_io: &pod_core::BoxedIo| {
        let n = count.fetch_add(1, Ordering::SeqCst);
        Some(Arc::new(n) as Arc<dyn std::any::Any + Send + Sync>)
    }));
    settings.net.check = None;
    let noted = Warp::from_parts(settings, warp.device().clone(), warp.identity().clone());
    let a = noted.connect().await.unwrap();
    let b = noted.connect().await.unwrap();
    let of = |net: &pod_warp::WarpNet| net.note().and_then(|n| n.downcast_ref::<usize>().copied());
    assert_eq!((of(&a), of(&b)), (Some(0), Some(1)), "one note for each stream that carried a session");
    assert_eq!(made.load(Ordering::SeqCst), 2, "a refused dial gives no note");
    let plain = with_check(&warp, None).connect().await.unwrap();
    assert!(plain.note().is_none(), "a way with no note");
}
