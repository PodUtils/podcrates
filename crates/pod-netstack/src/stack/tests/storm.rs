//! Random segments of a peer that breaks each rule of TCP, against the core of
//! the reactor (T-4563): no segment stops the core, and the app reads only
//! bytes that the peer sent, each at its place. The seed is fixed.

use smoltcp::wire::{TcpControl, TcpSeqNumber};
use tokio::io::ReadBuf;

use super::peer::{PEER, Peer, Segment};
use super::*;

/// SplitMix64.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Below `end`.
    fn below(&mut self, end: usize) -> usize {
        (self.next() % end.max(1) as u64) as usize
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn of<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

/// The byte at `at` of the stream of connection `id`.
fn byte(id: usize, at: usize) -> u8 {
    ((at + id * 7919).wrapping_mul(0x9e37_79b1) >> 13) as u8
}

/// The core of a stack with no task: the test moves it.
pub(super) struct Lab {
    pub(super) core: Core,
    pub(super) into: PacketQueue,
    pub(super) out: PacketQueue,
    now: i64,
}

impl Lab {
    fn new(config: StackConfig) -> Self {
        let device = link_device(&config, false);
        Self::over(config, device)
    }

    pub(super) fn over(config: StackConfig, device: LinkDevice) -> Self {
        let (into, out) = (device.inbound(), device.outbound());
        let core = Core::new(config, device, Events::default(), Arc::default(), Arc::default());
        Self { core, into, out, now: 0 }
    }

    /// One pass of the reactor, `after` milliseconds later, with no panic: the
    /// net under the reactor hides one (T-4566).
    pub(super) fn pass(&mut self, after: usize) {
        self.pass_with_the_net(after);
        assert_eq!(self.core.stats.panics.load(Ordering::Relaxed), 0, "a panic of smoltcp");
    }

    /// One pass of the reactor, in which the net can catch a panic.
    pub(super) fn pass_with_the_net(&mut self, after: usize) {
        self.now = self.core.clock.now_ms().max(self.now) + after as i64;
        self.core.clock = Clock::starting_at(self.now);
        self.core.poll_iface();
        self.core.service();
        self.core.poll_egress();
        self.core.next_delay();
    }
}

/// The app of one connection.
struct App {
    id: usize,
    stream: Option<TcpStream>,
    read: usize,
    /// The peer sent a FIN: it takes one place of the sequence, so a byte
    /// behind it comes one place earlier.
    fin: bool,
}

impl App {
    /// Read at most `most` bytes that are there, and compare each.
    fn read(&mut self, most: usize) {
        let Some(stream) = &mut self.stream else { return };
        let mut room = vec![0u8; most];
        let mut buf = ReadBuf::new(&mut room);
        let mut cx = Context::from_waker(std::task::Waker::noop());
        let _ = Pin::new(stream).poll_read(&mut cx, &mut buf);
        for got in buf.filled() {
            let right = byte(self.id, self.read) == *got || self.fin && byte(self.id, self.read + 1) == *got;
            assert!(right, "connection {}: byte {} is not of the peer", self.id, self.read);
            self.read += 1;
        }
    }

    /// Some work of the app.
    fn work(&mut self, random: &mut Random) {
        let most = random.of(&[0, 1, 1000, 70_000, 2_000_000]);
        self.read(most);
        let Some(stream) = &mut self.stream else { return };
        match random.below(40) {
            0..8 => {
                let mut cx = Context::from_waker(std::task::Waker::noop());
                let size = random.of(&[1, 1200, 9000, 60_000]);
                let _ = Pin::new(stream).poll_write(&mut cx, &vec![7; size]);
            }
            8 => TcpStream::shutdown(stream),
            9 if random.one_in(4) => stream.abort(),
            10 if random.one_in(4) => self.stream = None,
            _ => {}
        }
    }
}

/// The peer of one connection, with what it knows of the stack.
struct Storm {
    peer: Peer,
    id: usize,
    /// The sequence number of the first byte of the stream.
    start: TcpSeqNumber,
    /// The place of the next byte that the stack asks for, and the end of the
    /// window that it told.
    wants: usize,
    edge: usize,
    scale: u8,
    buffer: usize,
    fin: bool,
}

impl Storm {
    /// Take each segment of the stack.
    fn hear(&mut self, out: &PacketQueue) {
        while let Some(packet) = out.pop() {
            let head = Segment::parse(&packet);
            if head.control == TcpControl::Rst {
                continue;
            }
            if head.control == TcpControl::Syn {
                self.peer.stack = head.from;
                self.scale = head.scale.filter(|_| self.peer.scale.is_some()).unwrap_or(0);
            }
            self.peer.ack = Some(head.seq + head.len + head.control.len());
            if let Some(ack) = head.ack.filter(|ack| *ack >= self.start) {
                let window = usize::from(head.window) << if head.control == TcpControl::Syn { 0 } else { self.scale };
                (self.wants, self.edge) = (ack - self.start, ack - self.start + window);
            }
        }
    }

    /// Send one segment. Most follow the rules, so that the stream moves.
    fn send(&mut self, random: &mut Random) {
        let near = random.below(3000);
        let place = match random.below(20) {
            0..12 => self.wants,
            12 => self.wants + near,
            13 => self.wants.saturating_sub(near),
            // Around the edge of the window, of the buffer, and of the window
            // with a scale that it does not have.
            14 => (self.edge + 1500).saturating_sub(near),
            15 => (self.wants + self.buffer + 1500).saturating_sub(near),
            16 => (self.wants + (65_535 << self.scale) + 1500).saturating_sub(near),
            17 => self.wants + random.below(2 * self.buffer),
            18 => (self.edge + 3).saturating_sub(random.below(7)),
            _ => self.wants + random.below(1 << 31),
        };
        let len = random.of(&[0, 1, 2, 100, 1240, 1240, 1240, 9000, 30_000, 60_000]).min(1 + 2 * self.buffer);
        let control = match random.below(200) {
            0 => TcpControl::Rst,
            1..4 => TcpControl::Syn,
            4..7 => TcpControl::Fin,
            7..60 => TcpControl::Psh,
            _ => TcpControl::None,
        };
        // One FIN: a byte behind it has its place one lower.
        let control = if control == TcpControl::Fin && self.fin { TcpControl::None } else { control };
        self.fin |= control == TcpControl::Fin;
        let window = random.of(&[0, 1, 1000, u16::MAX, u16::MAX, u16::MAX]);
        self.peer.window = window;
        let ack = self.peer.ack;
        if random.one_in(30) {
            let to = random.of(&[1, 1000, 100_000, 1 << 31]);
            self.peer.ack = ack.map(|ack| ack + random.below(to));
        } else if random.one_in(100) {
            self.peer.ack = None;
        }
        if control == TcpControl::Syn && self.peer.ack.is_none() {
            // After a RST, it starts the stream again: at its first byte.
            self.peer.send_at(self.start - 1, control, &[]);
        } else {
            let payload: Vec<u8> = (place..place + len).map(|at| byte(self.id, at)).collect();
            // The numbers wrap, also half the space away.
            self.peer.send_at(TcpSeqNumber(self.start.0.wrapping_add(place as i32)), control, &payload);
        }
        self.peer.ack = ack;
    }
}

/// One stack with `connections` connections, one after the other, each with
/// about `segments` segments.
fn storm(random: &mut Random, connections: usize, segments: usize) {
    let sizes = [1, 536, 4096, 16 << 10, 65_535, 64 << 10, 128 << 10, 144_000, 262_080, 1_048_320, 1 << 20, 2 << 20];
    let limit = |random: &mut Random| random.one_in(2).then_some(Duration::from_secs(20));
    let config = StackConfig {
        tcp_buffer: random.of(&sizes),
        tcp_timeout: limit(random),
        tcp_keepalive: limit(random).map(|limit| limit / 4),
        linger: Duration::from_secs(5),
        nodelay: random.one_in(2),
        congestion_control: random.of(&[
            tcp::CongestionControl::None,
            tcp::CongestionControl::Reno,
            tcp::CongestionControl::Cubic,
        ]),
        random_seed: random.next(),
        ..StackConfig::default()
    };
    let buffer = config.tcp_buffer;
    let mut lab = Lab::new(config);
    let (reply, mut listener) = oneshot::channel();
    lab.core.handle(Command::Listen { local: Local::of(at(LOCAL_IP, 80)), reply });
    let mut listener = listener.try_recv().unwrap().unwrap();
    for id in 0..connections {
        let mut peer = Peer::new(lab.into.clone(), lab.out.clone(), at(LOCAL_IP, 80));
        peer.port = 4000 + id as u16;
        peer.scale = random.of(&[None, Some(0), Some(7), Some(14)]);
        let start = TcpSeqNumber(random.next() as i32);
        let mut app = App { id, stream: None, read: 0, fin: false };
        let connects = random.one_in(2);
        if connects {
            let (reply, mut stream) = oneshot::channel();
            let remote = SocketAddr::new(PEER.ip(), peer.port);
            lab.core.handle(Command::Connect { remote, local_port: 0, reply });
            app.stream = Some(stream.try_recv().unwrap().unwrap());
            lab.pass(0);
        }
        let mut storm = Storm { peer, id, start, wants: 0, edge: 0, scale: 0, buffer, fin: false };
        storm.hear(&lab.out);
        storm.peer.send_at(start - 1, TcpControl::Syn, &[]);
        if !connects {
            lab.pass(0);
            storm.hear(&lab.out);
        }
        (storm.wants, storm.edge) = (0, 65_535);
        let mut sent = 0;
        while sent < segments {
            // Many segments in one pass come before each ACK of the stack.
            let batch = random.of(&[1, 1, 2, 5, 40]);
            for _ in 0..batch {
                storm.send(random);
                if random.one_in(2) {
                    // The peer goes on with no ACK.
                    storm.wants += random.of(&[0, 1240, 9000]);
                }
            }
            sent += batch;
            app.fin |= storm.fin;
            let after = random.of(&[0, 0, 1, 12, 300, 1500, 8000]);
            lab.pass(after);
            while let Ok(stream) = listener.rx.try_recv() {
                if stream.remote.port() == storm.peer.port {
                    // A second one after a RST starts at the first byte.
                    (app.stream, app.read) = (Some(stream), 0);
                }
            }
            app.work(random);
            storm.hear(&lab.out);
        }
        app.read(usize::pow(2, 22));
        // The end of the connection frees its socket for the next one.
        drop(app);
        lab.pass(0);
        lab.pass(6000);
        lab.out.clear();
    }
}

fn storms(seed: u64, stacks: usize) {
    let mut random = Random(seed);
    for stack in 0..stacks {
        let from = random.0;
        let run = std::panic::catch_unwind(|| {
            let mut random = Random(from);
            storm(&mut random, 6, 80);
            random.0
        });
        random.0 = run.unwrap_or_else(|_| panic!("stack {stack}: the segments of the seed {from} stop the core"));
    }
}

/// About 24,000 segments.
#[test]
fn random_segments_stop_no_stack() {
    storms(4563, 50);
}

/// About 100,000 segments, for each change of the TCP core.
#[test]
#[ignore = "slow: about a minute"]
fn many_random_segments_stop_no_stack() {
    storms(45_630, 200);
}
