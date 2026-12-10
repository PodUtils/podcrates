//! What the payload will be: the argv, the environment, the working
//! directory, and the banner that says what the entry does and does not
//! do.
//!
//! docker's rules for the combination of the `Entrypoint` and the `Cmd` of
//! an image with the arguments of the caller are not obvious. They are
//! here as data, with tests, because a wrong rule runs a command that the
//! caller did not ask for, and the failure looks like a failure of the
//! image.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use pod_core::Class;
use pod_hostprobe::sys::CBuf;

use crate::names::{var_name, var_value};
use crate::{Error, Result};
use crate::{Fds, Names};

/// How the child looks for the program inside the new root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Program {
    /// The argument has a `/`, so it is a path and `PATH` is not used.
    Absolute(OsString),
    /// A bare name, to look for along `PATH`.
    OnPath(OsString),
}

/// The `/proc` of the payload on the namespace rung, where the payload is
/// in a user namespace and the ids of the payload are mapped: its kernel
/// user id is not 0. Where it is not, each value acts as `Fresh`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcMode {
    /// A fresh procfs, in the PID namespace of the plan if it has one. A
    /// refused one gives no `/proc` and the line on the standard error. The
    /// host's `/proc` is bound only where the plan has no PID namespace.
    #[default]
    Fresh,
    /// No fresh try and no PID namespace: bind the host's `/proc` with
    /// `nosuid`, `nodev` and `noexec`. The payload sees the processes of
    /// the host that its ids allow.
    Bind,
    /// A short-lived child tries a fresh procfs in the namespaces of the
    /// plan first. Where the kernel or a security module refuses it
    /// (`EPERM` or `EACCES`), the entry makes no PID namespace and binds
    /// the host's `/proc` as `Bind`. Else it acts as `Fresh`.
    Auto,
}

