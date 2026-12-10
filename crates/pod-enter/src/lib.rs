//! The entry of a payload into an extracted root file system, with no
//! daemon and no root.
//!
//! The chroot sequence has a fixed order. Each step prevents a known
//! defect, so do not change the order:
//!
//! 1. The caller opens the root file system with [`RootDir::open`]. A
//!    symbolic link is refused. The entry then holds the directory as a
//!    descriptor, so a change of the path cannot move the payload.
//! 2. The caller takes its image lock before the entry and gives it to
//!    the payload by inheritance, so a concurrent removal of the image
//!    cannot delete a root file system that a payload runs from.
//! 3. Each descriptor of the payload opens before the root changes
//!    ([`Fds`]): after a chroot no path outside the new root resolves,
//!    and an extracted root file system has no `/dev/null`.
//! 4. The caller checks the platform. A foreign architecture runs through
//!    a `binfmt_misc` interpreter, or the caller refuses it by name
//!    ([`binfmt`]). It never becomes a bare `Exec format error`.
//! 5. `fchdir`, `chroot(".")`, `chdir("/")`. Only then does the child
//!    resolve the program, in the process that changed the root.
//!
//! After the root change come the limits, `no_new_privs`, the capability
//! sets of the plan ([`Plan::caps`]) and, where the
//! plan has one, the confinement ([`Plan::confine`], `pod-confine`): its
//! paths open before the fork (guest paths on each rung with a chroot),
//! and the child applies it as the last step before the exec.
//!
//! The banner goes to the error writer. The payload owns the standard
//! output, so a banner cannot corrupt a pipeline of the payload.
//!
//! The other entries use the same fork: the rungs of the launch ladder
//! ([`ladder`], [`spawn_ladder`]), the mount namespace rung
//! ([`spawn_namespace`]) and the entry with no chroot ([`spawn_userland`],
//! [`userland`]).
//!
//! The crate reads no variable of the environment. The caller gives the
//! names of the variables and of the files in [`Names`]. A failure of the
//! entry is [`Error::Runtime`] with a `pod_core::Failure`; a payload that
//! did not start is [`Error::CannotInvoke`] or [`Error::NotFound`], with
//! the codes of the shell in [`status`]. The code of a failure of the
//! entry belongs to the caller (docker uses 125).
//!
//! The crate is Linux only. On another target it is empty.
#![cfg(target_os = "linux")]
#![forbid(unsafe_op_in_unsafe_fn)]

pub mod abi;
pub mod binfmt;
pub mod caps;
pub mod device;
pub mod fuse;
pub mod ladder;
pub mod limits;
pub mod memfd;
pub mod plan;
pub mod stage;
pub mod status;
pub mod title;
pub mod userland;
pub mod uts;

mod child;
mod confine;
mod ctty;
mod entry;
mod fgroup;
mod isolate;
mod launch;
mod names;
mod ns_binfmt;
mod ns_caller;
mod ns_cover;
mod ns_dev_bind;
mod ns_devfs;
mod ns_join;
mod ns_layer;
mod ns_lines;
mod ns_lock;
mod ns_mask;
mod ns_optional;
mod ns_overlay;
mod ns_own;
mod ns_pid;
mod ns_proc_bind;
mod ns_proc_mode;
mod ns_pts;
mod ns_range;
mod ns_root;
mod ns_subid;
mod ns_tmpfs;
mod ns_upper;
mod ns_user;
mod ns_volume;
mod pass_clear;
mod proc_outcome;
mod proc_predict;
mod reap;
mod workdir;

use std::io::Write;

use pod_core::{Class, Failure, Stage};
use pod_hostprobe::select::Rung;
use pod_hostprobe::sys::{self, CBuf};

