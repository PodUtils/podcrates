//! The L4 door (PodUtils/podnet issue 140 and #804) against a stand-in
//! door of HTTP/3 on the loopback ([`common::l4door`]): the session of
//! stream 0 comes first, a flow is one CONNECT stream with an IP literal, a
//! name becomes its addresses through the door, a closed connection opens
//! again, and a proxy over the door decides its rules with no lookup of a
//! name.

mod common;

use common::edge::{self, Edge, NAME_IP, Route};
use common::l4door::{self, LARGE, LARGE_AT, REFUSED};

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use pod_core::{Class, Dial, Report, Target};
use pod_quic::noq;
use pod_testkit::stand;
use pod_warp::h3;
use pod_warp::l4::L4;
use pod_warp::proxy::{Names, Pins, Proxy};
use pod_warp::resolver::{Resolver, Resolvers};
use pod_warp::rules::{Action, NoLint, Rules, Table};
use pod_warp::{Door, Identity, SystemUdp, Warp};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream};

/// The bound of each wait: a guard of a hang, five times longer under an
/// emulator (T-532).
fn limit() -> Duration {
    pod_testkit::host::scaled(Duration::from_secs(10))
}

/// The L4 door at `addr` with the key `pin`, on the UDP of the system.
fn door_at(addr: SocketAddr, pin: Vec<u8>) -> L4 {
    let client_id = Identity::generate().unwrap();
    let tls = pod_warp::tls::client_config(common::provider(), &client_id, pin, h3::ALPN).unwrap();
    L4::new(addr, Arc::new(SystemUdp), tls)
}

async fn echoes(pipe: &mut DuplexStream, text: &[u8]) {
    pipe.write_all(text).await.unwrap();
    let mut back = vec![0u8; text.len()];
    tokio::time::timeout(limit(), pipe.read_exact(&mut back)).await.expect("an echo").unwrap();
    assert_eq!(back, text);
}

/// PodUtils/podnet#804, ask 1: a new connection opens the session of
/// stream 0 first, with the fields of `cloudflare-warp`; each flow is a
/// plain CONNECT to an IP literal on the same connection.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_flow_through_an_l4_door_on_the_loopback() {
    pod_testkit::need_loopback!();
    let door_in = l4door::start(Vec::new()).await;
    let seen = door_in.seen.clone();
    let door = door_at(door_in.addr, door_in.pin.clone());
    let mut pipe = door.open(&Target::new("198.51.100.1", 443)).await.unwrap();
    echoes(&mut pipe, b"ping through L4").await;
    assert!(seen.saw("198.51.100.1:443"), "the plain CONNECT");
    let sessions = seen.sessions.lock().unwrap().clone();
    assert_eq!(sessions.len(), 1, "one session: {sessions:?}");
    let (stream, fields) = &sessions[0];
    assert_eq!(*stream, 0, "the session is on stream 0");
    let names: Vec<&str> = fields.iter().map(|(n, _)| n.as_str()).collect();
    let want = [":method", ":protocol", ":scheme", ":authority", ":path", "pq-enabled", "cf-client-version"];
    assert_eq!(names, want);
    let version = fields.iter().find(|(n, _)| n == "cf-client-version").map(|(_, v)| v.as_str());
    assert_eq!(version, Some(pod_warp::service::client_version()));
    // The Dial of the door: an IPv6 address goes in brackets.
    let deadline = tokio::time::Instant::now() + limit();
    let connected = door.dial(&Target::new("2001:db8::1", 22), deadline).await.unwrap();
    let mut io = connected.io;
    io.write_all(b"ssh").await.unwrap();
    let mut back = [0u8; 3];
    tokio::time::timeout(limit(), io.read_exact(&mut back)).await.expect("an echo").unwrap();
    assert_eq!(&back, b"ssh");
    assert!(seen.saw("[2001:db8::1]:22"));
    assert_eq!(seen.connections.load(Ordering::SeqCst), 1, "one QUIC connection for each flow");
    assert_eq!(seen.sessions.lock().unwrap().len(), 1, "one session for each connection");
    // A DATA frame larger than the limit of a frame of the client.
    let at: SocketAddr = LARGE_AT.parse().unwrap();
    let mut pipe = door.open(&Target::Addr(at)).await.unwrap();
    let mut all = Vec::new();
    tokio::time::timeout(limit(), pipe.read_to_end(&mut all)).await.expect("the end of the flow").unwrap();
    assert!(all.len() == LARGE && all.iter().all(|b| *b == 9), "{} bytes", all.len());
    // A refusal of the door.
    let err = door.open(&Target::Addr(REFUSED.parse().unwrap())).await.unwrap_err();
    assert_eq!(err.class, Class::Refused);
    assert!(err.chain().contains("403"), "{}", err.chain());
    assert!(seen.refused.lock().unwrap().is_empty(), "no flow of a wrong form");
}