pub struct Plan {
    /// The argv of the payload, as bytes: `execve` takes bytes, and a word
    /// need not be UTF-8. A word with a NUL byte is refused before the fork.
    pub argv: Vec<OsString>,
    /// The environment of the payload, each entry `NAME=VALUE` as bytes, as
    /// [`Plan::argv`].
    pub env: Vec<OsString>,
    pub working_dir: String,
    pub fds: Fds,
    pub banner: String,
    /// The `PATH` along which the child looks for the program, split, as
    /// bytes: a directory need not be UTF-8.
    pub path_dirs: Vec<OsString>,
    /// The names of the caller: the entry removes the mode variables from
    /// `env` and sets the active mode variable beside the exec.
    pub names: Names,
    /// The resource limits of the payload, set in its child before the
    /// exec ([`crate::limits`]); at most [`crate::limits::MOST`].
    pub limits: Vec<crate::Limit>,
    /// `PR_SET_NO_NEW_PRIVS` in the child before the exec.
    pub no_new_privs: bool,
    /// `PR_SET_PDEATHSIG(SIGKILL)` in the child, first after the fork: the
    /// payload ends with the thread that forked it, so a supervisor that is
    /// killed leaves no payload behind. Only for a caller that forks from a
    /// thread that lives as long as the payload (the launcher of
    /// `pod-supervise`): the signal fires at the exit of that thread.
    pub die_with_parent: bool,
    /// The confinement of the payload ([`pod_confine::Spec`]): compiled
    /// before the fork, applied in the child after the limits,
    /// `no_new_privs` and the root change, as the last step before the
    /// exec. Each rung with a chroot (the chroot sequence, the namespace
    /// rung, the ladder) takes guest paths; the entry with no chroot takes
    /// host paths. A host with no Landlock refuses the entry: the payload
    /// never runs unconfined.
    pub confine: Option<pod_confine::Spec>,
    /// The host name of the payload ([`crate::uts`]): the namespace rung
    /// enters a UTS namespace and sets it before the exec. Every other entry
    /// refuses a plan with a name, and the namespace rung does not fall back
    /// to chroot with one: the payload never sees the host's name instead.
    pub hostname: Option<String>,
    /// The volumes of the payload, bound in this order on the namespace
    /// rung ([`VolumeBind`], `ns_volume`). A later volume can be under an
    /// earlier one. A join of a run binds none: the mount namespace of the
    /// run holds them. Each other entry refuses a plan with a volume, and
    /// the namespace rung does not fall back to chroot with one: the
    /// payload never runs with a volume missing.
    pub volumes: Vec<VolumeBind>,
    /// The tmpfs mounts of the payload on the namespace rung, each with a
    /// byte limit ([`TmpfsMount`], `ns_tmpfs`), mounted in this order
    /// before the volumes. A join of a run mounts none: the mount namespace
    /// of the run holds them. Each other entry refuses a plan with one, and
    /// the namespace rung does not fall back to chroot with one.
    pub tmpfs: Vec<TmpfsMount>,
    /// The uid and the gid of the payload inside the user namespace of the
    /// namespace rung (`ns_user`); `None` is 0. The one-line maps then map
    /// the effective ids of the caller to these ids: the files of the
    /// caller show as owned by them, and the `execve` of a uid that is not
    /// 0 drops each capability of the payload. A caller that is uid 0 of a
    /// user namespace that is not the initial one gets them on each entry
    /// with a chroot through a nested user namespace (`<uid> 0 1`), after
    /// the mounts; where the namespace of the caller maps each id and its
    /// `setgroups` is `allow`, the child changes to the ids with
    /// `setgroups`, `setresgid` and `setresuid` before the exec instead,
    /// with no nested namespace. Where the rung maps the subordinate range
    /// of the caller (`ns_subid`), the ids are in it and the child changes
    /// to them the same way. A host root (the initial namespace), a join of a run (the
    /// map of the run holds) and the entry with no chroot keep the ids of
    /// the caller. With no ids, a payload of uid 0 of the namespace rung
    /// gets a nested user namespace too, which locks the mounts of the rung
    /// (`ns_lock`). `u32::MAX` is refused
    /// before the fork: the kernel maps no such id.
    pub userns_ids: Option<(u32, u32)>,
    /// A mapped range for a caller that is uid 0 (`ns_range`): the namespace
    /// rung makes a user namespace although the caller holds
    /// `CAP_SYS_ADMIN`, and the parent writes `0 START COUNT` into its
    /// `uid_map` and `gid_map`. The payload is uid 0 inside and holds no id
    /// of the caller; a file of the caller shows as owned by 65534. The
    /// range must lie in the map of the caller, and [`Plan::userns_ids`]
    /// must lie in `0..COUNT`. A nested user namespace of the identity of
    /// the range locks the mounts (`ns_lock`). `None` keeps the ids of the
    /// caller. A caller that is not uid 0, a join and the entry with no
    /// chroot ignore it, and the rung does not fall back to chroot with it.
    pub userns_range: Option<pod_hostprobe::subid::Range>,
    /// A PID namespace of the payload on the namespace rung (`ns_pid`): a
    /// fresh `proc` of it on `/proc`, the payload as pid 2 under an init
    /// of the entry, and a join of the run lands in it. Each other entry
    /// refuses the plan, and the namespace rung does not fall back to
    /// chroot with it: the payload never sees the processes of the host.
    pub pid_namespace: bool,
    /// How the namespace rung gets the `/proc` of the payload when a fresh
    /// procfs is refused ([`ProcMode`]). Each other entry reads none.
    pub proc: ProcMode,
    /// The namespace rung stops a payload that gets no `/proc` (an outcome
    /// of [`crate::ProcOutcome::None`] or [`crate::ProcOutcome::NotMade`]):
    /// the child does not exec, and the entry gives a failure that names
    /// the cause, with no fallback to chroot. [`crate::proc_outcome_of`]
    /// predicts the outcome before the banner. Each other entry reads none.
    pub proc_required: bool,
    /// The command line and the name that the init of [`Plan::pid_namespace`]
    /// and the relay of a join of such a run show in `/proc/PID`, with no
    /// environment ([`crate::title`]); `None` is the product of
    /// [`Plan::names`]. Each other entry reads none.
    pub relay_title: Option<String>,
    /// A read-only root of the payload on the namespace rung (`ns_root`):
    /// the root mount is remounted read-only after each mount of the rung,
    /// and `/dev` of the tree, each volume that is not `read_only`, each
    /// tmpfs and `/tmp` stay writable. A join of a run lands on the root of
    /// the run. Each other entry refuses the plan, and the namespace rung
    /// does not fall back to chroot with it: the payload never runs on a
    /// writable root.
    pub read_only_root: bool,
    /// The qemu-user of a foreign image on the namespace rung
    /// ([`crate::Qemu`]): the child registers it in the `binfmt_misc`
    /// instance of its user namespace as `PRODUCT-qemu-NAME`, with the
    /// flags `POF`, after the user namespace and before the pivot. A caller
    /// in the initial user namespace gets a user namespace of the rung for
    /// it. A join of a run registers nothing: the instance of the run holds
    /// the registration. Each other entry refuses the plan, and the
    /// namespace rung does not fall back to chroot with it.
    pub qemu: Option<crate::Qemu>,
    /// The devpts of the payload on the namespace rung ([`PtsSource`]).
    /// `New` (the default) mounts a new devpts instance where a user
    /// namespace owns the mounts. `Caller` binds the caller's `/dev/pts`
    /// on each rung: a pty that the caller opened before the entry
    /// (`run -t`) keeps its name in the payload. A join of a run keeps the
    /// devpts of the run. Each other entry ignores it.
    pub pts: PtsSource,
    /// The file mode mask of the payload (docker gives 0o022); `None` keeps
    /// the mask of the caller. The child of each entry sets it after the
    /// setup of the tree and before the exec, so the directories and the
    /// files of the setup keep their modes. The kernel keeps the bits
    /// 0o777 of it.
    pub umask: Option<u32>,
    /// The capability sets of the payload ([`crate::CapSet`]); `None` keeps
    /// the sets of the caller. The child of each entry applies them after
    /// the root change and `no_new_privs`, before the confinement and the
    /// exec ([`crate::caps`]): each capability out of the set leaves the
    /// bounding set, the permitted and the effective sets become the set,
    /// and the inheritable and the ambient sets become empty. A payload of
    /// uid 0 then holds the set, and a payload of another uid holds none
    /// (docker's `--cap-drop` and `--cap-add`). A refused call stops the
    /// entry with the call and its errno. A caller with no `CAP_SETPCAP`
    /// cannot drop from its bounding set: with no `no_new_privs` and no
    /// [`Plan::confine`], that is a refusal too.
    pub caps: Option<crate::CapSet>,
    /// The network of the payload ([`crate::Net`]): `Loopback` gives a
    /// network namespace of the namespace rung with `lo` up alone (`isolate`).
    /// A join of a run enters the network namespace of the run. Each other
    /// entry refuses `Loopback`, and the rung does not fall back to chroot
    /// with it; a refused join of a run with a network namespace of its own
    /// does not fall back to the caller's. With no [`Plan::pid_namespace`],
    /// the payload still reads `/proc/PID/net` of each process of the host
    /// (its listeners and the names of its abstract sockets).
    pub net: crate::Net,
    /// An IPC namespace of the payload on the namespace rung: no System V
    /// object and no POSIX message queue of the host. The same rules as
    /// [`Plan::net`].
    pub ipc: bool,
    /// The seccomp deny list of the payload with no Landlock (`isolate`):
    /// [`pod_confine::Deny::isolation`] is the list of an isolated payload.
    /// The child of each entry installs it before the capability sets and
    /// the change of the ids, so it stays across a set-uid `execve`; a
    /// refused filter stops the payload. `None` is the opt-out: no filter.
    pub seccomp: Option<Vec<pod_confine::Deny>>,
}