pub use caps::CapSet;
pub use child::Bounded;
pub use confine::{check_exec, check_exec_argv, check_exec_guest};
pub use entry::*;
pub use isolate::{IpcOutcome, Isolation, NS_IPC_STEP, NS_LO_STEP, NS_NET_STEP, Net, NetOutcome, isolation_of};
pub use limits::{Limit, Resource};
pub use names::Names;
pub use ns_binfmt::{NS_BINFMT_STEP, Qemu};
pub use ns_dev_bind::{
    Choice, DEVICES, Kind, NS_DEV_BIND_STEP, NS_DEV_POINT_STEP, NS_DEV_REMOUNT_STEP, caller_line as ns_dev_caller_line,
    choose, kind_of, no_dev_line, ptmx_link_reaches_pts, refused_start as ns_dev_refused_start,
    skipped_line as ns_dev_skipped_line,
};
pub use ns_join::{
    Member, NS_JOIN_MNT_STEP, NS_JOIN_NET_STEP, NS_JOIN_OWNER_STEP, NS_JOIN_PID_ONLY_STEP, NS_JOIN_PID_STEP,
    NS_JOIN_USER_PID_STEP, NS_JOIN_USER_STEP, fdinfo_pid, ids_of, joinable, mount_ns, mount_owner, other_namespace,
    other_user_namespace, spawn_joined_mount_ns,
};
pub use ns_layer::{NS_LAYER_LOWER_STEP, NS_LAYER_MOUNT_STEP, NS_LAYER_OVERLAP_STEP, mount_step as layer_mount_step};
pub use ns_lock::{NS_LOCK_PROC_STEP, NS_LOCK_USER_STEP, NS_NESTED_NS_STEP};
pub use ns_mask::{NS_PROC_MASK_STEP, PROC_MASKED, PROC_READ_ONLY};
pub use ns_optional::{
    NS_PROC_STEP, NS_PTS_STEP, binds_host_proc, devpts_instance, ns_proc_refused, ns_proc_target, ns_pts_target,
    ns_refused_line,
};
pub use ns_overlay::{
    NS_OVERLAY_DIRS_STEP, NS_OVERLAY_STEP, NS_OVERLAY_TMPFS_STEP, OVERLAY_OPTIONS_MOST, Root, USERXATTR, Upper,
    overlay_escape, overlay_options, run_namespace_root, spawn_namespace_root,
};
pub use ns_pid::{
    FORWARDED as PID_FORWARDED, NS_PID_FORK_STEP, NS_PID_STEP, NS_PID_USER_STEP, PROXIED as WAIT_FORWARDED,
};
pub use ns_proc_bind::{NS_PROC_BIND_STEP, NS_PROC_REMOUNT_STEP, proc_of_this_pid_namespace};
pub use ns_pts::{DEVPTS_FLAGS, DEVPTS_OPTIONS, NS_DEVPTS_STEP, NS_PTMX_BIND_STEP, devpts_refused, ptmx_of};
pub use ns_root::{
    NS_DEV_KEEP_STEP, NS_OLD_ROOT_STEP, NS_PIVOT_STEP, NS_READ_ONLY_STEP, NS_ROOT_BIND_STEP, NS_TMP_POINT_STEP,
};
pub use ns_subid::NS_SUBID_STEP;
pub use ns_tmpfs::{
    MODE_MOST as TMPFS_MODE_MOST, MOST as TMPFS_MOST, NS_TMPFS_CALLER_STEP, NS_TMPFS_LIMIT_STEP, NS_TMPFS_LINK_STEP,
    NS_TMPFS_MOUNT_STEP, NS_TMPFS_POINT_STEP, tmpfs_enforced, tmpfs_label, tmpfs_options,
};
pub use ns_user::{
    NS_GID_MAP_STEP, NS_NESTED_GID_MAP_STEP, NS_NESTED_SETGROUPS_STEP, NS_NESTED_UID_MAP_STEP, NS_NESTED_USER_STEP,
    NS_SETGROUPS_STEP, NS_UID_MAP_STEP, NS_USER_STEP, both_refused, calls_for_user_namespace,
};
pub use ns_volume::{
    MOST as VOLUMES_MOST, NS_VOLUME_BIND_STEP, NS_VOLUME_CALLER_STEP, NS_VOLUME_LINK_STEP, NS_VOLUME_POINT_STEP,
    NS_VOLUME_REMOUNT_STEP, guest_parts as volume_guest_parts, remount_flags as volume_remount_flags, volume_label,
};
pub use plan::{OverlayLayers, Plan, ProcMode, Program, PtsSource, TmpfsMount, VolumeBind};
/// Block [`WAIT_FORWARDED`] in the calling thread, and report the earlier
/// mask for `sys::sigrestore`: the call for each other thread of a process
/// that waits with [`Child::wait_forwarding`].
pub use pod_hostprobe::sys::sigblock_proxied as block_forwarded;
pub use proc_outcome::ProcOutcome;
pub use proc_predict::{NS_PROC_REQUIRE_STEP, proc_outcome_of, proc_rule};
pub use reap::Reap;
pub use status::exit_status;
pub use workdir::{WorkdirMade, check_workdir, check_workdir_as};

