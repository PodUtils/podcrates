//! `stun-binding`: a STUN server answers a Binding request (RFC 8489) with
//! a Binding success that maps an address. UDP goes direct: a proxy of the
//! runner carries TCP alone.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use pod_core::entropy::{Entropy, OsEntropy};
use pod_proxy::stun;
use pod_services::{Endpoint, Service, Watch};
use tokio::net::UdpSocket;

use crate::args::Args;
use crate::{Checked, Finding, Net, Outcome};

/// The tries of one request: a datagram can be lost.
const TRIES: u32 = 3;
/// The wait for an answer to one try.
const WAIT: Duration = Duration::from_secs(2);

/// `stun-binding`: the endpoint answers a Binding request with a Binding
/// success of the same transaction that holds a mapped address.
pub async fn binding(service: &Service, watch: &Watch, net: &Net) -> Checked {
    let endpoint = Args::new(service, watch).endpoint()?;
    let (addr, mapped) = mapped(endpoint, net).await?;
    let mut out = Outcome::default();
    out.saw(format!("{} ({addr}) mapped this host to {mapped}", endpoint.authority()));
    Ok(out)
}

/// The address of the server of `endpoint` that answered, and the address
/// that it mapped this host to.
async fn mapped(endpoint: &Endpoint, net: &Net) -> Result<(SocketAddr, SocketAddr), Finding> {
    let mut addrs = endpoint.socket_addrs();
    if addrs.is_empty() {
        let authority = (endpoint.host().trim_end_matches('.'), endpoint.port());
        let found = tokio::time::timeout(net.limit, tokio::net::lookup_host(authority)).await;
        addrs = match found {
            Ok(Ok(found)) => found.collect(),
            _ => return Err(Finding::failed(format!("{} has no address", endpoint.host()))),
        };
    }
    // An IPv4 address first: a runner has IPv4 more often than IPv6.
    addrs.sort_by_key(|a| !a.is_ipv4());
    let mut last = Finding::failed(format!("{} has no address", endpoint.host()));
    for addr in addrs {
        match ask(addr).await {
            Ok(mapped) => return Ok((addr, mapped)),
            Err(finding) => last = finding,
        }
    }
    Err(last)
}

/// The network of a run: the public address of this host that the first
/// STUN server of `stuns` (the services of the kind `stun`) that answers
/// maps over UDP, with the id of that service. Each result of a run holds for the network of its host
/// alone, so the count of a run names it (PodUtils/podnet#803). UDP goes
/// direct: through a proxy, TCP leaves from the address of the proxy.
pub async fn public_address<'a>(
    stuns: impl IntoIterator<Item = &'a Service>,
    net: &Net,
) -> Result<(IpAddr, String), String> {
    let mut failed = Vec::new();
    for service in stuns {
        for endpoint in service.endpoints().iter().filter(|e| e.scheme() == "stun") {
            match mapped(endpoint, net).await {
                Ok((_, mapped)) => return Ok((mapped.ip(), service.id().to_string())),
                Err(Finding::Failed(why) | Finding::NoAnswer(why)) => failed.push(format!("{}: {why}", service.id())),
                Err(moved) => failed.push(format!("{}: {moved:?}", service.id())),
            }
        }
    }
    if failed.is_empty() {
        return Err("no STUN server in the services".into());
    }
    Err(failed.join("; "))
}

/// The mapped address that the server at `addr` gives.
async fn ask(addr: SocketAddr) -> Result<SocketAddr, Finding> {
    let local: SocketAddr = if addr.is_ipv4() { ([0, 0, 0, 0], 0).into() } else { ([0u16; 8], 0).into() };
    let socket = UdpSocket::bind(local).await.map_err(|e| Finding::failed(format!("a UDP socket: {e}")))?;
    let mut id = [0u8; 12];
    OsEntropy.fill(&mut id).map_err(|e| Finding::failed(e.to_string()))?;
    let request = stun::binding_request(&id);
    let mut buf = [0u8; 1500];
    for _ in 0..TRIES {
        socket.send_to(&request, addr).await.map_err(|e| Finding::failed(format!("{addr}: {e}")))?;
        let deadline = tokio::time::Instant::now() + WAIT;
        while let Some(remaining) = deadline.checked_duration_since(tokio::time::Instant::now()) {
            let Ok(got) = tokio::time::timeout(remaining, socket.recv_from(&mut buf)).await else {
                break;
            };
            let (n, from) = got.map_err(|e| Finding::failed(format!("{addr}: {e}")))?;
            if from != addr {
                continue;
            }
            let message =
                stun::parse(&buf[..n]).map_err(|e| Finding::failed(format!("{addr} answered no STUN: {e}")))?;
            if message.id != id {
                continue;
            }
            if message.kind != stun::BINDING_SUCCESS {
                return Err(Finding::failed(format!("{addr} answered the message type 0x{:04x}", message.kind)));
            }
            let mapped =
                message.mapped().and_then(Result::ok).or_else(|| message.xor_mapped_alt().and_then(Result::ok));
            return mapped.ok_or_else(|| Finding::failed(format!("the answer of {addr} maps no address")));
        }
    }
    Err(Finding::no_answer(format!("{addr} did not answer {TRIES} Binding requests")))
}
