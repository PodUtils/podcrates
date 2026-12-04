//! The tree of an image as a disk of a guest holds it ([`super::image`]):
//! each name, kind, owner, mode, time, link and extended attribute, from
//! an extracted rootfs and what the image meant ([`Meant`]).
//!
//! An extraction as a user that is not root leaves the user's ids on the
//! tree, and a mode or an attribute that the kernel refused is only in
//! the record of the extraction (the sidecar `.meta.jsonl` of
//! `pod-extract`). [`Meant::from_sidecar`] reads that record: the owner
//! and the mode of each path, and each attribute that is not on the tree
//! (`security.capability` of `ping` is EPERM there). The tree gives
//! `security.capability`, `user.*` and the POSIX ACLs that it holds. A name
//! that the host gives a file (`security.selinux`) is the host's.
//!
//! A `security.capability` of the tree goes onto the disk as v2
//! ([`capability_as_v2`]). An extraction in a user namespace leaves v3,
//! with the host uid of the root of that namespace as its root id, and
//! the kernel of a guest ignores a v3 value whose root id is not 0 there
//! (PodUtils/podvm#753). A value of [`Meant`] stays as the image has it.
//!
//! A socket of the tree is left out: no image file system holds one that
//! a process can use.

use std::collections::HashMap;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use pod_core::{Class, Failure, Stage};

use crate::{Result, failure};

/// One extended attribute: its name and its value.
pub type Attr = (String, Vec<u8>);

/// What the image meant where the tree on the host differs, by the path
/// from the root with no leading `/` (`etc/shadow`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meant {
    /// The owner and the mode of the image: uid, gid and the mode (the
    /// bits past `0o7777` are not read). A path with no row is root's,
    /// with the mode of the tree.
    pub owners: HashMap<String, (u64, u64, u32)>,
    /// The attributes of the image that are not on the tree. A value here
    /// wins over the value of the same name on the tree.
    pub unset: HashMap<String, Vec<Attr>>,
}

impl Meant {
    /// What the sidecar `text` of `pod-extract` records
    /// ([`pod_extract::sidecar::read`]: a later row of a path wins), by the
    /// path with no leading `/`. An attribute with no value (a record past
    /// a bound of the extraction) carries nothing to set. A row that does
    /// not parse is the failure of the reader, with its line.
    pub fn from_sidecar(text: &str) -> Result<Meant> {
        let mut m = Meant::default();
        for row in pod_extract::sidecar::read(text)? {
            let path = row.path.trim_start_matches('/').to_string();
            let unset: Vec<Attr> = row.xattrs.into_iter().filter_map(|x| Some((x.name, x.value?))).collect();
            if !unset.is_empty() {
                m.unset.insert(path.clone(), unset);
            }
            m.owners.insert(path, (row.uid, row.gid, row.mode));
        }
        Ok(m)
    }
}

/// What one inode is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// The names in the directory, sorted, and the index of each node.
    Dir(Vec<(Vec<u8>, usize)>),
    /// A regular file: where its bytes are, and their count at the walk.
    Reg {
        src: PathBuf,
        size: u64,
    },
    /// A symbolic link and its target.
    Link(Vec<u8>),
    Fifo,
    /// A character or a block device: major and minor.
    Chr(u32, u32),
    Blk(u32, u32),
}

/// One inode of the image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub kind: Kind,
    /// The permission bits with set-id and sticky (`0o7777`).
    pub perm: u32,
    pub uid: u32,
    pub gid: u32,
    /// The modification time: seconds and nanoseconds.
    pub mtime: (i64, u32),
    pub xattrs: Vec<Attr>,
    /// The names of the inode: more than one for a hard link.
    pub links: u32,
}

/// The tree: `nodes[0]` is the root directory.
#[derive(Debug, Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
}

/// The name of the file capabilities.
const CAPABILITY: &str = "security.capability";
const REVISION_MASK: u32 = 0xff00_0000;
/// The revisions of `security.capability` and the bytes of each:
/// `vfs_cap_data` of one and of two words of sets, and
/// `vfs_ns_cap_data` with its root id.
const REVISIONS: [(u32, usize); 3] = [(0x0100_0000, 12), (0x0200_0000, 20), (0x0300_0000, 24)];