/// The devpts on the `/dev/pts` of the image on the namespace rung
/// ([`Plan::pts`], PodUtils/podvm#736). The rung mounts nothing where the
/// image holds no `/dev/pts` directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PtsSource {
    /// Where a user namespace owns the mount namespace (the one of the
    /// rung, or one of the caller): a new devpts instance of the payload
    /// (`ns_pts`), and its `ptmx` on `/dev/ptmx`. Elsewhere a bind of the
    /// caller's `/dev/pts`.
    #[default]
    New,
    /// A recursive bind of the caller's `/dev/pts` on each rung, and, where
    /// a user namespace owns the mounts, its `ptmx` on `/dev/ptmx`. The
    /// slave of a pty that the caller opened before the entry is then
    /// `/dev/pts/N` in the payload too, and `ttyname` finds it. A
    /// `/dev/ptmx` of the image that is a link to `pts/ptmx` reaches that
    /// `ptmx` with no bind.
    Caller,
}

/// One volume of the namespace rung: a recursive bind of the host path
/// `host` on the guest path `guest` (`-v HOST:GUEST[:ro]`).
///
/// `host` is an absolute path that exists. A directory gives a directory
/// as the mount point, each other file an empty file. `guest` is an
/// absolute normal path that is not `/`; the child makes each missing
/// directory of it, and refuses a path through a symbolic link of the
/// image. `read_only` remounts the bind read-only and keeps each flag of
/// the mount that a user namespace locks. The mounts under `host` keep
/// their own flags, as docker's `ro`.
///
/// `host_base`: a directory that the caller checked, which holds `host`.
/// Then `host` opens under it with `openat2(RESOLVE_BENEATH |
/// RESOLVE_NO_SYMLINKS)`, before the fork and again in the child, and the
/// bind takes that descriptor, not the path: a link that the job of a unit
/// makes in the source after the check of the caller cannot redirect the
/// bind (PodUtils/podrunner#277). A link under the base is a refusal that
/// names the volume.
///
/// `overlay` (`-v HOST:GUEST:overlay`, PodUtils/podvm#689): in place of the
/// bind, an overlayfs mount on `guest` whose read-only lower layer is the
/// directory `host` (opened under `host_base` where it is set), and whose
/// writes go to the upper directory of [`OverlayLayers`]. The kernel writes
/// no file of `host`: a change copies the file up, and a removal leaves a
/// whiteout in the upper directory. `read_only` with an overlay is refused.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VolumeBind {
    pub host: String,
    pub guest: String,
    pub read_only: bool,
    pub host_base: Option<String>,
    pub overlay: Option<OverlayLayers>,
}

