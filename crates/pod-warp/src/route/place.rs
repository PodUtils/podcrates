//! Whose resolver a TUN can change (T-4570).
//!
//! A process in a network namespace of its own can still share two things with
//! the host: `/etc`, when it has no mount namespace, and the bus on which
//! `resolvectl` talks to systemd-resolved. Then the resolver of the host gets
//! the servers of the tunnel, and the namespace gets none. So a resolver
//! changes only when it is proven to be the one of this network namespace:
//!
//! * systemd-resolved: the kernel lists a listening socket of it in this
//!   namespace, or its process runs in this namespace;
//! * the resolver file: PID 1 has this network namespace too, or PID 1 sees
//!   another file or another directory at that path. In a PID namespace, PID 1
//!   can share `/etc` with the host: a file that a systemd-resolved elsewhere
//!   writes then counts as the one of the host.

use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

/// The link of the first PID namespace (`PROC_PID_INIT_INO` of the kernel).
const FIRST_PIDS: &str = "pid:[4026531836]";
/// The flag of a listening socket in `/proc/net/unix` (`__SO_ACCEPTCON`).
const LISTENS: &str = "00010000";
/// The links that a path has at most.
const MOST_LINKS: usize = 16;

/// The places that the decision reads. A test gives its own.
#[derive(Debug, Clone)]
pub struct Sources {
    /// `/proc`.
    pub proc: PathBuf,
    /// The calling thread below `proc`: `thread-self`, as a thread can have a
    /// network namespace of its own.
    pub own: &'static str,
    /// The run directory of systemd-resolved.
    pub resolved: PathBuf,
    /// The resolver file.
    pub resolv: PathBuf,
}

impl Sources {
    /// Those of this host, for the resolver file `resolv`.
    pub fn system(resolv: PathBuf) -> Sources {
        Sources { proc: "/proc".into(), own: "thread-self", resolved: "/run/systemd/resolve".into(), resolv }
    }
}

/// A resolver file that belongs to this network namespace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// Where to write it: a mount over the file of the host is at the end of
    /// its links.
    pub path: PathBuf,
    /// The device and the inode that tell it from the file of the host, for a
    /// record of its own; `None`: it is the file of the host.
    pub own: Option<(u64, u64)>,
}

/// Why a resolver file stays as it is, with what to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stays {
    /// It is the file of the host, and this is another network namespace.
    OfTheHost,
    /// Nothing proves whose file it is.
    NoProof,
}

impl std::fmt::Display for Stays {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Stays::OfTheHost => "this network namespace shares the resolver file of the host",
            Stays::NoProof => "the network namespace of PID 1 cannot be read, so the file can be the one of the host",
        })?;
        f.write_str(". Give the namespace a file of its own (ip netns exec takes /etc/netns/NAME/resolv.conf)")
    }
}

/// What a TUN of this network namespace can change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// systemd-resolved serves this network namespace.
    pub resolved: bool,
    pub file: Result<File, Stays>,
}

impl Place {
    pub fn find(sources: &Sources) -> Place {
        let own = network(&sources.proc.join(sources.own));
        let resolved = own.as_ref().is_some_and(|own| resolved_is_here(sources, own));
        let file = own.ok_or(Stays::NoProof).and_then(|own| file(sources, &own, resolved));
        Place { resolved, file }
    }
}

/// The network namespace of the process at `dir`: `net:[4026531840]`.
fn network(dir: &Path) -> Option<PathBuf> {
    std::fs::read_link(dir.join("ns/net")).ok()
}

/// The device and the inode of the file at `path`, through its links.
fn id(path: &Path) -> Option<(u64, u64)> {
    std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))
}

fn resolved_is_here(sources: &Sources, own: &Path) -> bool {
    if !sources.resolved.is_dir() {
        return false;
    }
    // The table has the sockets of one network namespace. The connection of
    // a client has the path of the socket too, but it does not listen.
    let table = std::fs::read_to_string(sources.proc.join(sources.own).join("net/unix")).unwrap_or_default();
    let listens = table.lines().any(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        fields.get(3) == Some(&LISTENS)
            && fields.get(7).is_some_and(|path| Path::new(path).starts_with(&sources.resolved))
    });
    // An older version has the bus alone. The kernel cuts the name at 15.
    listens
        || std::fs::read_dir(&sources.proc).into_iter().flatten().flatten().any(|process| {
            let dir = process.path();
            std::fs::read_to_string(dir.join("comm")).is_ok_and(|name| name.trim_end() == "systemd-resolve")
                && network(&dir).as_deref() == Some(own)
        })
}

