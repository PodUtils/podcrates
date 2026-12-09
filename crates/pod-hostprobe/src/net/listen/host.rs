//! The listening sockets of this host: the two files of `/proc/net`, and the
//! owner of each socket from `/proc/PID/fd`.

use std::collections::HashMap;
use std::path::Path;

use super::{Family, Listener, MAX_BYTES, MAX_ROWS, Owner, TCP_V4, TCP_V6, parse};
use crate::sys::Errno;

/// The most processes that [`owners`] looks at, and the most descriptors of one.
const MAX_PIDS: usize = 1 << 20;
const MAX_FDS: usize = 1 << 16;

/// Why the sockets of a host were not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// `/proc/net/tcp` does not exist: no `/proc` is mounted.
    NoProc,
    /// The read of `/proc/net/tcp` failed with this errno.
    Denied(Errno),
    /// The read failed with no errno.
    Failed(String),
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reason::NoProc => write!(f, "no {TCP_V4}: /proc is not mounted"),
            Reason::Denied(e) => write!(f, "the read of {TCP_V4} failed: {}", e.name()),
            Reason::Failed(why) => write!(f, "the read of {TCP_V4} failed: {why}"),
        }
    }
}

/// The listening sockets of a host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listening {
    /// IPv4 rows, then IPv6 rows, at most the bound.
    pub rows: Vec<Listener>,
    pub truncated: bool,
    /// The lines of both files that did not parse.
    pub bad: usize,
}

/// The listening sockets of this host, with their owners. `Err`: why there
/// is no table. A host with no `/proc/net/tcp6` (IPv6 off) gives the IPv4 rows.
pub fn listening() -> Result<Listening, Reason> {
    listening_at(Path::new("/"), MAX_ROWS)
}

/// [`listening`] with the files under `root` and a bound of the rows.
pub fn listening_at(root: &Path, bound: usize) -> Result<Listening, Reason> {
    let mut out = Listening::default();
    for (file, family) in [(TCP_V4, Family::V4), (TCP_V6, Family::V6)] {
        let text = match read_bounded(&root.join(&file[1..])) {
            Ok(t) => t,
            Err(e) if family == Family::V6 && e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Reason::NoProc),
            Err(e) => {
                return Err(e
                    .raw_os_error()
                    .map_or_else(|| Reason::Failed(e.to_string()), |n| Reason::Denied(Errno(n))));
            }
        };
        let parsed = parse(&text, family, bound - out.rows.len());
        out.rows.extend(parsed.rows);
        out.truncated |= parsed.truncated;
        out.bad += parsed.bad;
    }
    owners(root, &mut out.rows);
    Ok(out)
}

/// Read at most one byte more than [`MAX_BYTES`], so the parser sees that the
/// file is over the bound.
fn read_bounded(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut text = Vec::new();
    std::fs::File::open(path)?.take(MAX_BYTES as u64 + 1).read_to_end(&mut text)?;
    Ok(text)
}

/// Set the owner of each row from `/proc/PID/fd` under `root`: the process
/// whose link `socket:[INODE]` names the inode of the row. A process whose
/// `fd` cannot be read stays out; a row with no owner found keeps `None`.
/// When two processes share a socket, the lowest process id is the owner.
pub fn owners(root: &Path, rows: &mut [Listener]) {
    if rows.is_empty() {
        return;
    }
    let mut want: HashMap<u64, Option<Owner>> = rows.iter().map(|r| (r.inode, None)).collect();
    let Ok(procs) = std::fs::read_dir(root.join("proc")) else { return };
    let mut pids: Vec<u32> = procs.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
    pids.sort_unstable();
    for pid in pids.into_iter().take(MAX_PIDS) {
        let dir = root.join(format!("proc/{pid}"));
        let Ok(fds) = std::fs::read_dir(dir.join("fd")) else { continue };
        for fd in fds.flatten().take(MAX_FDS) {
            let Ok(link) = std::fs::read_link(fd.path()) else { continue };
            let Some(inode) = socket_link_inode(link.as_os_str().as_encoded_bytes()) else { continue };
            if let Some(slot @ None) = want.get_mut(&inode) {
                let comm = std::fs::read_to_string(dir.join("comm")).unwrap_or_default();
                *slot = Some(Owner { pid, comm: comm.trim_end().to_string() });
            }
        }
        if want.values().all(Option::is_some) {
            break;
        }
    }
    for row in rows {
        row.owner = want.get(&row.inode).cloned().flatten();
    }
}

/// The inode of a link `socket:[INODE]` of `/proc/PID/fd`; `None` for another
/// link.
pub fn socket_link_inode(link: &[u8]) -> Option<u64> {
    let digits = link.strip_prefix(b"socket:[")?.strip_suffix(b"]")?;
    std::str::from_utf8(digits).ok()?.parse().ok()
}
