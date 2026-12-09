//! The quic carrier (T-423, PodUtils/podnet#515): a link over one stream
//! of a QUIC connection carries streams; the dial goes over the datagrams
//! of the caller's way out; the accept gives the key of the client;
//! another key is refused on each side and named; a peer that stops in its
//! handshake holds no other one; a silent listener ends the dial at its
//! time limit; the bytes before a drop reach the peer; an address out of
//! its form is a usage error.

#![cfg(feature = "quic")]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::dgram::{OneName, UdpWay};
use common::quic::{at, bound, carrier};
use common::tcp::{id, ring};
use common::{echo, limit, pattern};
use pod_core::{Class, Target};
use pod_identity::KeyName;
use pod_link::quic::{self, Quic};
use pod_link::tcp::{Refusal, refusal};
use pod_link::{Carrier, CarrierErrorKind, Facts, Link, Listener, Role, Settings};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::timeout;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_link_over_quic_carries_streams() {
    pod_testkit::need_loopback!();
    let (server, client) = (id(1), id(2));
    let way = Arc::new(UdpWay::default());
    let listening = carrier(1, &[client.public()]);
    let dialing = carrier(2, &[]).with_way(way.clone());
    let mut door = bound(&listening).await;
    assert_eq!(door.address(), door.local_addr().to_string());
    let address = at(&server.public(), &door);
    let both = async { tokio::join!(dialing.dial(&address), door.accept_peer()) };
    let (near, far) = timeout(limit(), both).await.expect("the dial and the accept in time");
    let (near, far) = (near.expect("the dial"), far.expect("the accept"));
    assert_eq!(far.peer, Some(client.public()), "the accept gives the key of the client");
    assert_eq!(way.sockets.load(Ordering::SeqCst), 1, "the dial goes over the datagrams of the way out");

    let dialer = Link::new(near, Role::Dialer, Settings::default()).unwrap();
    let _echo = echo(Link::new(far.io, Role::Listener, Settings::default()).unwrap());
    let mut moves = Vec::new();
    for seed in 0..3u32 {
        let mut stream = dialer.open().unwrap();
        moves.push(tokio::spawn(async move {
            let data = pattern(seed, 256 << 10);
            let (mut reader, mut writer) = tokio::io::split(&mut stream);
            let send = async {
                writer.write_all(&data).await.unwrap();
                writer.shutdown().await.unwrap();
            };
            let mut back = Vec::new();
            let (_, read) = tokio::join!(send, reader.read_to_end(&mut back));
            read.unwrap();
            assert!(back == data, "stream {seed}: the bytes came back whole");
        }));
    }
    for each in moves {
        timeout(limit(), each).await.expect("the echo in time").unwrap();
    }
    dialer.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_connect_gives_the_key_of_the_listener_and_a_name_resolves_through_the_resolver() {
    pod_testkit::need_loopback!();
    let (server, client) = (id(1), id(2));
    let listening = carrier(1, &[client.public()]);
    let mut door = bound(&listening).await;
    let names = Arc::new(OneName { name: "link.example", addr: door.local_addr(), asked: AtomicUsize::new(0) });
    let dialing = carrier(2, &[]).with_resolver(names.clone());
    let target = Target::Name { host: "link.example".into(), port: door.local_addr().port() };
    let named = KeyName::parse(&server.public().display_fingerprint()).unwrap();
    let both = async { tokio::join!(dialing.connect(&target, &named), door.accept_key()) };
    let (near, far) = timeout(limit(), both).await.expect("in time");
    assert_eq!(near.expect("the connect").1, server.public());
    assert_eq!(far.expect("the accept").1, client.public());
    assert_eq!(names.asked.load(Ordering::SeqCst), 1, "the name goes to the resolver of the caller");
    let other = Target::Name { host: "other.example".into(), port: 7000 };
    let e = dialing.connect(&other, &named).await.err().expect("a name that the resolver does not know");
    assert_eq!(e.kind, CarrierErrorKind::NotFound, "{e}");
}

#[tokio::test]
async fn the_dialer_refuses_a_listener_of_another_key_and_names_it() {
    pod_testkit::need_loopback!();
    let (server, client, stranger) = (id(1), id(2), id(3));
    let mut door = bound(&carrier(1, &[client.public()])).await;
    let dialing = carrier(2, &[]);
    let address = at(&stranger.public(), &door);
    let both = async { tokio::join!(dialing.dial(&address), door.accept_key()) };
    let (e, far) = timeout(limit(), both).await.expect("the refusal in time");
    let e = e.err().expect("a dial took another key");
    assert_eq!(e.kind, CarrierErrorKind::Refused, "{e}");
    assert_eq!(e.class().exit_code(), 77);
    assert_eq!(refusal(&e), Some(Refusal::Unpinned(server.public())), "{e}");
    assert!(e.to_string().contains(&server.public().fingerprint()), "the error names the key seen: {e}");
    let far = far.err().expect("the listener took a dialer that refused its key");
    assert_eq!(far.kind, CarrierErrorKind::KeyRefused, "the listener learns that its key was refused: {far}");
    assert_eq!(far.class().exit_code(), 77);
    // One mention of the key, and no Debug text of rustls (PodUtils/podnet#909).
    let line = far.to_string();
    assert_eq!(line.matches(&server.public().fingerprint()).count(), 1, "{line}");
    assert!(!line.contains("Other(") && !line.contains("PublicKey("), "{line}");
}

#[tokio::test]
async fn the_listener_refuses_a_client_of_another_key_and_stays_open() {
    pod_testkit::need_loopback!();
    let (server, client, stranger) = (id(1), id(2), id(4));
    let mut door = bound(&carrier(1, &[client.public()])).await;
    let address = at(&server.public(), &door);
    let other = carrier(4, &[]);
    let both = async { tokio::join!(other.dial(&address), door.accept_key()) };
    let (near, far) = timeout(limit(), both).await.expect("the refusal in time");
    let near = near.err().expect("a client of another key dialed");
    assert_eq!(near.kind, CarrierErrorKind::KeyRefused, "the dialer learns of the refusal at the dial: {near}");
    assert_eq!(near.class().exit_code(), 77);
    assert!(near.to_string().contains(&stranger.public().fingerprint()), "{near}");
    let far = far.err().expect("the listener took a client of another key");
    assert_eq!(far.kind, CarrierErrorKind::Refused, "{far}");
    assert_eq!(refusal(&far), Some(Refusal::Unpinned(stranger.public())), "{far}");

    let good = carrier(2, &[]);
    let both = async { tokio::join!(good.dial(&address), door.accept_key()) };
    let (near, far) = timeout(limit(), both).await.expect("the dial and the accept in time");
    near.expect("the pinned client after a refusal");
    assert_eq!(far.expect("the listener stays open").1, client.public());
}

#[tokio::test]
async fn both_ends_must_take_the_same_alpn() {
    pod_testkit::need_loopback!();
    let (server, client) = (id(1), id(2));
    let mut listening = carrier(1, &[client.public()]);
    listening.alpn = b"podnet/1";
    let mut door = bound(&listening).await;
    let address = at(&server.public(), &door);
    let e = carrier(2, &[]).dial(&address).await.err().expect("a dial of another ALPN");
    assert!(!matches!(e.kind, CarrierErrorKind::Refused | CarrierErrorKind::KeyRefused), "{e}");
    let far = timeout(limit(), door.accept_key()).await.expect("in time").err().expect("an accept of another ALPN");
    assert!(far.to_string().contains("QUIC handshake"), "{far}");
    let mut dialing = carrier(2, &[]);
    dialing.alpn = b"podnet/1";
    let both = async { tokio::join!(dialing.dial(&address), door.accept_key()) };
    let (near, far) = timeout(limit(), both).await.expect("in time");
    near.expect("the dial of the same ALPN");
    assert_eq!(far.expect("the accept").1, client.public());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_peer_that_stops_in_its_handshake_holds_no_other_one() {
    pod_testkit::need_loopback!();
    let (server, client) = (id(1), id(2));
    let mut listening = carrier(1, &[client.public()]);
    listening.handshake_timeout = Duration::from_secs(300);
    let mut door = bound(&listening).await;
    let address = at(&server.public(), &door);
    // The stopped client sends its first packet and nothing more.
    let mut stopped = carrier(2, &[]).with_way(Arc::new(UdpWay { passes: Some(1), ..UdpWay::default() }));
    stopped.handshake_timeout = Duration::from_secs(300);
    let held = tokio::spawn(async move { stopped.dial(&address).await.map(drop) });
    tokio::time::sleep(Duration::from_millis(200)).await;
    let address = at(&server.public(), &door);
    let good = carrier(2, &[]);
    let both = async { tokio::join!(good.dial(&address), door.accept_key()) };
    let (near, far) = timeout(Duration::from_secs(20), both).await.expect("the good client is not held");
    near.unwrap();
    assert_eq!(far.unwrap().1, client.public());
    held.abort();

    let mut quick = carrier(1, &[client.public()]);
    quick.handshake_timeout = Duration::from_millis(300);
    let mut door = bound(&quick).await;
    let address = at(&server.public(), &door);
    let mute = carrier(2, &[]).with_way(Arc::new(UdpWay { passes: Some(1), ..UdpWay::default() }));
    let _held = tokio::spawn(async move { mute.dial(&address).await.map(drop) });
    let e = timeout(limit(), door.accept_key()).await.expect("the limit of the handshake").err().unwrap();
    assert_eq!(e.kind, CarrierErrorKind::Io(std::io::ErrorKind::TimedOut), "{e}");
    assert_eq!(e.class(), Class::Timeout);
}

#[tokio::test]
async fn a_silent_listener_ends_the_dial_at_its_time_limit() {
    pod_testkit::need_loopback!();
    let silent = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let mut dialing = carrier(2, &[]);
    dialing.handshake_timeout = Duration::from_millis(300);
    let address = format!("{}@{}", id(1).public().hex(), silent.local_addr().unwrap());
    let e = timeout(limit(), dialing.dial(&address)).await.expect("the time limit of the dial").err().unwrap();
    assert_eq!(e.kind, CarrierErrorKind::Io(std::io::ErrorKind::TimedOut), "{e}");
    assert_eq!(e.class(), Class::Timeout);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_bytes_before_a_drop_reach_the_peer() {
    pod_testkit::need_loopback!();
    let (server, client) = (id(1), id(2));
    let mut door = bound(&carrier(1, &[client.public()])).await;
    let (mut dialing, address) = (carrier(2, &[]), at(&server.public(), &door));
    // The linger is the wait of the close for the acknowledgements: an
    // emulator needs more time than the 10 s of a kernel for 4 MiB.
    dialing.linger = pod_testkit::host::scaled(quic::LINGER);
    let both = async { tokio::join!(dialing.dial(&address), door.accept_key()) };
    let (near, far) = timeout(limit(), both).await.expect("in time");
    let (mut near, (mut far, _)) = (near.unwrap(), far.unwrap());
    let data = pattern(7, 4 << 20);
    // The dialer writes, ends its side and drops its stream at once; the
    // listener reads only after the drop.
    let sent = data.clone();
    let writer = tokio::spawn(async move {
        near.write_all(&sent).await.unwrap();
        near.shutdown().await.unwrap();
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut got = Vec::new();
    timeout(limit(), far.read_to_end(&mut got)).await.expect("the bytes and the end in time").unwrap();
    timeout(limit(), writer).await.unwrap().unwrap();
    assert!(got == data, "each byte before the drop came, then the end: {} of {}", got.len(), data.len());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_listener_runs_over_the_datagrams_of_the_caller() {
    pod_testkit::need_loopback!();
    let (server, client) = (id(1), id(2));
    let socket = pod_core::SystemDatagrams::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
    let mut door = carrier(1, &[client.public()]).bind_over(Arc::new(socket)).await.unwrap();
    let (dialing, address) = (carrier(2, &[]), at(&server.public(), &door));
    let both = async { tokio::join!(dialing.dial(&address), door.accept_key()) };
    let (near, far) = timeout(limit(), both).await.expect("in time");
    let (mut near, (mut far, key)) = (near.unwrap(), far.unwrap());
    assert_eq!(key, client.public());
    near.write_all(b"over the caller's datagrams").await.unwrap();
    let mut got = [0u8; 27];
    timeout(limit(), far.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(&got, b"over the caller's datagrams");
}

#[tokio::test]
async fn an_address_out_of_its_form_is_a_usage_error() {
    let quic = carrier(1, &[]);
    let key = id(2).public().hex();
    for bad in ["127.0.0.1:7000".to_string(), "nokey@127.0.0.1:7000".into(), format!("{key}@127.0.0.1")] {
        let e = quic.dial(&bad).await.err().unwrap_or_else(|| panic!("{bad} dialed"));
        assert_eq!(e.kind, CarrierErrorKind::Usage, "{bad}: {e}");
        assert_eq!(e.class().exit_code(), 64, "{bad}");
    }
    for bad in ["nowhere", "localhost:7000", "127.0.0.1"] {
        assert_eq!(quic.listen(bad).await.err().unwrap().kind, CarrierErrorKind::Usage, "{bad}");
    }
    let (named, target) = Quic::address(&format!("{}@[::1]:8443", id(2).public().fingerprint())).unwrap();
    assert!(matches!(named, KeyName::Fingerprint(_)) && named.matches(&id(2).public()));
    assert_eq!(target, Target::Addr("[::1]:8443".parse().unwrap()));
    let mut none = quic.clone();
    none.max_handshakes = 0;
    assert_eq!(none.listen("127.0.0.1:0").await.err().unwrap().kind, CarrierErrorKind::Usage);
}

#[tokio::test]
async fn the_carrier_says_what_it_gives_and_why_it_cannot_run() {
    let quic = Quic::new(ring(), id(1));
    assert_eq!((quic.name(), quic.facts()), ("quic", Facts::STREAM));
    if pod_testkit::host::loopback().is_ok() {
        assert!(quic.available().is_ok(), "{:?}", quic.available());
    }
    // A provider with no suite of TLS 1.3 cannot carry QUIC.
    let mut old = pod_tls::crypto::ring_classical();
    old.cipher_suites.retain(|s| s.version() != &rustls::version::TLS13);
    let e = Quic::new(Arc::new(old), id(1)).available().expect_err("a provider with no TLS 1.3");
    assert_eq!(e.kind, CarrierErrorKind::Unavailable, "{e}");
    let way = Quic::new(ring(), id(1)).with_way(Arc::new(UdpWay::default()));
    assert!(way.available().is_ok(), "a way out of the caller is known at a dial alone");
    assert_eq!((quic::NAME, quic::ALPN, quic::MAX_HANDSHAKES), ("quic", &b"podlink/1"[..], 64));
    assert_eq!((quic.handshake_timeout, quic.linger), (quic::HANDSHAKE_TIMEOUT, quic::LINGER));
    assert_eq!((quic.transport.silence, quic.transport.keepalive), (quic::SILENCE, Some(quic::KEEPALIVE)));
    let shown = format!("{way:?}");
    assert!(shown.contains(&id(1).public().fingerprint()) && shown.contains("test-udp"), "{shown}");
}

/// A quic dial to a closed port of the loopback ends at the ICMP refusal
/// of the host, not at the limit of the handshake: the socket of the dial
/// is connected to its peer (T-2054).
#[tokio::test]
async fn a_quic_dial_to_a_closed_port_ends_at_the_refusal_of_the_host() {
    pod_testkit::need_loopback!();
    let closed = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let address = format!("{}@{closed}", id(1).public().hex());
    let started = std::time::Instant::now();
    let e = timeout(limit(), carrier(2, &[]).dial(&address))
        .await
        .expect("the dial in time")
        .err()
        .expect("a dial to a closed port");
    assert!(started.elapsed() < Duration::from_secs(1), "{:?}: {e}", started.elapsed());
    assert_eq!(e.kind, CarrierErrorKind::NotFound, "{e}");
    assert!(e.to_string().contains("refused"), "{e}");
}
