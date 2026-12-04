//! The nested user and mount namespace of the payload (PodUtils/podvm#695,
//! PodUtils/podrunner#378).
//!
//! The kernel locks the flags of a mount (`MNT_LOCK_READONLY`, the locks of
//! `nosuid`, `nodev`, `noexec` and of the atime flags) and each mount under
//! the root (`MNT_LOCKED`) only when it copies a mount namespace into a user
//! namespace with less privilege. A payload that is uid 0 of the user
//! namespace that made the mounts of the rung holds `CAP_SYS_ADMIN` over
//! them: it can remount a `:ro` volume writable, clear `nosuid` of `/proc`,
//! give a tmpfs of the plan another size, and unmount a volume. So on each
//! entry of the namespace rung where the payload is uid 0 (the user
//! namespace of the rung, uid 0 of a user namespace of the caller, and host
//! root), the child makes a nested user namespace after the change of root,
//! then a mount namespace in it: the copy locks each mount, and the payload
//! holds no capability over the namespace of the mounts or over the
//! superblock of a tmpfs.
//!
//! The maps are the identity of each line of the maps of the outer
//! namespace, so each id stays the same and the payload stays uid 0 of its
//! namespace. The kernel takes a map of one id from the process itself
//! (with `deny` in `setgroups`); a map of more ids needs `CAP_SETUID` in the
//! outer namespace, so the parent of the fork writes it, which stays there.
//! `setgroups` then stays as it is. Where the user namespace of the rung
//! is the identity of a host root (`ns_user::rung_maps`), the parent is in
//! the initial namespace and the kernel refuses its write: a fork of the
//! child in the namespace of the rung writes the identity ([`by_fork`]).
//! With ids of the plan
//! ([`Plan::userns_ids`]), a caller that is uid 0 of a user namespace that
//! is not the initial one gets the map `<uid> 0 1` instead (`ns_user`).
//!
//! For host root the payload loses each capability of the initial user
//! namespace: it cannot load a module, set the clock, open a raw socket or
//! bind a port under 1024 in the network namespace of the host (call C990
//! of `docs/decisions.md`).

use std::io::Write as _;

use pod_core::Class;
use pod_hostprobe::sys::{self, Errno};
use pod_hostprobe::userns::{Maps, Step};

use crate::entry::NsEntry;
use crate::ns_user::{
    NS_NESTED_GID_MAP_STEP, NS_NESTED_SETGROUPS_STEP, NS_NESTED_UID_MAP_STEP, NS_NESTED_USER_STEP, nested_ids,
    userns_ids,
};
use crate::{Error, Plan, Result};

/// `unshare(CLONE_NEWUSER)` of the nested namespace of host root: a setup
/// step of the rung. A host that gives root no user namespace keeps the
/// rung's fallback to chroot, which refuses a plan with a mount.
pub const NS_LOCK_USER_STEP: u8 = 58;
/// `unshare(CLONE_NEWNS)` in the nested user namespace.
pub const NS_NESTED_NS_STEP: u8 = 59;
/// The parent did not write the maps: its `/proc` is not the proc of its
/// PID namespace, so `/proc/PID` would name another process.
pub const NS_LOCK_PROC_STEP: u8 = 72;

/// The nested namespace of one fork, built before it.
pub(crate) struct Nested {
    /// The maps that the child writes itself, or `None` where the parent
    /// writes them ([`Nested::parent_lines`]).
    child: Option<Maps>,
    /// A fork of the child writes `child`, not the child: the maps need
    /// privilege in the namespace of the child.
    fork: bool,
    /// The lines of `uid_map` and of `gid_map` that the parent writes.
    pub(crate) parent_lines: Option<(Vec<u8>, Vec<u8>)>,
    /// A mount namespace after the maps: each entry of the namespace rung.
    mount: bool,
    /// The caller is host root: a refused unshare is a setup step.
    host_root: bool,
    /// The maps are the ids of the plan, not the identity of the lock.
    ids: bool,
    /// No namespace: the namespace of the child maps the ids of the plan,
    /// and the child changes to them before the exec (`caps::apply`).
    pub(crate) drop: Option<(u32, u32)>,
}

