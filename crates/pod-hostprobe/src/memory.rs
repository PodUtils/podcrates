//! The memory that a host leaves to the caller.
//!
//! Two limits apply: the `MemAvailable` of the host and the room of each
//! cgroup2 from the cgroup of the caller up to the root of the mount. The
//! least value is the memory that the caller can use. The parsers take
//! text and the readers take a root, so a test reads a made-up tree.
//!
//! A value is `None` where its source is absent, is not a number or does
//! not fit: an absent limit never reads as "no memory".

use std::path::{Component, Path, PathBuf};

use crate::usage::bytes;

/// The mount of cgroup2 on a host.
pub const CGROUP_ROOT: &str = "/sys/fs/cgroup";
/// The memory limit of a cgroup2 (a number of bytes, or `max`).
pub const MEMORY_MAX: &str = "memory.max";
/// The memory use of a cgroup2, in bytes.
pub const MEMORY_CURRENT: &str = "memory.current";

/// The fields of `/proc/meminfo` that sizes use, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Meminfo {
    /// The line `MemTotal:`.
    pub total: Option<u64>,
    /// The line `MemAvailable:`.
    pub available: Option<u64>,
}

/// The bytes of the line `KEY: N kB`: `None` for a missing line, a value
/// that is not a number, another unit, or a value that overflows.
fn field(text: &str, key: &str) -> Option<u64> {
    let rest = text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))?;
    let mut words = rest.split_whitespace();
    let n: u64 = words.next()?.parse().ok()?;
    match words.next() {
        Some("kB") if words.next().is_none() => n.checked_mul(1024),
        _ => None,
    }
}

/// The `MemTotal` and the `MemAvailable` of the text of `/proc/meminfo`.
pub fn meminfo(text: &str) -> Meminfo {
    Meminfo { total: field(text, "MemTotal"), available: field(text, "MemAvailable") }
}

/// The cgroup of the caller: the path of the line `0::PATH` of the text of
/// `/proc/self/cgroup`. `None` for no such line, a path that is not
/// absolute, or a path with a `..` component.
pub fn own_cgroup(text: &str) -> Option<String> {
    let path = text.lines().find_map(|l| l.strip_prefix("0::"))?.trim();
    clean(path).then(|| path.to_string())
}

fn clean(path: &str) -> bool {
    path.starts_with('/') && !Path::new(path).components().any(|c| matches!(c, Component::ParentDir))
}

/// The room of the cgroup2 directory `dir`: `memory.max` less
/// `memory.current`, and 0 where the use is over the limit. `None` for
/// `max` (no limit) or for a file that is missing or not readable.
pub fn room(dir: &Path) -> Option<u64> {
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    let max = bytes(&read(MEMORY_MAX)?)?;
    let current = bytes(&read(MEMORY_CURRENT)?)?;
    Some(max.saturating_sub(current))
}

/// The least room of the cgroup `own` (as `own_cgroup` gives it) and of
/// each parent of it up to `root`, the root of the mount of cgroup2.
/// `None` where `own` is not clean or no level has a limit.
pub fn room_up(root: &Path, own: &str) -> Option<u64> {
    if !clean(own) {
        return None;
    }
    let mut dir: PathBuf = root.join(own.trim_start_matches('/'));
    let mut least: Option<u64> = None;
    loop {
        least = match (least, room(&dir)) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        if dir == root || !dir.pop() {
            return least;
        }
    }
}

