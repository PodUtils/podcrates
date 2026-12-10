//! The probes of a Linux host, and the raw system calls under them.
//!
//! Four rules make the probes correct:
//!
//! 1. Each probe runs in a disposable child ([`child`]).
//! 2. A probe records the errno, never a boolean ([`sys::Errno`]).
//! 3. "Could not run" is a third state, and it never reads as "denied"
//!    ([`verdict::Verdict::Skip`]).
//! 4. The controls run with the bogus-argument discriminator, so that a
//!    probe that stops to discriminate says so ([`select::Selection`]).
//!
//! The probes are Linux only. [`net`] reads only text, so it builds on each
//! target; on another target than Linux it has no `listen::host`, and the
//! rest of the crate is empty.
//!
//! [`sys`] uses no libc wrapper: a wrapper (`setuid(3)` of glibc or musl)
//! gives the errno of the library, and a probe needs the errno of the
//! kernel.
#![forbid(unsafe_op_in_unsafe_fn)]

#[cfg(target_os = "linux")]
pub mod binfmt;
#[cfg(target_os = "linux")]
pub mod cgroup;
#[cfg(target_os = "linux")]
pub mod child;
#[cfg(target_os = "linux")]
pub mod exec;
#[cfg(target_os = "linux")]
pub mod hostfacts;
#[cfg(target_os = "linux")]
pub mod identity;
#[cfg(target_os = "linux")]
pub mod interp;
#[cfg(target_os = "linux")]
pub mod isolation;
#[cfg(target_os = "linux")]
pub mod kvm;
#[cfg(target_os = "linux")]
pub mod ladder;
#[cfg(target_os = "linux")]
pub mod machine;
#[cfg(target_os = "linux")]
pub mod memory;
#[cfg(target_os = "linux")]
pub mod mounts;
pub mod net;
#[cfg(target_os = "linux")]
pub mod probes;
#[cfg(target_os = "linux")]
pub mod pvm;
#[cfg(all(target_os = "linux", feature = "report"))]
pub mod report;
#[cfg(target_os = "linux")]
pub mod select;
#[cfg(target_os = "linux")]
pub mod space;
#[cfg(target_os = "linux")]
pub mod subid;
#[cfg(target_os = "linux")]
pub mod supervise;
#[cfg(target_os = "linux")]
pub mod sys;
#[cfg(target_os = "linux")]
pub mod usage;
#[cfg(target_os = "linux")]
pub mod userns;
#[cfg(target_os = "linux")]
pub mod verdict;
#[cfg(target_os = "linux")]
pub mod wire;
#[cfg(target_os = "linux")]
pub mod writable;

#[cfg(target_os = "linux")]
use verdict::Outcome;

#[cfg(target_os = "linux")]
/// The values that the caller gives to the probes. The caller fills it one
/// time and gives it to each call that needs it.
#[derive(Clone, Debug)]
pub struct Settings {
    /// The private argument with which a probe child starts. The binary
    /// must read it before all other arguments, and then call
    /// [`run_child`] with the name that follows it.
    pub child_flag: String,
    /// The `argv[0]` of a probe child.
    pub child_name: String,
    /// The name of the setting with which the user gives a different
    /// directory, for example `$STORE`. The messages of [`space`] and
    /// [`exec`] name it. `None`: they name no setting.
    pub directory_setting: Option<String>,
    /// The rows that send a packet past the host ([`probes::NETWORK_ROWS`]):
    /// a `CONNECT` through the proxy of `HTTPS_PROXY`, a TLS handshake, a
    /// lookup of a name, each to a target of [`Network`]. `None` (the
    /// default): each of them is a skip that names this setting, and no
    /// row sends a packet out.
    pub network: Option<Network>,
    /// The path of the emulator that the machine legs (`qemu-system-x86_64
    /// --version` and `-accel help`) run, for example the QEMU of the store
    /// of the caller. `None` (the default): they search `PATH` for
    /// `qemu-system-x86_64`. A path with no `/` is read from the working
    /// directory, never from `PATH`. The text of a leg names the path.
    pub emulator: Option<std::path::PathBuf>,
    /// The directory in which the rows that make a device node or a file
    /// (`mknod`, `chown`, the exec of a file) make a private directory of
    /// their own, for example a directory of the store of the caller.
    /// It must be an absolute path. `None` (the default): `/tmp`. A
    /// probe removes its directory on each path out. A file that an unlink
    /// does not remove is named in the row, and its directory stays as
    /// `pod-hostprobe-stale-RANDOM`: the next probe of the same user names
    /// it and makes no new node.
    pub scratch: Option<std::path::PathBuf>,
}

#[cfg(target_os = "linux")]
impl Default for Settings {
    fn default() -> Settings {
        Settings {
            child_flag: "--hostprobe-child".to_string(),
            child_name: "pod-hostprobe".to_string(),
            directory_setting: None,
            network: None,
            emulator: None,
            scratch: None,
        }
    }
}