/// Whether PID 1 has the network namespace `own`; `None` when nothing tells.
/// A process with fewer rights than PID 1 cannot read the link. The files of
/// `/proc/PID/net` need no right, and each namespace has its own.
fn is_of_init(sources: &Sources, own: &Path) -> Option<bool> {
    if let Some(init) = network(&sources.proc.join("1")) {
        return Some(init == own);
    }
    let devices = |process: &str| id(&sources.proc.join(process).join("net/dev"));
    Some(devices("1")? == devices(sources.own)?)
}

fn file(sources: &Sources, own: &Path, resolved: bool) -> Result<File, Stays> {
    let resolv = &sources.resolv;
    if is_of_init(sources, own).ok_or(Stays::NoProof)? {
        // PID 1 of a sandbox tells of the sandbox alone.
        if !resolved && in_a_pid_namespace(sources) && written_by_resolved(sources) {
            return Err(Stays::OfTheHost);
        }
        return Ok(File { path: resolv.clone(), own: None });
    }
    let of_init = |path: &Path| below(&sources.proc.join("1/root"), path).and_then(|path| id(&path));
    let parent = |path: &Path| path.parent().unwrap_or(Path::new("/")).to_path_buf();
    // An own directory is enough: a new file takes the place of the old one
    // in it.
    let dir = parent(resolv);
    let theirs = of_init(&dir).ok_or(Stays::NoProof)?;
    // The file of the host can be bound into an own directory. No rename goes
    // over a mount, so a change would write into it. A link is replaced, and
    // not the file behind it.
    let is_link = std::fs::symlink_metadata(resolv).is_ok_and(|m| m.is_symlink());
    if !is_link && id(resolv).is_some_and(|mine| of_init(resolv) == Some(mine)) {
        return Err(Stays::OfTheHost);
    }
    if let Some(own) = id(&dir).filter(|own| *own != theirs) {
        return Ok(File { path: resolv.clone(), own: Some(own) });
    }
    // The directory is the one of the host, so a link in it is too. A mount
    // over the file is at the end of the links.
    let path = std::fs::canonicalize(resolv).map_err(|_| Stays::OfTheHost)?;
    let mine = id(&path).ok_or(Stays::OfTheHost)?;
    if of_init(resolv).is_none_or(|theirs| theirs == mine) {
        return Err(Stays::OfTheHost);
    }
    // In an own directory the file gets a new inode with each change, so the
    // directory names it.
    let dir = parent(&path);
    let own = id(&dir).filter(|own| of_init(&dir) != Some(*own)).unwrap_or(mine);
    Ok(File { path, own: Some(own) })
}

fn in_a_pid_namespace(sources: &Sources) -> bool {
    std::fs::read_link(sources.proc.join(sources.own).join("ns/pid")).is_ok_and(|pids| pids != Path::new(FIRST_PIDS))
}

/// Whether the resolver file is one of the run directory of systemd-resolved.
fn written_by_resolved(sources: &Sources) -> bool {
    match (std::fs::canonicalize(&sources.resolv), std::fs::canonicalize(&sources.resolved)) {
        (Ok(file), Ok(dir)) => file.starts_with(dir),
        _ => false,
    }
}

/// The end of the links of `path` below `root`, which can be the root of
/// another process. The kernel would follow an absolute link from the root of
/// this one.
fn below(root: &Path, path: &Path) -> Option<PathBuf> {
    let mut rest: Vec<std::ffi::OsString> = path.iter().rev().map(Into::into).collect();
    let (mut at, mut links) = (PathBuf::new(), 0);
    while let Some(part) = rest.pop() {
        if part == "/" || part == "." {
            continue;
        }
        if part == ".." {
            at.pop();
            continue;
        }
        let Ok(link) = std::fs::read_link(root.join(&at).join(&part)) else {
            at.push(part);
            continue;
        };
        links += 1;
        if links > MOST_LINKS {
            return None;
        }
        if link.is_absolute() {
            at.clear();
        }
        rest.extend(link.iter().rev().map(std::ffi::OsString::from));
    }
    Some(root.join(at))
}

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;