/// The least of `MemAvailable` and the room of the cgroups of the
/// caller, read from this host. `None` where no source gives a value.
pub fn left() -> Option<u64> {
    let available = std::fs::read_to_string("/proc/meminfo").ok().and_then(|t| meminfo(&t).available);
    let cgroup = std::fs::read_to_string("/proc/self/cgroup")
        .ok()
        .and_then(|t| own_cgroup(&t))
        .and_then(|own| room_up(Path::new(CGROUP_ROOT), &own));
    available.into_iter().chain(cgroup).min()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tree(PathBuf);

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Tree {
        fn path(&self) -> &Path {
            &self.0
        }
    }

    fn tree(levels: &[(&str, &str, &str)]) -> Tree {
        let id = format!("pod-hostprobe-memory-{}-{:?}", std::process::id(), std::thread::current().id());
        let root = std::env::temp_dir().join(id.replace(['(', ')'], ""));
        let _ = std::fs::remove_dir_all(&root);
        for (rel, max, cur) in levels {
            let d = root.join(rel);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join(MEMORY_MAX), max).unwrap();
            std::fs::write(d.join(MEMORY_CURRENT), cur).unwrap();
        }
        Tree(root)
    }

    #[test]
    fn meminfo_reads_both_fields() {
        let m = meminfo("MemTotal:       16384 kB\nMemFree: 1 kB\nMemAvailable:    2048 kB\n");
        assert_eq!(m, Meminfo { total: Some(16384 * 1024), available: Some(2048 * 1024) });
    }

    #[test]
    fn meminfo_refuses_bad_text() {
        assert_eq!(meminfo(""), Meminfo::default());
        let m = meminfo("MemTotal: abc kB\nMemAvailable: 99999999999999999999 kB\n");
        assert_eq!(m, Meminfo::default());
        // overflow of the checked multiply, a wrong unit and a key prefix
        let m = meminfo("MemTotal: 18014398509481984 kB\nMemAvailable: 5 MB\nMemTotalX: 7 kB\n");
        assert_eq!(m, Meminfo::default());
    }

    #[test]
    fn own_cgroup_takes_the_v2_line() {
        assert_eq!(own_cgroup("12:memory:/old\n0::/user.slice/a.scope\n").as_deref(), Some("/user.slice/a.scope"));
        assert_eq!(own_cgroup("0::/\n").as_deref(), Some("/"));
    }

    #[test]
    fn own_cgroup_refuses_bad_text() {
        assert_eq!(own_cgroup(""), None);
        assert_eq!(own_cgroup("1:name=x:/a\n"), None);
        assert_eq!(own_cgroup("0::relative/a\n"), None);
        assert_eq!(own_cgroup("0::/a/../b\n"), None);
    }

    #[test]
    fn room_reads_max_and_numbers() {
        let t = tree(&[("a", "max\n", "5\n"), ("b", "1000\n", "400\n"), ("c", "100\n", "400\n"), ("d", "x\n", "1\n")]);
        assert_eq!(room(&t.path().join("a")), None);
        assert_eq!(room(&t.path().join("b")), Some(600));
        assert_eq!(room(&t.path().join("c")), Some(0));
        assert_eq!(room(&t.path().join("d")), None);
        assert_eq!(room(&t.path().join("missing")), None);
    }

    #[test]
    fn room_up_keeps_the_least_level() {
        let t = tree(&[
            ("", "max\n", "1\n"),
            ("a", "1000\n", "100\n"),
            ("a/b", "500\n", "400\n"),
            ("a/b/c", "5000\n", "1\n"),
        ]);
        assert_eq!(room_up(t.path(), "/a/b/c"), Some(100));
        assert_eq!(room_up(t.path(), "/a"), Some(900));
        assert_eq!(room_up(t.path(), "/"), None);
    }

    #[test]
    fn room_up_refuses_bad_paths() {
        let t = tree(&[("a", "1000\n", "1\n")]);
        assert_eq!(room_up(t.path(), "/a/../a"), None);
        assert_eq!(room_up(t.path(), "a"), None);
    }

    #[test]
    fn left_does_not_exceed_this_host() {
        if let (Some(l), Some(a)) =
            (left(), std::fs::read_to_string("/proc/meminfo").ok().and_then(|t| meminfo(&t).available))
        {
            assert!(l <= a + (1 << 30));
        }
    }
}