/// The step of the nested user namespace that a byte names.
pub(crate) fn nested_step(byte: u8) -> Option<Step> {
    match byte {
        NS_NESTED_USER_STEP | NS_LOCK_USER_STEP => Some(Step::Unshare),
        NS_NESTED_SETGROUPS_STEP => Some(Step::Setgroups),
        NS_NESTED_UID_MAP_STEP => Some(Step::UidMap),
        NS_NESTED_GID_MAP_STEP => Some(Step::GidMap),
        _ => None,
    }
}

/// The name of a step byte of this module, for [`crate::ns_setup_step`]:
/// only the setup step.
pub(crate) fn step_name(byte: u8) -> Option<&'static str> {
    (byte == NS_LOCK_USER_STEP).then_some("unshare(CLONE_NEWUSER) of the nested user namespace of host root")
}

/// The fields of each line of a map (`inside outside count`), or `None`
/// where a line is not three numbers.
pub(crate) fn map_lines(map: &str) -> Option<Vec<(u32, u32, u32)>> {
    let line = |l: &str| {
        let w: Vec<u32> = l.split_whitespace().map(|w| w.parse().ok()).collect::<Option<_>>()?;
        <[u32; 3]>::try_from(w).ok().map(|[a, b, c]| (a, b, c))
    };
    map.lines().filter(|l| !l.trim().is_empty()).map(line).collect::<Option<Vec<_>>>().filter(|v| !v.is_empty())
}

/// The identity of each line of `map`: `inside inside count`.
pub(crate) fn identity(lines: &[(u32, u32, u32)]) -> Vec<u8> {
    lines.iter().map(|(a, _, c)| format!("{a} {a} {c}\n")).collect::<String>().into_bytes()
}

/// The ids inside of a map of one line of one id, or `None`.
fn one_id(lines: &[(u32, u32, u32)]) -> Option<u32> {
    match lines {
        [(a, _, 1)] => Some(*a),
        _ => None,
    }
}

/// The lock of a caller of the effective ids `ids` with the maps `uid_map`
/// and `gid_map` of its user namespace: the child writes the map of one
/// id where it holds that id, else the parent writes the identity.
pub(crate) fn lock(ids: (u32, u32), uid_map: &str, gid_map: &str) -> Result<Nested> {
    let unread = |what: &str| {
        Error::runtime(
            Class::Unavailable,
            format!("the lock of the mounts of the rung: /proc/self/{what} does not read as a map"),
        )
    };
    let uids = map_lines(uid_map).ok_or_else(|| unread("uid_map"))?;
    let gids = map_lines(gid_map).ok_or_else(|| unread("gid_map"))?;
    let host_root = pod_hostprobe::userns::is_initial_map(uid_map);
    let child = match (one_id(&uids), one_id(&gids)) {
        (Some(u), Some(g)) if (u, g) == ids => Some(Maps::with_inside(ids, ids.0, ids.1)),
        _ => None,
    };
    let parent_lines = child.is_none().then(|| (identity(&uids), identity(&gids)));
    Ok(Nested { child, fork: false, parent_lines, mount: true, host_root, ids: false, drop: None })
}

