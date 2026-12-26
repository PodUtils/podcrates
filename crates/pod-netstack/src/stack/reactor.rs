use pod_core::pick::siphash24;

use super::*;

// The core of the reactor: the interface, the socket set and the state of
// each connection.

pub(super) struct Conn {
    pub(super) handle: SocketHandle,
    pub(super) local: SocketAddr,
    pub(super) remote: SocketAddr,
    pub(super) to_app: mpsc::Sender<AppEvent>,
    pub(super) from_app: mpsc::Receiver<Vec<u8>>,
    pub(super) write_waker: Arc<AtomicWaker>,
    /// What the app holds and asks for; shared with the stream.
    pub(super) held: Arc<Held>,
    pub(super) closing: bool,
    /// Set when the app dropped its stream: the stack ends it alone.
    pub(super) orphan: Option<Orphan>,
    /// Set at a reset or a timeout: the error that the app reads. After an
    /// abort, the socket leaves the set when smoltcp sent its RST.
    pub(super) reset: Option<Ended>,
    /// A RST of the peer closed the socket (`Core::after_ingress`): a close
    /// with none is the TCP timeout of smoltcp.
    pub(super) peer_reset: bool,
    /// The state of the socket at the end of the last pass: a reset of the
    /// peer moves a synchronized socket to CLOSED at once.
    pub(super) state: tcp::State,
    pub(super) recv_eof_sent: bool,
    /// [`AppEvent::Connected`] was sent.
    pub(super) announced: bool,
    /// Bytes from the app that the socket did not take yet: `send_slice` can
    /// take part of a chunk when the send buffer is full.
    pub(super) pending: Vec<u8>,
    /// Why the stack ended the connection (a reset of each socket, the stop
    /// of the reactor); shared with the stream.
    pub(super) cause: Cause,
    /// How the connection ended; shared with the stream.
    pub(super) ending: Arc<Latch<Closed>>,
}

/// The watch of a stream that the app dropped: the last progress, and when.
/// No progress for `StackConfig::linger` aborts the connection.
pub(super) struct Orphan {
    pub(super) since: SmolInstant,
    /// The state, the send queue, and the bytes in `pending` with the chunks
    /// in the channel from the app.
    pub(super) seen: (tcp::State, usize, usize),
}

/// The local end of a listener or a UDP socket: one address, or each
/// address (`ip: None`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Local {
    pub(super) ip: Option<IpAddr>,
    pub(super) port: u16,
}

impl Local {
    pub(super) fn of(addr: SocketAddr) -> Self {
        Self { ip: Some(addr.ip()), port: addr.port() }
    }

    /// The address that the app sees: `[::]:port` for each address.
    pub(super) fn addr(self) -> SocketAddr {
        SocketAddr::new(self.ip.unwrap_or(IpAddr::V6(Ipv6Addr::UNSPECIFIED)), self.port)
    }

    pub(super) fn endpoint(self) -> IpListenEndpoint {
        IpListenEndpoint { addr: self.ip.map(to_smoltcp), port: self.port }
    }

    /// True when a packet can match both: smoltcp gives it to the first
    /// socket of its set, so the two would race.
    pub(super) fn overlaps(self, other: Local) -> bool {
        self.port == other.port && (self.ip.is_none() || other.ip.is_none() || self.ip == other.ip)
    }
}

/// A datagram from the stack to the app: its source and its destination.
pub(super) struct Inbound {
    pub(super) data: Vec<u8>,
    pub(super) from: SocketAddr,
    pub(super) to: SocketAddr,
}

/// A datagram from the app: its destination and, as an option, its source
/// address (the port is the port of the socket).
pub(super) struct Outbound {
    pub(super) data: Vec<u8>,
    pub(super) to: SocketAddr,
    pub(super) from: Option<IpAddr>,
}

