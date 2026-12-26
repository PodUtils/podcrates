//! A peer that the test writes by hand: it sends each segment that a hostile
//! or an unlucky host can send, and reads the segments of the stack.

use smoltcp::wire::{IpProtocol, IpRepr, Ipv4Packet, TcpControl, TcpPacket, TcpRepr, TcpSeqNumber};

use super::*;

/// The address of the peer.
pub(super) const PEER: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 66, 0, 9)), 4000);

/// `len` bytes of a stream from `at` on: each tells its place.
pub(super) fn bytes(at: usize, len: usize) -> Vec<u8> {
    (at..at + len).map(|at| (at.wrapping_mul(0x9e37_79b1) >> 11) as u8).collect()
}

/// The head of a segment that the stack sent.
#[derive(Clone, Copy, Debug)]
pub(super) struct Segment {
    pub(super) from: SocketAddr,
    pub(super) control: TcpControl,
    pub(super) seq: TcpSeqNumber,
    pub(super) ack: Option<TcpSeqNumber>,
    pub(super) window: u16,
    pub(super) scale: Option<u8>,
    pub(super) len: usize,
}

impl Segment {
    pub(super) fn parse(packet: &[u8]) -> Segment {
        let ip = Ipv4Packet::new_checked(packet).unwrap();
        let tcp = TcpPacket::new_checked(ip.payload()).unwrap();
        let (from, to) = (ip.src_addr().into(), ip.dst_addr().into());
        let tcp = TcpRepr::parse(&tcp, &from, &to, &ChecksumCapabilities::default()).unwrap();
        Segment {
            from: SocketAddr::new(from.into(), tcp.src_port),
            control: tcp.control,
            seq: tcp.seq_number,
            ack: tcp.ack_number,
            window: tcp.window_len,
            scale: tcp.window_scale,
            len: tcp.payload.len(),
        }
    }
}

/// One connection of the peer to the stack behind two packet queues.
pub(super) struct Peer {
    into: PacketQueue,
    pub(super) out: PacketQueue,
    /// The end of the stack.
    pub(super) stack: SocketAddr,
    /// The port of the peer.
    pub(super) port: u16,
    /// The next sequence number of the peer, and what it acknowledges.
    pub(super) seq: TcpSeqNumber,
    pub(super) ack: Option<TcpSeqNumber>,
    pub(super) window: u16,
    pub(super) scale: Option<u8>,
}

impl Peer {
    pub(super) fn new(into: PacketQueue, out: PacketQueue, stack: SocketAddr) -> Self {
        Self {
            into,
            out,
            stack,
            port: PEER.port(),
            seq: TcpSeqNumber(1000),
            ack: None,
            window: u16::MAX,
            scale: Some(0),
        }
    }

    /// Send a segment at `seq`. It moves nothing.
    pub(super) fn send_at(&self, seq: TcpSeqNumber, control: TcpControl, payload: &[u8]) {
        let syn = control == TcpControl::Syn;
        let tcp = TcpRepr {
            src_port: self.port,
            dst_port: self.stack.port(),
            control,
            seq_number: seq,
            ack_number: self.ack,
            window_len: self.window,
            window_scale: self.scale.filter(|_| syn),
            max_seg_size: syn.then_some(1240),
            sack_permitted: false,
            sack_ranges: [None; 3],
            timestamp: None,
            payload,
        };
        let (from, to) = (to_smoltcp(PEER.ip()), to_smoltcp(self.stack.ip()));
        let ip = IpRepr::new(from, to, IpProtocol::Tcp, tcp.buffer_len(), 64);
        let sums = ChecksumCapabilities::default();
        let mut packet = vec![0u8; ip.buffer_len()];
        ip.emit(&mut packet[..], &sums);
        tcp.emit(&mut TcpPacket::new_unchecked(&mut packet[ip.header_len()..]), &from, &to, &sums);
        assert!(self.into.push(packet), "the inbound queue is full");
    }

    /// Send a segment at the next byte.
    pub(super) fn send(&mut self, control: TcpControl, payload: &[u8]) {
        self.send_at(self.seq, control, payload);
        self.seq += payload.len() + control.len();
    }

    /// The next segment of the stack.
    pub(super) async fn next(&self) -> Segment {
        let packet = tokio::time::timeout(Duration::from_secs(5), self.out.recv()).await;
        Segment::parse(&packet.expect("no segment in 5 s"))
    }

    /// The handshake up to the point where the stack waits for the peer: the
    /// next segment of the peer completes it. `connects`: the stack opened
    /// the connection, and that segment comes behind the SYN-ACK.
    pub(super) async fn open(&mut self, connects: bool) -> Segment {
        if !connects {
            self.send(TcpControl::Syn, &[]);
        }
        let head = self.next().await;
        assert_eq!(head.control, TcpControl::Syn);
        self.stack = head.from;
        self.ack = Some(head.seq + 1);
        if connects {
            self.send(TcpControl::Syn, &[]);
        }
        head
    }
}