/// The nested namespace of `plan` on an entry, built before the fork, or
/// `None`. A join takes none (the namespaces of the run hold), nor the
/// entry with no chroot. The namespace rung takes the lock where its
/// payload is uid 0; a chroot rung of uid 0 of a user namespace that is
/// not the initial one takes the ids of the plan, with no mount namespace.
pub(crate) fn nested_for(plan: &Plan, ns: Option<&NsEntry<'_>>, userland: bool) -> Result<Option<Nested>> {
    if userland || matches!(ns, Some(NsEntry::Join(..))) {
        return Ok(None);
    }
    let read = |name: &str| std::fs::read_to_string(format!("/proc/self/{name}"));
    let own = matches!(ns, Some(NsEntry::Own(_)));
    // The user namespace of the rung maps the caller to the ids of the
    // plan: a payload of uid 0 there takes the lock with a map of one id.
    // The identity of a host root takes the identity again (T-1925).
    if let Some(NsEntry::Own(m)) = ns
        && let Some(user) = &m.user
    {
        let ids = userns_ids(plan)?;
        if user.tools().is_some() {
            return Ok(Some(of_range(user, ids)));
        }
        let (child, fork) = match user.needs_privilege() {
            true => (Maps::identity(), true),
            false => (Maps::with_inside(ids, ids.0, ids.1), false),
        };
        let lock = Nested {
            child: Some(child),
            fork,
            parent_lines: None,
            mount: true,
            host_root: false,
            ids: false,
            drop: None,
        };
        return Ok((ids.0 == 0).then_some(lock));
    }
    // Ids that the kernel cannot map are refused for each caller, not only
    // for uid 0.
    let ids = plan.userns_ids.map(|_| userns_ids(plan)).transpose()?;
    let euid = unsafe { sys::syscall6(sys::SYS_GETEUID, 0, 0, 0, 0, 0, 0) } as u32;
    if euid != 0 {
        return Ok(None);
    }
    // The ids of the plan for uid 0 of a user namespace that is not the
    // initial one; host root keeps its ids (T-791).
    if let Some(ids) = nested_ids(ids, euid, || read("uid_map"))? {
        // The namespace of the caller maps the ids: no nested namespace.
        let drop = crate::ns_user::maps_ids(ids, &read).then_some(ids);
        let maps = Maps::of_caller_inside(ids);
        let nested = Nested {
            child: Some(maps),
            fork: false,
            parent_lines: None,
            mount: own,
            host_root: false,
            ids: true,
            drop,
        };
        return Ok(Some(nested));
    }
    if !own {
        return Ok(None);
    }
    let egid = unsafe { sys::syscall6(sys::SYS_GETEGID, 0, 0, 0, 0, 0, 0) } as u32;
    let unread = |e: std::io::Error| {
        let what = format!("the lock of the mounts of the rung: the maps of this process cannot be read ({e})");
        Error::runtime(Class::Unavailable, what)
    };
    let uid_map = read("uid_map").map_err(unread)?;
    let gid_map = read("gid_map").map_err(unread)?;
    lock((0, egid), &uid_map, &gid_map).map(Some)
}

/// The nested namespace where the user namespace of the rung maps the
/// subordinate range of the caller (`ns_subid`): the lock with the
/// identity of the lines of the range, which a fork of the child writes,
/// for a payload of uid 0; else no namespace, and the child changes to the
/// ids, which the range holds.
fn of_range(user: &Maps, ids: (u32, u32)) -> Nested {
    let ident = |line: &[u8]| map_lines(&String::from_utf8_lossy(line)).map(|l| identity(&l)).unwrap_or_default();
    let child = Maps::of_lines(ident(user.uid_line()), ident(user.gid_line()));
    let drop = (ids.0 != 0).then_some(ids);
    Nested { child: Some(child), fork: true, parent_lines: None, mount: true, host_root: false, ids: false, drop }
}

/// Is the payload of the chroot rung for `plan` uid 0: the effective uid
/// of the caller is 0, and the plan gives no other uid for a user
/// namespace that is not the initial one? Such a payload refuses the
/// fallback of the namespace rung (T-1637).
pub(crate) fn chroot_payload_is_root(plan: &Plan) -> Result<bool> {
    let euid = unsafe { sys::syscall6(sys::SYS_GETEUID, 0, 0, 0, 0, 0, 0) } as u32;
    if euid != 0 {
        return Ok(false);
    }
    let ids = plan.userns_ids.map(|_| userns_ids(plan)).transpose()?;
    let nested = nested_ids(ids, euid, || std::fs::read_to_string("/proc/self/uid_map"))?;
    Ok(nested.is_none_or(|(u, _)| u == 0))
}

impl Nested {
    /// The byte after the step and the errno of a refusal: 0 for the ids
    /// of the plan, 1 for the lock ([`failure`]).
    pub(crate) fn at(&self) -> u8 {
        u8::from(!self.ids)
    }

