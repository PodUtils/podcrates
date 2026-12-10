//! The cases of the roads: a token taken or refused by the forward road and
//! the iroh road, a whole session of the forward road, a DERP exchange
//! between two keys (the client of `pod-derp`), an exchange of datagrams of
//! iroh (iroh-relay's own client), STUN (the codec of `pod-turn`) and QUIC
//! address discovery (iroh-relay's own client).

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use iroh::{EndpointId, RelayUrl, SecretKey};
use iroh_relay::client::{Client, ClientBuilder};
use iroh_relay::protos::relay::{ClientToRelayMsg, Datagrams, RelayToClientMsg};
use n0_future::{SinkExt, StreamExt};
use pod_core::entropy::{Entropy, OsEntropy};
use pod_relay_core::contract::{iroh as iroh_contract, ssh, ts};
use pod_relay_core::docs::Kind;
use pod_relay_core::middleware::Relay;
use pod_turn::stun;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::web::Web;
use super::{Host, Row, Verdict, row};

/// The target of a check of a token with no `--target`: a request with no
/// upgrade, so the relay dials nothing.
const NO_TARGET: &str = "example.com:22";

/// The path of the forward road to `target` (`HOST:PORT`).
fn connect_path(target: &str) -> String {
    let (host, port) = target.rsplit_once(':').unwrap_or((target, "22"));
    format!("/connect/{host}/{port}")
}

/// How a road answered a token.
enum Taken {
    Yes,
    Refused(String),
    Other(String),
}

/// The forward road with `token` and no upgrade: `426` after the token is
/// taken, `403` when it is not (the token comes before the `426`).
async fn forward(web: &Web, host: &Host, token: &str) -> Taken {
    let path = connect_path(NO_TARGET);
    match web.ask(host, "GET", &path, &[(ssh::TOKEN_HEADER, token)]).await {
        Ok(answer) if answer.status == 426 => Taken::Yes,
        Ok(answer) if matches!(answer.status, 401 | 403) => Taken::Refused(format!("{}", answer.status)),
        Ok(answer) => Taken::Other(format!("GET /connect/ answered {}", answer.status)),
        Err(why) => Taken::Other(why),
    }
}

/// The iroh road with `token`: a client of iroh-relay logs in, or the road
/// refuses it.
async fn iroh_road(web: &Web, host: &Host, token: &str) -> Taken {
    match iroh_client(web, host, SecretKey::generate(), token).await {
        Ok(_) => Taken::Yes,
        Err(why) if why.contains("401") || why.contains("403") => Taken::Refused(why),
        Err(why) => Taken::Other(why),
    }
}

async fn taken(web: &Web, host: &Host, token: &str) -> Taken {
    match host.relay {
        Relay::Iroh => iroh_road(web, host, token).await,
        _ => forward(web, host, token).await,
    }
}

/// The row of a token that `host` must refuse.
pub async fn refuses(web: &Web, host: &Host, token: &str, case: &'static str) -> Row {
    let verdict = match taken(web, host, token).await {
        Taken::Refused(_) => Verdict::Pass,
        Taken::Yes => Verdict::Fail("the host took the token".into()),
        Taken::Other(why) => Verdict::Fail(why),
    };
    row(host, case, true, verdict)
}

/// The row of the token that `a` minted on `b`: a whole session of the
/// forward road to the target of the options, else the token taken.
pub async fn opens(web: &Web, a: &Host, b: &Host, token: &str) -> Row {
    let verdict = match (b.relay, web.options.target.as_deref()) {
        (Relay::Ssh, Some(target)) => match session(web, b, token, target).await {
            Ok(()) => Verdict::Pass,
            Err(why) => Verdict::Fail(why),
        },
        _ => match taken(web, b, token).await {
            Taken::Yes => Verdict::Pass,
            Taken::Refused(why) => Verdict::Fail(format!("the host refused the token: {why}")),
            Taken::Other(why) => Verdict::Fail(why),
        },
    };
    let host = format!("{} -> {}", a.authority(), b.authority());
    Row { host, relay: b.relay, case: "token opens a session", required: true, verdict }
}