/// A `security.capability` value of the tree as the disk keeps it: v3
/// becomes v2 with the same flags and sets and no root id; v1 and v2
/// stay. A value that is not v1, v2 or v3 of its size is the reason in
/// the `Err`.
pub(crate) fn capability_as_v2(value: &[u8]) -> std::result::Result<Vec<u8>, String> {
    let Some(head) = value.first_chunk::<4>() else {
        return Err(format!("{} bytes: not v1, v2 or v3", value.len()));
    };
    let magic = u32::from_le_bytes(*head);
    let revision = magic & REVISION_MASK;
    match REVISIONS.iter().position(|&r| r == (revision, value.len())) {
        Some(2) => {
            let mut v2 = ((magic & !REVISION_MASK) | REVISIONS[1].0).to_le_bytes().to_vec();
            v2.extend_from_slice(&value[4..REVISIONS[1].1]);
            Ok(v2)
        }
        Some(_) => Ok(value.to_vec()),
        None => Err(format!("{} bytes of the revision {:#010x}: not v1, v2 or v3", value.len(), revision)),
    }
}

/// Whether an attribute on the tree is of the image (see the module note).
pub fn of_image(name: &str) -> bool {
    name == CAPABILITY
        || name.starts_with("user.")
        || name == "system.posix_acl_access"
        || name == "system.posix_acl_default"
}

impl Tree {
    /// The tree of `rootfs`, with the owners, the modes and the attributes
    /// of `meant`. A directory or a file that its owner cannot read (mode
    /// 0000 in an image) is read with the owner's bits for the read, and
    /// its mode goes back after it. The errors name the path: an I/O error
    /// has the class of its kind; a name past 255 bytes and an owner past
    /// 32 bits are [`Class::Data`].
    pub fn walk(rootfs: &Path, meant: &Meant) -> Result<Tree> {
        let mut t = Tree::default();
        let mut links = HashMap::new();
        let md = std::fs::symlink_metadata(rootfs).map_err(|e| at(rootfs, e))?;
        if !md.is_dir() {
            return Err(failure(Class::Usage, format!("{}: not a directory", rootfs.display())));
        }
        t.nodes.push(node(rootfs, "", &md, meant, Kind::Dir(Vec::new()))?);
        with_owner_bits(rootfs, 0o500, || t.dir(rootfs, "", 0, meant, &mut links).map_err(io::Error::other))
            .map_err(|e| inner(rootfs, e))?;
        Ok(t)
    }

    fn dir(
        &mut self,
        dir: &Path,
        rel: &str,
        me: usize,
        side: &Meant,
        links: &mut HashMap<(u64, u64), usize>,
    ) -> Result<()> {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .and_then(|d| d.collect::<std::result::Result<Vec<_>, _>>())
            .map_err(|e| at(dir, e))?;
        names.sort_by_key(|e| e.file_name());
        let mut entries = Vec::new();
        for e in names {
            let name = e.file_name();
            if name.len() > 255 {
                return Err(failure(Class::Data, format!("{}: a name of more than 255 bytes", e.path().display())));
            }
            let path = e.path();
            let r = if rel.is_empty() {
                name.to_string_lossy().into_owned()
            } else {
                format!("{rel}/{}", name.to_string_lossy())
            };
            let md = std::fs::symlink_metadata(&path).map_err(|e| at(&path, e))?;
            let ft = md.file_type();
            let key = (md.dev(), md.ino());
            if !ft.is_dir()
                && md.nlink() > 1
                && let Some(&n) = links.get(&key)
            {
                self.nodes[n].links += 1;
                entries.push((name.as_bytes().to_vec(), n));
                continue;
            }
            let (major, minor) = (dev_major(md.rdev()), dev_minor(md.rdev()));
            let kind = if ft.is_dir() {
                Kind::Dir(Vec::new())
            } else if ft.is_symlink() {
                let t = std::fs::read_link(&path).map_err(|e| at(&path, e))?;
                Kind::Link(t.as_os_str().as_bytes().to_vec())
            } else if ft.is_file() {
                Kind::Reg { src: path.clone(), size: md.len() }
            } else if ft.is_fifo() {
                Kind::Fifo
            } else if ft.is_char_device() {
                Kind::Chr(major, minor)
            } else if ft.is_block_device() {
                Kind::Blk(major, minor)
            } else {
                continue; // a socket
            };
            let n = self.nodes.len();
            self.nodes.push(node(&path, &r, &md, side, kind)?);
            if md.nlink() > 1 && !ft.is_dir() {
                links.insert(key, n);
            }
            entries.push((name.as_bytes().to_vec(), n));
            if ft.is_dir() {
                // A directory that its owner cannot read or search (mode
                // 0000 in an image) is the user's own: it is read with the
                // owner's bits, as the archive of the guest reads it.
                with_owner_bits(&path, 0o500, || self.dir(&path, &r, n, side, links).map_err(io::Error::other))
                    .map_err(|e| inner(&path, e))?;
            }
        }
        self.nodes[me].kind = Kind::Dir(entries);
        Ok(())
    }
}

