//! smoltcp over the link device of this crate, as the reactor polls it,
//! against segments that a hostile peer can send: the sequence numbers around
//! each edge, flags in each state, options and lengths that lie, IPv4
//! fragments, IPv6 extension headers and ICMP, in bursts, with a full
//! outbound queue, odd buffers and time that jumps. No round may panic, and
//! each egress must end (T-4563, T-4564, T-4565).
//!
//! The rounds are the same in each run. The long run:
//!
//! ```sh
//! POD_NETSTACK_FUZZ_ROUNDS=2000000 POD_NETSTACK_FUZZ_FIRST=1000000 \
//!     cargo test --release -p pod-netstack --test hostile_fuzz -- --ignored --nocapture
//! ```
//!
//! A failure gives the number of its round: `POD_NETSTACK_FUZZ_FIRST` with
//! one round repeats it.

use std::panic::{AssertUnwindSafe, catch_unwind};

use pod_netstack::device::{LinkDevice, PacketQueue};
use pod_netstack::smoltcp::iface::{Config, Interface, PollIngressSingleResult, PollResult, SocketHandle, SocketSet};
use pod_netstack::smoltcp::phy::ChecksumCapabilities;
use pod_netstack::smoltcp::socket::{tcp, udp};
use pod_netstack::smoltcp::time::{Duration, Instant};
use pod_netstack::smoltcp::wire::{HardwareAddress, IpAddress, IpCidr};

const FIN: u8 = 0x01;
const SYN: u8 = 0x02;
const RST: u8 = 0x04;
const ACK: u8 = 0x10;

const TCP: u8 = 6;
const UDP: u8 = 17;

/// xorshift64*: the same numbers for the same seed on each host.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 20) as usize) % n.max(1)
    }

    fn percent(&mut self, n: usize) -> bool {
        self.below(100) < n
    }

    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }
}

/// One connection as the peer sees it.
#[derive(Clone, Copy)]
struct Flow {
    v6: bool,
    from: u16,
    to: u16,
    /// The next sequence number of the peer, and what it acknowledges.
    seq: u32,
    ack: u32,
    /// The end of the window that the stack told, and its scale.
    edge: u32,
    scale: u8,
}

/// The TCP options of a segment: known ones with odd values, some cut short.
fn options(r: &mut Rng, syn: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if syn && r.percent(70) {
        out.extend([2, 4]);
        out.extend(r.pick(&[0u16, 1, 48, 536, 1240, 65535]).to_be_bytes());
    }
    if syn && r.percent(70) {
        out.extend([3, 3, r.pick(&[0u8, 1, 7, 14, 15, 255])]);
    }
    if syn && r.percent(50) {
        out.extend([4, 2]);
    }
    if r.percent(25) {
        out.extend([8, 10]);
        out.extend(r.next().to_be_bytes());
    }
    if r.percent(15) {
        let blocks = 1 + r.below(3);
        out.extend([5, (2 + 8 * blocks) as u8]);
        out.extend(r.bytes(8 * blocks));
    }
    if r.percent(5) {
        let len = 1 + r.below(2);
        out.extend(r.bytes(len));
    }
    out.truncate(40);
    while !out.len().is_multiple_of(4) {
        out.push(if r.percent(90) { 1 } else { 0 });
    }
    out
}

