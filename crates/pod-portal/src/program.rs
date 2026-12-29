//! The owner of a port by its program: the process of one user whose open
//! program file is the file at a path, or has a SHA-256, and that holds each
//! listener of the port.
//!
//! The program is `/proc/PID/exe`, the file that the kernel runs, and not the
//! first word of the command line, which a process chooses itself. A file at the
//! path that was deleted or replaced since the start of the process is another
//! file.

use std::collections::BTreeMap;
use std::fs::Metadata;
use std::io::{Error, ErrorKind, Read as _};
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use sha2::{Digest as _, Sha256};

use crate::code::Code;
use crate::owner::By;
use crate::process::{Process, all};

/// The largest program that is read for its digest.
const MOST: u64 = 1 << 30;

/// The digests that are remembered.
const DIGESTS: usize = 16;

/// A file that changed so short ago can change again with no new time.
const SETTLED: Duration = Duration::from_secs(2);

/// What tells one content of a file from another: the file, its size, and the
/// times of its last change. A user cannot set the last one.
type Content = (u64, u64, u64, (i64, i64), (i64, i64));

fn content(m: &Metadata) -> Content {
    (m.dev(), m.ino(), m.size(), (m.mtime(), m.mtime_nsec()), (m.ctime(), m.ctime_nsec()))
}

/// What the checks before found: a hint for the next one, which proves each
/// fact again, and the digest of each content.
#[derive(Default)]
pub(crate) struct Known {
    holders: Mutex<BTreeMap<u16, u32>>,
    digests: Mutex<Vec<(Content, [u8; 32])>>,
}

impl Known {
    fn holder(&self, port: u16) -> Option<u32> {
        self.holders.lock().unwrap_or_else(PoisonError::into_inner).get(&port).copied()
    }

    fn holds(&self, port: u16, pid: u32) {
        self.holders.lock().unwrap_or_else(PoisonError::into_inner).insert(port, pid);
    }

    /// The SHA-256 of the file that `process` runs.
    fn digest(&self, process: &Process) -> std::io::Result<[u8; 32]> {
        let mut file = std::fs::File::open(process.dir.join("exe"))?;
        let before = file.metadata()?;
        if !before.is_file() || before.len() > MOST {
            return Err(Error::new(ErrorKind::InvalidData, "the program is not a file, or it is too large"));
        }
        let now = content(&before);
        let known = |digests: &Vec<(Content, [u8; 32])>| digests.iter().find(|(of, _)| *of == now).map(|(_, d)| *d);
        if let Some(digest) = known(&self.digests.lock().unwrap_or_else(PoisonError::into_inner)) {
            return Ok(digest);
        }
        let (mut hash, mut part) = (Sha256::new(), vec![0; 1 << 16]);
        loop {
            match file.read(&mut part)? {
                0 => break,
                bytes => hash.update(&part[..bytes]),
            }
        }
        if content(&file.metadata()?) != now {
            return Err(Error::new(ErrorKind::InvalidData, "the program changed"));
        }
        let digest = hash.finalize().into();
        let changed = SystemTime::UNIX_EPOCH + Duration::from_secs(before.ctime().max(0).unsigned_abs());
        if changed.elapsed().is_ok_and(|since| since > SETTLED) {
            let mut digests = self.digests.lock().unwrap_or_else(PoisonError::into_inner);
            if digests.len() == DIGESTS {
                digests.remove(0);
            }
            digests.push((now, digest));
        }
        Ok(digest)
    }
}

/// Why a process is not the owner.
enum Not {
    /// It has nothing to do with the port, or it is another user's.
    Other,
    /// It holds a listener of the port, and it is another program or does not
    /// hold each one.
    Foreign,
    /// It runs a file that was at the path, and that is not there now.
    Replaced,
    /// The kernel hides what the check needs.
    Hidden,
}

/// The process that `by` names by its program among those of the `/proc` under
/// `root`, and that holds each socket of `inodes`, which listen on `port`.
pub(crate) fn holder(root: &Path, by: &By, port: u16, inodes: &[u64], known: &Known) -> Result<u32, Code> {
    let (mut replaced, mut foreign, mut hidden) = (false, false, false);
    let first = known.holder(port);
    for pid in first.into_iter().chain(all(root).into_iter().filter(|pid| Some(*pid) != first)) {
        match is(&Process::of(root, pid), by, inodes, known) {
            Ok(()) => {
                known.holds(port, pid);
                return Ok(pid);
            }
            Err(Not::Other) => {}
            Err(Not::Foreign) => foreign = true,
            Err(Not::Replaced) => replaced = true,
            Err(Not::Hidden) => hidden = true,
        }
    }
    Err(match (replaced, hidden && !foreign) {
        (true, _) => Code::OwnerChanged,
        (_, true) => Code::OwnerUnreadable,
        _ => Code::ForeignListener,
    })
}

/// Whether `process` is the owner: its user first, then its sockets, then its
/// program, all of one start.
fn is(process: &Process, by: &By, inodes: &[u64], known: &Known) -> Result<(), Not> {
    let start = process.start().ok_or(Not::Other)?;
    let uid = match by {
        By::File { uid, .. } | By::Digest { uid, .. } => *uid,
        By::Process { .. } => return Err(Not::Other),
    };
    if !process.is_of(uid) {
        return Err(Not::Other);
    }
    let held =
        process.sockets().map_err(|code| if code == Code::OwnerUnreadable { Not::Hidden } else { Not::Other })?;
    match inodes.iter().filter(|inode| held.contains(inode)).count() {
        0 => return Err(Not::Other),
        count if count < inodes.len() => return Err(Not::Foreign),
        _ => {}
    }
    let link = process.dir.join("exe");
    let hidden = |e: Error| if e.kind() == ErrorKind::PermissionDenied { Not::Hidden } else { Not::Other };
    match by {
        By::File { exe, .. } => {
            let runs = std::fs::metadata(&link).map_err(hidden)?;
            let same = |there: Metadata| there.is_file() && (there.dev(), there.ino()) == (runs.dev(), runs.ino());
            if !std::fs::metadata(exe).is_ok_and(same) {
                // The kernel writes " (deleted)" after the path of a file that is gone.
                let was = std::fs::read_link(&link).unwrap_or_default();
                let was = was.as_os_str().as_encoded_bytes();
                let there = exe.as_os_str().as_encoded_bytes();
                let replaced = was.strip_suffix(b" (deleted)").unwrap_or(was) == there;
                return Err(if replaced { Not::Replaced } else { Not::Foreign });
            }
        }
        By::Digest { sha256, .. } => {
            if known.digest(process).map_err(|_| Not::Hidden)? != *sha256 {
                return Err(Not::Foreign);
            }
        }
        By::Process { .. } => return Err(Not::Other),
    }
    // Each fact above is of this process.
    if process.start() == Some(start) { Ok(()) } else { Err(Not::Other) }
}