/// With no session of stream 0, the door refuses each flow with 403, as the
/// door of Cloudflare does.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_door_with_no_session_refuses_each_flow() {
    pod_testkit::need_loopback!();
    let door_in = l4door::start(Vec::new()).await;
    let door = door_at(door_in.addr, door_in.pin.clone()).with_bootstrap(false);
    let err = door.open(&Target::new("198.51.100.1", 443)).await.unwrap_err();
    assert_eq!(err.class, Class::Refused);
    assert!(err.chain().contains("403"), "{}", err.chain());
    assert!(door_in.seen.sessions.lock().unwrap().is_empty());
    assert_eq!(*door_in.seen.refused.lock().unwrap(), ["no session: 198.51.100.1:443"]);
}

/// A door that refuses the session: the flow fails with the status, and
/// the connection closes, so that the next flow opens a new one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_session_closes_its_connection() {
    pod_testkit::need_loopback!();
    let door_in = l4door::refusing_sessions().await;
    let door = door_at(door_in.addr, door_in.pin.clone());
    for _ in 0..2 {
        let err = door.open(&Target::new("198.51.100.1", 443)).await.unwrap_err();
        assert_eq!(err.class, Class::Refused);
        let chain = err.chain();
        assert!(chain.contains("session of stream 0") && chain.contains("400"), "{chain}");
    }
    assert_eq!(door_in.seen.connections.load(Ordering::SeqCst), 2, "a new connection for each try");
    assert!(door_in.seen.requests.lock().unwrap().is_empty(), "no flow without a session");
}

/// PodUtils/podnet#804, ask 1: the door takes no name. With no names, a
/// flow to a name is `Usage` and sends nothing; with names, the name
/// becomes its address through the door (DNS over TLS to the address of
/// the resolver), and a pin of the caller needs no question.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_becomes_an_address_through_the_door() {
    pod_testkit::need_loopback!();
    let (dot, tls) = common::dot::dot_server().await;
    let door_in = l4door::start(vec![("192.0.2.53:853".to_string(), dot)]).await;
    let seen = door_in.seen.clone();
    let bare = door_at(door_in.addr, door_in.pin.clone());
    let err = bare.open(&Target::new("example.com", 443)).await.unwrap_err();
    assert_eq!(err.class, Class::Usage);
    assert!(err.chain().contains("no resolver of names"), "{}", err.chain());
    assert!(seen.requests.lock().unwrap().is_empty(), "no CONNECT of a name");
    let resolver = Resolver::parse("tls://192.0.2.53#dns.test").unwrap();
    let pins: Pins = Arc::new(|name: &str| match name {
        "pinned.test" => vec![IpAddr::from([203, 0, 113, 7])],
        _ => Vec::new(),
    });
    let names = Names {
        resolvers: Resolvers { list: vec![resolver], tls: Some(tls), ..Resolvers::default() },
        pins: Some(pins),
    };
    let door = door_at(door_in.addr, door_in.pin.clone()).with_names(names);
    let mut pipe = door.open(&Target::new("example.com", 443)).await.unwrap();
    echoes(&mut pipe, b"by name").await;
    assert!(seen.saw(&format!("{NAME_IP}:443")), "the flow takes the address of the answer");
    let questions = seen.count("192.0.2.53:853");
    assert!(questions >= 1, "the question goes through the door to the address of the resolver");
    let mut pipe = door.open(&Target::new("pinned.test", 443)).await.unwrap();
    echoes(&mut pipe, b"by pin").await;
    assert!(seen.saw("203.0.113.7:443"));
    assert_eq!(seen.count("192.0.2.53:853"), questions, "a pin needs no question");
    // A literal in brackets needs no question.
    let mut pipe = door.open(&Target::Name { host: "[2001:db8::5]".into(), port: 80 }).await.unwrap();
    echoes(&mut pipe, b"by literal").await;
    assert!(seen.saw("[2001:db8::5]:80"));
    assert!(seen.refused.lock().unwrap().is_empty(), "the door saw no name: {:?}", seen.refused.lock().unwrap());
}

/// The door opens a new QUIC connection when the one of now has closed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_l4_door_opens_a_new_connection_after_a_close() {
    pod_testkit::need_loopback!();
    let door_in = l4door::start(Vec::new()).await;
    let seen = door_in.seen.clone();
    let door = door_at(door_in.addr, door_in.pin.clone());
    let first = door.connection().await.unwrap();
    assert_eq!(door.connection().await.unwrap().stable_id(), first.stable_id(), "the open connection is kept");
    first.close(0u32.into(), b"closed by the test");
    let mut pipe = door.open(&Target::new("198.51.100.1", 443)).await.unwrap();
    echoes(&mut pipe, b"after the close").await;
    assert_eq!(seen.connections.load(Ordering::SeqCst), 2);
    let sessions = seen.sessions.lock().unwrap().clone();
    assert!(sessions.len() == 2 && sessions.iter().all(|(id, _)| *id == 0), "a session on each new connection");
}

