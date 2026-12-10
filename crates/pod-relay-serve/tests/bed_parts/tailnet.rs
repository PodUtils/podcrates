//! A stock `tailscaled` pair forced through one DERP region: headscale of
//! the run with the map of that region alone, two nodes that keep each
//! packet on DERP (`TS_DEBUG_ALWAYS_USE_DERP`), the key of each node
//! admitted where the relay admits known keys alone, a disco ping that
//! comes back `via DERP(CODE)`, and bytes through the tailnet to the TCP
//! target while the peer has no direct address.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant};

use pod_relay_serve::conform::Verdict;
use pod_testkit::headscale::{ALWAYS_DERP, Derp, Headscale, Node, Options, Region, Tools};

use super::{ECHO_BYTES, GREETING, pattern};

/// The time of one ping.
const PING: &str = "5s";

/// Run the pair through `region`. `admit` takes the node key of each node
/// (`nodekey:HEX`) before the first ping; `wait` bounds the pings and the
/// first connection, as a relay may take an admitted key late. `Ok`: the
/// line of the ping; `Err`: the verdict of `admit`, else a failure.
pub fn pair(
    tools: &Tools,
    region: Region,
    target_port: u16,
    admit: &dyn Fn(&str) -> Result<(), Verdict>,
    wait: Duration,
) -> Result<String, Verdict> {
    let code = region.code.clone();
    let nodes = Nodes::start(tools, region).map_err(Verdict::Fail)?;
    for node in [&nodes.target, &nodes.peer] {
        admit(&node_key(node).map_err(Verdict::Fail)?)?;
    }
    nodes.carry(&code, target_port, wait).map_err(Verdict::Fail)
}

/// headscale and its two nodes; the nodes stop before headscale.
struct Nodes {
    target: Node,
    peer: Node,
    _hs: Headscale,
}

impl Nodes {
    fn start(tools: &Tools, region: Region) -> Result<Nodes, String> {
        let options = Options {
            derp: Derp::Region(region),
            node_env: vec![(ALWAYS_DERP.0.to_string(), ALWAYS_DERP.1.to_string())],
        };
        let hs = Headscale::start_with(tools, &options)?;
        let key = hs.key(true)?;
        let target = hs.join("target", &key, false)?;
        let peer = hs.join("peer", &key, false)?;
        Ok(Nodes { target, peer, _hs: hs })
    }

    /// The ping through DERP `code`, the bytes to the target's port, and
    /// no direct path, within `wait`.
    fn carry(&self, code: &str, target_port: u16, wait: Duration) -> Result<String, String> {
        let (peer, target) = (&self.peer, &self.target);
        let deadline = Instant::now() + wait;
        let pong = ping(peer, target, code, deadline).map_err(|why| logs(why, peer, target))?;
        let to = SocketAddrV4::new(target.ipv4(), target_port);
        echo(peer, to, deadline).map_err(|why| logs(why, peer, target))?;
        no_direct_path(peer, target.ipv4(), code)?;
        Ok(pong)
    }
}

/// The node key of `node`, as DERP sees it.
fn node_key(node: &Node) -> Result<String, String> {
    let status = node.status()?;
    match status["Self"]["PublicKey"].as_str() {
        Some(key) if key.starts_with("nodekey:") => Ok(key.to_string()),
        _ => Err(format!("node {}: the status has no node key: {status}", node.name())),
    }
}

/// `why` with the end of the log of each node.
fn logs(why: String, peer: &Node, target: &Node) -> String {
    let tail =
        |log: String| log.lines().rev().take(30).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
    format!("{why}\npeer:\n{}\ntarget:\n{}", tail(peer.log()), tail(target.log()))
}

/// Disco pings of `target` from `peer` until one comes back through DERP
/// `code`. A pong on another path fails at once.
fn ping(peer: &Node, target: &Node, code: &str, deadline: Instant) -> Result<String, String> {
    let ip = target.ipv4().to_string();
    let via = format!("via DERP({code})");
    let mut last = String::new();
    while Instant::now() < deadline {
        let out = peer.tailscale(&["ping", "--until-direct=false", "--c=1", &format!("--timeout={PING}"), &ip])?;
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        if let Some(line) = text.lines().find(|l| l.starts_with("pong from ")) {
            if line.contains(&via) {
                return Ok(line.trim().to_string());
            }
            return Err(format!("the pong came on another path than {via}: {line}"));
        }
        last = text.trim().to_string();
        std::thread::sleep(Duration::from_secs(1));
    }
    Err(format!("no pong {via} in time; the last ping said: {last}"))
}

/// [`ECHO_BYTES`] to the target through the SOCKS5 server of `peer` and
/// back, after the greeting of the target.
fn echo(peer: &Node, to: SocketAddrV4, deadline: Instant) -> Result<(), String> {
    let mut stream = loop {
        match peer.connect(to) {
            Ok(stream) => break stream,
            Err(why) if Instant::now() >= deadline => return Err(why),
            Err(_) => std::thread::sleep(Duration::from_millis(500)),
        }
    };
    let fail = |e: std::io::Error| format!("the stream to {to} through the tailnet: {e}");
    stream.set_read_timeout(Some(Duration::from_secs(60))).map_err(fail)?;
    let mut greeting = vec![0u8; GREETING.len()];
    stream.read_exact(&mut greeting).map_err(fail)?;
    if greeting != GREETING {
        return Err(format!("the target greeted with {:?}", String::from_utf8_lossy(&greeting)));
    }
    let out = pattern(ECHO_BYTES, 7);
    let mut writer = stream.try_clone().map_err(fail)?;
    let sent = out.clone();
    let send = std::thread::spawn(move || writer.write_all(&sent));
    let mut back = vec![0u8; out.len()];
    stream.read_exact(&mut back).map_err(fail)?;
    send.join().map_err(|_| "the writer of the stream stopped".to_string())?.map_err(fail)?;
    if back != out {
        return Err("the bytes that came back through the tailnet are not the bytes sent".into());
    }
    Ok(())
}

/// The status of `peer` names the node of `ip` on DERP `code`, with no
/// direct address.
fn no_direct_path(peer: &Node, ip: Ipv4Addr, code: &str) -> Result<(), String> {
    let status = peer.status()?;
    let ip = ip.to_string();
    let peers = status["Peer"].as_object().map(|m| m.values().collect::<Vec<_>>()).unwrap_or_default();
    let found = peers.iter().find(|p| p["TailscaleIPs"].as_array().is_some_and(|a| a.iter().any(|i| i == &*ip)));
    let Some(found) = found else {
        return Err(format!("the status of the peer has no node {ip}: {status}"));
    };
    match (found["Relay"].as_str(), found["CurAddr"].as_str()) {
        (Some(relay), Some("") | None) if relay == code => Ok(()),
        (relay, addr) => {
            Err(format!("the node {ip} is on DERP {relay:?} with the direct address {addr:?}, not on {code} alone"))
        }
    }
}
