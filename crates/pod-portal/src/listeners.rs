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

use std::collections::HashSet;
use std::io::{BufReader, Error, ErrorKind};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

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
    let (file, _) = pod_core::files::open_public(Path::new(TCP_V4))?;
    order_of(BufReader::new(file), &listening, &connected)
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

/// The address and the inode of each socket that listens on `port`, IPv4
/// first, from the tables under `root`. A host with IPv6 off has no second
/// table. A line that does not parse could be a listener: the check then has
/// no answer.
pub(crate) fn on_port(root: &Path, port: u16, order: Order) -> Result<Vec<(IpAddr, u64)>, Code> {
    let mut out = Vec::new();
    for (file, family) in [(TCP_V4, Family::V4), (TCP_V6, Family::V6)] {
        let table = match pod_core::files::open_public(&root.join(file.trim_start_matches('/'))) {
            Ok((table, _)) => BufReader::new(table),
            Err(e) if family == Family::V6 && e.kind() == ErrorKind::NotFound => continue,
            Err(_) => return Err(Code::OwnerUnreadable),
        };
        let each = |Line { addr, port: at, state, inode }: Line| {
            if state == LISTEN && at == port {
                out.push((addr, inode));
            }
            out.len() <= MAX_ROWS && (order == Order::Any || among_listeners(state))
        };
        let bad = scan(table, family, each).map_err(|_| Code::OwnerUnreadable)?;
        if bad > 0 || out.len() > MAX_ROWS {
            return Err(Code::OwnerUnreadable);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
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