    /// In the child, after the change of root and before the working
    /// directory: the user namespace, its maps, then the mount namespace.
    /// `proc_self` is a descriptor of `/proc/self` opened before the change
    /// of root; `pipes` go to the parent where it writes the maps.
    /// Async-signal-safe.
    pub(crate) fn enter(&self, proc_self: i64, pipes: &Pipes) -> std::result::Result<(), (u8, Errno)> {
        if self.drop.is_some() {
            return Ok(());
        }
        let unshare = if self.host_root { NS_LOCK_USER_STEP } else { NS_NESTED_USER_STEP };
        match &self.child {
            // The fork makes its copy before the unshare, so it stays in
            // the namespace of the child.
            Some(maps) if self.fork => by_fork::enter(proc_self, maps, unshare)?,
            Some(maps) => {
                sys::unshare(sys::CLONE_NEWUSER).map_err(|e| (unshare, e))?;
                pod_hostprobe::userns::write_maps_at(proc_self, maps).map_err(|(step, e)| (nested_byte(step), e))?
            }
            None => {
                sys::unshare(sys::CLONE_NEWUSER).map_err(|e| (unshare, e))?;
                pipes.ask(NS_NESTED_UID_MAP_STEP)?
            }
        }
        if self.mount {
            sys::unshare(sys::CLONE_NEWNS).map_err(|e| (NS_NESTED_NS_STEP, e))?;
        }
        Ok(())
    }
}

/// The step byte of a refused write of the maps of the nested namespace.
fn nested_byte(step: Step) -> u8 {
    match step {
        Step::Unshare => NS_NESTED_USER_STEP,
        Step::Setgroups => NS_NESTED_SETGROUPS_STEP,
        Step::UidMap => NS_NESTED_UID_MAP_STEP,
        Step::GidMap => NS_NESTED_GID_MAP_STEP,
    }
}

/// Ask the writer of the maps on `ask` and read its answer on `answer`:
/// one byte goes; three come back, the step and the errno, or a zero
/// step. A signal can stop either call before it moved a byte: try it
/// again. `step` names a refused call of the pipes. Async-signal-safe.
fn ask_writer(ask: i64, answer: i64, step: u8) -> std::result::Result<(), (u8, Errno)> {
    retry(|| sys::write(ask, &[1])).map_err(|e| (step, e))?;
    let mut got = [0u8; 3];
    match retry(|| sys::read(answer, &mut got)) {
        Ok(3) if got[0] == 0 => Ok(()),
        Ok(3) => Err((got[0], Errno(i32::from(got[1]) | (i32::from(got[2]) << 8)))),
        Ok(_) => Err((step, sys::EIO)),
        Err(e) => Err((step, e)),
    }
}

/// `call` again while it fails with `EINTR`. Async-signal-safe.
fn retry(mut call: impl FnMut() -> sys::Sysres) -> sys::Sysres {
    loop {
        match call() {
            Err(e) if e == sys::EINTR => continue,
            r => return r,
        }
    }
}

/// The maps that the parent writes into the child: the lines of
/// `uid_map` and of `gid_map`, and whether they are of the user namespace
/// of the rung (`ns_user`) or of the nested one. One fork has one of them
/// at most: where the rung's need the parent, a fork of the child writes
/// the nested ones ([`by_fork`]).
pub(crate) struct Served<'a> {
    pub(crate) lines: (&'a [u8], &'a [u8]),
    pub(crate) rung: bool,
    /// `newuidmap` and `newgidmap` write the lines (`ns_subid`).
    pub(crate) tools: Option<&'a [std::path::PathBuf; 2]>,
}