pub(super) struct UdpConn {
    pub(super) handle: SocketHandle,
    pub(super) local: Local,
    pub(super) to_app: mpsc::Sender<Inbound>,
    pub(super) from_app: mpsc::Receiver<Outbound>,
    /// A datagram of the app that the send buffer of smoltcp did not take:
    /// it goes first at the next pass. A full buffer holds the app (the
    /// channel from the app fills), and loses nothing.
    pub(super) pending: Option<Outbound>,
    /// The datagrams that came in while the channel to the app was full,
    /// oldest first: at most `udp_packets` datagrams and `udp_payload`
    /// bytes. The reactor takes each datagram from smoltcp at once, so the
    /// receive buffer of smoltcp never fills and drops one with no count.
    pub(super) backlog: VecDeque<Inbound>,
    pub(super) backlog_bytes: usize,
    /// Set when the channel to the app was full: the next receive of the app
    /// kicks the reactor, so that the backlog moves at once.
    pub(super) read_stalled: Arc<AtomicBool>,
    /// When the reactor saw that the app dropped its socket.
    pub(super) gone: Option<SmolInstant>,
    /// Why the stack ended the socket; shared with the handle.
    pub(super) cause: Cause,
}

/// The UDP service of the consumer at the gateway.
pub(super) struct GatewayUdp {
    pub(super) handle: SocketHandle,
    pub(super) service: Arc<dyn GatewayService>,
}

pub(super) enum Command {
    Listen { local: Local, reply: oneshot::Sender<io::Result<TcpListener>> },
    Connect { remote: SocketAddr, local_port: u16, reply: oneshot::Sender<io::Result<TcpStream>> },
    BindUdp { local: Local, reply: oneshot::Sender<io::Result<UdpSocket>> },
    Shutdown,
}

pub(super) struct Core {
    /// The stop of the reactor, shared with the handle (`Drop for Core`).
    pub(super) halt: Arc<Halt>,
    /// The reason of a reset that the consumer asked for
    /// (`NetStack::reset_all`); the reactor takes it at its next pass.
    pub(super) reset_slot: Arc<Mutex<Option<String>>>,
    pub(super) iface: Interface,
    pub(super) device: LinkDevice,
    pub(super) buffers: Buffers,
    /// The panics of smoltcp that the reactor caught (`Core::caught`).
    pub(super) net: Net,
    pub(super) sockets: SocketSet<'static>,
    /// The memory of large buffers that closed connections left.
    pub(super) rings: Rings,
    /// The live and the highest socket counts, shared with the handle.
    ///
    /// The set lives in the task of the reactor, and it only grows unless the
    /// reactor removes the socket of each closed connection. The count shows
    /// that from outside: a test asserts on it, and does not infer a leak
    /// from a later failure.
    pub(super) socket_count: Arc<SocketCount>,
    pub(super) clock: Clock,
    pub(super) config: StackConfig,
    pub(super) listeners: Vec<Listener>,
    pub(super) conns: HashMap<u32, Conn>,
    /// The sockets whose app has the end, and whose RST waits for room.
    pub(super) parting: Vec<SocketHandle>,
    pub(super) udp: HashMap<u32, UdpConn>,
    pub(super) next_id: u32,
    /// The key of the ephemeral ports (`ephemeral_port`).
    pub(super) port_key: [u64; 2],
    pub(super) events: Events,
    pub(super) stats: Arc<NetStats>,
    pub(super) kick: Arc<Notify>,
    pub(super) gateway: Option<GatewayUdp>,
    /// The addresses that a listener made the stack own (`Core::own`).
    pub(super) owned: Vec<IpAddr>,
    /// The inbound queue of the device: the reactor reads the head of each
    /// packet before smoltcp takes it (`Core::admit_syn`).
    pub(super) inbound: PacketQueue,
    /// Scratch buffers reused on each `service_conns` pass.
    pub(super) conn_ids: Vec<u32>,
    pub(super) reap_ids: Vec<u32>,
}

/// The time between two looks at the time limits while the link has no room.
const FULL_TICK: Duration = Duration::from_millis(100);

