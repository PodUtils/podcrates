use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};

use pod_core::entropy::Entropy;
#[cfg(not(test))]
use pod_core::entropy::OsEntropy;

use super::*;

// The net under the reactor (T-4566): a panic in smoltcp ends one socket, and
// the stack goes on. Each call of smoltcp that works on a packet or on the
// sockets goes through `Core::caught`.
//
// What a panic can leave half changed, and what goes away for it:
//
// * the packet: it went with its token.
// * one socket (`Interface::socket_at_work`): a TCP socket leaves the set, and
//   its app and its peer get a reset; a UDP socket loses its datagrams and
//   binds again.
// * the interface, with its fragments and its assembler of packets: a new one
//   takes its place.
//
// The other sockets, the queues and the state of the reactor did not take
// part. A panic of the reactor's own code, or of a hook of the consumer, is
// not in the net: it ends the stack (`Drop for Core`).

thread_local! {
    /// The calls of `held` that this thread is in. A number with no drop: a
    /// panic hook can read it at each time, also while the thread ends.
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// True while this thread runs in the net of a stack: a panic now ends one
/// socket of that stack, and the program goes on.
///
/// A panic hook runs before the unwinding, so a hook that ends the process
/// ends it also at a panic that the net catches. Such a hook asks first:
///
/// ```
/// std::panic::set_hook(Box::new(|panic| {
///     eprintln!("{panic}");
///     if !pod_netstack::panic_is_caught() { std::process::abort() }
/// }));
/// ```
///
/// It allocates nothing, takes no lock and never panics. The net needs
/// unwinding: with `panic = "abort"` there is no net, and each panic ends the
/// process.
pub fn panic_is_caught() -> bool {
    DEPTH.try_with(|depth| depth.get() > 0).unwrap_or(false)
}

/// Run `call`, and catch its panic.
fn held<R>(call: impl FnOnce() -> R) -> Option<R> {
    struct Inside;
    impl Drop for Inside {
        fn drop(&mut self) {
            DEPTH.set(DEPTH.get() - 1);
        }
    }
    DEPTH.set(DEPTH.get() + 1);
    let _inside = Inside;
    // Unwind safe: the callers throw away each part that the call can leave
    // half changed.
    catch_unwind(AssertUnwindSafe(call)).ok()
}

/// The most panics in a minute. A peer can cause each of them by a packet, so
/// the bound is far over an accident, and far below the load of a loop.
pub(super) const MOST: u32 = 1000;
/// The most panics in a minute after which nothing went away that could cause
/// the next one: no packet, and no TCP socket.
pub(super) const MOST_LOOSE: u32 = 16;
/// The panics in a minute that the log tells. `NetStats::panics` counts each.
const TOLD: u32 = 16;
const MINUTE: SmolDuration = SmolDuration::from_secs(60);

/// What smoltcp worked on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Work {
    /// An inbound packet: the protocol of its IP header, and its bytes.
    Packet { protocol: Option<u8>, len: usize },
    /// The outbound packets of the sockets.
    Send,
    /// The time of the next poll, and the age of the fragments.
    Timer,
}

impl Work {
    pub(super) fn packet(packet: &[u8]) -> Work {
        let at = if packet.first().is_some_and(|byte| byte >> 4 == 6) { 6 } else { 9 };
        Work::Packet { protocol: packet.get(at).copied(), len: packet.len() }
    }
}

/// The panics of the last minute.
#[derive(Default)]
pub(super) struct Net {
    /// The start of the minute.
    since: Option<SmolInstant>,
    panics: u32,
    loose: u32,
    /// Set when the net does not hold: the reactor stops with this cause.
    pub(super) broken: Option<&'static str>,
}