/// The rung that the chroot sequence enters. It is not always the rung
/// that the probe selects.
///
/// [`run`] does the chroot sequence and nothing more: no `unshare`, no
/// mount, no network or PID namespace. A banner must name this rung, not
/// the rung that the machine permits: no output may imply a namespace,
/// a cgroup or a device that does not exist. The selection of the machine
/// is a second fact, and a caller can report both.
///
/// The namespace rung does not change this constant: [`entered_rung`]
/// maps a namespace selection to `Rung::Namespace`, in one place, so the
/// banner, the record and a strict check cannot disagree.
pub const ENTERED_RUNG: Rung = Rung::Chroot;

/// The rung that a run enters for a selection of the probe.
///
/// `userland` where the probe selects `interpose`: chroot is denied
/// there, so a run enters with no chroot where a family holds, and
/// refuses where none holds. `namespace` where the probe selects it: the
/// entry tries the mount namespace, and chroot is the fallback that the
/// banner names. Each other selection enters the chroot sequence.
pub fn entered_rung(selection: Rung) -> Rung {
    match selection {
        Rung::Interpose => Rung::Userland,
        Rung::Namespace => Rung::Namespace,
        _ => ENTERED_RUNG,
    }
}

/// The word of the rung that a run enters for a selection of the probe.
pub fn entered_word(selection: Rung) -> &'static str {
    entered_rung(selection).word()
}

/// Why an entry did not start the payload.
#[derive(Debug)]
pub enum Error {
    /// The entry could not do its work. The caller gives the exit code
    /// (docker uses 125).
    Runtime(Failure),
    /// The program of the payload exists and the kernel refused to run
    /// it. The shell and docker exit 126 ([`status::CANNOT_INVOKE`]).
    CannotInvoke(String),
    /// The program of the payload was not found. The shell and docker
    /// exit 127 ([`status::NOT_FOUND`]).
    NotFound(String),
    /// The setup of the namespace rung failed before the chroot sequence.
    /// [`spawn_namespace`] catches it, enters chroot, and names the
    /// fallback on the banner, so a caller does not see it there.
    NsSetup {
        /// The step that failed: unshare, the private remount, the mount.
        step: &'static str,
        errno: sys::Errno,
    },
    /// The overlay root was refused ([`Root::Overlay`]): an older kernel,
    /// a host policy, a lower layer that overlayfs does not take. The
    /// payload did not start, and it never runs on the lower directory.
    Overlay {
        /// The step that failed: the unshare, a mount, the landing check.
        step: &'static str,
        errno: sys::Errno,
    },
    /// The plan gives two limits of one resource ([`limits::repeated`]).
    /// The payload did not start. The caller keeps one limit for each
    /// resource.
    LimitTwice(Resource),
}

impl Error {
    /// A failure of the entry at `Stage::Host`.
    pub fn runtime(class: Class, text: impl Into<String>) -> Error {
        Error::Runtime(Failure::new(Stage::Host, class, text))
    }

    /// The exit code of a payload that did not start: 126 or 127.
    /// `None` for a failure of the entry, whose code the caller gives.
    pub fn payload_code(&self) -> Option<i32> {
        match self {
            Error::CannotInvoke(_) => Some(status::CANNOT_INVOKE),
            Error::NotFound(_) => Some(status::NOT_FOUND),
            Error::Runtime(_) | Error::NsSetup { .. } | Error::Overlay { .. } | Error::LimitTwice(_) => None,
        }
    }

    /// The exit code: [`Error::payload_code`], or `runtime` for a failure
    /// of the entry.
    pub fn code_or(&self, runtime: i32) -> i32 {
        self.payload_code().unwrap_or(runtime)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Runtime(failure) => write!(f, "{failure}"),
            Error::CannotInvoke(s) | Error::NotFound(s) => write!(f, "{s}"),
            Error::NsSetup { step, errno } => {
                write!(f, "namespace setup failed at {step}: {} ({})", errno.name(), errno.0)
            }
            Error::Overlay { step, errno } => write!(
                f,
                "the overlay root was refused at {step}: {} ({}); the payload did not run",
                errno.name(),
                errno.0
            ),
            Error::LimitTwice(r) => {
                write!(f, "the plan gives two limits of {} ({}); give one limit for each resource", r.name(), r.word())
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Runtime(failure) => std::error::Error::source(failure),
            _ => None,
        }
    }
}