/// A SOCKS5 client of `proxy` on a pipe: the greeting, then `command` to
/// the name `host`; the reply.
async fn socks5(proxy: &Arc<Proxy>, command: u8, host: &str, port: u16) -> (DuplexStream, [u8; 10]) {
    let (mut client, server) = tokio::io::duplex(64 * 1024);
    assert!(proxy.client(server, Some(("127.0.0.1".parse().unwrap(), "127.0.0.1".parse().unwrap()))));
    client.write_all(&[5, 1, 0]).await.unwrap();
    let mut reply = [0u8; 2];
    client.read_exact(&mut reply).await.unwrap();
    let mut head = vec![5, command, 0];
    match host.parse::<std::net::Ipv4Addr>() {
        Ok(ip) => {
            head.push(1);
            head.extend_from_slice(&ip.octets());
        }
        Err(_) => {
            head.extend_from_slice(&[3, host.len() as u8]);
            head.extend_from_slice(host.as_bytes());
        }
    }
    head.extend_from_slice(&port.to_be_bytes());
    client.write_all(&head).await.unwrap();
    let mut reply = [0u8; 10];
    tokio::time::timeout(limit(), client.read_exact(&mut reply)).await.expect("a reply").unwrap();
    (client, reply)
}

/// PodUtils/podnet issue 140: the rules of a proxy over the L4 door apply
/// with no lookup of a name. A domain rule refuses its name, an address
/// rule refuses its address, a name that only an address rule could
/// decide takes the default (the door gives it its address, here a pin), a
/// `direct` name goes to the direct dial, and a UDP command gets the reply
/// 7.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_proxy_over_the_l4_door_decides_with_no_lookup() {
    pod_testkit::need_loopback!();
    let door_in = l4door::start(Vec::new()).await;
    let seen = door_in.seen.clone();
    let echo = common::edge::echo_server().await;
    let direct = common::Moved::new(vec![]);
    let specs: Vec<String> = ["domain:blocked.test=reject", "cidr:198.51.100.0/24=reject", "domain:direct.test=direct"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let (table, _) = Table::build(&specs, None, Action::Tunnel, &NoLint, false).unwrap();
    let kept = Arc::new(common::Kept::default());
    let pins: Pins = Arc::new(|name: &str| match name {
        "named.test" => vec![IpAddr::from([203, 0, 113, 9])],
        _ => Vec::new(),
    });
    let door = door_at(door_in.addr, door_in.pin.clone()).with_names(Names { pins: Some(pins), ..Names::default() });
    let mut proxy = Proxy::over_l4(Arc::new(door), direct.clone());
    proxy.rules = Arc::new(Rules::new(table));
    proxy.report = Report { events: kept.clone(), observer: kept.clone() };
    let proxy = Arc::new(proxy);
    let (_c, reply) = socks5(&proxy, 1, "blocked.test", 443).await;
    assert_eq!(reply[1], 2, "a domain rule refuses");
    let (_c, reply) = socks5(&proxy, 1, "198.51.100.7", 443).await;
    assert_eq!(reply[1], 2, "an address rule refuses");
    let (mut client, reply) = socks5(&proxy, 1, "named.test", 443).await;
    assert_eq!(reply[1], 0, "no lookup: the default");
    echoes(&mut client, b"ping").await;
    assert!(seen.saw("203.0.113.9:443"), "the door takes the address of the name");
    let (mut client, reply) = socks5(&proxy, 1, "direct.test", echo.port()).await;
    assert_eq!(reply[1], 0);
    echoes(&mut client, b"ping").await;
    assert_eq!(direct.dials.load(Ordering::SeqCst), 1, "the direct dial took it");
    let (_c, reply) = socks5(&proxy, 3, "0.0.0.0", 0).await;
    assert_eq!(reply[1], 7, "the door carries no UDP");
    assert_eq!(seen.requests.lock().unwrap().len(), 1, "the door saw one CONNECT");
    let health = proxy.health();
    assert_eq!((health.rejected, health.direct, health.tunnel), (2, 1, 1));
    let decisions = kept.decisions.lock().unwrap().clone();
    assert!(decisions.contains(&("warp.rule".into(), "l4".into())), "{decisions:?}");
}

