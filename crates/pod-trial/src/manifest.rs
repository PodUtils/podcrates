//! The manifest of a measurement: what to run, how often, and how to judge
//! a trial. The evidence binds to the SHA-256 of its bytes.

use serde::Deserialize;

use crate::Error;
use crate::record::Status;

/// The schema of a manifest.
pub const SCHEMA: &str = "pod-trial.manifest.v1";
/// The most runs of one case.
pub const MOST_RUNS: u32 = 10_000;
/// The most cases of one manifest.
pub const MOST_CASES: usize = 1_000;
/// The default byte limit of each stored output.
pub const DEFAULT_OUTPUT_LIMIT: u64 = 1 << 20;

/// The manifest of a measurement.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: String,
    /// The name of the measurement.
    pub name: String,
    /// The runs of each measured case.
    pub runs: u32,
    /// The time limit of each process of a trial, in milliseconds.
    pub timeout_ms: u64,
    /// The byte limit of each stored output. More output fails the trial.
    #[serde(default = "default_output_limit")]
    pub output_limit: u64,
    /// The metric that counts the work of a trial. A trial with no such
    /// metric, or with a value that is not above 0, fails.
    pub work: String,
    /// A trial whose stdout or stderr holds one of these texts fails, also
    /// with exit 0.
    #[serde(default)]
    pub failure_markers: Vec<String>,
    pub cases: Vec<Case>,
}

fn default_output_limit() -> u64 {
    DEFAULT_OUTPUT_LIMIT
}

/// One case of the manifest.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// The name of the case: `[A-Za-z0-9_-]`, 1 to 64 bytes.
    pub id: String,
    /// `measured` (the default): the runner runs the case. `unavailable`
    /// or `not_applicable`: the runner does not run it, and `reason` says
    /// why.
    #[serde(default = "measured")]
    pub status: Status,
    #[serde(default)]
    pub reason: Option<String>,
    /// The program and its words. No shell reads them.
    #[serde(default)]
    pub argv: Vec<String>,
    /// The commands before each trial, in order.
    #[serde(default)]
    pub setup: Vec<Vec<String>>,
    /// The commands after each trial, in order.
    #[serde(default)]
    pub cleanup: Vec<Vec<String>>,
    /// The oracle group: each case of one group must give the same
    /// checksum in each trial.
    #[serde(default)]
    pub oracle: Option<String>,
}

fn measured() -> Status {
    Status::Measured
}

impl Case {
    /// True when the runner runs the case.
    pub fn runs(&self) -> bool {
        self.status == Status::Measured
    }
}

/// A name of a case, a metric or an oracle group.
pub fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl Manifest {
    /// Read a manifest from its bytes, and check it.
    pub fn parse(bytes: &[u8]) -> Result<Manifest, Error> {
        let m: Manifest =
            serde_json::from_slice(bytes).map_err(|e| Error::Config(format!("the manifest is not valid: {e}")))?;
        m.validate()?;
        Ok(m)
    }

    /// The case of the name `id`.
    pub fn case(&self, id: &str) -> Option<&Case> {
        self.cases.iter().find(|c| c.id == id)
    }

    fn validate(&self) -> Result<(), Error> {
        let bad = |why: String| Err(Error::Config(format!("the manifest is not valid: {why}")));
        if self.schema != SCHEMA {
            return bad(format!("the schema is {:?}, not {SCHEMA:?}", self.schema));
        }
        if self.name.trim().is_empty() || self.name.chars().any(char::is_control) {
            return bad("the name is empty or holds a control character".into());
        }
        if !(1..=MOST_RUNS).contains(&self.runs) {
            return bad(format!("runs is {}, not 1 to {MOST_RUNS}", self.runs));
        }
        if self.timeout_ms == 0 {
            return bad("timeout_ms is 0".into());
        }
        if self.output_limit == 0 {
            return bad("output_limit is 0".into());
        }
        if !valid_name(&self.work) {
            return bad(format!("the work metric {:?} is not a name", self.work));
        }
        if self.failure_markers.iter().any(String::is_empty) {
            return bad("a failure marker is empty".into());
        }
        if self.cases.is_empty() || self.cases.len() > MOST_CASES {
            return bad(format!("{} cases, not 1 to {MOST_CASES}", self.cases.len()));
        }
        for (i, case) in self.cases.iter().enumerate() {
            if !valid_name(&case.id) {
                return bad(format!("the case id {:?} is not a name", case.id));
            }
            if self.cases[..i].iter().any(|c| c.id == case.id) {
                return bad(format!("the case {} is there two times", case.id));
            }
            if let Some(group) = &case.oracle
                && !valid_name(group)
            {
                return bad(format!("the oracle group {group:?} of the case {} is not a name", case.id));
            }
            match case.status {
                Status::Measured => {
                    let empty = |argv: &Vec<String>| argv.first().is_none_or(String::is_empty);
                    if empty(&case.argv) || case.setup.iter().chain(&case.cleanup).any(empty) {
                        return bad(format!("the case {} has an empty argv", case.id));
                    }
                }
                Status::Unavailable | Status::NotApplicable => {
                    if case.reason.as_deref().is_none_or(|r| r.trim().is_empty()) {
                        return bad(format!("the case {} is {} and gives no reason", case.id, case.status.name()));
                    }
                }
                Status::Failed => return bad(format!("the case {} has the status failed", case.id)),
            }
        }
        Ok(())
    }
}