impl Tree {
    /// Put `kind` at the absolute path `path` of the tree (a file of the
    /// caller, such as the agent of a guest), root's with `perm`, over the file of that name. Each
    /// missing directory above it comes with mode 0755; a part above it
    /// that is not a directory (a link included) is an error that names it,
    /// and so is a directory at `path`. A node of one name takes the new
    /// file in place; a hard link keeps its other names. The new nodes take
    /// the newest time of the tree, so the same tree gives the same disk.
    /// Each refusal is a [`Class::Usage`] failure.
    pub fn put(&mut self, path: &str, kind: Kind, perm: u32) -> Result<()> {
        let usage = |why: String| failure(Class::Usage, why);
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let Some((last, above)) = parts.split_last() else {
            return Err(usage(format!("{path:?}: no name to put in the tree")));
        };
        if parts.iter().any(|p| *p == "." || *p == ".." || p.len() > 255) {
            return Err(usage(format!("{path:?}: not a plain path")));
        }
        if self.nodes.is_empty() {
            return Err(usage(format!("{path:?}: the tree has no root directory")));
        }
        let mtime = self.nodes.iter().map(|n| n.mtime).max().unwrap_or((0, 0));
        let fresh = |kind: Kind, perm: u32| Node { kind, perm, uid: 0, gid: 0, mtime, xattrs: Vec::new(), links: 1 };
        let mut dir = 0usize;
        for part in above {
            let found = self.child(dir, part);
            dir = match found {
                Some(n) if matches!(self.nodes[n].kind, Kind::Dir(_)) => n,
                Some(_) => return Err(usage(format!("{path}: {part} above it is not a directory"))),
                None => {
                    let n = self.nodes.len();
                    self.nodes.push(fresh(Kind::Dir(Vec::new()), 0o755));
                    self.link(dir, part, n);
                    n
                }
            };
        }
        match self.child(dir, last) {
            Some(n) if matches!(self.nodes[n].kind, Kind::Dir(_)) => {
                Err(usage(format!("{path}: the image has a directory there")))
            }
            Some(n) if self.nodes[n].links == 1 => {
                self.nodes[n] = fresh(kind, perm);
                Ok(())
            }
            Some(n) => {
                self.nodes[n].links -= 1;
                let m = self.nodes.len();
                self.nodes.push(fresh(kind, perm));
                self.unlink(dir, last);
                self.link(dir, last, m);
                Ok(())
            }
            None => {
                let m = self.nodes.len();
                self.nodes.push(fresh(kind, perm));
                self.link(dir, last, m);
                Ok(())
            }
        }
    }

    /// The node of the name `name` in the directory `dir`.
    fn child(&self, dir: usize, name: &str) -> Option<usize> {
        match &self.nodes[dir].kind {
            Kind::Dir(list) => list.iter().find(|(n, _)| n.as_slice() == name.as_bytes()).map(|(_, c)| *c),
            _ => None,
        }
    }

    /// Add the name `name` of the node `n` to `dir`, in the order of names.
    fn link(&mut self, dir: usize, name: &str, n: usize) {
        if let Kind::Dir(list) = &mut self.nodes[dir].kind {
            let at = list.partition_point(|(k, _)| k.as_slice() < name.as_bytes());
            list.insert(at, (name.as_bytes().to_vec(), n));
        }
    }