/// A WebSocket of the forward road to `target` with `token`, and the first
/// bytes of the target.
async fn session(web: &Web, host: &Host, token: &str, target: &str) -> Result<(), String> {
    let limit = web.options.limit;
    let (tls, _) = web
        .way
        .open_tls(&host.name, host.port, &host.name, &web.options.trust, limit, &[])
        .await
        .map_err(|e| e.to_string())?;
    let key = pod_ws::handshake::generate_key().map_err(|e| e.to_string())?;
    let ask = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n{}: {token}\r\n\r\n",
        connect_path(target),
        host.authority(),
        crate::SERVER,
        ssh::TOKEN_HEADER,
    );
    let upgraded = pod_ws::client::upgrade_with(tls, ask.as_bytes(), &key);
    let (io, pending) = tokio::time::timeout(limit, upgraded)
        .await
        .map_err(|_| "the upgrade did not answer in time".to_string())?
        .map_err(|e| format!("the upgrade failed: {e}"))?;
    let session = pod_ws::RelaySession::new(io, pending, Some(limit), limit);
    let frame = tokio::time::timeout(limit, session.read_frame())
        .await
        .map_err(|_| "the target sent nothing in time".to_string())?
        .map_err(|e| format!("the session ended before the first bytes: {e}"))?;
    let _ = session.send_close(1000, "").await;
    match frame.opcode {
        pod_ws::frame::OPCODE_BINARY if !frame.payload.is_empty() => Ok(()),
        opcode => Err(format!("the first frame of the session has the opcode {opcode}, not binary bytes")),
    }
}

/// A client of iroh-relay of `secret` at `host` with `token`.
async fn iroh_client(web: &Web, host: &Host, secret: SecretKey, token: &str) -> Result<Client, String> {
    let url: RelayUrl = format!("https://{}", host.authority()).parse().map_err(|e| format!("{e}"))?;
    let dns = iroh::dns::DnsResolver::custom(pod_iroh::resolve::Chain::new(web.options.resolve.clone()));
    let tls = web.way.tls.config_for(&web.options.trust).map_err(|e| e.to_string())?;
    let builder = ClientBuilder::new(url, secret, dns).tls_client_config((*tls).clone()).auth_token(token);
    match tokio::time::timeout(web.options.limit, builder.connect()).await {
        Ok(Ok(client)) => Ok(client),
        Ok(Err(e)) => Err(format!("{e:#}")),
        Err(_) => Err("the iroh client did not log in in time".into()),
    }
}

/// The rows of the exchange of the relay of `host`: none for the ssh relay.
pub async fn exchange(web: &Web, host: &Host, token: Option<&str>) -> Vec<Row> {
    match host.relay {
        Relay::Ssh => Vec::new(),
        Relay::Ts => vec![row(host, "DERP exchange", true, verdict(derp(web, host).await))],
        Relay::Iroh => vec![match token {
            Some(token) => row(host, "iroh exchange", true, verdict(datagrams(web, host, token).await)),
            None => {
                row(host, "iroh exchange", false, Verdict::NotSeen("no host gave a token of the scope iroh".into()))
            }
        }],
    }
}

fn verdict(result: Result<(), String>) -> Verdict {
    match result {
        Ok(()) => Verdict::Pass,
        Err(why) => Verdict::Fail(why),
    }
}

