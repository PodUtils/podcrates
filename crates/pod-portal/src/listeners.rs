//! The sockets of this host that listen on one port, from `/proc/net/tcp`
//! and `/proc/net/tcp6`, in the memory of one line.
//!
//! A host can have hundreds of thousands of sockets, and each one is a line,
//! TIME_WAIT too. Linux lists the listening sockets of a table first
//! (`tcp_get_idx` of `net/ipv4/tcp_ipv4.c` reads the listening hash, then the
//! established one; `tcp6` has the same functions), so the read can end at the
//! first other line. Another kernel can mix them: gVisor lists the sockets of
//! all states in one row. A read that ends early there could miss a listener
//! of another process. So the order is proven one time for each process
//! ([`Order::of_host`]). Without the proof, each table is read to its end.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Error, ErrorKind, Read};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use pod_hostprobe::net::listen::{Family, Line, MAX_ROWS, TCP_V4, TCP_V6, scan};

use crate::code::Code;

const LISTEN: u8 = 0x0A;

/// The sockets of each kind that the proof of the order makes. A table with
/// no order at all passes one time in 12870.
const PAIRS: usize = 8;

/// The order of the lines of a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    /// Each listening socket comes before the sockets of the connections.
    ListenersFirst,
    /// Not known, or mixed.
    Any,
}

/// Whether the line of a socket in `state` can stand between the listening
/// ones on Linux: LISTEN; SYN_RECV, which a kernel before 4.4 lists under its
/// listener; CLOSE and NEW_SYN_RECV, the ends of a change.
fn among_listeners(state: u8) -> bool {
    matches!(state, LISTEN | 0x03 | 0x07 | 0x0C)
}

/// A read of a table that gives less than this ends it. The kernel fills a page
/// with whole lines, and a line has less than 512 bytes: a read that is shorter
/// than a page without one line stopped at the last line
/// (`seq_read_iter` of `fs/seq_file.c`).
const SHORT: usize = 4096 - 512;

/// A table, with no read after its end. After the last line the kernel looks
/// through all its connections for one more, so an empty read costs as much as
/// the one before it.
struct Table {
    file: File,
    ended: bool,
}

impl Read for Table {
    fn read(&mut self, room: &mut [u8]) -> std::io::Result<usize> {
        if self.ended {
            return Ok(0);
        }
        let bytes = self.file.read(room)?;
        self.ended = bytes < SHORT.min(room.len());
        Ok(bytes)
    }
}

/// The table at `path`.
fn table(path: &Path) -> std::io::Result<BufReader<Table>> {
    let (file, _) = pod_core::files::open_public(path)?;
    Ok(BufReader::new(Table { file, ended: false }))
}

impl Order {
    /// The order of this host. A proof that fails is tried again at the next
    /// call, and gives [`Order::Any`] now.
    pub(crate) fn of_host() -> Order {
        static KNOWN: OnceLock<Order> = OnceLock::new();
        match KNOWN.get() {
            Some(order) => *order,
            None => prove().map_or(Order::Any, |order| *KNOWN.get_or_init(|| order)),
        }
    }
}

/// Make listening sockets and connections in turn, and read where the table of
/// this host has them.
fn prove() -> std::io::Result<Order> {
    let (mut listeners, mut clients) = (Vec::new(), Vec::new());
    for _ in 0..PAIRS {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        clients.push(TcpStream::connect_timeout(&listener.local_addr()?, Duration::from_secs(1))?);
        listeners.push(listener);
    }
    let ports = |at: Vec<std::io::Result<SocketAddr>>| -> std::io::Result<HashSet<u16>> {
        at.into_iter().map(|at| at.map(|at| at.port())).collect()
    };
    let listening = ports(listeners.iter().map(TcpListener::local_addr).collect())?;
    let connected = ports(clients.iter().map(TcpStream::local_addr).collect())?;
    order_of(table(Path::new(TCP_V4))?, &listening, &connected)
}

/// The order of the table `text`, which must have a listening socket on each
/// port of `listening` and a connection on each one of `connected`.
fn order_of(text: impl std::io::BufRead, listening: &HashSet<u16>, connected: &HashSet<u16>) -> std::io::Result<Order> {
    let (mut found, mut after, mut mixed) = (HashSet::new(), false, false);
    let bad = scan(text, Family::V4, |line| {
        after |= !among_listeners(line.state);
        mixed |= after && line.state == LISTEN;
        let wanted = if line.state == LISTEN { listening } else { connected };
        if wanted.contains(&line.port) {
            found.insert((line.state == LISTEN, line.port));
        }
        !mixed
    })?;
    if mixed {
        return Ok(Order::Any);
    }
    if bad > 0 || found.len() < listening.len() + connected.len() {
        return Err(Error::new(ErrorKind::InvalidData, "the table does not have each socket of the proof"));
    }
    Ok(Order::ListenersFirst)
}

/// The address and the inode of a socket that listens.
type Row = (IpAddr, u64);

/// How long the listeners of IPv6 of one port are remembered.
const REMEMBERED: Duration = Duration::from_secs(10);

/// The listeners of IPv6 that a read of `/proc/net/tcp6` found, for each port.
///
/// That table is dear: with few connections of IPv6 the kernel looks through
/// all its connections to find its end. `/proc/net/tcp` is read for each check.
/// So what this memory can hide for [`REMEMBERED`] is a new listener of IPv6
/// alone, beside a listener of IPv4 on the loopback that the check just saw. The
/// target is dialed at that IPv4 address, and the kernel gives such a connection
/// to no socket of IPv6: `[::1]` and a `[::]` with `IPV6_V6ONLY` do not match,
/// and a socket for both families cannot listen beside the IPv4 one. With
/// `SO_REUSEPORT` on both, which needs one user, it can, and the kernel still
/// takes the IPv4 one. Thus the memory can tell of a second listener some
/// seconds late, and no login goes to it.
#[derive(Default)]
pub(crate) struct Six(Mutex<BTreeMap<u16, (Instant, Vec<Row>)>>);

