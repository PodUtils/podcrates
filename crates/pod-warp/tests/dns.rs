//! Names inside the tunnel, against the stand-in edge on the loopback: the
//! question over UDP, the question over TCP when UDP gives no answer, and
//! the cache of a session and of a view.

mod common;

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use common::dead;
use common::edge::{self, Edge, Route};
use pod_core::{Dial, Target};
use pod_testkit::stand;
use pod_warp::Warp;
use pod_warp::dns::DnsCache;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

fn limit() -> Duration {
    pod_testkit::host::scaled(Duration::from_secs(10))
}
const ECHO_TCP: u16 = 80;

async fn world() -> (stand::warp::Api, stand::Stand, Edge, Arc<common::Moved>) {
    let echo = edge::echo_server().await;
    let api = stand::warp::Api::new("", "192.0.2.1", "2001:db8::1");
    let edge = Edge::start(api.clone(), vec![Route { port: ECHO_TCP, outside: echo }]).await;
    api.serve_key(&edge.pem());
    let served = stand::http(api.handler()).unwrap();
    let moved = common::Moved::new(vec![(edge::door_v4(), dead()), (edge::door_v6(), edge.addr)]);
    (api, served, edge, moved)
}

/// Dial the echo service by its name; the address that answered.
async fn echo_by_name(net: &pod_warp::WarpNet) -> SocketAddr {
    let target = Target::Name { host: "echo.test".into(), port: ECHO_TCP };
    let deadline = tokio::time::Instant::now() + limit();
    let mut connected = net.dial(&target, deadline).await.unwrap();
    connected.io.write_all(b"by name").await.unwrap();
    let mut got = [0u8; 7];
    tokio::time::timeout(limit(), connected.io.read_exact(&mut got)).await.expect("an echo").unwrap();
    assert_eq!(&got, b"by name");
    connected.peer.unwrap()
}

fn questions(edge: &Edge) -> usize {
    edge.watch.dns_questions.load(Ordering::SeqCst)
}

fn tcp_questions(edge: &Edge) -> usize {
    edge.watch.dns_tcp_questions.load(Ordering::SeqCst)
}

/// A name goes over UDP, and the session keeps the answer for its TTL: the
/// second dial asks no question.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_goes_over_udp_and_the_session_keeps_it() {
    pod_testkit::need_loopback!();
    let (_api, served, edge, moved) = world().await;
    let (settings, _kept) = common::settings(&format!("http://{}", served.addr()), moved);
    let net = Warp::register(settings).await.unwrap().connect().await.unwrap();
    let (before, tcp_before) = (questions(&edge), tcp_questions(&edge));
    assert_eq!(echo_by_name(&net).await.ip(), IpAddr::V4(edge::NAME_IP));
    let asked = questions(&edge) - before;
    assert!(asked >= 1, "the question went over UDP");
    assert_eq!(tcp_questions(&edge), tcp_before, "a UDP answer needs no TCP question");
    assert_eq!(echo_by_name(&net).await.ip(), IpAddr::V4(edge::NAME_IP));
    assert_eq!(questions(&edge) - before, asked, "the second dial took the answer of the cache");
}

/// UDP that gives no answer costs at most the UDP wait: the question then
/// goes over TCP, and the dial succeeds in the time limit of the lookup.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lost_udp_answer_goes_over_tcp() {
    pod_testkit::need_loopback!();
    let (_api, served, edge, moved) = world().await;
    let (settings, _kept) = common::settings(&format!("http://{}", served.addr()), moved);
    let net = Warp::register(settings).await.unwrap().connect().await.unwrap();
    edge.watch.dns_drop.store(usize::MAX / 2, Ordering::SeqCst);
    let start = std::time::Instant::now();
    assert_eq!(echo_by_name(&net).await.ip(), IpAddr::V4(edge::NAME_IP));
    let took = start.elapsed();
    assert!(tcp_questions(&edge) >= 1, "the question went over TCP");
    assert!(took >= pod_warp::dns::UDP_TIMEOUT / 2, "UDP had its wait: {took:?}");
    assert!(took < pod_warp::net::DNS_TIMEOUT, "TCP answered in time: {took:?}");
}

/// Each session has its own cache; one cache in the settings is shared by
/// the sessions that take it (the lanes of one view).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cache_is_shared_only_when_given() {
    pod_testkit::need_loopback!();
    let (_api, served, edge, moved) = world().await;
    let (settings, _kept) = common::settings(&format!("http://{}", served.addr()), moved.clone());
    let warp = Warp::register(settings).await.unwrap();
    let first = warp.connect().await.unwrap();
    echo_by_name(&first).await;
    let second = warp.connect().await.unwrap();
    let before = questions(&edge);
    echo_by_name(&second).await;
    assert!(questions(&edge) > before, "a new session asks again");

    let (mut settings, _kept) = common::settings(&format!("http://{}", served.addr()), moved);
    let cache = Arc::new(DnsCache::new());
    settings.net.dns_cache = Some(cache.clone());
    let warp = Warp::register(settings).await.unwrap();
    echo_by_name(&warp.connect().await.unwrap()).await;
    assert!(!cache.is_empty());
    let other = warp.connect().await.unwrap();
    let before = questions(&edge);
    echo_by_name(&other).await;
    assert_eq!(questions(&edge), before, "the shared cache answered");
}

/// The cache is the answer of a dial when it knows each family: a dial to a
/// name with a cached A and a cached "no AAAA" asks no question.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dial_takes_the_addresses_of_the_cache() {
    pod_testkit::need_loopback!();
    let (_api, served, edge, moved) = world().await;
    let (mut settings, _kept) = common::settings(&format!("http://{}", served.addr()), moved);
    let cache = Arc::new(DnsCache::new());
    cache.put("echo.test", pod_dns::wire::A, &[IpAddr::V4(edge::NAME_IP)], Some(60));
    cache.put("echo.test", pod_dns::wire::AAAA, &[], Some(60));
    settings.net.dns_cache = Some(cache.clone());
    let net = Warp::register(settings).await.unwrap().connect().await.unwrap();
    let before = (questions(&edge), tcp_questions(&edge));
    assert_eq!(echo_by_name(&net).await.ip(), IpAddr::V4(edge::NAME_IP));
    assert_eq!((questions(&edge), tcp_questions(&edge)), before, "no question");
}
