//! The budget of a host of 1 GB: a cap of the open connections in all and
//! one of each source address, and a memory ceiling that the daemon reads
//! itself (the resident memory of the process). A connection past a cap is
//! closed at its accept, before its TLS costs memory. The cap of an address
//! counts an IPv4 address, or the /64 of an IPv6 one, so that one source
//! cannot take the whole cap; a peer on the loopback (a proxy in front of
//! the daemon) counts in all alone (`pod_relay_core::ssh::slots`). While the
//! process is over the ceiling, a new session (an upgrade of DERP or of
//! iroh) is refused with a close code, and `/health` says `ok: false`, so
//! that the Workers take the other hosts; the sessions that are up stay up.
//! Each ticket of the caps lives as long as its stream ([`Held`]), also
//! where a road keeps the stream after the request.

use std::io;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::task::{Context, Poll};
use std::time::Instant;

use pod_core::Event;
use pod_relay_core::ssh::slots::{Caps, Slot, Slots};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// The default cap of connections. A connection of TLS holds some tens of
/// KiB; 2048 of them stay under the default ceiling.
pub const CONNECTIONS: usize = 2048;
/// The default cap of each address: one client session holds one
/// connection, so this leaves room for an office behind one address.
pub const PER_ADDRESS: usize = pod_relay_core::ssh::slots::PER_ADDRESS;
/// The default memory ceiling: 640 MiB of the 1 GB of a middleware, with
/// room for the kernel and the page cache.
pub const MEMORY: u64 = 640 << 20;
/// The close code of a session that the ceiling refuses (RFC 6455, 7.4.1:
/// "Try Again Later"), and its reason.
pub const OVER_CODE: u16 = 1013;
pub const OVER_REASON: &str = "the relay is over its memory ceiling";

/// What the budget allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The open connections of all listeners.
    pub connections: usize,
    /// The open connections of one address, or of one /64 of IPv6; 0 is no
    /// cap.
    pub per_address: usize,
    /// The resident memory of the process, in bytes; `None`: no ceiling.
    pub memory: Option<u64>,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { connections: CONNECTIONS, per_address: PER_ADDRESS, memory: Some(MEMORY) }
    }
}

/// The reader of the resident memory of the process, in bytes.
pub type Meter = Arc<dyn Fn() -> Option<u64> + Send + Sync>;

/// The resident memory of this process (`VmRSS` of `/proc/self/status`);
/// `None` where the system has no such file.
pub fn resident() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    resident_of(&text)
}

/// `VmRSS` of the text of `/proc/self/status`, in bytes.
pub fn resident_of(status: &str) -> Option<u64> {
    let line = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
    let kib: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    kib.checked_mul(1024)
}

/// Why a connection was closed at its accept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The cap of all connections is full.
    Full,
    /// Its address holds its cap; the line to say, once a minute at most
    /// for each address.
    Address(Option<String>),
}

/// The counts of the budget, shared by each listener.
pub struct Budget {
    limits: Limits,
    meter: Meter,
    open: Arc<AtomicUsize>,
    /// The connections of each address, on the clock of `started`.
    slots: Slots,
    started: Instant,
    refused: AtomicU64,
    /// The refusals since the last line, and whether the cap refuses now.
    run: AtomicU64,
    refusing: AtomicBool,
    over: AtomicU64,
}

impl Budget {
    /// A budget of `limits` that reads the memory with [`resident`].
    pub fn new(limits: Limits) -> Arc<Budget> {
        Budget::with_meter(limits, Arc::new(resident))
    }