/// A segment of `flow`, near what the stack expects.
fn segment(r: &mut Rng, flow: &mut Flow, buffer: usize) -> Vec<u8> {
    let flags = match r.below(20) {
        0..=3 => SYN,
        4 | 5 => SYN | ACK,
        6 => RST,
        7 => RST | ACK,
        8..=10 => FIN | ACK,
        11 => FIN,
        12 => 0,
        13 => r.next() as u8,
        _ => ACK,
    };
    let len = r.pick(&[0usize, 0, 1, 50, 1000, 1240, 60_000]);
    let ahead = flow.edge.wrapping_sub(flow.seq).min(1 << 22) as usize;
    let seq = match r.below(13) {
        0..=4 => flow.seq,
        5 => flow.seq.wrapping_sub(1),
        6 => flow.seq.wrapping_add(r.below(3000) as u32),
        7 => flow.seq.wrapping_add(buffer as u32).wrapping_sub(r.below(3) as u32),
        8 => flow.edge.wrapping_sub(r.below(60) as u32),
        9 => flow.seq.wrapping_add((65_535 << r.below(6)) - r.below(100) as u32),
        10 => flow.seq.wrapping_sub(r.below(70_000) as u32),
        // Half the sequence space away, where each number is before the other.
        11 => flow.seq.wrapping_add(1 << 31).wrapping_add(r.below(5) as u32).wrapping_sub(2),
        _ if r.percent(20) => r.next() as u32,
        _ => flow.seq.wrapping_add(r.below(ahead) as u32),
    };
    let ack = match r.below(12) {
        0 => flow.ack.wrapping_add(r.below(4) as u32),
        1 => flow.ack.wrapping_sub(r.below(3000) as u32),
        2 => flow.ack.wrapping_add(65_536),
        3 => flow.ack.wrapping_add(1 << 31),
        _ => flow.ack,
    };
    let options = options(r, flags & SYN != 0);
    if seq == flow.seq {
        flow.seq = seq.wrapping_add(len as u32 + u32::from(flags & FIN) + u32::from(flags & SYN != 0));
    }
    let mut out = Vec::with_capacity(20 + options.len() + len);
    out.extend(flow.from.to_be_bytes());
    out.extend(flow.to.to_be_bytes());
    out.extend(seq.to_be_bytes());
    out.extend(ack.to_be_bytes());
    out.extend([((5 + options.len() / 4) as u8) << 4, flags]);
    out.extend(r.pick(&[0u16, 1, 1000, 65_535, 65_535]).to_be_bytes());
    out.extend([0; 4]);
    out.extend(options);
    out.resize(out.len() + len, 9);
    out
}

/// `body` in a packet of the peer to the stack. The device checks no
/// checksum.
fn packet(r: &mut Rng, v6: bool, protocol: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(64 + body.len());
    if v6 {
        let (mut next, mut extension) = (protocol, Vec::new());
        if r.percent(8) {
            let more = r.below(3);
            extension = r.bytes(8 * (more + 1));
            (extension[0], extension[1]) = (protocol, more as u8);
            next = r.pick(&[0, 0, 0, 43, 44, 60]);
        }
        out.extend([0x60, 0, 0, 0]);
        out.extend(((body.len() + extension.len()) as u16).to_be_bytes());
        out.extend([next, 64]);
        for host in [9, 2] {
            out.extend([0xfd, 0, 0, 0x66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, host]);
        }
        out.extend(extension);
    } else {
        out.extend([0x45, 0]);
        out.extend(((body.len() + 20) as u16).to_be_bytes());
        out.extend([0, r.below(3) as u8, 0, 0, 64, protocol, 0, 0, 10, 66, 0, 9, 10, 66, 0, 2]);
    }
    out.extend(body);
    out
}

/// A packet of the peer: most are segments of `flows`.
fn hostile(r: &mut Rng, flows: &mut [Flow], buffer: usize) -> Vec<u8> {
    let v6 = r.percent(40);
    let mut out = match r.below(20) {
        0 => {
            let len = r.below(3000);
            let told = if r.percent(80) { len + 8 } else { r.below(70_000) } as u16;
            let mut body = 4000u16.to_be_bytes().to_vec();
            body.extend(r.pick(&[53u16, 53, 99, 0]).to_be_bytes());
            body.extend(told.to_be_bytes());
            body.resize(10 + len, 1);
            packet(r, v6, UDP, &body)
        }
        1 => {
            let len = 2 + r.below(200);
            let mut body = r.bytes(len);
            body[0] = r.pick(&[0, 1, 2, 3, 4, 5, 8, 11, 12, 128, 129, 133, 134, 135, 136, 137, 143]);
            body[1] = r.below(6) as u8;
            packet(r, v6, if v6 { 58 } else { 1 }, &body)
        }
        2 => {
            let (len, protocol) = (r.below(1600), r.pick(&[TCP, UDP, 1, 99]));
            let mut out = packet(r, false, protocol, &vec![1; len]);
            let more = if r.percent(60) { 0x2000 } else { 0 };
            let fragment = r.pick(&[0u16, 1, 100, 185, 8000, 8191]) | more;
            out[6..8].copy_from_slice(&fragment.to_be_bytes());
            out
        }
        3 => {
            let (len, protocol) = (r.below(100), r.next() as u8);
            let body = r.bytes(len);
            packet(r, v6, protocol, &body)
        }
        _ => {
            let at = r.below(flows.len());
            let flow = &mut flows[at];
            let v6 = flow.v6;
            let body = segment(r, flow, buffer);
            packet(r, v6, TCP, &body)
        }
    };
    if r.percent(5) {
        for _ in 0..1 + r.below(3) {
            let at = r.below(out.len().min(100));
            out[at] = r.next() as u8;
        }
    }
    if r.percent(2) {
        out.truncate(r.below(out.len()));
    }
    out
}

