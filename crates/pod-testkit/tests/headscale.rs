//! The stand-in tailnet against headscale and `tailscaled` (T-502): a peer
//! reaches a TCP server of the target's host through the tailnet, the
//! target runs Tailscale SSH, and a node with a key that headscale does not
//! know does not join. Each test prints a line that
//! `scripts/ci/headscale-tests.sh` must read, so that a skip cannot pass
//! the step.
//!
//! The programs are in `POD_TESTKIT_HEADSCALE_BIN`, else in `PATH`; a host
//! without them skips, unless `POD_TESTKIT_HEADSCALE=required`.
#![cfg(unix)]

use std::io::{Read, Write};
use std::net::{SocketAddrV4, TcpListener};
use std::time::{Duration, Instant};

use pod_testkit::headscale::{Headscale, Tailnet};
use pod_testkit::{need_headscale, need_loopback};

/// The bound of the first connection through the tailnet: the peer learns
/// the target from its map some time after its `up`.
const REACH: Duration = Duration::from_secs(60);

#[test]
fn a_peer_reaches_the_target_through_the_tailnet() {
    need_loopback!();
    let tools = need_headscale!();
    let net = Tailnet::start(&tools).unwrap_or_else(|why| panic!("the tailnet did not start: {why}"));
    assert_ne!(net.target.ipv4(), net.peer.ipv4());
    let mode = std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(net.key()).unwrap().permissions());
    assert_eq!(mode & 0o777, 0o600, "the key file is private");
    let nodes = net.headscale.nodes().unwrap();
    assert_eq!(nodes.as_array().map(Vec::len), Some(2), "headscale knows two nodes: {nodes}");

    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for conn in server.incoming() {
            let Ok(mut conn) = conn else { continue };
            let mut buf = [0u8; 4];
            if conn.read_exact(&mut buf).is_ok() {
                let _ = conn.write_all(&buf);
            }
        }
    });
    let to = SocketAddrV4::new(net.target.ipv4(), port);
    let deadline = Instant::now() + pod_testkit::host::scaled(REACH);
    let mut stream = loop {
        match net.peer.connect(to) {
            Ok(stream) => break stream,
            Err(why) if Instant::now() >= deadline => {
                panic!("{why}\npeer:\n{}\ntarget:\n{}", net.peer.log(), net.target.log())
            }
            Err(_) => std::thread::sleep(Duration::from_millis(500)),
        }
    };
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    stream.write_all(b"ping").unwrap();
    let mut back = [0u8; 4];
    stream.read_exact(&mut back).unwrap();
    assert_eq!(&back, b"ping");
    eprintln!("headscale: the peer reached the target through the tailnet");

    let prefs = net.target.tailscale(&["debug", "prefs"]).unwrap();
    let prefs: serde_json::Value = serde_json::from_slice(&prefs.stdout)
        .unwrap_or_else(|e| panic!("the prefs of the target are not JSON: {e}: {prefs:?}"));
    assert_eq!(prefs["RunSSH"], true, "the target runs Tailscale SSH: {prefs}");
    eprintln!("headscale: the target runs Tailscale SSH");
}

#[test]
fn an_unknown_key_is_refused() {
    need_loopback!();
    let tools = need_headscale!();
    let hs = Headscale::start(&tools).unwrap_or_else(|why| panic!("headscale did not start: {why}"));
    let key = hs.unknown_key().unwrap();
    let Err(why) = hs.join("stranger", &key, false) else {
        panic!("a node joined with a key that headscale does not know");
    };
    assert!(why.contains("tailscale up exited"), "the up failed, not the start: {why}");
    assert!(!why.contains("too short"), "the client parsed the key: {why}");
    let seen = format!("{why}\n{}", hs.log()).to_lowercase();
    // headscale 0.29.7 answers "invalid pre auth key" to the client for a key
    // of the right form that it does not hold; its log can say "not found".
    let unknown = seen.contains("invalid pre auth key") || seen.contains("auth-key not found");
    assert!(unknown, "headscale refused the key as unknown: {seen}");
    let nodes = hs.nodes().unwrap();
    assert_eq!(nodes.as_array().map(Vec::len).unwrap_or(0), 0, "headscale knows no node: {nodes}");
    eprintln!("headscale: an unknown pre-auth key was refused");
}