impl Net {
    /// Count a panic at `now`. `loose`: nothing went away that could cause the
    /// next one. True when the log tells it.
    pub(super) fn count(&mut self, now: SmolInstant, loose: bool) -> bool {
        if self.since.is_none_or(|since| now >= since + MINUTE) {
            *self = Net { since: Some(now), broken: self.broken, ..Net::default() };
        }
        self.panics += 1;
        self.loose += u32::from(loose);
        if self.loose > MOST_LOOSE {
            self.broken = Some("the reactor of the stack stopped: smoltcp panics again and again");
        } else if self.panics > MOST {
            self.broken = Some("the reactor of the stack stopped: too many panics of smoltcp in a minute");
        }
        self.panics <= TOLD
    }
}

/// A key of the first sequence numbers of one interface (RFC 6528) or of the
/// ports of one stack (RFC 6056), from the random source of the system. A
/// system that gives none leaves the seed, and the log says so.
pub(super) fn drawn_key(entropy: &mut impl Entropy, seed: u64) -> [u64; 2] {
    let mut bytes = [0; 16];
    if let Err(e) = entropy.fill(&mut bytes) {
        tracing::warn!(error = %e, "a peer can compute the ports and the first sequence numbers of this stack");
        return [seed, !seed];
    }
    let (words, _) = bytes.as_chunks::<8>();
    [u64::from_le_bytes(words[0]), u64::from_le_bytes(words[1])]
}

#[cfg(not(test))]
pub(super) fn own_key(seed: u64) -> [u64; 2] {
    drawn_key(&mut OsEntropy, seed)
}

/// The unit tests repeat a run by its seed; `tests/sequence.rs` looks at the
/// drawn key.
#[cfg(test)]
pub(super) fn own_key(seed: u64) -> [u64; 2] {
    [seed, !seed]
}

/// The interface of a stack that owns `addrs`.
pub(super) fn interface(config: &StackConfig, device: &mut LinkDevice, seed: u64, addrs: &[IpCidr]) -> Interface {
    let mut iface_config = IfaceConfig::new(HardwareAddress::Ip);
    iface_config.random_seed = seed;
    iface_config.sequence_key = own_key(seed);
    let mut iface = Interface::new(iface_config, device, SmolInstant::ZERO);
    iface.set_any_ip(config.any_ip);
    iface.update_ip_addrs(|own| {
        for addr in addrs {
            let _ = own.push(*addr);
        }
    });
    iface
}

impl Core {
    /// Run one call of smoltcp. None: it panicked, and what it left half
    /// changed is gone.
    pub(super) fn caught<R>(
        &mut self,
        work: Work,
        call: impl FnOnce(&mut Interface, &mut LinkDevice, &mut SocketSet<'static>) -> R,
    ) -> Option<R> {
        let (iface, device, sockets) = (&mut self.iface, &mut self.device, &mut self.sockets);
        let result = held(|| call(iface, device, sockets));
        if result.is_none() {
            self.clean_up(work);
        }
        result
    }

    #[cold]
    fn clean_up(&mut self, work: Work) {
        let handle = self.iface.socket_at_work();
        self.new_interface();
        let socket = handle.map_or("none", |handle| self.throw_away(handle));
        let loose = socket != "TCP" && !matches!(work, Work::Packet { .. });
        NetStats::count(&self.stats.panics);
        if self.net.count(self.clock.now(), loose) {
            // The sizes and never the bytes.
            tracing::error!(?work, socket, "a panic in smoltcp: the stack goes on without this packet or socket");
        }
        if let Some(why) = self.net.broken {
            tracing::error!("{why}");
        }
    }

    /// A new interface in the place of the one that a panic left: with its
    /// addresses, with none of its fragments.
    fn new_interface(&mut self) {
        let addrs = self.iface.ip_addrs().to_vec();
        // Another seed: the first sequence numbers do not come again.
        let turn = self.stats.panics.load(Ordering::Relaxed) + 1;
        let seed = self.config.random_seed ^ turn.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.iface = interface(&self.config, &mut self.device, seed, &addrs);
    }

    /// Throw away the socket that a panic left, and tell its app. The kind of
    /// the socket, for the log.
    fn throw_away(&mut self, handle: SocketHandle) -> &'static str {
        if let Some(gateway) = self.gateway.as_ref().filter(|gateway| gateway.handle == handle) {
            let endpoint = IpListenEndpoint {
                addr: Some(IpAddress::Ipv4(self.config.subnet.gateway_v4())),
                port: gateway.service.port(),
            };
            self.bind_again(handle, endpoint);
            return "the gateway service";
        }
        if let Some(endpoint) = self.udp.values().find(|conn| conn.handle == handle).map(|conn| conn.local.endpoint()) {
            self.bind_again(handle, endpoint);
            return "UDP";
        }
        for listener in &mut self.listeners {
            listener.handles.retain(|own| *own != handle);
        }
        self.parting.retain(|own| *own != handle);
        let id = self.conns.iter().find(|(_, conn)| conn.handle == handle).map(|(id, _)| *id);
        if let Some(conn) = id.and_then(|id| self.conns.remove(&id)) {
            // The channels of the app close after this: it reads the bytes
            // that it has, then the cause.
            let _ = conn.cause.set("a fault in the stack ended the connection".into());
        }
        // Its memory goes back to the kernel, and never to another socket.
        self.rings.discard(true);
        self.reset_alone(handle);
        self.drop_socket(handle);
        self.rings.discard(false);
        if let Some(id) = id {
            self.emit(StackEvent::Closed { id });
            self.stats.closed.fetch_add(1, Ordering::Relaxed);
            if !self.owned.is_empty() {
                self.release_addresses();
            }
        }
        "TCP"
    }

