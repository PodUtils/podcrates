//! The budget of a host of 1 GB: a cap of the open connections, and a
//! memory ceiling that the daemon reads itself (the resident memory of the
//! process). A connection past the cap is closed at its accept, before its
//! TLS costs memory. While the process is over the ceiling, a new session
//! (an upgrade of DERP or of iroh) is refused with a close code, and
//! `/health` says `ok: false`, so that the Workers take the other hosts;
//! the sessions that are up stay up. Each ticket of the cap lives as long
//! as its stream ([`Held`]), also where a road keeps the stream after the
//! request.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::task::{Context, Poll};

use pod_core::Event;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// The default cap of connections. A connection of TLS holds some tens of
/// KiB; 2048 of them stay under the default ceiling.
pub const CONNECTIONS: usize = 2048;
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
    /// The resident memory of the process, in bytes; `None`: no ceiling.
    pub memory: Option<u64>,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { connections: CONNECTIONS, memory: Some(MEMORY) }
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

/// The counts of the budget, shared by each listener.
pub struct Budget {
    limits: Limits,
    meter: Meter,
    open: Arc<AtomicUsize>,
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

    /// A ticket for one more connection, or `None` when the cap is full.
    pub fn admit(&self) -> Option<Ticket> {
        let taken = self
            .open
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n < self.limits.connections).then_some(n + 1));
        match taken {
            Ok(_) => Some(Ticket { open: self.open.clone() }),
            Err(_) => {
                self.refused.fetch_add(1, Ordering::SeqCst);
                self.run.fetch_add(1, Ordering::SeqCst);
                None
            }
        }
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

/// One open connection of the cap, until it drops.
#[derive(Debug)]
pub struct Ticket {
    open: Arc<AtomicUsize>,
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

    #[test]
    fn the_cap_admits_its_count_and_frees_a_slot_when_a_ticket_drops() {
        let budget = Budget::with_meter(Limits { connections: 2, memory: None }, Arc::new(|| None));
        let (a, b) = (budget.admit().unwrap(), budget.admit().unwrap());
        assert!(budget.admit().is_none(), "the third connection is past the cap");
        assert_eq!((budget.open(), budget.refused()), (2, 1));
        drop(a);
        assert_eq!(budget.open(), 1);
        assert!(budget.admit().is_some(), "a dropped ticket frees its slot");
        drop(b);
    }

    #[test]
    fn a_run_of_refusals_gives_two_lines() {
        let budget = Budget::with_meter(Limits { connections: 1, memory: None }, Arc::new(|| None));
        let held = budget.admit().unwrap();
        assert!(budget.admit().is_none());
        assert!(budget.say_refusals(false).is_some_and(|e| e.to_string().contains("is full")));
        assert!(budget.admit().is_none());
        assert!(budget.say_refusals(false).is_none(), "one line for the run");
        drop(held);
        let _again = budget.admit().unwrap();
        let end = budget.say_refusals(true).unwrap().to_string();
        assert!(end.contains("it closed 2 connections"), "{end}");
        assert!(budget.say_refusals(true).is_none());
    }

    #[test]
    fn the_ceiling_holds_at_and_over_its_bytes() {
        let at =
            |now: u64| Budget::with_meter(Limits { connections: 1, memory: Some(100) }, Arc::new(move || Some(now)));
        assert!(!at(99).over_ceiling());
        assert!(at(100).over_ceiling());
        let none = Budget::with_meter(Limits { connections: 1, memory: None }, Arc::new(|| Some(u64::MAX)));
        assert!(!none.over_ceiling(), "no ceiling");
        let blind = Budget::with_meter(Limits { connections: 1, memory: Some(1) }, Arc::new(|| None));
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