    /// A budget of `limits` that reads the memory with `meter`.
    pub fn with_meter(limits: Limits, meter: Meter) -> Arc<Budget> {
        Arc::new(Budget {
            limits,
            meter,
            open: Arc::new(AtomicUsize::new(0)),
            slots: Slots::new(Caps { per_address: limits.per_address, total: 0 }),
            started: Instant::now(),
            refused: AtomicU64::new(0),
            run: AtomicU64::new(0),
            refusing: AtomicBool::new(false),
            over: AtomicU64::new(0),
        })
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// The open connections.
    pub fn open(&self) -> usize {
        self.open.load(Ordering::SeqCst)
    }

    /// The connections that the cap closed since the start.
    pub fn refused(&self) -> u64 {
        self.refused.load(Ordering::SeqCst)
    }

    /// The sessions that the ceiling refused since the start.
    pub fn over_refused(&self) -> u64 {
        self.over.load(Ordering::SeqCst)
    }

    /// A ticket for one more connection from `peer`, or why not: the cap of
    /// its address (checked first), or the cap of all.
    pub fn admit(&self, peer: Option<IpAddr>) -> Result<Ticket, Refused> {
        let slot = match peer {
            Some(peer) => match self.slots.admit(peer.to_canonical(), self.now_ms()) {
                Ok(slot) => Some(slot),
                Err(line) => {
                    self.refused.fetch_add(1, Ordering::SeqCst);
                    return Err(Refused::Address(line));
                }
            },
            None => None,
        };
        let taken = self
            .open
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n < self.limits.connections).then_some(n + 1));
        match taken {
            Ok(_) => Ok(Ticket { open: self.open.clone(), _slot: slot }),
            Err(_) => {
                self.refused.fetch_add(1, Ordering::SeqCst);
                self.run.fetch_add(1, Ordering::SeqCst);
                Err(Refused::Full)
            }
        }
    }

    /// The open connections of `peer`'s address (or /64).
    pub fn open_of(&self, peer: IpAddr) -> usize {
        self.slots.open(peer.to_canonical()).1
    }

    /// The line of a failed `accept` whose error reads `why`, once a minute
    /// at most; the caller pauses [`ACCEPT_PAUSE`] after each failure.
    pub fn accept_failed(&self, why: &str) -> Option<Event> {
        let line = self.slots.accept_failed(why, self.now_ms())?;
        Some(Event::warn(crate::event::ACCEPT, line))
    }

    /// Milliseconds on the budget's own clock, which never goes back.
    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// The line of a change of the cap's state after an admission
    /// (`admitted`): the first refusal of a run, and the end of the run
    /// with its count. A flood gives two lines, not one for each
    /// connection.
    pub fn say_refusals(&self, admitted: bool) -> Option<Event> {
        let cap = self.limits.connections;
        if !admitted && !self.refusing.swap(true, Ordering::SeqCst) {
            let line = format!("the cap of {cap} connections is full: each new connection is closed at its accept");
            return Some(Event::warn(crate::event::CAP, line));
        }
        if admitted && self.refusing.swap(false, Ordering::SeqCst) {
            let n = self.run.swap(0, Ordering::SeqCst);
            let line = format!("the cap of {cap} connections has room again; it closed {n} connections");
            return Some(Event::info(crate::event::CAP, line));
        }
        None
    }

    /// The resident memory now, in bytes.
    pub fn resident(&self) -> Option<u64> {
        (self.meter)()
    }

    /// True when the process is at or over its ceiling.
    pub fn over_ceiling(&self) -> bool {
        match (self.limits.memory, self.resident()) {
            (Some(ceiling), Some(now)) => now >= ceiling,
            _ => false,
        }
    }

    /// Count a session that the ceiling refused.
    pub fn count_over(&self) {
        self.over.fetch_add(1, Ordering::SeqCst);
    }
}

/// The pause after a failed `accept`: a full table of files makes each
/// accept fail at once, and a loop with no pause takes a whole core.
pub use pod_relay_core::ssh::slots::ACCEPT_PAUSE;

/// One open connection of the caps, until it drops.
pub struct Ticket {
    open: Arc<AtomicUsize>,
    _slot: Option<Slot>,
}

impl std::fmt::Debug for Ticket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ticket")
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.open.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A stream that holds its ticket of the cap: the connection counts until
/// the last owner of the stream drops it.
#[derive(Debug)]
pub struct Held<S> {
    inner: S,
    _ticket: Ticket,
}