impl From<Failure> for Error {
    fn from(f: Failure) -> Error {
        Error::Runtime(f)
    }
}

impl From<Error> for Failure {
    /// One failure for a caller that does not need the code of the shell:
    /// a refused program is `Class::Refused`, a missing one
    /// `Class::NotFound`, a refused namespace or overlay root
    /// `Class::Unsupported`, and a limit given two times `Class::Usage`.
    fn from(e: Error) -> Failure {
        match e {
            Error::Runtime(f) => f,
            Error::CannotInvoke(s) => Failure::new(Stage::Host, Class::Refused, s),
            Error::NotFound(s) => Failure::new(Stage::Host, Class::NotFound, s),
            e @ (Error::NsSetup { .. } | Error::Overlay { .. }) => {
                Failure::new(Stage::Host, Class::Unsupported, e.to_string())
            }
            e @ Error::LimitTwice(_) => Failure::new(Stage::Host, Class::Usage, e.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// A failure of the entry for a refused system call: the text, then the
/// name and the number of the errno. The class follows the errno.
pub(crate) fn errno_failure(text: &str, e: sys::Errno) -> Error {
    Error::runtime(errno_class(e), format!("{text}: {} ({})", e.name(), e.0))
}

/// The class of a failure for an errno of the kernel.
pub(crate) fn errno_class(e: sys::Errno) -> Class {
    match e.0 {
        2 | 20 => Class::NotFound,
        1 | 13 | 30 => Class::Refused,
        38 | 95 => Class::Unsupported,
        11 | 4 => Class::TempFail,
        _ => Class::Unavailable,
    }
}

/// A directory descriptor on the root file system, opened before anything
/// changes.
///
/// `chroot` follows a symbolic link, so a root path that is a link puts
/// the payload in a directory that the caller did not choose. The path is
/// read with `AT_SYMLINK_NOFOLLOW`, refused when it is a link, and then
/// held open: `fchdir` onto a descriptor does not follow a later change
/// of the path.
#[derive(Debug)]
pub struct RootDir {
    fd: i64,
    pub path: String,
}

impl RootDir {
    pub fn open(path: &str) -> Result<RootDir> {
        let c = CBuf::new(path).ok_or_else(|| Error::runtime(Class::Usage, format!("{path:?} contains a NUL byte")))?;
        let st =
            sys::fstatat(sys::AT_FDCWD as i64, &c, sys::AT_SYMLINK_NOFOLLOW).map_err(|e| errno_failure(path, e))?;
        if st.st_mode & sys::S_IFMT == sys::S_IFLNK {
            let target = sys::readlink(&c).unwrap_or_else(|_| "(unreadable)".into());
            return Err(Error::runtime(
                Class::Policy,
                format!(
                    "{path} is a symlink to {target}. The entry refuses it and does not \
                     resolve it: chroot follows a symlink, so the payload would run in a \
                     directory that the caller did not choose"
                ),
            ));
        }
        if st.st_mode & sys::S_IFMT != sys::S_IFDIR {
            return Err(Error::runtime(Class::Usage, format!("{path} is not a directory")));
        }
        let fd = sys::open(&c, sys::O_RDONLY | sys::O_DIRECTORY | sys::O_CLOEXEC | sys::O_NOFOLLOW, 0)
            .map_err(|e| errno_failure(&format!("opening {path}"), e))?;
        Ok(RootDir { fd, path: path.to_string() })
    }

    pub fn fd(&self) -> i64 {
        self.fd
    }
}

impl Drop for RootDir {
    fn drop(&mut self) {
        let _ = sys::close(self.fd);
    }
}

/// The descriptors of the payload, opened before the fork.
///
/// A descriptor opened before the root changes works after the change,
/// and it is the only thing that crosses into the new root: there is no
/// attach path and no bind mount. The default is empty on purpose: the
/// payload inherits the standard streams, so the standard output of the
/// caller is the standard output of the payload. A `--device` or a
/// terminal pair adds its descriptors here.
#[derive(Default)]
pub struct Fds {
    /// `(child_fd, host_fd)` pairs, each duplicated into place in the
    /// child.
    pub pass: Vec<(i64, i64)>,
    /// A terminal (a number in the child, after the passes) that becomes
    /// the controlling terminal of the payload: the payload starts a new
    /// session and takes it with `TIOCSCTTY`, before its exec. A refusal
    /// is one line on the standard error of the payload, and the payload
    /// runs on. `None`: the payload stays in the session of the caller.
    pub ctty: Option<i64>,
}

/// Run a payload inside `root`, and return its exit status.
///
/// The exit status is the status of the payload. A caller reads the exit
/// code first, so the entry never changes it.
pub fn run(root: &RootDir, plan: &Plan, err: &mut dyn Write) -> Result<i32> {
    let child = spawn(root, plan, err)?;
    child.wait_forwarding(err)
}

/// A payload that reached its `execve`, and its PID.
///
/// This value exists only after the exec succeeded: the parent reads the
/// error pipe to its end, and a sleep does not decide it. A failure before
/// the exec arrives on the pipe as an errno and becomes an [`Error`], so a
/// caller never has to decide whether a process that it cannot see yet
/// starts or is already dead.
///
/// `entered` is the rung that the entry entered, which a fallback can make
/// weaker than the rung that the caller selected (an image with no `/tmp`
/// mount point falls back to chroot): the caller records this one, and a
/// strict caller refuses a weaker one (PodUtils/podvm#569). `None` for a
/// child that no entry of a rung made.
#[derive(Debug)]
pub struct Child {
    pub pid: i64,
    pub entered: Option<Rung>,
    /// What the `/proc` step of the namespace rung gave the payload
    /// ([`ProcOutcome`]). `None` for a rung that is not the namespace rung.
    pub proc: Option<ProcOutcome>,
    /// What the entry gave the payload for its network, its IPC and its
    /// system calls ([`Isolation`]). `None` for a child that no entry made.
    pub isolation: Option<Isolation>,
    /// Where the payload gets a signal of its terminal ([`Terminal`]).
    pub terminal: Terminal,
    /// How [`Child::end`] ends each process of the payload.
    pub reap: Reap,
}

impl Child {
    /// A child that no entry of a rung made: a payload to wait for.
    pub fn of(pid: i64) -> Child {
        let reap = Reap::ChildOnly("no entry made this child".into());
        Child { pid, entered: None, proc: None, isolation: None, terminal: Terminal::None, reap }
    }
}

/// The terminal of a payload (`Fds::ctty`), as the waiter of
/// [`Child::wait_forwarding`] needs it. With a terminal, the payload leads
/// its own session, and a SIGINT, SIGQUIT or SIGTSTP of the caller goes to
/// the foreground process group of that terminal, as a shell with job
/// control gives Ctrl-C, Ctrl-backslash and Ctrl-Z. The waiter also forwards
/// SIGTSTP then.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Terminal {
    /// The plan has no `Fds::ctty`: the payload is in the group of the
    /// caller, and the signals go to the payload.
    #[default]
    None,
    /// [`Child::pid`] is the payload: the waiter finds the foreground
    /// group of its terminal and gives it the signal.
    Direct,
    /// [`Child::pid`] is the init or the relay of a PID namespace: it
    /// finds the foreground group in the namespace, and the waiter gives
    /// the signal to it.
    Relayed,
}

impl Terminal {
    /// The terminal of a plan: `ctty` is `Fds::ctty` set, `relay` is a
    /// payload under an init or a relay of a PID namespace.
    pub(crate) fn of(ctty: bool, relay: bool) -> Terminal {
        match (ctty, relay) {
            (false, _) => Terminal::None,
            (true, false) => Terminal::Direct,
            (true, true) => Terminal::Relayed,
        }
    }
}

/// The rung of `word`, as [`Rung::word`] gives it.
pub(crate) fn rung_of(word: &str) -> Option<Rung> {
    [Rung::Namespace, Rung::Supervise, Rung::Chroot, Rung::Userland, Rung::Interpose, Rung::Unsupported]
        .into_iter()
        .find(|r| r.word() == word)
}

#[cfg(test)]
mod tests;
