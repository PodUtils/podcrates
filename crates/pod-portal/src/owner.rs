//! The owner file of a target, and the check that the process that it names
//! holds the target's port. A supervisor writes the port, the process id and
//! the start time of the process. Or the file names the program of the process
//! ([`By`]), and a new process of it needs no new file. Each connection reads
//! the file again.
//!
//! With a process, the file can have more proofs ([`Proof`]): its name, its
//! program and a file in its root, as a container or a guest has one. So a
//! program that replaced itself in the same process is another one.
//!
//! The check reads `/proc`: the start time (field 22 of `/proc/PID/stat`) or the
//! program (`/proc/PID/exe`), the listening sockets of `/proc/net/tcp` and
//! `/proc/net/tcp6`, and the descriptors of the process. Each socket that
//! listens on the port must be held by the process and bound to the loopback.

use std::mem::take;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::code::Code;
use crate::token::bytes_of;

/// The most bytes of an owner file.
const MOST: u64 = 4096;

/// What an owner file holds: the port, and what names its process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    pub port: u16,
    pub by: By,
    /// What else must be true of a process ([`By::Process`]).
    pub proof: Proof,
}

/// The proofs of a process beside its start. Each one that a file has must be
/// true.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Proof {
    /// `"comm":"sshd"`: the name of the process.
    pub comm: Option<String>,
    /// `"runs":["/PATH",...]`: the program of the process is the file that is at
    /// one of these paths now.
    pub runs: Vec<PathBuf>,
    /// `"root_has":{"at":"/PATH","is":"/PATH"}`: `at` in the root of the process
    /// is the same file or directory as `is` here.
    pub root_has: Option<Inside>,
}

/// A file in the root of a process, and what it is here.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inside {
    pub at: PathBuf,
    pub is: PathBuf,
}

/// What names the process of an owner file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum By {
    /// `{"port":N,"pid":N,"start":"TICKS"}`: one process.
    Process {
        pid: u32,
        /// Field 22 of `/proc/PID/stat`: the start of the process in clock ticks
        /// after the boot, in decimal digits.
        start: String,
    },
    /// `{"port":N,"exe":"/PATH","uid":N}`: a process of the user `uid` that runs
    /// the file that is at the path now.
    File { exe: PathBuf, uid: u32 },
    /// `{"port":N,"exe_sha256":"HEX"}`, with or without `uid`: a process of that
    /// user, else of the user of this server, whose program has the digest.
    Digest { sha256: [u8; 32], uid: u32 },
}

/// The fields of an owner file. Another field is passed over. With `pid` or
/// `start`, those of a program are such fields, of any form.
#[derive(Deserialize)]
struct Fields {
    port: u16,
    pid: Option<u32>,
    #[serde(alias = "birth")]
    start: Option<String>,
    comm: Option<String>,
    #[serde(default)]
    runs: Vec<PathBuf>,
    root_has: Option<Inside>,
    #[serde(default)]
    exe: Value,
    #[serde(default)]
    exe_sha256: Value,
    #[serde(default)]
    uid: Value,
}

/// The user of this process.
fn own_uid() -> Option<u32> {
    #[cfg(unix)]
    return Some(pod_core::files::euid());
    #[cfg(not(unix))]
    None
}

impl Fields {
    /// The proofs, each of a form that the check can use. They are of a process:
    /// beside a program, one would be passed over, and nobody would know.
    fn proof(&mut self) -> Option<Proof> {
        let proof = Proof { comm: self.comm.take(), runs: take(&mut self.runs), root_has: self.root_has.take() };
        let comm = proof.comm.as_ref().is_none_or(|comm| !comm.is_empty());
        let inside = proof.root_has.iter().flat_map(|inside| [&inside.at, &inside.is]);
        let absolute = proof.runs.iter().chain(inside).all(|path| path.is_absolute());
        (comm && absolute && (self.pid.is_some() || proof == Proof::default())).then_some(proof)
    }

