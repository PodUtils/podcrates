use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::*;

/// A Connection Confirm, with a negotiation part of `(type, value)`.
fn cc(neg: Option<(u8, u32)>) -> Vec<u8> {
    let mut b = vec![0x03, 0x00, 0x00, 0x00, 0x06, 0xd0, 0, 0, 0x12, 0x34, 0];
    if let Some((t, v)) = neg {
        b.extend_from_slice(&[t, 0, 8, 0]);
        b.extend_from_slice(&v.to_le_bytes());
    }
    let n = u16::try_from(b.len()).unwrap();
    b[2..4].copy_from_slice(&n.to_be_bytes());
    b
}

/// How the stand-in answers after it read the request.
enum Peer {
    /// These pieces, with a pause between two pieces.
    Send(Vec<Vec<u8>>),
    /// Nothing; it keeps the connection open until the test ends.
    Silent,
}

/// A stand-in of an RDP service on the loopback. It checks that the
/// request is [`REQUEST`].
fn stand_in(peer: Peer) -> (SocketAddr, JoinHandle<()>, mpsc::Sender<()>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let (done, wait) = mpsc::channel::<()>();
    let t = std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut got = [0u8; 19];
        s.read_exact(&mut got).unwrap();
        assert_eq!(got, REQUEST);
        match peer {
            Peer::Send(pieces) => {
                for p in pieces {
                    s.write_all(&p).unwrap();
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            Peer::Silent => {
                let _ = wait.recv_timeout(Duration::from_secs(30));
            }
        }
    });
    (addr, t, done)
}

fn check(peer: Peer, within: Duration) -> Result<Answer, Error> {
    let (addr, t, done) = stand_in(peer);
    let r = ready(addr, Instant::now() + within);
    let _ = done.send(());
    t.join().unwrap();
    r
}

#[test]
fn rdp_parse_reads_each_reply() {
    let mut wrong_code = cc(None);
    wrong_code[5] = 0xf0;
    let mut bad_len = cc(None);
    bad_len[3] = 40;
    let ok = [
        (cc(Some((2, 2))), Answer::Ready(Protocol::CredSsp)),
        (cc(Some((2, 1))), Answer::Ready(Protocol::Tls)),
        (cc(Some((2, 0))), Answer::Ready(Protocol::Standard)),
        (cc(Some((2, 8))), Answer::Ready(Protocol::RdsTls)),
        (cc(Some((2, 0x10))), Answer::Ready(Protocol::Other(0x10))),
        (cc(None), Answer::Ready(Protocol::Standard)),
        (cc(Some((3, 5))), Answer::Refused(5)),
    ];
    for (reply, want) in ok {
        assert_eq!(parse(&reply), Ok(want), "{reply:02x?}");
    }
    let bad: [(Vec<u8>, &str); 5] = [
        (wrong_code, "code 0xf0"),
        (bad_len, "TPKT length"),
        (vec![0x16, 0x03, 0x01, 0, 0, 0, 0, 0, 0, 0, 0], "no TPKT"),
        (vec![3, 0, 0, 4], "4 bytes"),
        (cc(Some((9, 0))), "negotiation type 0x09"),
    ];
    for (reply, want) in bad {
        let e = parse(&reply).unwrap_err();
        assert_eq!(e.step, Step::Parse, "{reply:02x?}: {e}");
        assert!(e.detail.contains(want), "{e}");
    }
}

#[test]
fn rdp_a_confirm_is_ready_also_in_pieces() {
    assert_eq!(
        check(Peer::Send(vec![cc(Some((2, 2)))]), Duration::from_secs(10)),
        Ok(Answer::Ready(Protocol::CredSsp))
    );
    let whole = cc(Some((2, 1)));
    let pieces = vec![whole[..2].to_vec(), whole[2..7].to_vec(), whole[7..].to_vec()];
    assert_eq!(check(Peer::Send(pieces), Duration::from_secs(10)), Ok(Answer::Ready(Protocol::Tls)));
}

#[test]
fn rdp_a_negotiation_failure_is_refused_with_its_code() {
    assert_eq!(check(Peer::Send(vec![cc(Some((3, 2)))]), Duration::from_secs(10)), Ok(Answer::Refused(2)));
}

#[test]
fn rdp_a_peer_that_closes_is_a_read_failure() {
    let e = check(Peer::Send(Vec::new()), Duration::from_secs(10)).unwrap_err();
    assert_eq!(e.step, Step::Read, "{e}");
    let e = check(Peer::Send(vec![vec![3, 0]]), Duration::from_secs(10)).unwrap_err();
    assert_eq!(e.step, Step::Read, "{e}");
    assert!(e.detail.contains("after 2 bytes"), "{e}");
}

#[test]
fn rdp_a_silent_peer_ends_at_the_deadline() {
    let start = Instant::now();
    let e = check(Peer::Silent, Duration::from_millis(300)).unwrap_err();
    assert_eq!(e.step, Step::Time, "{e}");
    let took = start.elapsed();
    assert!(took >= Duration::from_millis(300) && took < Duration::from_secs(5), "{took:?}");
}

#[test]
fn rdp_a_reply_that_is_not_tpkt_is_a_parse_failure() {
    // The first bytes of a TLS alert: a server that takes TLS at once.
    let e =
        check(Peer::Send(vec![vec![0x15, 0x03, 0x01, 0x00, 0x02, 0x02, 0x28]]), Duration::from_secs(10)).unwrap_err();
    assert_eq!(e.step, Step::Parse, "{e}");
    assert!(e.detail.contains("no TPKT"), "{e}");
    let mut long = cc(None);
    long[2..4].copy_from_slice(&1000u16.to_be_bytes());
    let e = check(Peer::Send(vec![long]), Duration::from_secs(10)).unwrap_err();
    assert_eq!(e.step, Step::Parse, "{e}");
}

#[test]
fn rdp_no_listener_is_a_connect_failure_and_a_past_deadline_is_time() {
    let addr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let e = ready(addr, Instant::now() + Duration::from_secs(5)).unwrap_err();
    assert_eq!(e.step, Step::Connect, "{e}");
    let e = ready(addr, Instant::now()).unwrap_err();
    assert_eq!(e.step, Step::Time, "{e}");
    assert_eq!(e.to_string(), "rdp time: the deadline came before the connect");
}