/// A DERP connection of a new key to `host`; `serves` takes links.
async fn derp_conn(web: &Web, host: &Host, serves: bool) -> Result<(pod_derp::Conn, pod_derp::Key), String> {
    let secret = pod_derp::Secret::random(&mut OsEntropy).map_err(|e| format!("{e:?}"))?;
    let key = secret.public();
    let (tls, _) = web
        .way
        .open_tls(&host.name, host.port, &host.name, &web.options.trust, web.options.limit, &[])
        .await
        .map_err(|e| e.to_string())?;
    let setup = pod_derp::conn::Setup {
        secret: Arc::new(secret),
        serves,
        events: Arc::new(pod_core::NoEvents),
        names: pod_derp::Names::default(),
    };
    let server = pod_derp::Server::new(&host.name, host.port)?;
    let started = pod_derp::Conn::start(server, Box::new(tls), setup);
    let conn = tokio::time::timeout(web.options.limit, started)
        .await
        .map_err(|_| "the DERP login did not end in time".to_string())?
        .map_err(|e| format!("the DERP login failed: {}", e.chain()))?;
    Ok((conn, key))
}

/// Two keys log in to DERP at `host`, and a link carries bytes between them.
async fn derp(web: &Web, host: &Host) -> Result<(), String> {
    const SAID: &[u8] = b"podrelay conform";
    let (node, node_key) = derp_conn(web, host, true).await?;
    let (client, _) = derp_conn(web, host, false).await?;
    let limit = web.options.limit;
    let carried = async {
        let mut link = client.open_link(node_key, &mut OsEntropy).map_err(|e| e.chain())?;
        let accepting = async { node.accept().await.ok_or_else(|| "the node took no link".to_string()) };
        let (far, opened) = tokio::join!(accepting, link.opened());
        let mut far = far?;
        opened.map_err(|e| format!("the link did not open: {e}"))?;
        link.write_all(SAID).await.map_err(|e| e.to_string())?;
        let mut got = vec![0u8; SAID.len()];
        far.read_exact(&mut got).await.map_err(|e| e.to_string())?;
        if got != SAID { Err("the bytes changed on the way".to_string()) } else { Ok(()) }
    };
    let result = tokio::time::timeout(limit, carried).await.unwrap_or_else(|_| Err("no bytes came in time".into()));
    node.close();
    client.close();
    result
}

/// Two clients of iroh-relay log in to `host` with `token`, and a datagram
/// of one reaches the other.
async fn datagrams(web: &Web, host: &Host, token: &str) -> Result<(), String> {
    let (a_key, b_key) = (SecretKey::generate(), SecretKey::generate());
    let (a_id, b_id) = (a_key.public(), b_key.public());
    let mut a = iroh_client(web, host, a_key, token).await?;
    let mut b = iroh_client(web, host, b_key, token).await?;
    let deadline = tokio::time::Instant::now() + web.options.limit;
    // A client may not be in the registry of the relay when its login ends:
    // send again each 100 ms.
    while tokio::time::Instant::now() < deadline {
        if reached(&mut a, &mut b, b_id, a_id).await? {
            return Ok(());
        }
    }
    Err("no datagram came through the relay in time".into())
}

async fn reached(from: &mut Client, to: &mut Client, to_id: EndpointId, from_id: EndpointId) -> Result<bool, String> {
    let datagram = ClientToRelayMsg::Datagrams { dst_endpoint_id: to_id, datagrams: Datagrams::from(&b"conform"[..]) };
    from.send(datagram).await.map_err(|e| format!("the relay did not take a datagram: {e}"))?;
    match tokio::time::timeout(Duration::from_millis(100), to.next()).await {
        Ok(Some(Ok(RelayToClientMsg::Datagrams { remote_endpoint_id, .. }))) => Ok(remote_endpoint_id == from_id),
        Ok(Some(Ok(_))) | Err(_) => Ok(false),
        Ok(other) => Err(format!("the relay ended the client: {other:?}")),
    }
}