/// Read a packet of the stack, as a peer that follows its numbers.
fn follow(r: &mut Rng, flows: &mut [Flow], packet: &[u8]) {
    let (v6, protocol, head) = if packet[0] >> 4 == 6 { (true, packet[6], 40) } else { (false, packet[9], 20) };
    let segment = &packet[head..];
    if protocol != TCP || segment.len() < 20 {
        return;
    }
    let short = |at: usize| u16::from_be_bytes([segment[at], segment[at + 1]]);
    let long = |at: usize| u32::from(short(at)) << 16 | u32::from(short(at + 2));
    let (header, flags) = (usize::from(segment[12] >> 4) * 4, segment[13]);
    let Some(flow) = flows.iter_mut().find(|flow| flow.to == short(0) && flow.v6 == v6) else { return };
    let syn = flags & SYN != 0;
    if syn {
        flow.scale = segment[20..header].windows(3).find(|o| o[..2] == [3, 3]).map_or(0, |o| o[2].min(14));
    }
    let len = (segment.len() - header) as u32 + u32::from(flags & FIN) + u32::from(syn);
    flow.ack = long(4).wrapping_add(len);
    if flags & ACK != 0 {
        if r.percent(70) {
            flow.seq = long(8);
        }
        flow.edge = long(8).wrapping_add(u32::from(short(14)) << flow.scale);
    }
}

struct Net {
    iface: Interface,
    device: LinkDevice,
    sockets: SocketSet<'static>,
    tcp: Vec<SocketHandle>,
    udp: SocketHandle,
}

impl Net {
    /// One pass as `Core::poll_iface` and `Core::next_delay` do it.
    fn poll(&mut self, now: Instant) {
        self.iface.poll_maintenance(now);
        while self.iface.poll_ingress_single(now, &mut self.device, &mut self.sockets) != PollIngressSingleResult::None
        {
        }
        let mut passes = 0;
        while self.iface.poll_egress(now, &mut self.device, &mut self.sockets) == PollResult::SocketStateChanged {
            passes += 1;
            assert!(passes < 5000, "the egress does not end");
            if self.device.outbound().is_full() {
                break;
            }
        }
        let _ = self.iface.poll_delay(now, &self.sockets);
    }

    /// What an app does with one socket.
    fn app(&mut self, r: &mut Rng) {
        let handle = self.tcp[r.below(self.tcp.len())];
        let socket = self.sockets.get_mut::<tcp::Socket>(handle);
        match r.below(40) {
            0..=9 => {
                let len = r.pick(&[1usize, 100, 3000, 100_000]);
                let _ = socket.send_slice(&vec![7; len]);
            }
            10..=31 => {
                let most = r.pick(&[1, 1000, usize::MAX]);
                let _ = socket.recv(|data| (data.len().min(most), ()));
            }
            32 | 33 => socket.close(),
            34 => socket.abort(),
            _ => {
                let socket = self.sockets.get_mut::<udp::Socket>(self.udp);
                let datagram = socket.recv().map(|(data, meta)| (data.to_vec(), meta.endpoint));
                if let Ok((data, from)) = datagram {
                    let _ = socket.send_slice(&data, from);
                }
            }
        }
    }
}

const BUFFERS: [usize; 14] =
    [1, 100, 1000, 4096, 16_384, 65_535, 65_536, 65_537, 100_000, 131_072, 144_000, 262_144, 1_048_320, 3 << 20];
/// The first sequence number of the peer, near each edge of the space.
const FIRST: [u32; 7] = [0, 1000, u32::MAX, u32::MAX - 10, (1 << 31) - 1, 1 << 31, u32::MAX - 70_000];

fn host(v6: bool, last: u8) -> IpAddress {
    match v6 {
        true => IpAddress::v6(0xfd00, 0x66, 0, 0, 0, 0, 0, last.into()),
        false => IpAddress::v4(10, 66, 0, last),
    }
}

