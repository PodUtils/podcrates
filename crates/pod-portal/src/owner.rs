//! The owner file of a target, and the check that the process that it names
//! holds the target's port: a supervisor writes the port, the process id and
//! the start time of the process, and each connection reads them again.
//!
//! The check reads `/proc`: the start time (field 22 of `/proc/PID/stat`),
//! the listening sockets of `/proc/net/tcp` and `/proc/net/tcp6`, and the
//! descriptors of the process. Each socket that listens on the port must be
//! held by the process and bound to the loopback.

use std::net::SocketAddr;
use std::path::Path;

use serde::Deserialize;

use crate::code::Code;

/// The most bytes of an owner file.
const MOST: u64 = 4096;

/// What an owner file holds: `{"port":N,"pid":N,"start":"TICKS"}`. Another
/// field is passed over.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Owner {
    pub port: u16,
    pub pid: u32,
    /// Field 22 of `/proc/PID/stat`: the start of the process in clock ticks
    /// after the boot, in decimal digits.
    pub start: String,
}

impl Owner {
    /// The owner of the text of a file.
    pub fn parse(text: &[u8]) -> Result<Owner, Code> {
        let owner: Owner = serde_json::from_slice(text).map_err(|_| Code::OwnerFileBad)?;
        let digits = !owner.start.is_empty() && owner.start.bytes().all(|b| b.is_ascii_digit());
        if owner.port == 0 || owner.pid == 0 || !digits {
            return Err(Code::OwnerFileBad);
        }
        Ok(owner)
    }

    /// The owner that `file` names now.
    pub fn read(file: &Path) -> Result<Owner, Code> {
        let text = pod_core::files::read_public(file, MOST).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory => Code::OwnerFileMissing,
            _ => Code::OwnerFileBad,
        })?;
        Owner::parse(&text)
    }

    /// The address where the process listens on its port, once each listener
    /// of the port is its own and on the loopback.
    pub fn check(&self) -> Result<SocketAddr, Code> {
        self.listener().map(|(at, _)| at)
    }

    /// [`Owner::check`] with the inode of the socket that listens there: another
    /// inode is another socket, also of the same process.
    #[cfg(target_os = "linux")]
    pub(crate) fn listener(&self) -> Result<(SocketAddr, u64), Code> {
        use crate::listeners::{Order, Six};
        static SIX: std::sync::LazyLock<Six> = std::sync::LazyLock::new(Six::default);
        linux::check_at(Path::new("/"), self, Order::of_host(), &SIX)
    }

    /// This system has no `/proc` of Linux.
    #[cfg(not(target_os = "linux"))]
    pub(crate) fn listener(&self) -> Result<(SocketAddr, u64), Code> {
        Err(Code::OwnerUnreadable)
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashSet;
    use std::io::ErrorKind;
    use std::net::SocketAddr;
    use std::path::Path;

    use pod_hostprobe::net::listen::host::socket_link_inode;

    use super::Owner;
    use crate::code::Code;
    use crate::listeners::{Order, Six, on_port};

    /// The index of field 22 in the fields after the name, which starts at
    /// field 3.
    const START: usize = 22 - 3;

    /// [`Owner::check`] with the `/proc` under `root`, whose tables have
    /// `order`. No refusal comes from the memory `six`: the tables are then read
    /// again.
    pub(super) fn check_at(root: &Path, owner: &Owner, order: Order, six: &Six) -> Result<(SocketAddr, u64), Code> {
        match check_with(root, owner, order, six) {
            Err(_) if six.forget(owner.port) => check_with(root, owner, order, six),
            checked => checked,
        }
    }

    fn check_with(root: &Path, owner: &Owner, order: Order, six: &Six) -> Result<(SocketAddr, u64), Code> {
        let process = root.join(format!("proc/{}", owner.pid));
        same_process(&process, &owner.start)?;
        let rows = on_port(root, owner.port, order, six)?;
        let Some((first, inode)) = rows.first() else { return Err(Code::NoListener) };
        let held = held(&process.join("fd"))?;
        if rows.iter().any(|(_, inode)| !held.contains(inode)) {
            return Err(Code::ForeignListener);
        }
        // An IPv4 address in its IPv6 form is judged as the IPv4 address.
        if rows.iter().any(|(addr, _)| !addr.to_canonical().is_loopback()) {
            return Err(Code::BeyondLoopback);
        }
        Ok((SocketAddr::new(first.to_canonical(), owner.port), *inode))
    }

    /// The process lives and started at `start`. A process that ended and
    /// that no parent reaped keeps its entry: it is gone too.
    fn same_process(process: &Path, start: &str) -> Result<(), Code> {
        let stat = std::fs::read(process.join("stat")).map_err(|_| Code::OwnerChanged)?;
        let stat = String::from_utf8_lossy(&stat);
        let fields = pod_core::proc_stat::after_name(&stat).ok_or(Code::OwnerChanged)?;
        let ended = matches!(fields.first(), None | Some(&"Z" | &"X" | &"x"));
        if ended || fields.get(START) != Some(&start) { Err(Code::OwnerChanged) } else { Ok(()) }
    }

    /// The inodes of the sockets that the process holds, from the links of
    /// its directory `fd`. The kernel hides them where the process is not
    /// dumpable or another user's.
    fn held(fd: &Path) -> Result<HashSet<u64>, Code> {
        let hidden = |e: std::io::Error| match e.kind() {
            ErrorKind::NotFound => Code::OwnerChanged,
            _ => Code::OwnerUnreadable,
        };
        let mut out = HashSet::new();
        for entry in std::fs::read_dir(fd).map_err(hidden)? {
            match std::fs::read_link(entry.map_err(hidden)?.path()) {
                Ok(link) => out.extend(socket_link_inode(link.as_os_str().as_encoded_bytes())),
                Err(e) if e.kind() == ErrorKind::PermissionDenied => return Err(Code::OwnerUnreadable),
                // The process closed it in the meantime.
                Err(_) => {}
            }
        }
        Ok(out)
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "owner_tests.rs"]
mod tests;