/// The rows of the UDP of `host`: STUN for the ts relay, QUIC address
/// discovery for the iroh relay. A Worker has no UDP, unless the options
/// give a port.
pub async fn udp(web: &Web, host: &Host) -> Vec<Row> {
    let (case, given, port) = match host.relay {
        Relay::Ssh => return Vec::new(),
        Relay::Ts => ("STUN", web.options.stun_port, ts::STUN_PORT),
        Relay::Iroh => ("QUIC address discovery", web.options.qad_port, iroh_contract::QAD_PORT),
    };
    if given.is_none() && host.kind == Kind::Worker {
        return vec![row(host, case, false, Verdict::NotSeen("a Worker has no UDP".into()))];
    }
    let port = given.unwrap_or(port);
    let deadline = tokio::time::Instant::now() + web.options.limit;
    let addr = match web.options.resolve.resolve(&host.name, port, deadline).await {
        Ok(addrs) => match addrs.into_iter().next() {
            Some(addr) => addr,
            None => return vec![row(host, case, true, Verdict::Fail(format!("{} has no address", host.name)))],
        },
        Err(why) => return vec![row(host, case, true, Verdict::Fail(why.chain()))],
    };
    let result = match host.relay {
        Relay::Ts => binding(addr, web.options.limit).await,
        _ => discovery(web, host, addr).await,
    };
    vec![row(host, case, true, verdict(result))]
}

/// A socket of the family of `addr`, on any port.
fn local_of(addr: SocketAddr) -> SocketAddr {
    if addr.is_ipv4() { (Ipv4Addr::UNSPECIFIED, 0).into() } else { (Ipv6Addr::UNSPECIFIED, 0).into() }
}

/// A Binding request of STUN to `addr`, sent again each second, and its
/// success with a mapped address.
async fn binding(addr: SocketAddr, limit: Duration) -> Result<(), String> {
    let socket = tokio::net::UdpSocket::bind(local_of(addr)).await.map_err(|e| format!("a UDP socket: {e}"))?;
    let mut id = [0u8; 12];
    OsEntropy.fill(&mut id).map_err(|e| e.to_string())?;
    let request = stun::binding_request(&id);
    let deadline = tokio::time::Instant::now() + limit;
    let mut buf = [0u8; 1500];
    while tokio::time::Instant::now() < deadline {
        socket.send_to(&request, addr).await.map_err(|e| format!("{addr}: {e}"))?;
        let Ok(got) = tokio::time::timeout(Duration::from_secs(1), socket.recv_from(&mut buf)).await else { continue };
        let (n, from) = got.map_err(|e| format!("{addr}: {e}"))?;
        let Ok(message) = stun::parse(&buf[..n]) else { continue };
        if from != addr || message.id != id {
            continue;
        }
        if message.kind != stun::BINDING_SUCCESS {
            return Err(format!("{addr} answered the message type 0x{:04x}", message.kind));
        }
        let mapped = message.mapped().and_then(Result::ok).or_else(|| message.xor_mapped_alt().and_then(Result::ok));
        return mapped.map(|_| ()).ok_or_else(|| format!("the answer of {addr} maps no address"));
    }
    Err(format!("{addr} did not answer a Binding request of STUN in time"))
}

/// A QUIC connection of address discovery to `addr`, verified for the name
/// of `host`, and the address that the server saw.
async fn discovery(web: &Web, host: &Host, addr: SocketAddr) -> Result<(), String> {
    let tls = web.way.tls.config_for(&web.options.trust).map_err(|e| e.to_string())?;
    let endpoint = noq::Endpoint::client(local_of(addr)).map_err(|e| format!("a UDP socket: {e}"))?;
    let quic = iroh_relay::quic::QuicClient::new(endpoint.clone(), (*tls).clone());
    let asked = async {
        let conn = quic.create_conn(addr, &host.name).await.map_err(|e| format!("{addr}: {e}"))?;
        let seen = conn.observed_external_addr().next().await;
        conn.close(iroh_relay::quic::QUIC_ADDR_DISC_CLOSE_CODE, iroh_relay::quic::QUIC_ADDR_DISC_CLOSE_REASON);
        seen.map(|_| ()).ok_or_else(|| format!("{addr} gave no observed address"))
    };
    let result = tokio::time::timeout(web.options.limit, asked)
        .await
        .unwrap_or_else(|_| Err(format!("{addr} did not answer QUIC address discovery in time")));
    endpoint.close(0u32.into(), b"");
    result
}