#[cfg(target_os = "linux")]
impl Settings {
    /// These settings with the machine legs set to run the emulator at
    /// `path` ([`Settings::emulator`]).
    pub fn with_emulator(mut self, path: impl Into<std::path::PathBuf>) -> Settings {
        self.emulator = Some(path.into());
        self
    }

    /// These settings with the scratch directory set to `dir`
    /// ([`Settings::scratch`]).
    pub fn with_scratch(mut self, dir: impl Into<std::path::PathBuf>) -> Settings {
        self.scratch = Some(dir.into());
        self
    }
}

#[cfg(target_os = "linux")]
/// The targets of the rows that send a packet out ([`Settings::network`]).
/// A real host needs real names; a lab of `pod-lab` gives its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    /// A host name that the way out of the host passes, and its port: the
    /// `CONNECT` rows, the handshake and the lookup take it.
    pub name: String,
    pub port: u16,
    /// A second host name, which a proxy can answer in another way (a 504,
    /// the CA of the server in place of its own).
    pub other: Option<String>,
    /// A port that a proxy refuses, or holds with no byte: 22.
    pub closed_port: u16,
    /// An IP literal: a `CONNECT` to it, and a handshake to it with no
    /// name. A direct handshake goes to it where it is set (the server of
    /// a filter of names that a host reaches by address).
    pub literal: Option<std::net::IpAddr>,
    /// The time limit of each step of a row, in milliseconds.
    pub wait_ms: u32,
}

#[cfg(target_os = "linux")]
impl Network {
    /// The targets `name:port`, with no other name and no literal, the
    /// closed port 22 and a limit of 5 s.
    pub fn new(name: impl Into<String>, port: u16) -> Network {
        Network { name: name.into(), port, other: None, closed_port: 22, literal: None, wait_ms: 5000 }
    }
}

#[cfg(target_os = "linux")]
/// All that one run measured.
pub struct Findings {
    /// Each probe, in the fixed order of [`probes::PROBES`].
    pub rows: Vec<(&'static str, Outcome)>,
    pub identity: identity::Identity,
    pub writable: Vec<writable::WriteProbe>,
    /// The path from which the probe children started, for the report.
    pub self_exe: String,
}

#[cfg(target_os = "linux")]
impl Findings {
    /// An empty set, for a test that builds one field at a time.
    pub fn empty() -> Findings {
        Findings {
            rows: Vec::new(),
            identity: identity::Identity::default(),
            writable: Vec::new(),
            self_exe: String::new(),
        }
    }

    pub fn get(&self, name: &str) -> Option<&Outcome> {
        self.rows.iter().find(|(n, _)| *n == name).map(|(_, o)| o)
    }
}

#[cfg(target_os = "linux")]
/// Run the whole set: one disposable child for each probe, in a fixed
/// order. `candidates` are the directories of the write probe, as
/// [`writable::candidates`] gives them.
pub fn run(settings: &Settings, candidates: &[(String, String)]) -> Findings {
    let spawner = child::Spawner::new(settings);
    let rows = probes::PROBES.iter().map(|p| (p.name, p.measure(&spawner))).collect();
    Findings {
        rows,
        identity: identity::read(),
        writable: writable::probe(candidates),
        self_exe: spawner.exe_source.clone(),
    }
}

#[cfg(target_os = "linux")]
/// The work of a probe child: run one probe in this process, write its line
/// to `out` (the standard output of the child), and return the exit status.
///
/// The line and the exit status must agree. [`child::Spawner`] refuses a
/// child whose line and exit status do not agree: such a child gives no
/// verdict. A name that is not a probe gives a skip line and status 2.
pub fn run_child(name: &str, out: &mut dyn std::io::Write) -> i32 {
    let outcome = match probes::find(name) {
        None => Outcome::skip(None, format!("no probe named {name:?}")),
        Some(probe) => match probe.kind {
            probes::Kind::Child { body, .. } | probes::Kind::Here { body } | probes::Kind::Network { body } => body(),
            // The measurement of a `Clone` probe is the clone of the
            // parent, so a child has nothing to run. The parent and the
            // table do not agree: that is a defect, not a denial.
            probes::Kind::Clone(_) => {
                Outcome::skip(None, format!("{name:?} is measured by the parent's clone(2) and has no child body"))
            }
        },
    };
    let _ = writeln!(out, "{}", verdict::encode(&outcome));
    let _ = out.flush();
    outcome.verdict.exit_code()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    // The real path, one child for each probe, is `tests/children.rs`: a
    // binary with no libtest, which takes the child flag. A child of this
    // binary refuses the flag.

    #[test]
    fn a_probe_name_that_does_not_exist_exits_two() {
        let mut out = Vec::new();
        assert_eq!(run_child("no such probe", &mut out), 2);
        let line = String::from_utf8(out).unwrap();
        let got = verdict::decode(line.trim_end()).unwrap();
        assert_eq!(got.verdict, verdict::Verdict::Skip);
        assert!(got.reason.contains("no such probe"), "{line}");
    }
}