pub(super) fn new_tcp_socket(
    config: &StackConfig,
    [receive, send]: [tcp::SocketBuffer<'static>; 2],
) -> tcp::Socket<'static> {
    let mut socket = tcp::Socket::new(receive, send);
    // smoltcp 0.12 and later take CUBIC when its feature is on: the stack
    // sets the controller of its settings, none by default
    // (PodUtils/podnet#134).
    socket.set_congestion_control(config.congestion_control);
    socket.set_timeout(config.tcp_timeout.map(smol_duration));
    socket.set_keep_alive(config.tcp_keepalive.map(smol_duration));
    socket.set_nagle_enabled(!config.nodelay);
    socket
}

pub(super) fn smol_duration(duration: Duration) -> SmolDuration {
    SmolDuration::from_micros(duration.as_micros().try_into().unwrap_or(u64::MAX))
}

pub(super) fn new_udp_socket(config: &StackConfig) -> udp::Socket<'static> {
    let buffer =
        || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; config.udp_packets], vec![0u8; config.udp_payload]);
    udp::Socket::new(buffer(), buffer())
}

pub(super) fn refuse(kind: io::ErrorKind, message: String) -> io::Error {
    io::Error::new(kind, message)
}

impl Core {
    pub(super) fn new(
        config: StackConfig,
        mut device: LinkDevice,
        events: Events,
        kick: Arc<Notify>,
        socket_count: Arc<SocketCount>,
    ) -> Self {
        let gateway_v4 = config.subnet.gateway_v4();
        let gateway_v6 = config.subnet.gateway_v6();
        let (prefix, v6_prefix) = (config.subnet.v4_prefix, config.subnet.v6_prefix);
        let mut addrs = vec![
            IpCidr::new(IpAddress::Ipv4(config.local_v4), prefix),
            IpCidr::new(IpAddress::Ipv6(config.local_v6), v6_prefix),
        ];
        // The stack answers for the gateway too, where the service of the
        // consumer lives, so that a client reaches `10.66.0.1:53`.
        if gateway_v4 != config.local_v4 {
            addrs.push(IpCidr::new(IpAddress::Ipv4(gateway_v4), prefix));
        }
        if gateway_v6 != config.local_v6 {
            addrs.push(IpCidr::new(IpAddress::Ipv6(gateway_v6), v6_prefix));
        }
        let iface = interface(&config, &mut device, config.random_seed, &addrs);
        let mut sockets: SocketSet<'static> = SocketSet::new(Vec::new());
        // The first socket of the set, for the life of the stack: smoltcp
        // gives a datagram to the first socket that takes it, so the service
        // keeps the gateway from a UDP socket on any address of its port.
        let gateway = config.gateway_service.clone().and_then(|service| {
            let handle = sockets.add(new_udp_socket(&config));
            let socket = sockets.get_mut::<udp::Socket>(handle);
            let listen = IpListenEndpoint { addr: Some(IpAddress::Ipv4(gateway_v4)), port: service.port() };
            socket.bind(listen).ok()?;
            Some(GatewayUdp { handle, service })
        });
        let inbound = device.inbound();
        let buffers = device.buffers();
        let port_key = own_key(config.random_seed);
        Self {
            halt: Arc::default(),
            reset_slot: Arc::default(),
            iface,
            device,
            buffers,
            net: Net::default(),
            sockets,
            rings: Rings::default(),
            socket_count: socket_count.clone(),
            clock: Clock::starting_at(0),
            config,
            listeners: Vec::new(),
            conns: HashMap::new(),
            parting: Vec::new(),
            udp: HashMap::new(),
            next_id: 1,
            port_key,
            events,
            stats: Arc::new(NetStats::default()),
            kick,
            gateway,
            owned: Vec::new(),
            inbound,
            conn_ids: Vec::new(),
            reap_ids: Vec::new(),
        }
    }

