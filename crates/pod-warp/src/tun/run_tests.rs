//! [`run`] over a session whose far end the test holds. A pair of datagram
//! sockets is in the place of the interface, so no privilege is necessary.

use std::os::unix::net::UnixDatagram;

use bytes::BytesMut;
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::probe::{PROBE_PORT, tcp_packet};
use super::*;
use crate::capsule::{self, CapsuleDecoder};

const OWN: Ipv4Addr = Ipv4Addr::new(172, 16, 0, 2);
const PEER: Ipv4Addr = Ipv4Addr::new(100, 96, 0, 7);
const SYN: u8 = 0x02;
const RST: u8 = 0x04;
const SYN_ACK: u8 = 0x12;

/// The far end of a session: each packet that came, and a way to send one.
struct Far {
    got: mpsc::UnboundedReceiver<Vec<u8>>,
    give: mpsc::UnboundedSender<Vec<u8>>,
}

async fn session() -> (MasqueSession, Far) {
    let (client_io, server_io) = tokio::io::duplex(1 << 16);
    let (got_tx, got) = mpsc::unbounded_channel();
    let (give, mut given) = mpsc::unbounded_channel::<Vec<u8>>();
    tokio::spawn(async move {
        let mut conn = h2::server::handshake(server_io).await.unwrap();
        let (request, mut respond) = conn.accept().await.unwrap().unwrap();
        let mut send = respond.send_response(http::Response::new(()), false).unwrap();
        tokio::spawn(async move {
            while let Some(packet) = given.recv().await {
                let mut frame = BytesMut::new();
                capsule::put_capsule(&mut frame, capsule::CAPSULE_DATA, &packet);
                send.send_data(frame.freeze(), false).unwrap();
            }
        });
        tokio::spawn(async move {
            let mut body = request.into_body();
            let mut decoder = CapsuleDecoder::new();
            while let Some(Ok(data)) = body.data().await {
                let _ = body.flow_control().release_capacity(data.len());
                decoder.push(&data);
                while let Some(packet) = decoder.next_packet() {
                    let _ = got_tx.send(packet.to_vec());
                }
            }
        });
        while let Some(next) = conn.accept().await {
            drop(next);
        }
    });
    let (client, connection) = h2::client::handshake(client_io).await.unwrap();
    tokio::spawn(connection);
    (crate::session::tests::connect_on(client).await, Far { got, give })
}

/// The interface of [`run`], and the side of the host.
fn tun() -> (Tun, tokio::net::UnixDatagram) {
    let (inside, outside) = UnixDatagram::pair().unwrap();
    let mut tun = Tun::from_fd(inside.into(), "test").unwrap();
    tun.address = Some(OWN);
    outside.set_nonblocking(true).unwrap();
    (tun, tokio::net::UnixDatagram::from_std(outside).unwrap())
}

/// A filter that lets nothing through.
#[derive(Debug)]
struct Shut;

impl PacketFilter for Shut {
    fn outbound(&self, _packet: &[u8]) -> bool {
        false
    }

    fn inbound(&self, _packet: &[u8]) -> bool {
        false
    }
}

/// PodUtils/podnet#1075: other devices reach a new session only after it sent
/// TCP, so the first SYN leaves at once and not after the interval of the
/// probe (30 s). It comes again until the first answer. The filter of the
/// caller does not hold it.
#[tokio::test(start_paused = true)]
async fn a_new_session_sends_a_syn_at_once_and_until_an_answer() {
    let (session, mut far) = session().await;
    let (tun, _host) = tun();
    let settings = TunSettings { filter: Some(Arc::new(Shut)), ..TunSettings::default() };
    let start = Instant::now();
    let checks = async {
        let first = far.got.recv().await.unwrap();
        assert!(start.elapsed() < Duration::from_millis(100), "{:?}", start.elapsed());
        assert_eq!(first[33], SYN);
        let second = far.got.recv().await.unwrap();
        assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
        assert_eq!(second[33], SYN);
        let target = Ipv4Addr::new(second[16], second[17], second[18], second[19]);
        far.give.send(tcp_packet(target, OWN, 443, PROBE_PORT, 7, 1, SYN_ACK)).unwrap();
        assert_eq!(far.got.recv().await.unwrap()[33], RST, "the answer to the SYN-ACK");
        assert_eq!(far.got.recv().await.unwrap()[33], SYN);
        assert!(start.elapsed() >= Duration::from_secs(30), "the next SYN is the probe's: {:?}", start.elapsed());
    };
    tokio::select! {
        ended = run(&tun, session, &settings) => panic!("the session ended: {ended:?}"),
        () = checks => {}
    }
}

/// A session with no answer ends at the third miss of the probe itself: the
/// first SYNs do not end it earlier.
#[tokio::test(start_paused = true)]
async fn the_first_syns_do_not_end_a_silent_session_earlier() {
    let (session, _far) = session().await;
    let (tun, _host) = tun();
    let start = Instant::now();
    let err = run(&tun, session, &TunSettings::default()).await.unwrap_err();
    assert!(err.text().contains("no answer 3 times"), "{}", err.chain());
    assert_eq!(start.elapsed().as_secs(), 120, "four intervals of the probe");
}

/// SSH from the other devices, and no UDP of the host.
#[derive(Debug)]
struct SshOnly;

impl PacketFilter for SshOnly {
    fn outbound(&self, packet: &[u8]) -> bool {
        packet[9] != 17
    }

    fn inbound(&self, packet: &[u8]) -> bool {
        packet[0] >> 4 == 4 && packet[9] == 6 && packet[22..24] == 22u16.to_be_bytes()
    }
}

/// The filter decides on each packet of the two ways, IPv4 and IPv6. The
/// packet after a refused one arrives, so that the refused one is lost and
/// not late.
#[tokio::test]
async fn the_filter_decides_on_each_packet_of_the_two_ways() {
    let (session, mut far) = session().await;
    let (tun, host) = tun();
    let settings = TunSettings { probe: None, filter: Some(Arc::new(SshOnly)), ..TunSettings::default() };
    let checks = async {
        let mut udp = tcp_packet(OWN, PEER, 5000, 53, 1, 0, SYN);
        udp[9] = 17;
        host.send(&udp).await.unwrap();
        let out = tcp_packet(OWN, PEER, 5000, 22, 1, 0, SYN);
        host.send(&out).await.unwrap();
        assert_eq!(far.got.recv().await.unwrap(), out);

        far.give.send(tcp_packet(PEER, OWN, 5000, 2375, 1, 0, SYN)).unwrap();
        far.give.send(vec![0x60; 40]).unwrap();
        let ssh = tcp_packet(PEER, OWN, 5000, 22, 1, 0, SYN);
        far.give.send(ssh.clone()).unwrap();
        let mut buf = [0u8; 2048];
        let n = host.recv(&mut buf).await.unwrap();
        assert_eq!(&buf[..n], ssh);
    };
    let checks = tokio::time::timeout(Duration::from_secs(20), checks);
    tokio::select! {
        ended = run(&tun, session, &settings) => panic!("the session ended: {ended:?}"),
        done = checks => done.unwrap(),
    }
}