/// `Warp::l4` takes the pinned door, the UDP of the way, the certificate
/// of the device and the pinned key of the record; a way with no UDP is
/// refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_l4_door_of_a_device_takes_its_door_and_its_key() {
    pod_testkit::need_loopback!();
    let door_in = l4door::start(Vec::new()).await;
    let (addr, seen) = (door_in.addr, door_in.seen.clone());
    let api = stand::warp::Api::new("", "192.0.2.1", "2001:db8::1");
    api.serve_key(&pod_warp::der::pem(&door_in.pin, "PUBLIC KEY"));
    let served = stand::http(api.handler()).unwrap();
    let (mut settings, _kept) = common::settings(&format!("http://{}", served.addr()), common::Moved::new(vec![]));
    settings.way.udp = Some(Arc::new(SystemUdp));
    settings.door = Door::Pinned(Target::Addr(addr));
    let warp = Warp::register(settings).await.unwrap();
    let door = warp.l4().unwrap().with_sni("l4.test");
    assert_eq!(door.door(), addr);
    let mut pipe = door.open(&Target::new("198.51.100.1", 443)).await.unwrap();
    echoes(&mut pipe, b"ping").await;
    assert!(seen.saw("198.51.100.1:443"));
    let (mut settings, _) = common::settings(&format!("http://{}", served.addr()), common::Moved::new(vec![]));
    settings.door = Door::Pinned(Target::Name { host: "door.test".into(), port: 443 });
    settings.way.udp = Some(Arc::new(SystemUdp));
    let named = Warp::from_parts(settings, warp.device().clone(), warp.identity().clone());
    assert_eq!(named.l4().unwrap_err().class, Class::Usage);
    let (settings, _) = common::settings(&format!("http://{}", served.addr()), common::Moved::new(vec![]));
    let sealed = Warp::from_parts(settings, warp.device().clone(), warp.identity().clone());
    let err = sealed.l4().unwrap_err();
    assert_eq!(err.class, Class::Usage);
    assert!(err.chain().contains("TCP only"), "{}", err.chain());
}

/// The UDP port inside the tunnel that the stand-in edge carries to the
/// QUIC server of the loopback.
const QUIC_INSIDE: u16 = 4433;

/// PodUtils/podnet#524: a QUIC handshake through the datagrams of a WARP
/// session reaches an IPv4 peer. The socket of the session binds `[::]`, so
/// noq sends to the IPv4-mapped form of the peer; the datagrams of the
/// session take it as IPv4, and give the answers back in the same form.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_quic_handshake_through_the_datagrams_of_a_session_reaches_an_ipv4_peer() {
    pod_testkit::need_loopback!();
    let door_in = l4door::start(Vec::new()).await;
    let (addr, pin) = (door_in.addr, door_in.pin.clone());
    let api = stand::warp::Api::new("", "192.0.2.1", "2001:db8::1");
    let udp = vec![Route { port: QUIC_INSIDE, outside: addr }];
    let edge = Edge::start_with_udp(api.clone(), vec![], udp).await;
    api.serve_key(&edge.pem());
    let served = stand::http(api.handler()).unwrap();
    let moved = common::Moved::new(vec![(edge::door_v4(), edge.addr), (edge::door_v6(), edge.addr)]);
    let (mut settings, _) = common::settings(&format!("http://{}", served.addr()), moved);
    settings.net.check = None;
    let net = Warp::register(settings).await.unwrap().connect().await.unwrap();
    let endpoint = pod_quic::endpoint::over(net.datagrams().await.unwrap(), None).unwrap();
    let client_id = Identity::generate().unwrap();
    let tls = pod_warp::tls::client_config(common::provider(), &client_id, pin, h3::ALPN).unwrap();
    let crypto = noq::crypto::rustls::QuicClientConfig::try_from(tls).unwrap();
    let to: SocketAddr = format!("198.51.100.30:{QUIC_INSIDE}").parse().unwrap();
    let connecting = endpoint.connect_with(noq::ClientConfig::new(Arc::new(crypto)), to, "warp.test").unwrap();
    let conn = tokio::time::timeout(limit(), connecting).await.expect("a QUIC handshake in time").unwrap();
    conn.close(0u32.into(), b"done");
    // The packets to the peer are IPv4 packets inside the tunnel: WARP's
    // network drops an IPv6 packet to `::ffff:a.b.c.d`.
    let seen = edge.watch.udp.lock().unwrap().clone();
    let to_peer: Vec<_> = seen.iter().filter(|(_, at)| at.port() == QUIC_INSIDE).collect();
    assert!(!to_peer.is_empty(), "no packet to the peer: {seen:?}");
    assert!(to_peer.iter().all(|(_, at)| *at == to), "{to_peer:?}");
}