    /// `Interface::poll`, one inbound packet at a time. The reactor reads the
    /// head of each packet first: a SYN finds a free listen socket of its
    /// listener, so a burst to one port gets no RST (`Core::admit_syn`); a
    /// datagram goes from smoltcp to its socket's backlog at once
    /// (`Core::after_ingress`).
    ///
    /// A panic in smoltcp takes one packet or one socket with it, and the pass
    /// goes on (`Core::caught`).
    pub(super) fn poll_iface(&mut self) {
        let now = self.clock.now();
        let _ = self.caught(Work::Timer, |iface, _, _| iface.poll_maintenance(now));
        while self.net.broken.is_none() {
            let Some((head, work)) = self.inbound.peek(|packet| (Head::parse(packet), Work::packet(packet))) else {
                break;
            };
            if !self.admit_head(head) {
                continue;
            }
            let ingress = self.caught(work, |iface, device, sockets| iface.poll_ingress_single(now, device, sockets));
            match ingress {
                Some(PollIngressSingleResult::None) => break,
                Some(_) => self.after_ingress(head),
                None => {}
            }
        }
        while self.net.broken.is_none() {
            let egress = self.caught(Work::Send, |iface, device, sockets| {
                device.start_pass();
                iface.poll_egress(now, device, sockets)
            });
            if egress == Some(PollResult::None) {
                break;
            }
        }
    }

    pub(super) fn next_delay(&mut self) -> Option<Duration> {
        // Each socket that has something to send asks for a pass at once. With no
        // room, that is a loop: wait for room, and look at the time limits.
        if self.device.no_room() {
            return Some(FULL_TICK.min(self.config.max_poll_interval));
        }
        let now = self.clock.now();
        while self.net.broken.is_none() {
            let delay = self.caught(Work::Timer, |iface, _, sockets| {
                let delay = iface.poll_delay(now, sockets);
                #[cfg(test)]
                planted::timer();
                delay
            });
            if let Some(delay) = delay {
                return delay
                    .map(|delay| Duration::from_millis(delay.total_millis()).min(self.config.max_poll_interval));
            }
        }
        None
    }

    /// Add a TCP socket with the settings of the stack to the set.
    pub(super) fn add_tcp_socket(&mut self) -> SocketHandle {
        let buffers = self.rings.take(self.config.tcp_buffer);
        self.stats.buffers_reused.store(self.rings.reused(), Ordering::Relaxed);
        let handle = self.sockets.add(new_tcp_socket(&self.config, buffers));
        self.socket_count.add();
        handle
    }

