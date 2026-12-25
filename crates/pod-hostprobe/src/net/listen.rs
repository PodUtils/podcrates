//! The listening TCP sockets of a host, read from the text of
//! `/proc/net/tcp` and `/proc/net/tcp6`. [`parse`] takes a text and reads no
//! file, so a caller can give it the output of `cat /proc/net/tcp` that ran
//! on another host. [`host`] reads this host and finds the owner of each
//! socket.
//!
//! Each line has the columns `sl local remote st queues timer retrnsmt uid
//! timeout inode`. Only the state `0A` (LISTEN) is kept. A line that does not
//! parse is counted in [`Parsed::bad`] and passed over; the other lines still
//! count. A bound limits the rows kept, the bytes read and the bytes of one
//! line, so a file of any size costs a bounded amount of work. [`scan`] streams
//! a table of any size in the memory of one line, and its caller stops it.

use std::io::{BufRead, Read as _};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[cfg(target_os = "linux")]
pub mod host;

/// The file of the IPv4 sockets.
pub const TCP_V4: &str = "/proc/net/tcp";
/// The file of the IPv6 sockets.
pub const TCP_V6: &str = "/proc/net/tcp6";

/// The state of a listening socket in the column `st`.
const LISTEN: u8 = 0x0A;
/// The most bytes of one line. A real line has about 150.
pub const MAX_LINE: usize = 512;
/// The most bytes of a file that [`parse`] reads. A host with 100000 sockets
/// writes about 15 MB; the rows past the bound are cut, and [`Parsed::truncated`]
/// tells it.
pub const MAX_BYTES: usize = 8 << 20;
/// The default bound of the rows.
pub const MAX_ROWS: usize = 4096;

/// The family of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "report", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "report", serde(rename_all = "lowercase"))]
pub enum Family {
    V4,
    V6,
}

/// The byte order that the host of the text prints its address words in: the
/// kernel prints each 32-bit word of an address as a number of its own
/// CPU. The port is a plain number on each CPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Little,
    Big,
}

impl Order {
    /// The order of this CPU.
    pub const HOST: Order = if cfg!(target_endian = "big") { Order::Big } else { Order::Little };

    fn octets(self, word: u32) -> [u8; 4] {
        match self {
            Order::Little => word.to_le_bytes(),
            Order::Big => word.to_be_bytes(),
        }
    }
}

/// The state of a kept row: only LISTEN is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "report", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "report", serde(rename_all = "UPPERCASE"))]
pub enum State {
    Listen,
}

/// The process that holds a socket: its id and the name in `comm`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "report", derive(serde::Serialize, serde::Deserialize))]
pub struct Owner {
    pub pid: u32,
    pub comm: String,
}

/// One listening socket.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "report", derive(serde::Serialize, serde::Deserialize))]
pub struct Listener {
    pub family: Family,
    /// The local address; `0.0.0.0` and `::` are a bind to each address.
    pub addr: IpAddr,
    pub port: u16,
    pub state: State,
    pub inode: u64,
    /// The process that holds the inode, when `/proc/PID/fd` of it is
    /// readable and [`host::owners`] ran; else none.
    pub owner: Option<Owner>,
}

/// What [`parse`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    /// The listening sockets in the order of the text, at most the bound.
    pub rows: Vec<Listener>,
    /// A listening socket past the bound, or text past [`MAX_BYTES`], was not
    /// kept.
    pub truncated: bool,
    /// The lines that did not parse (a cut line, a line over [`MAX_LINE`],
    /// text that is not UTF-8, a field that is not a number).
    pub bad: usize,
}

/// The listening sockets of `text`, at most `bound` rows, with the address
/// words in the order of this CPU.
pub fn parse(text: &[u8], family: Family, bound: usize) -> Parsed {
    parse_with(text, family, bound, Order::HOST)
}