impl Six {
    /// What was found for `port`, when it is not too old.
    fn recall(&self, port: u16) -> Option<Vec<Row>> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.get(&port).filter(|(at, _)| at.elapsed() < REMEMBERED).map(|(_, rows)| rows.clone())
    }

    fn keep(&self, port: u16, rows: &[Row]) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|_, (at, _)| at.elapsed() < REMEMBERED);
        kept.insert(port, (Instant::now(), rows.to_vec()));
    }

    /// Read the table for `port` at the next check. True when there was a
    /// memory.
    pub(crate) fn forget(&self, port: u16) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(&port).is_some()
    }
}

/// The address and the inode of each socket that listens on `port`, IPv4
/// first, from the tables under `root`; those of IPv6 can be of `six`, when one
/// of IPv4 listens. A line that does not parse could be a listener: the check
/// then has no answer.
pub(crate) fn on_port(root: &Path, port: u16, order: Order, six: &Six) -> Result<Vec<Row>, Code> {
    let mut out = rows(root, Family::V4, port, order)?;
    let more = match six.recall(port).filter(|_| !out.is_empty()) {
        Some(rows) => rows,
        None => {
            let rows = rows(root, Family::V6, port, order)?;
            six.keep(port, &rows);
            rows
        }
    };
    out.extend(more);
    Ok(out)
}

/// The listeners on `port` of one table. A host with IPv6 off has no second
/// table.
fn rows(root: &Path, family: Family, port: u16, order: Order) -> Result<Vec<Row>, Code> {
    let file = if family == Family::V4 { TCP_V4 } else { TCP_V6 };
    let table = match table(&root.join(file.trim_start_matches('/'))) {
        Ok(table) => table,
        Err(e) if family == Family::V6 && e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(Code::OwnerUnreadable),
    };
    let mut out = Vec::new();
    let each = |Line { addr, port: at, state, inode }: Line| {
        if state == LISTEN && at == port {
            out.push((addr, inode));
        }
        out.len() <= MAX_ROWS && (order == Order::Any || among_listeners(state))
    };
    let bad = scan(table, family, each).map_err(|_| Code::OwnerUnreadable)?;
    if bad > 0 || out.len() > MAX_ROWS { Err(Code::OwnerUnreadable) } else { Ok(out) }
}

#[cfg(test)]
mod tests {
    use std::io::BufRead as _;

    use super::*;

    fn line(port: u16, state: u8) -> String {
        format!("   0: 0100007F:{port:04X} 00000000:0000 {state:02X} 0:0 00:0 0 0 0 7 1\n")
    }

    /// The order is proven only by a table that has each socket of the proof
    /// and no listening one after a connection.
    #[test]
    fn a_table_that_mixes_its_sockets_is_read_to_its_end() {
        let (listening, connected) = (HashSet::from([1, 2]), HashSet::from([3, 4]));
        let order = |rows: &[(u16, u8)]| {
            let text: String = rows.iter().map(|(port, state)| line(*port, *state)).collect();
            order_of(text.as_bytes(), &listening, &connected).ok()
        };
        let first = Some(Order::ListenersFirst);
        assert_eq!(order(&[(1, 10), (2, 10), (3, 1), (4, 1)]), first);
        assert_eq!(order(&[(1, 10), (9, 3), (2, 10), (3, 1), (9, 3), (4, 1)]), first, "SYN_RECV under a listener");
        assert_eq!(order(&[(1, 10), (3, 1), (2, 10), (4, 1)]), Some(Order::Any));
        assert_eq!(order(&[(1, 10), (2, 10), (3, 1), (4, 1), (9, 10)]), Some(Order::Any));
        assert_eq!(order(&[(1, 10), (2, 10), (3, 1)]), None, "a connection is not there");
        assert_eq!(order(&[(1, 10), (3, 1), (4, 1)]), None, "a listener is not there");
    }

    /// The end of a table takes no read of its own, and a table of any size is
    /// read whole.
    #[test]
    fn a_short_read_is_the_end_of_a_table() {
        let dir = pod_core::files::new_temp_dir(&std::env::temp_dir(), "pod-portal-table").unwrap();
        let path = dir.join("tcp");
        for lines in [1, 40, 600] {
            std::fs::write(&path, line(1, 10).repeat(lines)).unwrap();
            let mut table = table(&path).unwrap();
            // Line by line, as a scan reads: a large read goes past the buffer.
            let read = table.by_ref().lines().take(lines).filter(|line| line.is_ok()).count();
            assert_eq!(read, lines);
            assert!(table.get_ref().ended, "{lines} lines: one more read would come");
            assert_eq!(table.read_to_end(&mut Vec::new()).unwrap(), 0);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Linux keeps the order.
    #[test]
    fn this_host_lists_its_listeners_first() {
        pod_testkit::need_loopback!();
        let version = std::fs::read_to_string("/proc/version").unwrap_or_default();
        if version.contains("gVisor") || pod_testkit::host::emulated() {
            pod_testkit::host::skip_line("not the table of a Linux kernel");
            return;
        }
        assert_eq!(prove().unwrap(), Order::ListenersFirst);
        assert_eq!(Order::of_host(), Order::ListenersFirst);
    }
}
