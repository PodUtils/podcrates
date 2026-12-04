//! One versioned trial record of a measurement, the runner that writes it,
//! and the validator that checks the evidence again (PodUtils/podvm#730).
//!
//! A measurement has a manifest ([`manifest::Manifest`]): the cases, the
//! argv of each case, the count of runs, the time limit, the byte limit of
//! the output, the metric of work, the failure markers and the oracle
//! groups. [`run::run`] runs each case and run of the manifest and writes a
//! directory of evidence:
//!
//! * `commands.jsonl`: one [`record::Command`] for each trial, written and
//!   synced before the first process of the trial starts;
//! * `trials.jsonl`: one [`record::Trial`] for each trial;
//! * `out/CASE.RUN.stdout` and `out/CASE.RUN.stderr`: the stored output;
//! * `summary.json`: the [`record::Summary`], bound to the SHA-256 of the
//!   manifest and of each other file.
//!
//! [`check::check`] reads the manifest and the directory, and refuses a
//! summary that the raw files do not give: it maps each case and run to
//! exactly one command and one trial, compares each argv with the
//! manifest, parses the metrics again from the stored output, judges each
//! trial again, computes each cell and its statistics again from all the
//! trials, and refuses a failed setup or a leftover process.
//!
//! The crate prints nothing and reads no variable of the environment. The
//! records hold no host name.

pub mod check;
pub mod evidence;
pub mod judge;
pub mod manifest;
pub mod record;
pub mod run;
#[cfg(unix)]
mod spawn;
pub mod stats;
pub mod summary;

#[cfg(feature = "cli")]
pub mod cli;

use pod_core::failure::Class;
use sha2::Digest;

pub use check::{Kind, Refusal, check};
pub use manifest::Manifest;
pub use record::{Cell, Command, Status, Summary, Trial};

/// The variable that the runner sets on each process of a trial: a random
/// mark of the trial. A process that leaves the process group of its step
/// keeps it, and the runner finds it in `/proc/PID/environ` (Linux). A
/// process that clears its environment and leaves the group is found only
/// by a pipe of the output that it holds.
pub const MARK_VARIABLE: &str = "POD_TRIAL_MARK";

/// A failure of the crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The manifest or a setting cannot be used.
    Config(String),
    /// A file that the step needs is not there.
    NotFound(String),
    /// A file cannot be read, or the host cannot run a trial.
    Unavailable(String),
    /// A file of the evidence cannot be written.
    CantWrite(String),
    /// The evidence does not hold: each refusal, in the order of the check.
    Refused(Vec<Refusal>),
}

impl Error {
    /// The class of the failure. A consumer maps it to its exit code.
    pub fn class(&self) -> Class {
        match self {
            Error::Config(_) => Class::Config,
            Error::NotFound(_) => Class::NotFound,
            Error::Unavailable(_) => Class::Unavailable,
            Error::CantWrite(_) => Class::CantCreate,
            Error::Refused(_) => Class::Refused,
        }
    }

    /// The text of the failure, on one line.
    pub fn why(&self) -> String {
        match self {
            Error::Config(why) | Error::NotFound(why) | Error::Unavailable(why) | Error::CantWrite(why) => why.clone(),
            Error::Refused(all) => {
                let first = all.first().map(|r| r.to_string()).unwrap_or_default();
                match all.len() {
                    0 | 1 => first,
                    n => format!("{first} (and {} more)", n - 1),
                }
            }
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.why())
    }
}

impl std::error::Error for Error {}

/// The SHA-256 of `bytes` in lower-case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}
