//! One process of this host by its `/proc`: its start, its user, its sockets
//! and its command line, for the owner of a target and for an old server that
//! hangs.

use std::collections::HashSet;
use std::fs::Metadata;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Component, Path, PathBuf};

use pod_hostprobe::net::listen::host::socket_link_inode;

use crate::code::Code;
use crate::owner::{Inside, Proof};

/// The index of field 22 in the fields after the name, which starts at
/// field 3.
const START: usize = 22 - 3;

/// A process id, and what `/proc` tells of it now.
pub(crate) struct Process {
    /// Its directory.
    pub(crate) dir: PathBuf,
}

impl Process {
    /// The process `pid` of the `/proc` under `root`.
    pub(crate) fn of(root: &Path, pid: u32) -> Process {
        Process { dir: root.join(format!("proc/{pid}")) }
    }

    /// The start of the process: field 22 of its `stat`. A process that ended
    /// and that no parent reaped keeps its entry: it is gone too.
    pub(crate) fn start(&self) -> Option<String> {
        let stat = std::fs::read(self.dir.join("stat")).ok()?;
        let stat = String::from_utf8_lossy(&stat);
        let fields = pod_core::proc_stat::after_name(&stat)?;
        let ended = matches!(fields.first(), None | Some(&"Z" | &"X" | &"x"));
        fields.get(START).filter(|_| !ended).map(|start| start.to_string())
    }

    /// Whether each user id of the process (real, effective, saved and of the
    /// file system) is `uid`.
    pub(crate) fn is_of(&self, uid: u32) -> bool {
        let status = std::fs::read(self.dir.join("status")).unwrap_or_default();
        let status = String::from_utf8_lossy(&status);
        let ids = status.lines().find_map(|line| line.strip_prefix("Uid:")).unwrap_or_default();
        let ids: Vec<_> = ids.split_whitespace().map(str::parse::<u32>).collect();
        ids.len() == 4 && ids.iter().all(|id| *id == Ok(uid))
    }

    /// Whether each fact of `proof` is true of the process now, with the files
    /// of this host under `root`.
    pub(crate) fn proves(&self, root: &Path, proof: &Proof) -> Result<(), Code> {
        if let Some(name) = &proof.comm {
            let comm = std::fs::read_to_string(self.dir.join("comm")).map_err(unproven)?;
            if comm.trim_end_matches('\n') != name {
                return Err(Code::OwnerChanged);
            }
        }
        let here = |path: &Path| root.join(path.strip_prefix("/").unwrap_or(path));
        if !proof.runs.is_empty() {
            let runs = std::fs::metadata(self.dir.join("exe")).map_err(unproven)?;
            let is = |path: &PathBuf| std::fs::metadata(here(path)).is_ok_and(|there| same_file(&runs, &there));
            if !proof.runs.iter().any(is) {
                return Err(Code::OwnerChanged);
            }
        }
        if let Some(Inside { at, is }) = &proof.root_has {
            let inside = inside(&self.dir.join("root"), at).map_err(unproven)?;
            if !std::fs::metadata(here(is)).is_ok_and(|there| same_file(&inside, &there)) {
                return Err(Code::OwnerChanged);
            }
        }
        Ok(())
    }

    /// The inodes of the sockets that the process holds, from the links of
    /// its directory `fd`. The kernel hides them where the process is not
    /// dumpable or another user's.
    pub(crate) fn sockets(&self) -> Result<HashSet<u64>, Code> {
        let hidden = |e: std::io::Error| match e.kind() {
            ErrorKind::NotFound => Code::OwnerChanged,
            _ => Code::OwnerUnreadable,
        };
        let mut out = HashSet::new();
        for entry in std::fs::read_dir(self.dir.join("fd")).map_err(hidden)? {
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

/// What `at` is in the directory `root`, as a process with that root finds it.
/// A link goes on inside: one of the guest's with a path of this host would else
/// name the file of this host.
fn inside(root: &Path, at: &Path) -> std::io::Result<Metadata> {
    const LINKS: usize = 40;
    let parts = |path: &Path| path.components().rev().map(|part| part.as_os_str().to_owned()).collect::<Vec<_>>();
    let (mut todo, mut found, mut links) = (parts(at), PathBuf::new(), 0);
    while let Some(part) = todo.pop() {
        match Path::new(&part).components().next() {
            Some(Component::Normal(name)) => {
                let here = root.join(&found).join(name);
                if !std::fs::symlink_metadata(&here)?.is_symlink() {
                    found.push(name);
                    continue;
                }
                links += 1;
                if links > LINKS {
                    return Err(std::io::Error::other("too many links"));
                }
                todo.extend(parts(&std::fs::read_link(here)?));
            }
            Some(Component::RootDir) => found.clear(),
            Some(Component::ParentDir) => drop(found.pop()),
            _ => {}
        }
    }
    // No part of `found` is a link; `/proc/PID/root` itself is one.
    std::fs::metadata(root.join(found))
}

/// Whether two entries are one file or one directory.
fn same_file(a: &Metadata, b: &Metadata) -> bool {
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

/// The code of a fact that cannot be read: the kernel hides it, or the process
/// or the file is gone.
fn unproven(e: std::io::Error) -> Code {
    if e.kind() == ErrorKind::PermissionDenied { Code::OwnerUnreadable } else { Code::OwnerChanged }
}

/// The process ids of the `/proc` under `root`.
pub(crate) fn all(root: &Path) -> Vec<u32> {
    let entries = std::fs::read_dir(root.join("proc")).into_iter().flatten().flatten();
    entries.filter_map(|entry| entry.file_name().to_str()?.parse().ok()).collect()
}
