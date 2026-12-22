use super::*;

const GUEST: [u8; 4] = [10, 66, 0, 4];
const FAR: [u8; 4] = [93, 184, 216, 34];
const GATEWAY: Ipv4Addr = Ipv4Addr::new(10, 66, 0, 1);

/// An IPv4 packet of `proto` from `src` to `dst` with `options` (a multiple
/// of 4 bytes) and `body`, with a correct header checksum.
fn packet(proto: u8, src: [u8; 4], dst: [u8; 4], options: &[u8], body: &[u8]) -> Vec<u8> {
    let ihl = 20 + options.len();
    let total = (ihl + body.len()) as u16;
    let mut p = vec![0x40 | (ihl / 4) as u8, 0];
    p.extend_from_slice(&total.to_be_bytes());
    p.extend_from_slice(&[0x12, 0x34, 0x40, 0, 63, proto, 0, 0]);
    p.extend_from_slice(&src);
    p.extend_from_slice(&dst);
    p.extend_from_slice(options);
    let c = ipv4_checksum(&p[..ihl]);
    p[10..12].copy_from_slice(&c.to_be_bytes());
    p.extend_from_slice(body);
    p
}

/// A UDP datagram 40000 -> 443 with `payload`.
fn udp(payload: &[u8]) -> Vec<u8> {
    let mut d = Vec::new();
    d.extend_from_slice(&40000u16.to_be_bytes());
    d.extend_from_slice(&443u16.to_be_bytes());
    d.extend_from_slice(&((8 + payload.len()) as u16).to_be_bytes());
    d.extend_from_slice(&[0xab, 0xcd]);
    d.extend_from_slice(payload);
    d
}

fn echo(id: u16, seq: u16, data: &[u8]) -> Vec<u8> {
    let mut m = vec![ECHO_REQUEST, 0, 0, 0];
    m.extend_from_slice(&id.to_be_bytes());
    m.extend_from_slice(&seq.to_be_bytes());
    m.extend_from_slice(data);
    let c = ipv4_checksum(&m);
    m[2..4].copy_from_slice(&c.to_be_bytes());
    m
}

/// The error quotes the header with its options and 8 bytes of the
/// datagram, comes from the given address, and has both checksums right.
#[test]
fn an_error_quotes_the_header_and_eight_bytes() {
    let options = [0x94, 0x04, 0, 0]; // router alert
    for (opts, payload, code) in [
        (&[][..], &b"quic initial"[..], PORT_UNREACHABLE),
        (&options[..], &b"x"[..], ADMIN_PROHIBITED),
        (&[][..], &b""[..], PORT_UNREACHABLE),
    ] {
        let pkt = packet(17, GUEST, FAR, opts, &udp(payload));
        let err = unreachable(&pkt, code, GATEWAY).expect("an error");
        let ihl = 20 + opts.len();
        assert_eq!(err[0], 0x45);
        assert_eq!(&err[4..9], &[0, 0, 0x40, 0, 64], "ID 0, DF, TTL 64");
        assert_eq!(usize::from(u16::from_be_bytes([err[2], err[3]])), err.len());
        assert_eq!(err[9], 1, "ICMP");
        assert_eq!(&err[12..16], &GATEWAY.octets());
        assert_eq!(&err[16..20], &GUEST);
        assert_eq!(ipv4_checksum(&err[..20]), 0, "the header checksum");
        assert_eq!(ipv4_checksum(&err[20..]), 0, "the ICMP checksum");
        assert_eq!(&err[20..28], &[3, code, err[22], err[23], 0, 0, 0, 0]);
        assert_eq!(&err[28..], &pkt[..ihl + 8], "the exact quote");
        assert_eq!(quote(&pkt), Some(&pkt[..ihl + 8]));
        assert_eq!(unreachable_of_quote(&pkt[..ihl + 8], code, GATEWAY), Some(err));
    }
    // The longest header (60 bytes) and padding after the total length: the
    // quote is the header and 8 bytes, and the padding is not in it.
    let mut padded = packet(17, GUEST, FAR, &[1; 40], &udp(b"payload"));
    padded.extend_from_slice(&[0xee; 16]);
    let err = unreachable(&padded, PORT_UNREACHABLE, GATEWAY).expect("an error");
    assert_eq!(err.len(), 20 + 8 + 68);
    assert_eq!(&err[28..], &padded[..68]);
}

/// The packet with its header checksum made again.
fn fixed(mut p: Vec<u8>) -> Vec<u8> {
    let ihl = usize::from(p[0] & 0x0f) * 4;
    p[10..12].copy_from_slice(&[0, 0]);
    let c = ipv4_checksum(&p[..ihl]);
    p[10..12].copy_from_slice(&c.to_be_bytes());
    p
}

