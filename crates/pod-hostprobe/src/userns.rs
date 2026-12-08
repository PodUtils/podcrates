//! The user namespace of a caller with no capabilities, as `unshare -Ur`
//! makes it: `unshare(CLONE_NEWUSER)`, then `deny` into
//! `/proc/self/setgroups`, then a map of one line in `uid_map` and in
//! `gid_map` (the id of the caller to 0, or to the ids that the caller
//! names: [`Maps::with_inside`]). In that namespace the process holds each
//! capability, whatever its id inside, so a mount namespace that it makes
//! after this takes mounts. [`Maps::identity`] maps each id to itself: a
//! holder of `CAP_SETUID` and `CAP_SETGID` in the parent namespace writes
//! it, not the process itself.
//!
//! The namespace rung of `pod-enter` and the probe leg
//! [`crate::probes::USERNS_LEG`] call [`enter`], so the two cannot drift
//! into different sequences. [`Maps`] is built before a fork, and [`enter`]
//! does only system calls on it: it is async-signal-safe.

use crate::sys::{self, CBuf, Errno};

/// The call of the sequence that the kernel refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Unshare,
    Setgroups,
    UidMap,
    GidMap,
}

impl Step {
    /// The name of the call, for a fallback line and for a probe row.
    pub fn name(self) -> &'static str {
        match self {
            Step::Unshare => "unshare(CLONE_NEWUSER)",
            Step::Setgroups => "writing deny to /proc/self/setgroups",
            Step::UidMap => "writing /proc/self/uid_map",
            Step::GidMap => "writing /proc/self/gid_map",
        }
    }
}

/// The paths and the lines of the maps, built before the fork.
pub struct Maps {
    setgroups: CBuf,
    uid_map: CBuf,
    gid_map: CBuf,
    /// The same three files by name, under a descriptor of `/proc/self`
    /// ([`write_maps_at`]).
    names: [CBuf; 3],
    uid_line: Vec<u8>,
    gid_line: Vec<u8>,
    /// `deny` goes into `setgroups` before the maps: the kernel needs it for
    /// a map that the process writes itself.
    deny: bool,
    /// `newuidmap` and `newgidmap`, where they write the maps
    /// ([`Maps::of_range`]).
    tools: Option<[std::path::PathBuf; 2]>,
}

/// One line of a map: `<inside> <id> 1`, the id `id` of the parent
/// namespace to the id `inside`. The kernel takes one line with no
/// capability in the parent namespace only where `id` is the effective id
/// of the writer; `inside` can be each id but `u32::MAX`.
pub fn map_line(inside: u32, id: u32) -> String {
    format!("{inside} {id} 1\n")
}

impl Maps {
    /// The maps of `uid` and `gid` to 0.
    pub fn new(uid: u32, gid: u32) -> Maps {
        Maps::with_inside((0, 0), uid, gid)
    }

    /// The maps of `uid` and `gid` to the uid and the gid of `inside`.
    pub fn with_inside(inside: (u32, u32), uid: u32, gid: u32) -> Maps {
        let c = |s: &str| CBuf::new(s).expect("a literal path has no NUL");
        Maps {
            setgroups: c("/proc/self/setgroups"),
            uid_map: c("/proc/self/uid_map"),
            gid_map: c("/proc/self/gid_map"),
            names: [c("setgroups"), c("uid_map"), c("gid_map")],
            uid_line: map_line(inside.0, uid).into_bytes(),
            gid_line: map_line(inside.1, gid).into_bytes(),
            deny: true,
            tools: None,
        }
    }

    /// Maps of the lines `uid_line` and `gid_line` (`inside outside count`,
    /// one for each line) that a holder of `CAP_SETUID` and `CAP_SETGID` in
    /// the parent namespace writes ([`Maps::needs_privilege`]). `setgroups`
    /// stays `allow`.
    pub fn of_lines(uid_line: Vec<u8>, gid_line: Vec<u8>) -> Maps {
        Maps { uid_line, gid_line, deny: false, ..Maps::new(0, 0) }
    }

    /// The maps of the user `uid` and `gid` to 0 and of its subordinate
    /// ranges from 1 (`0 UID 1` and `1 START COUNT`), which the setuid
    /// tools `newuidmap` and `newgidmap` (`tools`) write
    /// ([`crate::subid`]).
    pub fn of_range(ids: (u32, u32), ranges: [crate::subid::Range; 2], tools: [std::path::PathBuf; 2]) -> Maps {
        let lines = |id: u32, r: crate::subid::Range| format!("0 {id} 1\n1 {} {}\n", r.start, r.count).into_bytes();
        Maps { tools: Some(tools), ..Maps::of_lines(lines(ids.0, ranges[0]), lines(ids.1, ranges[1])) }
    }

    /// The tools that write the maps ([`Maps::of_range`]), or `None`.
    pub fn tools(&self) -> Option<&[std::path::PathBuf; 2]> {
        self.tools.as_ref()
    }