impl<S> Held<S> {
    pub fn new(inner: S, ticket: Ticket) -> Held<S> {
        Held { inner, _ticket: ticket }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Held<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Held<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.inner.is_write_vectored()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> Option<IpAddr> {
        Some(text.parse().unwrap())
    }

    fn caps(connections: usize, per_address: usize) -> Arc<Budget> {
        Budget::with_meter(Limits { connections, per_address, memory: None }, Arc::new(|| None))
    }

    #[test]
    fn the_cap_admits_its_count_and_frees_a_slot_when_a_ticket_drops() {
        let budget = caps(2, 0);
        let (a, b) = (budget.admit(None).unwrap(), budget.admit(ip("192.0.2.1")).unwrap());
        assert_eq!(budget.admit(None).unwrap_err(), Refused::Full, "the third connection is past the cap");
        assert_eq!((budget.open(), budget.refused()), (2, 1));
        drop(a);
        assert_eq!(budget.open(), 1);
        assert!(budget.admit(None).is_ok(), "a dropped ticket frees its slot");
        drop(b);
    }

    /// PodUtils/podssh@T-748: an address over its cap is refused until one
    /// of its connections ends, and said once a minute; another address has
    /// its own count.
    #[test]
    fn an_address_over_its_cap_is_refused_until_one_of_its_connections_ends() {
        let budget = caps(100, 2);
        let (a, b) = (budget.admit(ip("192.0.2.1")).unwrap(), budget.admit(ip("192.0.2.1")).unwrap());
        let Err(Refused::Address(Some(line))) = budget.admit(ip("192.0.2.1")) else { panic!("not refused") };
        assert_eq!(line, "refused a connection from 192.0.2.1: its address holds 2, the cap of each address");
        assert_eq!(budget.admit(ip("192.0.2.1")).unwrap_err(), Refused::Address(None), "said once a minute");
        assert_eq!((budget.open(), budget.refused(), budget.open_of("192.0.2.1".parse().unwrap())), (2, 2, 2));
        let other = budget.admit(ip("192.0.2.2")).expect("another address has its own count");
        drop(a);
        assert!(budget.admit(ip("192.0.2.1")).is_ok(), "a place freed is taken again");
        drop((b, other));
        assert_eq!(budget.say_refusals(true), None, "the cap of an address is no run of the cap of all");
    }

    /// PodUtils/podssh@T-748: the addresses of one /64 share a count, an
    /// IPv4 address mapped in IPv6 is the address itself, and the loopback
    /// (a proxy in front of the daemon) counts in all alone.
    #[test]
    fn one_slash_64_shares_a_count_and_the_loopback_counts_in_all_alone() {
        let budget = caps(3, 1);
        let _one = budget.admit(ip("2001:db8:1:2::10")).unwrap();
        assert!(budget.admit(ip("2001:db8:1:2::20")).is_err(), "the /64 holds one");
        let _v4 = budget.admit(ip("::ffff:198.51.100.7")).unwrap();
        assert!(budget.admit(ip("198.51.100.7")).is_err(), "the mapped address is the same address");
        let _proxy = budget.admit(ip("127.0.0.1")).expect("the loopback has no cap of an address");
        assert_eq!(budget.admit(ip("::1")).unwrap_err(), Refused::Full, "the cap of all holds the loopback");
        assert_eq!(budget.open(), 3);
    }

    #[test]
    fn no_cap_of_an_address_refuses_nothing_and_a_failed_accept_is_said_once_a_minute() {
        let budget = caps(1000, 0);
        let held: Vec<Ticket> = (0..1000).map(|_| budget.admit(ip("192.0.2.1")).unwrap()).collect();
        assert_eq!(budget.open_of("192.0.2.1".parse().unwrap()), 1000);
        drop(held);
        assert_eq!((budget.open(), budget.open_of("192.0.2.1".parse().unwrap())), (0, 0), "each slot given back");
        let why = "Too many open files (os error 24)";
        let said = budget.accept_failed(why).unwrap().to_string();
        assert!(said.contains("the listener could not accept (Too many open files") && said.contains("pauses 100 ms"));
        assert!(budget.accept_failed(why).is_none(), "once a minute");
        assert_eq!(Limits::default().per_address, 256, "podssh's default");
    }

    #[test]
    fn a_run_of_refusals_gives_two_lines() {
        let budget = caps(1, 0);
        let held = budget.admit(None).unwrap();
        assert!(budget.admit(None).is_err());
        assert!(budget.say_refusals(false).is_some_and(|e| e.to_string().contains("is full")));
        assert!(budget.admit(None).is_err());
        assert!(budget.say_refusals(false).is_none(), "one line for the run");
        drop(held);
        let _again = budget.admit(None).unwrap();
        let end = budget.say_refusals(true).unwrap().to_string();
        assert!(end.contains("it closed 2 connections"), "{end}");
        assert!(budget.say_refusals(true).is_none());
    }

    #[test]
    fn the_ceiling_holds_at_and_over_its_bytes() {
        let at = |now: u64| {
            Budget::with_meter(
                Limits { connections: 1, per_address: 0, memory: Some(100) },
                Arc::new(move || Some(now)),
            )
        };
        assert!(!at(99).over_ceiling());
        assert!(at(100).over_ceiling());
        let none =
            Budget::with_meter(Limits { connections: 1, per_address: 0, memory: None }, Arc::new(|| Some(u64::MAX)));
        assert!(!none.over_ceiling(), "no ceiling");
        let blind = Budget::with_meter(Limits { connections: 1, per_address: 0, memory: Some(1) }, Arc::new(|| None));
        assert!(!blind.over_ceiling(), "a system with no reading refuses nothing");
    }

    #[test]
    fn the_resident_memory_is_vmrss_in_bytes() {
        let status = "Name:\tpodrelay\nVmPeak:\t  9000 kB\nVmRSS:\t    1234 kB\nThreads:\t4\n";
        assert_eq!(resident_of(status), Some(1234 * 1024));
        assert_eq!(resident_of("VmRSS:\t12 MB\n"), None);
        assert_eq!(resident_of("Name:\tx\n"), None);
        if cfg!(target_os = "linux") {
            assert!(resident().is_some_and(|b| b > 0), "this process has a resident set");
        }
    }
}