/// The layers of an overlay volume ([`VolumeBind::overlay`]): the upper
/// directory, which takes each write, and an empty work directory on the
/// same file system. Both are absolute host paths of directories that the
/// caller made; neither is in the other layers. The root of the guest path
/// takes the mode and the owner of `upper`. In a user namespace the mount
/// has `userxattr`, so the file system of `upper` must take `user.*`
/// attributes (Linux 5.11 or later).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OverlayLayers {
    pub upper: String,
    pub work: String,
}

/// One tmpfs of the namespace rung: a file system in memory of at most
/// `bytes` bytes on the guest path `guest` (`--tmpfs GUEST:size=N`), with
/// `nosuid` and `nodev`. `mode` is the mode of its root
/// (`--tmpfs GUEST:mode=M,size=N`), at most `0o7777`; `None` is the mode of
/// the kernel, `1777`.
///
/// `guest` is an absolute normal path that is not `/`, and not at or under
/// the guest path of a volume; the child makes each missing directory of
/// it, and refuses a path through a symbolic link of the image. The kernel
/// rounds `bytes` up to whole pages. After the mount the child reads the
/// size back, and a mount with no such limit stops the payload: the
/// payload never runs with no limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TmpfsMount {
    pub guest: String,
    pub bytes: std::num::NonZeroU64,
    pub mode: Option<u32>,
}

