//! The records of the evidence: the command, the trial, the summary. Each
//! record names its schema with a version; a reader refuses another
//! version. No record holds a host name.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The schema of a line of `commands.jsonl`.
pub const COMMAND_SCHEMA: &str = "pod-trial.command.v1";
/// The schema of a line of `trials.jsonl`.
pub const TRIAL_SCHEMA: &str = "pod-trial.trial.v1";
/// The schema of `summary.json`.
pub const SUMMARY_SCHEMA: &str = "pod-trial.summary.v1";

/// The file of the command records.
pub const COMMANDS: &str = "commands.jsonl";
/// The file of the trial records.
pub const TRIALS: &str = "trials.jsonl";
/// The file of the summary.
pub const SUMMARY: &str = "summary.json";

/// The stored stdout of a trial, relative to the directory of the evidence.
pub fn stdout_file(case: &str, run: u32) -> String {
    format!("out/{case}.{run}.stdout")
}

/// The stored stderr of a trial, relative to the directory of the evidence.
pub fn stderr_file(case: &str, run: u32) -> String {
    format!("out/{case}.{run}.stderr")
}

/// The record of a trial before its first process starts: the full argv.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub schema: String,
    pub case: String,
    pub run: u32,
    pub argv: Vec<String>,
}

/// The end of one process of a trial: a setup command, the trial command
/// or a cleanup command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub argv: Vec<String>,
    /// The exit code; none when a signal ended the process or it did not
    /// start.
    pub exit: Option<i32>,
    /// The signal that ended the process.
    pub signal: Option<i32>,
    /// The process ran past the time limit, and its group was killed.
    pub timed_out: bool,
    /// The monotonic time from the start to the end, in nanoseconds.
    pub wall_ns: u64,
    /// Why the process did not start.
    pub error: Option<String>,
}

impl Step {
    /// True when the process started and ended with 0 within the limit.
    pub fn ok(&self) -> bool {
        self.error.is_none() && !self.timed_out && self.signal.is_none() && self.exit == Some(0)
    }

    /// The words of the end of a step that is not ok, else none.
    pub fn fault(&self) -> Option<String> {
        if let Some(e) = &self.error {
            return Some(format!("it did not start: {e}"));
        }
        if self.timed_out {
            return Some("it ran past the time limit".into());
        }
        if let Some(sig) = self.signal {
            return Some(format!("the signal {sig} ended it"));
        }
        match self.exit {
            Some(0) => None,
            Some(code) => Some(format!("it exited with {code}")),
            None => Some("it has no exit code".into()),
        }
    }
}

/// A stored output of a trial: the file, its SHA-256, its size, and whether
/// the byte limit cut it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    pub file: String,
    pub sha256: String,
    pub bytes: u64,
    /// The process wrote more than the byte limit; the file holds the
    /// first bytes.
    pub truncated: bool,
}

/// The record of one trial.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    pub schema: String,
    pub case: String,
    pub run: u32,
    pub argv: Vec<String>,
    /// Each setup command, in order. The first that fails stops the setup,
    /// and the trial command does not start.
    pub setup: Vec<Step>,
    /// The trial command; none when the setup failed.
    pub trial: Option<Step>,
    /// Each cleanup command, in order. Each runs, also after a failure.
    pub cleanup: Vec<Step>,
    pub stdout: Output,
    pub stderr: Output,
    /// The processes of the trial that stayed after the cleanup: in the
    /// process group, with the mark of the trial, or with a pipe of the
    /// trial open. The runner killed them.
    pub leftover: u32,
    /// The metrics that the stored stdout gives.
    pub metrics: BTreeMap<String, f64>,
    /// The checksum that the stored stdout gives, for an oracle group.
    pub checksum: Option<String>,
    /// The judgement of the trial (`judge::judge`).
    pub ok: bool,
    /// Why the trial is not ok.
    pub reason: Option<String>,
}

/// The status of a cell: one case of the manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Each run of the case is ok.
    Measured,
    /// A run of the case is not ok, or its oracle group disagrees.
    Failed,
    /// The manifest says that the host cannot run the case.
    Unavailable,
    /// The manifest says that the case does not apply.
    NotApplicable,
}

impl Status {
    /// The name of the status in the records.
    pub fn name(self) -> &'static str {
        match self {
            Status::Measured => "measured",
            Status::Failed => "failed",
            Status::Unavailable => "unavailable",
            Status::NotApplicable => "not_applicable",
        }
    }
}

/// The median, the minimum, the maximum and p95 of the ok trials of a cell.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stats {
    /// The count of the values.
    pub count: u32,
    pub median: f64,
    pub min: f64,
    pub max: f64,
    /// The nearest-rank 95th percentile.
    pub p95: f64,
}

/// One case of the summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cell {
    pub case: String,
    pub status: Status,
    /// Why the cell is not measured.
    pub reason: Option<String>,
    /// The runs of the manifest.
    pub n: u32,
    /// The ok trials among all the runs.
    pub n_ok: u32,
    /// The wall time of the trial command of the ok trials, in nanoseconds.
    pub wall_ns: Option<Stats>,
    /// Each metric of the ok trials.
    pub metrics: BTreeMap<String, Stats>,
}

/// The summary of a measurement, bound to its manifest and to each raw
/// file by SHA-256.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    pub schema: String,
    /// The name of the measurement in the manifest.
    pub name: String,
    /// The SHA-256 of the bytes of the manifest.
    pub manifest_sha256: String,
    /// The SHA-256 of each other file of the directory, by its path.
    pub files: BTreeMap<String, String>,
    /// One cell for each case of the manifest, in its order.
    pub cells: Vec<Cell>,
}