/// No error for a packet that RFC 1812 keeps silent, and none for a
/// packet that is not a whole IPv4 header.
#[test]
fn no_error_for_a_packet_that_gets_none() {
    let good = packet(17, GUEST, FAR, &[], &udp(b"q"));
    let with = |at: usize, bytes: &[u8]| {
        let mut p = good.clone();
        p[at..at + bytes.len()].copy_from_slice(bytes);
        fixed(p)
    };
    let mut bad_sum = good.clone();
    bad_sum[10] ^= 1;
    let cases: [(&str, Vec<u8>); 13] = [
        ("a later fragment", with(6, &185u16.to_be_bytes())),
        ("the first fragment (more fragments, offset 0)", with(6, &[0x20, 0])),
        ("a header checksum that is wrong", bad_sum),
        (
            "fewer than 8 transport bytes",
            fixed({
                let mut p = good[..27].to_vec();
                p[2..4].copy_from_slice(&27u16.to_be_bytes());
                p
            }),
        ),
        ("a loopback destination", packet(17, GUEST, [127, 0, 0, 1], &[], &udp(b"q"))),
        ("ICMP", packet(1, GUEST, FAR, &[], &echo(1, 1, b"x"))),
        ("a multicast destination", packet(17, GUEST, [224, 0, 0, 251], &[], &udp(b"q"))),
        ("the broadcast destination", packet(17, GUEST, [255; 4], &[], &udp(b"q"))),
        ("an unspecified source", packet(17, [0; 4], FAR, &[], &udp(b"q"))),
        ("a multicast source", packet(17, [239, 1, 1, 1], FAR, &[], &udp(b"q"))),
        ("IPv6", {
            let mut p = good.clone();
            p[0] = 0x60;
            p
        }),
        ("a short packet", good[..19].to_vec()),
        ("a total length past the packet", good[..good.len() - 1].to_vec()),
    ];
    for (what, pkt) in cases {
        assert_eq!(unreachable(&pkt, PORT_UNREACHABLE, GATEWAY), None, "{what}");
    }
    // DF and a zero UDP checksum are legal; the UDP checksum is not read.
    assert!(unreachable(&with(26, &[0, 0]), PORT_UNREACHABLE, GATEWAY).is_some());
    assert!(unreachable(&with(26, &[0x12, 0x34]), PORT_UNREACHABLE, GATEWAY).is_some());
}

/// The echo reply keeps the identifier, the sequence and the data, swaps
/// the addresses, and has both checksums right.
#[test]
fn an_echo_reply_keeps_its_identifier_sequence_and_data() {
    let data: Vec<u8> = (0..57u8).collect(); // an odd length
    let req = packet(1, GUEST, GATEWAY.octets(), &[], &echo(0x4242, 7, &data));
    let reply = echo_reply(&req).expect("a reply");
    assert_eq!(&reply[12..16], &GATEWAY.octets());
    assert_eq!(&reply[16..20], &GUEST);
    assert_eq!(&reply[4..9], &[0, 0, 0x40, 0, 64], "ID 0, DF, TTL 64");
    assert_eq!(reply.len(), req.len());
    assert_eq!(ipv4_checksum(&reply[..20]), 0);
    assert_eq!(ipv4_checksum(&reply[20..]), 0);
    assert_eq!((reply[20], reply[21]), (ECHO_REPLY, 0));
    assert_eq!(&reply[24..28], &[0x42, 0x42, 0, 7]);
    assert_eq!(&reply[28..], &data[..]);
}

/// Only a whole echo request with correct checksums gets a reply.
#[test]
fn no_echo_reply_for_another_packet() {
    let req = packet(1, GUEST, GATEWAY.octets(), &[], &echo(1, 2, b"ping"));
    let with = |at: usize, byte: u8| {
        let mut p = req.clone();
        p[at] = byte;
        p
    };
    let cases: [(&str, Vec<u8>); 7] = [
        ("an ICMP checksum that is wrong", with(30, req[30] ^ 1)),
        ("a header checksum that is wrong", with(8, 1)),
        (
            "an echo reply",
            packet(1, GUEST, GATEWAY.octets(), &[], &{
                let mut m = echo(1, 2, b"ping");
                m[0] = ECHO_REPLY;
                m
            }),
        ),
        ("UDP", packet(17, GUEST, GATEWAY.octets(), &[], &udp(b"ping"))),
        ("a fragment", with(6, 0x20)),
        ("a short message", packet(1, GUEST, GATEWAY.octets(), &[], &[8, 0, 0])),
        ("a broadcast source", packet(1, [255; 4], GATEWAY.octets(), &[], &echo(1, 2, b"p"))),
    ];
    for (what, pkt) in cases {
        assert_eq!(echo_reply(&pkt), None, "{what}");
        assert!(!is_echo_request(&pkt), "{what}");
    }
    assert!(is_echo_request(&req));
}