/// One round: some sockets, some hundred packets. The packets that it sent.
fn round(number: u64) -> usize {
    let r = &mut Rng(number.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    for _ in 0..4 {
        r.next();
    }
    let mtu = r.pick(&[576, 1280, 1500, 9000]);
    let mut device = LinkDevice::tunnel_bounded(mtu, r.pick(&[1, 2, 8, 512, 512]));
    device = device.with_checksum(ChecksumCapabilities::ignored());
    let (into, out): (PacketQueue, PacketQueue) = (device.inbound(), device.outbound());
    let mut config = Config::new(HardwareAddress::Ip);
    config.random_seed = r.next();
    config.sequence_key = [r.next(), r.next()];
    let mut now = Instant::from_millis(0);
    let mut iface = Interface::new(config, &mut device, now);
    iface.set_any_ip(r.percent(30));
    iface.update_ip_addrs(|addrs| {
        addrs.push(IpCidr::new(host(false, 2), 24)).unwrap();
        addrs.push(IpCidr::new(host(true, 2), 64)).unwrap();
    });
    let (buffer, send) = (r.pick(&BUFFERS), r.pick(&[1000usize, 5000, 65_535, 200_000]));
    let controller =
        r.pick(&[tcp::CongestionControl::None, tcp::CongestionControl::Reno, tcp::CongestionControl::Cubic]);
    let (keepalive, timeout, nagle) = (r.percent(20), r.percent(20), r.percent(50));
    let socket = || {
        let mut socket =
            tcp::Socket::new(tcp::SocketBuffer::new(vec![0; buffer]), tcp::SocketBuffer::new(vec![0; send]));
        socket.set_congestion_control(controller);
        socket.set_keep_alive(keepalive.then(|| Duration::from_secs(5)));
        socket.set_timeout(timeout.then(|| Duration::from_secs(20)));
        socket.set_nagle_enabled(nagle);
        socket
    };
    let datagrams = || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 3000]);
    let mut sockets = SocketSet::new(Vec::new());
    let mut service = udp::Socket::new(datagrams(), datagrams());
    service.bind(53).unwrap();
    let udp = sockets.add(service);
    let mut net = Net { iface, device, sockets, tcp: Vec::new(), udp };
    let mut flows = Vec::new();
    let mut flow = |r: &mut Rng, v6, from, to| {
        flows.push(Flow { v6, from, to, seq: r.pick(&FIRST), ack: 0, edge: 0, scale: 0 });
    };
    for port in [80, 81] {
        let mut listener = socket();
        listener.listen(port).unwrap();
        net.tcp.push(net.sockets.add(listener));
        let v6 = r.percent(30);
        flow(r, v6, 4000 + port, port);
    }
    // The connects of the round: some before the first packet, some later.
    let mut connects = r.below(5) as u16;
    for port in 0..connects {
        let v6 = r.percent(30);
        flow(r, v6, 4100, 50_000 + port);
    }
    let mut sent = 0;
    for _ in 0..20 + r.below(120) {
        if connects > 0 && r.percent(20) {
            connects -= 1;
            let mut client = socket();
            let flow = flows[2 + usize::from(connects)];
            client.connect(net.iface.context(), (host(flow.v6, 9), flow.from), flow.to).unwrap();
            net.tcp.push(net.sockets.add(client));
        }
        for _ in 0..r.below(4) {
            net.app(r);
        }
        for _ in 0..r.below(6) {
            into.push(hostile(r, &mut flows, buffer));
            sent += 1;
        }
        if r.percent(85) {
            net.poll(now);
        }
        if r.percent(80) {
            while let Some(packet) = out.pop() {
                follow(r, &mut flows, &packet);
            }
        }
        now += Duration::from_millis(r.pick(&[0, 1, 10, 200, 1100, 5000, 30_000]));
    }
    sent
}

/// The rounds from `first`: how many packets they sent. Each round that
/// panics is named.
fn rounds(first: u64, count: u64) -> usize {
    let (mut sent, mut faults) = (0, Vec::new());
    for number in first..first + count {
        match catch_unwind(AssertUnwindSafe(|| round(number))) {
            Ok(packets) => sent += packets,
            Err(_) => faults.push(number),
        }
    }
    let shown = &faults[..faults.len().min(20)];
    assert!(faults.is_empty(), "{} of {count} rounds from {first} panic: {shown:?}", faults.len());
    sent
}

#[test]
fn no_packet_of_a_hostile_peer_panics() {
    let sent = rounds(0, 1500);
    assert!(sent > 100_000, "only {sent} packets");
}

#[test]
#[ignore = "a long run: the head of this file has its command"]
fn no_packet_of_a_hostile_peer_panics_in_a_long_run() {
    let number = |name: &str, or: u64| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(or);
    let (first, count) = (number("POD_NETSTACK_FUZZ_FIRST", 1 << 20), number("POD_NETSTACK_FUZZ_ROUNDS", 200_000));
    println!("{count} rounds from {first}: {} packets, no panic", rounds(first, count));
}