impl<'a> Served<'a> {
    /// The maps of the user namespace of the rung of `ns` where they need
    /// privilege, else the lines of `nested` that the parent writes.
    pub(crate) fn of(ns: Option<&'a NsEntry<'_>>, nested: Option<&'a Nested>) -> Option<Served<'a>> {
        if let Some(NsEntry::Own(m)) = ns
            && let Some(user) = m.user.as_ref().filter(|u| u.needs_privilege())
        {
            return Some(Served { lines: (user.uid_line(), user.gid_line()), rung: true, tools: user.tools() });
        }
        let lines = nested?.parent_lines.as_ref()?;
        Some(Served { lines: (&lines.0, &lines.1), rung: false, tools: None })
    }
}

/// The two pipes between the child and the parent where the parent writes
/// the maps: the read end of the ask, its write end, the read end of the
/// answer and its write end. `None` where the child writes them.
pub(crate) struct Pipes(Option<[i64; 4]>);

impl Pipes {
    /// The pipes for `served`, made before the fork, clear of the passed
    /// descriptors.
    pub(crate) fn of(plan: &Plan, served: Option<&Served<'_>>) -> Result<Pipes> {
        if served.is_none() {
            return Ok(Pipes(None));
        }
        let mut fds = [-1i64; 4];
        let mut out = Ok(());
        for at in [0, 2] {
            let mut p = [0i32; 2];
            if let Err(e) = sys::pipe2(&mut p, sys::O_CLOEXEC) {
                out = Err(crate::errno_failure("pipe2 for the maps of the nested user namespace failed", e));
                break;
            }
            for (i, fd) in p.into_iter().enumerate() {
                match crate::pass_clear::clear_of_passes(plan, i64::from(fd)) {
                    Ok(fd) => fds[at + i] = fd,
                    Err(e) => out = Err(e),
                }
            }
        }
        if out.is_err() {
            for fd in fds.into_iter().filter(|fd| *fd >= 0) {
                let _ = sys::close(fd);
            }
        }
        out.map(|()| Pipes(Some(fds)))
    }

    /// Close the ends of the parent: in the child first, and in the parent
    /// after its answer.
    pub(crate) fn close_parent_ends(&self) {
        if let Some([ask, _, _, answer]) = self.0 {
            let _ = (sys::close(ask), sys::close(answer));
        }
    }

    /// Close the ends of the child: in the parent after the fork, and in
    /// the child after the maps.
    pub(crate) fn close_child_ends(&self) {
        if let Some([_, ask, answer, _]) = self.0 {
            let _ = (sys::close(ask), sys::close(answer));
        }
    }

    /// In the child: ask the parent for its maps, after the unshare.
    /// `step` names a refused call of the pipes. Async-signal-safe.
    pub(crate) fn ask(&self, step: u8) -> std::result::Result<(), (u8, Errno)> {
        let (ask, answer) = self.0.map_or((-1, -1), |[_, ask, answer, _]| (ask, answer));
        ask_writer(ask, answer, step)
    }