impl Plan {
    /// The `Entrypoint` and the `Cmd` of the image, with the arguments of
    /// the caller.
    ///
    /// docker's rules:
    ///
    /// | image has | caller wrote | what runs |
    /// | --- | --- | --- |
    /// | `Entrypoint` | nothing | `Entrypoint` + `Cmd` |
    /// | `Entrypoint` | `args` | `Entrypoint` + `args`; `Cmd` is dropped |
    /// | no `Entrypoint` | nothing | `Cmd` |
    /// | no `Entrypoint` | `args` | `args`; `Cmd` is dropped |
    ///
    /// The second row: the `Cmd` of an image is the default arguments of
    /// its entrypoint, so arguments of the caller replace them. With both,
    /// `docker run img --help` would run the default command with `--help`
    /// added.
    ///
    /// Each word is bytes: the image gives text, and a word of the caller
    /// need not be UTF-8.
    pub fn argv_for<I: AsRef<OsStr>, C: AsRef<OsStr>>(
        entrypoint: Option<&[I]>,
        cmd: Option<&[I]>,
        caller: &[C],
        override_entrypoint: Option<&OsStr>,
    ) -> Vec<OsString> {
        let owned = |w: &[I]| w.iter().map(|x| x.as_ref().to_os_string()).collect::<Vec<_>>();
        let callers = caller.iter().map(|x| x.as_ref().to_os_string());
        // `--entrypoint` replaces the entrypoint of the image, and the
        // `Cmd` of the image goes too: its default arguments belonged to
        // the entrypoint that no longer runs.
        if let Some(e) = override_entrypoint {
            return std::iter::once(e.to_os_string()).chain(callers).collect();
        }
        let mut v = entrypoint.map(owned).unwrap_or_default();
        if caller.is_empty() {
            v.extend(cmd.map(owned).unwrap_or_default());
        } else {
            v.extend(callers);
        }
        v
    }

    /// The `Env` of the image, then the variables of the caller, so the
    /// caller wins.
    ///
    /// A later value of a name replaces the earlier one; the earlier one is
    /// removed, not hidden. `execve` takes an array, not a map, and a name
    /// that is in it two times resolves to the entry that `getenv` finds
    /// first, which is not the same on glibc and musl. The entry decides
    /// here, so the answer does not depend on the C library of the payload.
    ///
    /// Each entry is bytes: a value need not be UTF-8.
    pub fn env_for<I: AsRef<OsStr>, C: AsRef<OsStr>>(names: &Names, image: &[I], caller: &[C]) -> Vec<OsString> {
        let mut out: Vec<OsString> = Vec::new();
        let each = image.iter().map(AsRef::as_ref).chain(caller.iter().map(AsRef::as_ref));
        for e in each {
            let name = var_name(e);
            out.retain(|existing| var_name(existing) != name);
            out.push(e.to_os_string());
        }
        // The request variable and an old active claim go out of what the
        // image or the caller declared: the caller reads the request before
        // it builds the plan, and the entry sets the active claim beside
        // the exec ([`Plan::set_active_mode`]). Either one in the payload
        // would be a directive to a nested run.
        out.retain(|e| {
            let name = var_name(e);
            name != names.mode_request.as_bytes() && name != names.mode_active.as_bytes()
        });
        // docker's defaults where the image declares none. An image whose
        // `Env` has no `PATH` (`quay.io/rockylinux/rockylinux:9` declares
        // only `container=oci`) gets docker's `PATH`: with none, the shell
        // of the payload sets a `PATH` that it does not export, gcc then
        // finds no `PATH` to find its own directory, and each compile
        // fails to execute `cc1`.
        //
        // `HOSTNAME` is not added, as docker does: the entry has no UTS
        // namespace, so `gethostname(2)` gives the name of the host, and a
        // variable that disagrees with the system call is worse than no
        // variable.
        let has = |out: &[OsString], name: &str| out.iter().any(|e| var_name(e) == name.as_bytes());
        if !has(&out, "PATH") {
            out.push(format!("PATH={}", Self::DEFAULT_PATH).into());
        }
        if !has(&out, "HOME") {
            // docker takes `HOME` from the passwd entry of the user. With
            // no `Plan::userns_ids` the payload runs as uid 0, so this is
            // the value that docker gives for root. A caller that names
            // other ids gives the `HOME` of that user in `caller`.
            out.push("HOME=/root".into());
        }
        out
    }