    fn by(self) -> Option<By> {
        if self.pid.is_some() || self.start.is_some() {
            let (pid, start) = (self.pid.filter(|pid| *pid > 0)?, self.start?);
            let digits = !start.is_empty() && start.bytes().all(|b| b.is_ascii_digit());
            return digits.then_some(By::Process { pid, start });
        }
        let uid = match self.uid {
            Value::Null => None,
            uid => Some(u32::try_from(uid.as_u64()?).ok()?),
        };
        match (self.exe, self.exe_sha256) {
            (Value::String(exe), Value::Null) => {
                let exe = PathBuf::from(exe);
                exe.is_absolute().then_some(By::File { exe, uid: uid? })
            }
            (Value::Null, Value::String(digest)) => {
                Some(By::Digest { sha256: bytes_of(&digest)?, uid: uid.or_else(own_uid)? })
            }
            _ => None,
        }
    }
}

impl Owner {
    /// The owner of the text of a file.
    pub fn parse(text: &[u8]) -> Result<Owner, Code> {
        let mut fields: Fields = serde_json::from_slice(text).map_err(|_| Code::OwnerFileBad)?;
        let proof = fields.proof().ok_or(Code::OwnerFileBad)?;
        let port = Some(fields.port).filter(|port| *port > 0).ok_or(Code::OwnerFileBad)?;
        Ok(Owner { port, by: fields.by().ok_or(Code::OwnerFileBad)?, proof })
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
        use crate::listeners::Order;
        static MEMORY: std::sync::LazyLock<linux::Memory> = std::sync::LazyLock::new(Default::default);
        linux::check_at(Path::new("/"), self, Order::of_host(), &MEMORY)
    }

    /// This system has no `/proc` of Linux.
    #[cfg(not(target_os = "linux"))]
    pub(crate) fn listener(&self) -> Result<(SocketAddr, u64), Code> {
        Err(Code::OwnerUnreadable)
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::net::SocketAddr;
    use std::path::Path;

    use super::{By, Owner};
    use crate::code::Code;
    use crate::listeners::{Order, Six, on_port};
    use crate::process::Process;
    use crate::program::{Known, holder};

    /// What the checks of this process remember.
    #[derive(Default)]
    pub(super) struct Memory {
        pub(super) six: Six,
        pub(super) known: Known,
    }

    /// [`Owner::check`] with the `/proc` under `root`, whose tables have
    /// `order`. No refusal comes from the memory: the tables are then read again.
    pub(super) fn check_at(
        root: &Path,
        owner: &Owner,
        order: Order,
        memory: &Memory,
    ) -> Result<(SocketAddr, u64), Code> {
        match check_with(root, owner, order, memory) {
            Err(_) if memory.six.forget(owner.port) => check_with(root, owner, order, memory),
            checked => checked,
        }
    }

    fn check_with(root: &Path, owner: &Owner, order: Order, memory: &Memory) -> Result<(SocketAddr, u64), Code> {
        let named = match &owner.by {
            By::Process { pid, start } => Some(Process::of(root, *pid)).filter(|p| p.start().as_ref() == Some(start)),
            By::File { .. } | By::Digest { .. } => None,
        };
        if named.is_none() && matches!(owner.by, By::Process { .. }) {
            return Err(Code::OwnerChanged);
        }
        if let Some(process) = &named {
            process.proves(root, &owner.proof)?;
        }
        let rows = on_port(root, owner.port, order, &memory.six)?;
        let Some((first, inode)) = rows.first() else { return Err(Code::NoListener) };
        match named {
            Some(process) => {
                let held = process.sockets()?;
                if rows.iter().any(|(_, inode)| !held.contains(inode)) {
                    return Err(Code::ForeignListener);
                }
            }
            None => {
                let inodes: Vec<u64> = rows.iter().map(|(_, inode)| *inode).collect();
                holder(root, &owner.by, owner.port, &inodes, &memory.known)?;
            }
        }
        // An IPv4 address in its IPv6 form is judged as the IPv4 address.
        if rows.iter().any(|(addr, _)| !addr.to_canonical().is_loopback()) {
            return Err(Code::BeyondLoopback);
        }
        Ok((SocketAddr::new(first.to_canonical(), owner.port), *inode))
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "owner_tests.rs"]
mod tests;