    /// In the parent, after the fork: the maps of the child `pid` where the
    /// parent writes them ([`serve`]).
    pub(crate) fn serve(&self, served: Option<&Served<'_>>, pid: i64) {
        if let (Some([ask, _, _, answer]), Some(served)) = (self.0, served) {
            serve(served, pid, ask, answer);
        }
    }
}

/// In the parent, after the fork, where it writes the maps: wait for the
/// ask of the child `pid` on `ask`, write the lines into its maps, and
/// give the answer on `answer`. An end of file on `ask` is a child that
/// stopped before it asked: nothing to write.
fn serve(served: &Served<'_>, pid: i64, ask: i64, answer: i64) {
    let lines = served.lines;
    // A refusal names the map of the rung's user namespace, a setup step
    // of the rung, or of the nested one.
    let (uid_step, gid_step, proc_step) = match served.rung {
        true => (crate::ns_user::NS_UID_MAP_STEP, crate::ns_user::NS_GID_MAP_STEP, crate::ns_user::NS_UID_MAP_STEP),
        false => (NS_NESTED_UID_MAP_STEP, NS_NESTED_GID_MAP_STEP, NS_LOCK_PROC_STEP),
    };
    let mut b = [0u8; 1];
    let asked = loop {
        match sys::read(ask, &mut b) {
            Ok(n) => break n == 1,
            Err(e) if e == sys::EINTR => continue,
            Err(_) => break false,
        }
    };
    if !asked {
        return;
    }
    // The child is a pid of the PID namespace of this process: only a proc
    // of that namespace names it (`ns_proc_bind::host_proc`).
    let ours = sys::readlink(&sys::CBuf::new("/proc/self").expect("a literal"))
        .is_ok_and(|link| crate::proc_of_this_pid_namespace(&link, sys::getpid()));
    let write = |name: &str, bytes: &[u8]| -> std::io::Result<()> {
        if !ours {
            return Err(std::io::Error::from_raw_os_error(sys::EXDEV.0));
        }
        let mut f = std::fs::OpenOptions::new().write(true).open(format!("/proc/{pid}/{name}"))?;
        // The kernel takes a map in one write only.
        match f.write(bytes)? {
            n if n == bytes.len() => Ok(()),
            _ => Err(std::io::Error::from_raw_os_error(sys::EIO.0)),
        }
    };
    let errno = |e: std::io::Error| Errno(e.raw_os_error().unwrap_or(sys::EIO.0));
    let by_files = || match write("uid_map", lines.0) {
        Err(_) if !ours => (proc_step, sys::EXDEV),
        Err(e) => (uid_step, errno(e)),
        Ok(()) => match write("gid_map", lines.1) {
            Err(e) => (gid_step, errno(e)),
            Ok(()) => (0, Errno(0)),
        },
    };
    let (step, e) = match served.tools {
        Some(_) if !ours => (proc_step, sys::EXDEV),
        Some(tools) => crate::ns_subid::write(tools, pid, lines)
            .map_or_else(|e| (crate::ns_subid::NS_SUBID_STEP, e), |()| (0, Errno(0))),
        None => by_files(),
    };
    answer_with_no_sigpipe(answer, &[step, (e.0 & 0xff) as u8, ((e.0 >> 8) & 0xff) as u8]);
}

/// Write `bytes` to the pipe `answer` with SIGPIPE blocked in this thread:
/// a child that ended after its ask closed the read end, and the write
/// then raises SIGPIPE, which ends a caller that did not ignore it. A
/// SIGPIPE that the write raised is taken back before the mask returns.
fn answer_with_no_sigpipe(answer: i64, bytes: &[u8]) {
    let pipe = sys::sigbit(sys::SIGPIPE);
    let mut old = 0u64;
    let blocked = sys::sigblock(pipe, &mut old).is_ok();
    let wrote = retry(|| sys::write(answer, bytes));
    if blocked && old & pipe == 0 {
        // The kernel queues a blocked SIGPIPE also where its action is to
        // ignore it; read it from a signalfd of this thread.
        if wrote == Err(sys::EPIPE)
            && let Ok(fd) = sys::signalfd(pipe)
        {
            let mut info = [0u8; 128];
            let _ = sys::read(fd, &mut info);
            let _ = sys::close(fd);
        }
        let _ = sys::sigrestore(old);
    }
}

/// The refusal of a step of the nested namespace, or `None` where `byte`
/// is another step or the setup step of host root. `at` is
/// [`Nested::at`]: the ids of the plan, or the lock.
pub(crate) fn failure(plan: &Plan, byte: u8, errno: Errno, at: u8) -> Option<Error> {
    let call = match byte {
        NS_NESTED_NS_STEP => "unshare(CLONE_NEWNS)",
        NS_LOCK_PROC_STEP => {
            "the write of its maps through /proc/PID (the /proc of the caller is not the proc of its PID namespace)"
        }
        NS_LOCK_USER_STEP => return None,
        _ => nested_step(byte)?.name(),
    };
    let need = match plan.userns_ids {
        Some((u, g)) if at == 0 => format!(
            "the ids {u}:{g} of the plan need a nested user namespace (the caller is uid 0 of a user namespace \
             that is not the initial one)"
        ),
        _ => {
            "the payload of uid 0 needs a nested user namespace that locks the mounts of the namespace rung".to_string()
        }
    };
    Some(Error::runtime(
        crate::errno_class(errno),
        format!("{need}, and {call} failed with {} ({}); the payload did not run", errno.name(), errno.0),
    ))
}

mod by_fork;

#[cfg(test)]
mod tests;