/// [`parse`] with the order of the host that printed the text.
pub fn parse_with(text: &[u8], family: Family, bound: usize, order: Order) -> Parsed {
    let mut out = Parsed::default();
    let mut text = text;
    if text.len() > MAX_BYTES {
        // Cut at the last whole line: the part after it is a cut line.
        text = &text[..MAX_BYTES];
        text = &text[..text.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1)];
        out.truncated = true;
    }
    for (n, line) in text.split(|&b| b == b'\n').enumerate() {
        let line = line.trim_ascii();
        if line.is_empty() || (n == 0 && line.starts_with(b"sl")) {
            continue;
        }
        let Some(row) = line_row(line, family, order) else {
            out.bad += 1;
            continue;
        };
        let Some(row) = row else { continue };
        if out.rows.len() == bound {
            out.truncated = true;
            break;
        }
        out.rows.push(row);
    }
    out
}

/// One line of a table: a socket in any state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// The local address and port.
    pub addr: IpAddr,
    pub port: u16,
    /// The column `st`: `0x0A` is LISTEN.
    pub state: u8,
    pub inode: u64,
}

/// Give each line of the table `text` of this host to `each`, until `each`
/// gives false or the text ends. It returns the count of the lines that did
/// not parse, as [`Parsed::bad`].
///
/// Linux lists the listening sockets of a family before each other socket
/// (`tcp_get_idx` of `net/ipv4/tcp_ipv4.c`, for `tcp` and `tcp6`), so a caller
/// that wants them alone can stop early. Another kernel, such as gVisor, can
/// mix the states.
pub fn scan(mut text: impl BufRead, family: Family, mut each: impl FnMut(Line) -> bool) -> std::io::Result<usize> {
    let (mut bytes, mut bad, mut first) = (Vec::with_capacity(MAX_LINE + 1), 0, true);
    loop {
        bytes.clear();
        // The rest of a line that is too long is one more line that does not
        // parse.
        if text.by_ref().take(MAX_LINE as u64 + 1).read_until(b'\n', &mut bytes)? == 0 {
            return Ok(bad);
        }
        let line = bytes.trim_ascii();
        let head = std::mem::take(&mut first) && line.starts_with(b"sl");
        if head || line.is_empty() {
            continue;
        }
        match columns(line, family, Order::HOST) {
            Some(line) if !each(line) => return Ok(bad),
            Some(_) => {}
            None => bad += 1,
        }
    }
}

/// `None`: the line does not parse. `Some(None)`: it parses and is not LISTEN.
fn line_row(line: &[u8], family: Family, order: Order) -> Option<Option<Listener>> {
    let Line { addr, port, state, inode } = columns(line, family, order)?;
    if state != LISTEN {
        return Some(None);
    }
    Some(Some(Listener { family, addr, port, state: State::Listen, inode, owner: None }))
}

/// The columns of a line that a caller needs; `None`: it does not parse.
fn columns(line: &[u8], family: Family, order: Order) -> Option<Line> {
    if line.len() > MAX_LINE {
        return None;
    }
    let mut cols = std::str::from_utf8(line).ok()?.split_ascii_whitespace();
    let (addr, port) = address(cols.nth(1)?, family, order)?;
    // The state must be two hex digits, also on a row that is passed over.
    let state = u8::try_from(hex(cols.nth(1)?, 2)?).ok()?;
    let inode: u64 = cols.nth(5)?.parse().ok()?;
    Some(Line { addr, port, state, inode })
}

/// `len` hex digits and no sign, as the number.
fn hex(s: &str, len: usize) -> Option<u32> {
    (s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u32::from_str_radix(s, 16).ok()).flatten()
}

/// `ADDR:PORT` with 8 or 32 hex digits for the address, and 4 for the port.
fn address(field: &str, family: Family, order: Order) -> Option<(IpAddr, u16)> {
    let (addr, port) = field.split_once(':')?;
    if port.len() != 4 {
        return None;
    }
    let port = u16::try_from(hex(port, 4)?).ok()?;
    let word = |s: &str| hex(s, 8);
    let addr = match family {
        Family::V4 => IpAddr::V4(Ipv4Addr::from(order.octets(word(addr)?))),
        Family::V6 => {
            if addr.len() != 32 || !addr.is_ascii() {
                return None;
            }
            let mut octets = [0u8; 16];
            for (i, chunk) in octets.chunks_mut(4).enumerate() {
                chunk.copy_from_slice(&order.octets(word(&addr[i * 8..i * 8 + 8])?));
            }
            IpAddr::V6(Ipv6Addr::from(octets))
        }
    };
    Some((addr, port))
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