    fn unlink(&mut self, dir: usize, name: &str) {
        if let Kind::Dir(list) = &mut self.nodes[dir].kind {
            list.retain(|(k, _)| k.as_slice() != name.as_bytes());
        }
    }
}

fn at(p: &Path, e: io::Error) -> Failure {
    Failure::io(Stage::Host, p.display().to_string(), e)
}

/// The failure of a walk under `p`: the failure of a step below, or an
/// I/O error of the change of the mode of `p`.
fn inner(p: &Path, e: io::Error) -> Failure {
    match e.get_ref().and_then(|i| i.downcast_ref::<Failure>()) {
        Some(_) => match e.into_inner().map(|i| i.downcast::<Failure>()) {
            Some(Ok(f)) => *f,
            _ => failure(Class::Internal, format!("{}: the walk lost its failure", p.display())),
        },
        None => at(p, e),
    }
}

/// Run `f` with the owner's bits `bits` added to the mode of `path` where
/// the owner lacks them, and the mode back after. An extraction as a user
/// that is not root leaves a file of mode 0000 (`/etc/shadow` of some
/// images) to that user, who still cannot open it.
pub(crate) fn with_owner_bits<T>(path: &Path, bits: u32, f: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let mode = std::fs::symlink_metadata(path)?.permissions().mode() & 0o7777;
    if mode & bits == bits {
        return f();
    }
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode | bits))?;
    let r = f();
    let back = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
    let v = r?;
    back?;
    Ok(v)
}

/// glibc's `gnu_dev_major` and `gnu_dev_minor`.
fn dev_major(d: u64) -> u32 {
    (((d >> 32) & 0xffff_f000) | ((d >> 8) & 0xfff)) as u32
}

fn dev_minor(d: u64) -> u32 {
    (((d >> 12) & 0xffff_ff00) | (d & 0xff)) as u32
}

/// The node of `path` (the path `rel` of [`Meant`]): the owner and the
/// mode of the image where `side` has a row, and the attributes of both.
fn node(path: &Path, rel: &str, md: &std::fs::Metadata, side: &Meant, kind: Kind) -> Result<Node> {
    let (uid, gid, perm) =
        side.owners.get(rel).map(|&(u, g, m)| (u, g, m & 0o7777)).unwrap_or((0, 0, md.permissions().mode() & 0o7777));
    let (uid, gid) = match (u32::try_from(uid), u32::try_from(gid)) {
        (Ok(u), Ok(g)) => (u, g),
        _ => {
            return Err(failure(Class::Data, format!("{}: the owner {uid}:{gid} is past 32 bits", path.display())));
        }
    };
    // `user.*` reads need the read bit of the file: a file of mode 0000
    // is read with the owner's bit. A link has no mode of its own.
    let read = || pod_extract::xattr::of_path(path);
    let mine = match read() {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied && !md.is_symlink() => with_owner_bits(path, 0o400, read),
        r => r,
    }
    .map_err(|e| Failure::io(Stage::Host, "read the extended attributes", e))?;
    let given = side.unset.get(rel);
    let mut xattrs = Vec::new();
    for (name, value) in mine.into_iter().filter(|(n, _)| of_image(n)) {
        // A value of the caller replaces this one below, as it is.
        let replaced = given.is_some_and(|g| g.iter().any(|(n, _)| *n == name));
        let value = if name == CAPABILITY && !replaced {
            capability_as_v2(&value).map_err(|why| {
                failure(Class::Data, format!("{}: the {CAPABILITY} of the tree has {why}", path.display()))
            })?
        } else {
            value
        };
        xattrs.push((name, value));
    }
    for (name, value) in given.into_iter().flatten() {
        xattrs.retain(|(n, _)| n != name);
        xattrs.push((name.clone(), value.clone()));
    }
    Ok(Node {
        kind,
        perm,
        uid,
        gid,
        mtime: (md.mtime(), md.mtime_nsec().clamp(0, 999_999_999) as u32),
        xattrs,
        links: 1,
    })
}