    /// A UDP socket with no datagram, on its old port.
    fn bind_again(&mut self, handle: SocketHandle, endpoint: IpListenEndpoint) {
        let socket = self.sockets.get_mut::<udp::Socket>(handle);
        socket.close();
        // A closed socket takes each endpoint with a port.
        let _ = socket.bind(endpoint);
    }

    /// Send the RST of a half changed TCP socket, with no other socket near
    /// it. A second panic loses the RST: the peer then gets one for its next
    /// segment, as each segment for no socket does.
    fn reset_alone(&mut self, handle: SocketHandle) {
        let now = self.clock.now();
        let mut alone = SocketSet::new(Vec::new());
        let empty = || tcp::SocketBuffer::new(Vec::new());
        let own = alone.add(new_tcp_socket(&self.config, [empty(), empty()]));
        std::mem::swap(alone.get_mut::<tcp::Socket>(own), self.sockets.get_mut::<tcp::Socket>(handle));
        alone.get_mut::<tcp::Socket>(own).abort();
        let (iface, device) = (&mut self.iface, &mut self.device);
        if held(|| iface.poll_egress(now, device, &mut alone)).is_none() {
            self.new_interface();
        }
    }
}

/// The planted panics of the tests: a packet that ends with a mark.
#[cfg(test)]
pub(crate) mod planted {
    use std::cell::Cell;

    /// The marks of a packet that comes in, of one that goes out, and of one
    /// after which the next look at the timers panics.
    pub(crate) const PACKET: &[u8] = b"a planted panic at a packet";
    pub(crate) const SEND: &[u8] = b"a planted panic at a send";
    pub(crate) const TIMER: &[u8] = b"a planted panic at a timer";

    thread_local! {
        /// The looks at the timers that panic.
        pub(crate) static TIMERS: Cell<u32> = const { Cell::new(0) };
    }

    pub(crate) fn inbound(packet: &[u8]) {
        if packet.ends_with(TIMER) {
            TIMERS.set(1);
        }
        assert!(!packet.ends_with(PACKET), "planted");
    }

    pub(crate) fn outbound(packet: &[u8]) {
        assert!(!packet.ends_with(SEND), "planted");
    }

    pub(crate) fn timer() {
        if let Some(left) = TIMERS.get().checked_sub(1) {
            TIMERS.set(left);
            panic!("planted");
        }
    }
}