    /// The identity of each id, `0 0 4294967295` for the uid and the gid.
    /// The kernel takes it only from a holder of `CAP_SETUID` and
    /// `CAP_SETGID` in the parent namespace ([`Maps::needs_privilege`]).
    /// `setgroups` stays `allow`, so a payload of uid 0 can change its
    /// groups.
    pub fn identity() -> Maps {
        let full = format!("0 0 {}\n", u32::MAX).into_bytes();
        Maps::of_lines(full.clone(), full)
    }

    /// Does the kernel take these maps only from a holder of `CAP_SETUID`
    /// and `CAP_SETGID` in the parent namespace? The maps of one id
    /// ([`Maps::new`]) the process writes itself.
    pub fn needs_privilege(&self) -> bool {
        !self.deny
    }

    /// The maps of the effective ids of this process to 0: the probe legs.
    pub fn of_caller() -> Maps {
        Maps::of_caller_inside((0, 0))
    }

    /// The maps of the effective ids of this process to the uid and the gid
    /// of `inside`: the namespace rung of `pod-enter`.
    pub fn of_caller_inside(inside: (u32, u32)) -> Maps {
        let id = |nr| unsafe { sys::sys(nr, [0; 6]) }.map_or(0, |n| n as u32);
        Maps::with_inside(inside, id(sys::SYS_GETEUID), id(sys::SYS_GETEGID))
    }

    /// The line of `uid_map`.
    pub fn uid_line(&self) -> &[u8] {
        &self.uid_line
    }

    /// The line of `gid_map`.
    pub fn gid_line(&self) -> &[u8] {
        &self.gid_line
    }
}

/// Is `uid_map` (the text of `/proc/self/uid_map`) the map of the initial
/// user namespace: one line `0 0 4294967295`? Each other map is the map of
/// a user namespace that a process made, also a full map that a runtime
/// wrote: the kernel gives the initial namespace alone each id.
pub fn is_initial_map(uid_map: &str) -> bool {
    let mut lines = uid_map.lines().filter(|l| !l.trim().is_empty());
    let first = lines.next().map(|l| l.split_whitespace().collect::<Vec<_>>());
    first.as_deref() == Some(&["0", "0", "4294967295"][..]) && lines.next().is_none()
}

/// Does `map` (the text of a `uid_map` or a `gid_map`) map the id `id` of
/// its namespace? A line is `inside outside count`; a line that does not
/// read maps no id.
pub fn maps_id(map: &str, id: u32) -> bool {
    map.lines().any(|l| {
        let w: Vec<u64> = l.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        matches!(w[..], [inside, _, count] if (inside..inside + count).contains(&u64::from(id)))
    })
}

/// Write `bytes` into the file at `path` under the directory `dir` in one
/// `write(2)`: the kernel takes a map in one write only. No allocation.
fn write_file_at(dir: i64, path: &CBuf, bytes: &[u8]) -> Result<(), Errno> {
    let fd = sys::openat(dir, path, sys::O_WRONLY | sys::O_CLOEXEC, 0)?;
    let n = sys::write(fd, bytes);
    let _ = sys::close(fd);
    match n {
        Ok(n) if n as usize == bytes.len() => Ok(()),
        Ok(_) => Err(sys::EIO),
        Err(e) => Err(e),
    }
}

/// Enter a new user namespace and map the caller in it by `m`. The process
/// must have one thread: the kernel refuses `CLONE_NEWUSER` to a process
/// with more (`EINVAL`). Async-signal-safe.
pub fn enter(m: &Maps) -> Result<(), (Step, Errno)> {
    sys::unshare(sys::CLONE_NEWUSER).map_err(|e| (Step::Unshare, e))?;
    write_maps(m)
}

/// Map the caller by `m` in the user namespace that it is in: the second
/// half of [`enter`], for a child that `clone(CLONE_NEWUSER)` made. The
/// clone makes the user namespace first, so it owns each other namespace
/// of the same call. Async-signal-safe.
pub fn write_maps(m: &Maps) -> Result<(), (Step, Errno)> {
    write_three(sys::AT_FDCWD as i64, [&m.setgroups, &m.uid_map, &m.gid_map], m)
}

/// [`write_maps`] through `proc_self`, a descriptor of `/proc/self` that
/// the process opened before it changed its root: a process whose root
/// holds no `/proc` writes its maps through it. The kernel opens a map of
/// the user namespace that the process is in at the time of the open, so
/// a descriptor of the directory serves a user namespace made after it.
/// Async-signal-safe.
pub fn write_maps_at(proc_self: i64, m: &Maps) -> Result<(), (Step, Errno)> {
    let [setgroups, uid_map, gid_map] = &m.names;
    write_three(proc_self, [setgroups, uid_map, gid_map], m)
}

