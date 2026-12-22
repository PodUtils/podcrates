//! One question to one resolver through the tunnel: over UDP first (one
//! round trip), and over TCP (RFC 7766, a length of two bytes before each
//! message) when UDP gives no usable answer in time. A question over UDP
//! has a random ID; with no random bytes, the question goes over TCP alone
//! with the ID 0. Only the answer to the question decides.

use std::net::{IpAddr, SocketAddr};

use pod_core::entropy::{Entropy, OsEntropy};
use pod_dns::wire;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::time::Instant;

use super::UDP_TIMEOUT;
use crate::net::WarpNet;

/// The TC bit (a truncated answer), the QR bit (an answer), the opcode and
/// the status of the flags of a DNS header (RFC 1035, section 4.1.1).
const TRUNCATED: u16 = 0x0200;
const RESPONSE: u16 = 0x8000;
const OPCODE: u16 = 0x7800;
const RCODE: u16 = 0x000F;
const NXDOMAIN: u16 = 3;

/// The end of one question: NXDOMAIN is apart, as it is an answer.
pub(crate) enum Asked {
    NxDomain(String),
    Failed(String),
}

/// The addresses of an answer and the seconds that it stays valid.
pub(crate) type Answer = Result<(Vec<IpAddr>, Option<u32>), Asked>;

/// The question of `kind` for `name` to `resolver`: over UDP, then over
/// TCP when UDP gives no usable answer in time.
pub(crate) async fn ask(net: &WarpNet, resolver: SocketAddr, name: &str, kind: u16, deadline: Instant) -> Answer {
    let mut query = wire::query(name, kind).map_err(Asked::Failed)?;
    if let Some(id) = query_id(&mut OsEntropy) {
        query[..2].copy_from_slice(&id);
        let left = deadline.saturating_duration_since(Instant::now());
        let udp_deadline = Instant::now() + left.min(UDP_TIMEOUT).min(left / 2);
        let udp = ask_udp(net, resolver, &query, name, kind);
        if let Ok(Some(answer)) = tokio::time::timeout_at(udp_deadline, udp).await {
            return answer;
        }
    }
    if Instant::now() >= deadline {
        return Err(Asked::Failed("no answer in time".into()));
    }
    ask_tcp(net, resolver, &query, name, kind, deadline).await
}

/// A random ID for a question over UDP. None: the system gave no random
/// bytes, and the question goes over TCP alone, with the ID 0 (the
/// connection is the question's own).
pub(crate) fn query_id(entropy: &mut impl Entropy) -> Option<[u8; 2]> {
    let mut id = [0u8; 2];
    entropy.fill(&mut id).ok()?;
    Some(id)
}

/// The question over UDP. None: no usable answer (no socket, a truncated
/// answer, a failure status), and TCP asks again. A datagram that does
/// not answer this question is ignored.
async fn ask_udp(net: &WarpNet, resolver: SocketAddr, query: &[u8], name: &str, kind: u16) -> Option<Answer> {
    let mut socket = net.bind_udp().await.ok()?;
    socket.send_to(query, resolver).await.ok()?;
    let mut buf = vec![0u8; 4096];
    loop {
        let (n, from) = socket.recv_from(&mut buf).await.ok()?;
        let answer = &buf[..n];
        // Only the answer to this question decides: its endpoint, its
        // header and its question, before the TC bit and the status.
        if from != resolver || answers(answer, query).is_err() {
            continue;
        }
        if flags(answer) & TRUNCATED != 0 {
            return None;
        }
        return match read_answer(answer, name, kind) {
            Err(Asked::Failed(_)) => None,
            answer => Some(answer),
        };
    }
}

/// The question over a TCP connection of its own. The answer passes the
/// same checks as over UDP, and a truncated answer is no answer.
async fn ask_tcp(
    net: &WarpNet,
    resolver: SocketAddr,
    query: &[u8],
    name: &str,
    kind: u16,
    deadline: Instant,
) -> Answer {
    let mut stream = net.connect_addr(resolver, deadline).await.map_err(|e| Asked::Failed(e.chain()))?.io;
    let exchange = async {
        let len = u16::try_from(query.len()).map_err(|_| std::io::Error::other("the query is too long"))?;
        let mut framed = Vec::with_capacity(2 + query.len());
        framed.extend_from_slice(&len.to_be_bytes());
        framed.extend_from_slice(query);
        stream.write_all(&framed).await?;
        let mut len = [0u8; 2];
        stream.read_exact(&mut len).await?;
        let mut answer = vec![0u8; usize::from(u16::from_be_bytes(len))];
        stream.read_exact(&mut answer).await?;
        Ok::<_, std::io::Error>(answer)
    };
    let answer = tokio::time::timeout_at(deadline, exchange)
        .await
        .map_err(|_| Asked::Failed("no answer in time".into()))?
        .map_err(|e| Asked::Failed(e.to_string()))?;
    answers(&answer, query).map_err(Asked::Failed)?;
    if flags(&answer) & TRUNCATED != 0 {
        return Err(Asked::Failed("a truncated answer over TCP".into()));
    }
    read_answer(&answer, name, kind)
}

fn flags(msg: &[u8]) -> u16 {
    u16::from_be_bytes([msg[2], msg[3]])
}

/// Whether `msg` answers `query`: the same ID, the QR bit, the opcode
/// QUERY, one question, and the same question bytes (the case of the
/// letters is free).
pub(crate) fn answers(msg: &[u8], query: &[u8]) -> Result<(), String> {
    let Some(header) = msg.get(..12) else { return Err("an answer shorter than a DNS header".into()) };
    let flags = u16::from_be_bytes([header[2], header[3]]);
    if header[..2] != query[..2] {
        return Err("an answer with another ID".into());
    }
    if flags & RESPONSE == 0 || flags & OPCODE != 0 || header[4..6] != [0, 1] {
        return Err("no answer to one standard query".into());
    }
    let question = &query[12..];
    if !msg.get(12..12 + question.len()).is_some_and(|q| q.eq_ignore_ascii_case(question)) {
        return Err("an answer to another question".into());
    }
    Ok(())
}

/// The addresses of an answer to this question, with NXDOMAIN from the
/// status of its header.
pub(crate) fn read_answer(answer: &[u8], name: &str, kind: u16) -> Answer {
    if flags(answer) & RCODE == NXDOMAIN {
        return Err(Asked::NxDomain(format!("{name}: {}", pod_dns::NXDOMAIN)));
    }
    wire::addrs_with_ttl(answer, name, kind).map_err(Asked::Failed)
}