    /// The `PATH` for an image with none: the value that POSIX names and
    /// that each base image sets. A banner can print the `PATH` that the
    /// entry used.
    pub const DEFAULT_PATH: &'static str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

    /// Set the active mode variable to the entered rung, and remove the
    /// request variable beside it.
    ///
    /// The payload sees the active mode and never the request, so a nested
    /// run starts with no request. An older active claim in the vector is
    /// replaced: only the rung that the entry enters can report itself.
    pub fn set_active_mode(names: &Names, env: &mut Vec<OsString>, entered: &str) {
        env.retain(|e| {
            let name = var_name(e);
            name != names.mode_request.as_bytes() && name != names.mode_active.as_bytes()
        });
        env.push(format!("{}={entered}", names.mode_active).into());
    }

    /// The directories of the last `PATH` in `env`, or of
    /// [`Plan::DEFAULT_PATH`], as bytes: a directory that is not UTF-8 is
    /// in the list, as the kernel of the guest reads it.
    pub fn path_from(env: &[OsString]) -> Vec<OsString> {
        let raw = env.iter().rev().find_map(|e| var_value(e, "PATH")).unwrap_or(Self::DEFAULT_PATH.as_bytes());
        raw.split(|c| *c == b':').filter(|s| !s.is_empty()).map(|s| OsStr::from_bytes(s).to_os_string()).collect()
    }

    /// How the child looks for the first argument.
    pub fn program(&self) -> Option<Program> {
        let first = self.argv.first()?;
        if first.as_bytes().contains(&b'/') {
            Some(Program::Absolute(first.clone()))
        } else {
            Some(Program::OnPath(first.clone()))
        }
    }

    /// Each path that the child gives to `execve`, in order, as bytes.
    ///
    /// Built before the fork and tried after it: a path that the parent
    /// resolves names the outer tree, which is gone after the chroot.
    pub fn program_candidates(&self) -> Vec<OsString> {
        match self.program() {
            None => Vec::new(),
            Some(Program::Absolute(p)) => vec![p],
            Some(Program::OnPath(name)) => self.path_dirs.iter().map(|d| on_path(d, &name)).collect(),
        }
    }

    /// The first word of the argv as a line shows it: in quotes, each byte
    /// that is not UTF-8 as `\xNN`.
    pub(crate) fn shown_program(&self) -> String {
        format!("{:?}", self.argv.first().map(OsString::as_os_str).unwrap_or_default())
    }
}

/// The C strings of `words` (an argv or an environment) from their bytes.
/// A word with a NUL byte is refused with one line: the kernel would cut
/// it there.
pub(crate) fn c_words(words: &[std::ffi::OsString], what: &str) -> Result<Vec<CBuf>> {
    (words.iter())
        .map(|w| {
            CBuf::from_bytes(w.as_bytes())
                .ok_or_else(|| Error::runtime(Class::Usage, format!("{what} {w:?} contains a NUL byte")))
        })
        .collect()
}

/// The path of the name `name` in the directory `dir` of `PATH`: the
/// directory with no `/` at its end, a `/`, and the name, as bytes.
pub(crate) fn on_path(dir: &OsStr, name: &OsStr) -> OsString {
    let d = dir.as_bytes();
    let end = d.iter().rposition(|c| *c != b'/').map_or(0, |i| i + 1);
    let mut p = d[..end].to_vec();
    p.push(b'/');
    p.extend_from_slice(name.as_bytes());
    OsString::from_vec(p)
}

#[cfg(test)]
mod tests;