/// `deny` into `setgroups`, then the two maps, each under `dir`.
fn write_three(dir: i64, [setgroups, uid_map, gid_map]: [&CBuf; 3], m: &Maps) -> Result<(), (Step, Errno)> {
    // A kernel before 3.19 has no `setgroups` file, and takes the map of
    // the group with no `deny`.
    match if m.deny { write_file_at(dir, setgroups, b"deny") } else { Ok(()) } {
        Ok(()) | Err(sys::ENOENT) => {}
        Err(e) => return Err((Step::Setgroups, e)),
    }
    write_file_at(dir, uid_map, &m.uid_line).map_err(|e| (Step::UidMap, e))?;
    write_file_at(dir, gid_map, &m.gid_line).map_err(|e| (Step::GidMap, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_is_one_line_of_the_id_to_0() {
        assert_eq!(map_line(0, 1000), "0 1000 1\n");
        let m = Maps::new(1000, 100);
        assert_eq!(m.uid_line(), b"0 1000 1\n");
        assert_eq!(m.gid_line(), b"0 100 1\n");
    }

    /// The ids inside come first, then the ids of the caller, one each.
    #[test]
    fn a_map_with_ids_inside_names_them_first() {
        assert_eq!(map_line(1001, 1000), "1001 1000 1\n");
        let m = Maps::with_inside((1001, 1002), 1000, 100);
        assert_eq!(m.uid_line(), b"1001 1000 1\n");
        assert_eq!(m.gid_line(), b"1002 100 1\n");
        let zero = Maps::with_inside((0, 0), 1000, 100);
        let new = Maps::new(1000, 100);
        assert_eq!((zero.uid_line(), zero.gid_line()), (new.uid_line(), new.gid_line()));
    }

    #[test]
    fn the_maps_of_the_caller_are_its_effective_ids() {
        let euid = unsafe { sys::sys(sys::SYS_GETEUID, [0; 6]) }.expect("geteuid") as u32;
        let egid = unsafe { sys::sys(sys::SYS_GETEGID, [0; 6]) }.expect("getegid") as u32;
        let m = Maps::of_caller();
        assert_eq!(m.uid_line(), map_line(0, euid).as_bytes());
        assert_eq!(m.gid_line(), map_line(0, egid).as_bytes());
        let m = Maps::of_caller_inside((1001, 1001));
        assert_eq!(m.uid_line(), map_line(1001, euid).as_bytes());
        assert_eq!(m.gid_line(), map_line(1001, egid).as_bytes());
    }

    /// The identity maps the full range of ids from 0, and only it needs a
    /// writer with privilege.
    #[test]
    fn the_identity_maps_each_id_to_itself() {
        let m = Maps::identity();
        assert_eq!((m.uid_line(), m.gid_line()), (&b"0 0 4294967295\n"[..], &b"0 0 4294967295\n"[..]));
        assert!(is_initial_map(std::str::from_utf8(m.uid_line()).unwrap()));
        assert!(m.needs_privilege());
        assert!(!Maps::new(1000, 100).needs_privilege() && !Maps::of_caller_inside((1, 1)).needs_privilege());
    }

    #[test]
    fn the_subid_maps_are_the_caller_to_0_and_its_range_from_1() {
        use crate::subid::Range;
        let tools = [std::path::PathBuf::from("/u/newuidmap"), std::path::PathBuf::from("/u/newgidmap")];
        let ranges = [Range { start: 100000, count: 65536 }, Range { start: 200000, count: 1000 }];
        let m = Maps::of_range((1000, 1001), ranges, tools.clone());
        assert_eq!(m.uid_line(), b"0 1000 1\n1 100000 65536\n");
        assert_eq!(m.gid_line(), b"0 1001 1\n1 200000 1000\n");
        assert!(m.needs_privilege(), "the tools write the maps, with setgroups allow");
        assert_eq!(m.tools(), Some(&tools));
        assert_eq!(Maps::identity().tools(), None);
    }

    /// The kernel writes each field in a width of 10; only one line of the
    /// full range from 0 is the initial namespace.
    #[test]
    fn only_the_full_map_from_0_is_the_initial_namespace() {
        assert!(is_initial_map("         0          0 4294967295\n"));
        assert!(is_initial_map("0 0 4294967295"));
        for other in
            ["         0       1000          1\n", "0 0 4294967294\n", "0 0 4294967295\n1 1 1\n", "1001 0 1\n", ""]
        {
            assert!(!is_initial_map(other), "{other:?}");
        }
    }

    /// A map of a container of 65536 ids has no id 65536; the initial map
    /// and a second line do.
    #[test]
    fn an_id_is_mapped_only_inside_a_line_of_the_map() {
        let incus = "         0    1262144      65536\n";
        assert!(maps_id(incus, 0) && maps_id(incus, 65535));
        assert!(!maps_id(incus, 65536) && !maps_id(incus, 100_000));
        assert!(maps_id("0 0 4294967295\n", 100_000) && maps_id("0 0 4294967295\n", u32::MAX - 1));
        assert!(maps_id("0 1000 1\n100000 200000 10\n", 100_009));
        assert!(!maps_id("0 1000 1\n100000 200000 10\n", 100_010));
        assert!(!maps_id("", 0) && !maps_id("0 x 1\n", 0));
    }

    #[test]
    fn each_step_has_a_name() {
        let names: Vec<_> = [Step::Unshare, Step::Setgroups, Step::UidMap, Step::GidMap].map(Step::name).into();
        assert_eq!(names[0], "unshare(CLONE_NEWUSER)");
        assert!(names.iter().all(|n| !n.is_empty()));
        let mut d = names.clone();
        d.dedup();
        assert_eq!(d.len(), 4);
    }
}