    pub(super) fn udp_socket(&self) -> udp::Socket<'static> {
        new_udp_socket(&self.config)
    }

    pub(super) fn emit(&self, event: StackEvent) {
        self.events.send(event);
    }

    pub(super) fn in_subnet(&self, addr: &SocketAddr) -> bool {
        self.config.subnet.contains(addr.ip())
    }

    pub(super) fn handle(&mut self, command: Command) {
        match command {
            Command::Listen { local, reply } => {
                let _ = reply.send(self.listen(local));
            }
            Command::Connect { remote, local_port, reply } => {
                let _ = reply.send(self.connect(remote, local_port));
            }
            Command::BindUdp { local, reply } => {
                let _ = reply.send(self.bind_udp(local));
            }
            Command::Shutdown => {}
        }
    }

    /// The checks of a bind: one address in the subnet, and admitted. The
    /// admit sees `[::]:port` for each address.
    pub(super) fn bindable(&self, local: Local) -> io::Result<()> {
        let addr = local.addr();
        if local.ip.is_some() && !self.in_subnet(&addr) {
            return Err(refuse(io::ErrorKind::AddrNotAvailable, format!("{addr} is outside the subnet of the stack")));
        }
        if !self.config.admits(addr) {
            return Err(refuse(io::ErrorKind::PermissionDenied, format!("the policy refuses a bind of {addr}")));
        }
        Ok(())
    }

    /// Remove a socket from the set: a set frees no slot itself.
    pub(super) fn drop_socket(&mut self, handle: SocketHandle) {
        drop(self.sockets.remove(handle));
        self.socket_count.remove();
    }

    fn refused(&self, remote: SocketAddr, reason: &str) {
        self.stats.refused.fetch_add(1, Ordering::Relaxed);
        self.emit(StackEvent::Refused { remote, reason: reason.into() });
    }

    pub(super) fn connect(&mut self, remote: SocketAddr, local_port: u16) -> io::Result<TcpStream> {
        if !self.in_subnet(&remote) {
            self.refused(remote, "outside the subnet");
            return Err(refuse(
                io::ErrorKind::AddrNotAvailable,
                format!("{remote} is outside the subnet of the stack"),
            ));
        }
        if !self.config.admits(remote) {
            self.refused(remote, "refused by the policy");
            return Err(refuse(io::ErrorKind::PermissionDenied, format!("the policy refuses a connect to {remote}")));
        }
        if self.connections() >= self.config.max_connections {
            return Err(io::Error::new(io::ErrorKind::WouldBlock, "the stack is at its connection limit"));
        }
        let local_port =
            if local_port == 0 { ephemeral_port(self.port_key, self.next_id, Some(remote)) } else { local_port };
        // The local address has the family of the remote: smoltcp connects
        // no IPv4 socket to an IPv6 peer, and no IPv6 socket to an IPv4 peer.
        let local_ip =
            if remote.is_ipv4() { IpAddr::V4(self.config.local_v4) } else { IpAddr::V6(self.config.local_v6) };
        let local = SocketAddr::new(local_ip, local_port);
        let handle = self.add_tcp_socket();
        let socket = self.sockets.get_mut::<tcp::Socket>(handle);
        if let Err(err) = socket.connect(
            self.iface.context(),
            IpEndpoint::new(to_smoltcp(remote.ip()), remote.port()),
            IpListenEndpoint { addr: Some(to_smoltcp(local.ip())), port: local.port() },
        ) {
            self.drop_socket(handle);
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("{remote}: {err}")));
        }
        let id = self.next_id;
        self.next_id += 1;
        let stream = self.adopt(id, handle, local, remote);
        self.emit(StackEvent::Connected { id, local, remote });
        self.stats.connected.fetch_add(1, Ordering::Relaxed);
        Ok(stream)
    }

    /// Keep the state of the connection `id` on `handle`, and give its handle
    /// to the app.
    pub(super) fn adopt(&mut self, id: u32, handle: SocketHandle, local: SocketAddr, remote: SocketAddr) -> TcpStream {
        let state = self.sockets.get::<tcp::Socket>(handle).state();
        let (to_app_tx, to_app_rx) = mpsc::channel(64);
        let (from_app_tx, from_app_rx) = mpsc::channel(64);
        let write_waker = Arc::new(AtomicWaker::new());
        let held = Arc::new(Held::default());
        let cause = Cause::default();
        let ending = Arc::<Latch<Closed>>::default();
        self.conns.insert(
            id,
            Conn {
                handle,
                local,
                remote,
                to_app: to_app_tx,
                from_app: from_app_rx,
                write_waker: write_waker.clone(),
                held: held.clone(),
                closing: false,
                orphan: None,
                reset: None,
                peer_reset: false,
                state,
                recv_eof_sent: false,
                announced: false,
                pending: Vec::new(),
                cause: cause.clone(),
                ending: ending.clone(),
            },
        );
        TcpStream {
            id,
            local,
            remote,
            read_rx: to_app_rx,
            write_tx: from_app_tx,
            write_waker,
            held,
            kick: self.kick.clone(),
            read_buf: Vec::new(),
            read_pos: 0,
            next: None,
            buffers: self.buffers.clone(),
            eof: false,
            nodelay: self.config.nodelay,
            cause,
            ending,
        }
    }
}

/// The first port of the dynamic range; the range ends at 65535.
pub(super) const EPHEMERAL_FIRST: u16 = 49152;

/// The port of the socket `id`. A peer that sees the ports of its own
/// connections does not learn the port to another peer, or of a UDP socket.
pub(super) fn ephemeral_port([k0, k1]: [u64; 2], id: u32, remote: Option<SocketAddr>) -> u16 {
    let at = match remote {
        // RFC 6056, algorithm 3: the connections to one peer take each port of
        // the range before one comes again.
        Some(remote) => siphash24((k0, k1), remote.to_string().as_bytes()).wrapping_add(u64::from(id)),
        // `free_udp_port` looks for a free port from here.
        None => siphash24((k0, k1), &id.to_le_bytes()),
    };
    EPHEMERAL_FIRST + (at % (u64::from(u16::MAX - EPHEMERAL_FIRST) + 1)) as u16
}
