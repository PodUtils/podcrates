//! The validator of a directory of evidence against its manifest.
//!
//! The check trusts no derived value: it reads each raw file again. Each
//! fault is a [`Refusal`] with its [`Kind`]; the check gives all of them.

use std::collections::BTreeMap;

use crate::evidence::{self, Files};
use crate::judge;
use crate::manifest::Manifest;
use crate::record::{self, COMMANDS, Cell, Command, SUMMARY, Summary, TRIALS, Trial};
use crate::{Error, stats};

/// The kind of a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A file is not a record of its schema and version.
    Schema,
    /// The summary is not of this manifest.
    ManifestDigest,
    /// A file that the summary or a trial names is not there.
    MissingFile,
    /// A file is there and the summary does not name it.
    ExtraFile,
    /// A file does not have the SHA-256 of the summary.
    FileDigest,
    /// A case and run has no command record, more than one, or a record
    /// that the manifest does not ask for.
    Command,
    /// A case and run has no trial record, more than one, or a record that
    /// the manifest does not ask for.
    Trial,
    /// A recorded argv is not the argv of the manifest.
    Argv,
    /// A stored output is not the output of its trial record.
    Output,
    /// The metrics of a record are not the metrics of its stored stdout.
    Metrics,
    /// The `ok` or the reason of a record is not the judgement of its
    /// stored output.
    Judgement,
    /// A setup command of a trial failed.
    Setup,
    /// A process of a trial stayed after it.
    Leftover,
    /// A cell of the summary is not the cell of the trials: the status,
    /// the reason, `n` or `n_ok`.
    Cell,
    /// A statistic of the summary is not the statistic of the trials.
    Stats,
}

/// One fault of the evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub kind: Kind,
    pub text: String,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// The faults that the check found so far.
struct Faults(Vec<Refusal>);

impl Faults {
    fn add(&mut self, kind: Kind, text: String) {
        self.0.push(Refusal { kind, text });
    }
}

/// Check the evidence `files` against the manifest of the bytes
/// `manifest`. The cells of the summary when each check holds; else each
/// refusal, as [`Error::Refused`].
pub fn check(manifest: &[u8], files: &Files) -> Result<Vec<Cell>, Error> {
    let m = Manifest::parse(manifest)?;
    let mut f = Faults(Vec::new());
    let Some(summary) = read_summary(files, &mut f) else {
        return Err(Error::Refused(f.0));
    };
    let digest = crate::sha256_hex(manifest);
    if summary.manifest_sha256 != digest {
        f.add(
            Kind::ManifestDigest,
            format!("the summary is of the manifest {}, not of this manifest {digest}", summary.manifest_sha256),
        );
    }
    digests(&summary, files, &mut f);
    let commands = read_lines::<Command>(files, COMMANDS, record::COMMAND_SCHEMA, |c| &c.schema, &mut f);
    let trials = read_lines::<Trial>(files, TRIALS, record::TRIAL_SCHEMA, |t| &t.schema, &mut f);
    map_commands(&m, &commands, &mut f);
    let trials = map_trials(&m, trials, &mut f);
    let judged: Vec<Trial> = trials.iter().map(|t| trial(&m, t, files, &mut f)).collect();
    cells(&m, &summary, &judged, &mut f);
    if f.0.is_empty() { Ok(summary.cells) } else { Err(Error::Refused(f.0)) }
}

fn read_summary(files: &Files, f: &mut Faults) -> Option<Summary> {
    let Some(bytes) = files.get(SUMMARY) else {
        f.add(Kind::MissingFile, format!("{SUMMARY} is not there"));
        return None;
    };
    match serde_json::from_slice::<Summary>(bytes) {
        Ok(s) if s.schema == record::SUMMARY_SCHEMA => Some(s),
        Ok(s) => {
            f.add(Kind::Schema, format!("{SUMMARY}: the schema is {:?}, not {:?}", s.schema, record::SUMMARY_SCHEMA));
            None
        }
        Err(e) => {
            f.add(Kind::Schema, format!("{SUMMARY}: {e}"));
            None
        }
    }
}

/// Each file but the summary has the SHA-256 that the summary names, and
/// the summary names no other file.
fn digests(s: &Summary, files: &Files, f: &mut Faults) {
    for (name, want) in &s.files {
        match files.get(name) {
            None => f.add(Kind::MissingFile, format!("{name}: the summary names it, and it is not there")),
            Some(bytes) => {
                let got = crate::sha256_hex(bytes);
                if &got != want {
                    f.add(Kind::FileDigest, format!("{name}: the SHA-256 is {got}, the summary says {want}"));
                }
            }
        }
    }
    for name in files.keys().filter(|n| n.as_str() != SUMMARY && !s.files.contains_key(*n)) {
        f.add(Kind::ExtraFile, format!("{name}: the summary does not name it"));
    }
}

fn read_lines<T: serde::de::DeserializeOwned>(
    files: &Files,
    name: &str,
    schema: &str,
    of: impl Fn(&T) -> &String,
    f: &mut Faults,
) -> Vec<T> {
    let Some(bytes) = files.get(name) else {
        f.add(Kind::MissingFile, format!("{name} is not there"));
        return Vec::new();
    };
    match evidence::lines::<T>(bytes) {
        Ok(all) => {
            let (good, bad): (Vec<T>, Vec<T>) = all.into_iter().partition(|r| of(r) == schema);
            if let Some(r) = bad.first() {
                f.add(Kind::Schema, format!("{name}: a record has the schema {:?}, not {schema:?}", of(r)));
            }
            good
        }
        Err(e) => {
            f.add(Kind::Schema, format!("{name}: {e}"));
            Vec::new()
        }
    }
}

/// The case and run of each record, and whether the manifest asks for it.
fn wanted(m: &Manifest, case: &str, run: u32) -> bool {
    m.case(case).is_some_and(|c| c.runs()) && (1..=m.runs).contains(&run)
}

/// Each case and run of the manifest has exactly one command record, with
/// the argv of the manifest.
fn map_commands(m: &Manifest, commands: &[Command], f: &mut Faults) {
    let mut seen: BTreeMap<(&str, u32), u32> = BTreeMap::new();
    for c in commands {
        if !wanted(m, &c.case, c.run) {
            f.add(Kind::Command, format!("{COMMANDS}: the case {} run {} is not of the manifest", c.case, c.run));
            continue;
        }
        *seen.entry((c.case.as_str(), c.run)).or_default() += 1;
        let want = &m.case(&c.case).map(|k| k.argv.clone()).unwrap_or_default();
        if &c.argv != want {
            f.add(
                Kind::Argv,
                format!("{COMMANDS}: the case {} run {}: the argv is not of the manifest", c.case, c.run),
            );
        }
    }
    for case in m.cases.iter().filter(|c| c.runs()) {
        for run in 1..=m.runs {
            match seen.get(&(case.id.as_str(), run)).copied().unwrap_or(0) {
                1 => {}
                0 => f.add(Kind::Command, format!("{COMMANDS}: the case {} run {run} has no record", case.id)),
                n => f.add(Kind::Command, format!("{COMMANDS}: the case {} run {run} has {n} records", case.id)),
            }
        }
    }
}

/// Each case and run of the manifest has exactly one trial record. The
/// trials that the manifest asks for, one for each case and run.
fn map_trials(m: &Manifest, trials: Vec<Trial>, f: &mut Faults) -> Vec<Trial> {
    let mut by: BTreeMap<(String, u32), Vec<Trial>> = BTreeMap::new();
    for t in trials {
        if wanted(m, &t.case, t.run) {
            by.entry((t.case.clone(), t.run)).or_default().push(t);
        } else {
            f.add(Kind::Trial, format!("{TRIALS}: the case {} run {} is not of the manifest", t.case, t.run));
        }
    }
    let mut out = Vec::new();
    for case in m.cases.iter().filter(|c| c.runs()) {
        for run in 1..=m.runs {
            match by.remove(&(case.id.clone(), run)) {
                None => f.add(Kind::Trial, format!("{TRIALS}: the case {} run {run} has no record", case.id)),
                Some(v) if v.len() > 1 => {
                    f.add(Kind::Trial, format!("{TRIALS}: the case {} run {run} has {} records", case.id, v.len()))
                }
                Some(mut v) => out.extend(v.pop()),
            }
        }
    }
    out
}

/// The checks of one trial against the manifest and its stored output. The
/// trial with the metrics and the judgement of its stored output.
fn trial(m: &Manifest, t: &Trial, files: &Files, f: &mut Faults) -> Trial {
    let at = format!("{TRIALS}: the case {} run {}", t.case, t.run);
    // map_trials keeps the trials of the cases of the manifest alone.
    let case = m.case(&t.case).cloned().unwrap_or_else(|| m.cases[0].clone());
    let setup: Vec<Vec<String>> = t.setup.iter().map(|s| s.argv.clone()).collect();
    let cleanup: Vec<Vec<String>> = t.cleanup.iter().map(|s| s.argv.clone()).collect();
    let trial_argv = t.trial.as_ref().map(|s| &s.argv);
    // A setup stops at its first failure: the recorded steps are a prefix
    // of the manifest's, and all of them when each is ok.
    let setup_ok = t.setup.iter().all(|s| s.ok());
    let setup_fits = if setup_ok { setup == case.setup } else { case.setup.starts_with(&setup) };
    if t.argv != case.argv || trial_argv.is_some_and(|a| a != &case.argv) || !setup_fits || cleanup != case.cleanup {
        f.add(Kind::Argv, format!("{at}: a recorded argv is not the argv of the manifest"));
    }
    if setup_ok == t.trial.is_none() {
        f.add(
            Kind::Judgement,
            format!("{at}: the trial command ran after a failed setup, or did not run after an ok setup"),
        );
    }
    if !setup_ok {
        f.add(Kind::Setup, format!("{at}: a setup command failed"));
    }
    if t.leftover > 0 {
        f.add(Kind::Leftover, format!("{at}: {} processes stayed after the trial", t.leftover));
    }
    let mut stored = Vec::new();
    for (out, want) in
        [(&t.stdout, record::stdout_file(&t.case, t.run)), (&t.stderr, record::stderr_file(&t.case, t.run))]
    {
        if out.file != want {
            f.add(Kind::Output, format!("{at}: the output file is {:?}, not {want:?}", out.file));
        }
        let Some(bytes) = files.get(&want) else {
            f.add(Kind::MissingFile, format!("{at}: {want} is not there"));
            stored.push(Vec::new());
            continue;
        };
        let got = crate::sha256_hex(bytes);
        if got != out.sha256 || bytes.len() as u64 != out.bytes {
            f.add(Kind::Output, format!("{at}: {want} is not the output of the record"));
        }
        if bytes.len() as u64 > m.output_limit {
            f.add(Kind::Output, format!("{at}: {want} is larger than the limit of {} bytes", m.output_limit));
        }
        stored.push(bytes.clone());
    }
    let (stdout, stderr) = (&stored[0], &stored[1]);
    let parsed = judge::parse(stdout);
    if parsed.metrics != t.metrics || parsed.checksum != t.checksum {
        f.add(Kind::Metrics, format!("{at}: the metrics or the checksum are not the ones of the stored stdout"));
    }
    let reason = judge::judge(m, t, stdout, stderr);
    if t.ok != reason.is_none() || t.reason != reason {
        let says = if t.ok { "ok".to_string() } else { format!("not ok ({})", t.reason.as_deref().unwrap_or("")) };
        let is = reason.as_ref().map(|r| format!("not ok ({r})")).unwrap_or_else(|| "ok".into());
        f.add(Kind::Judgement, format!("{at}: the record says {says}; the stored output gives {is}"));
    }
    Trial { metrics: parsed.metrics, checksum: parsed.checksum, ok: reason.is_none(), reason, ..t.clone() }
}

/// Each cell of the summary is the cell of `judged`: the trials with the
/// metrics and the judgement of their stored output, not of their records.
fn cells(m: &Manifest, s: &Summary, judged: &[Trial], f: &mut Faults) {
    let want = crate::summary::cells(m, judged);
    if s.cells.len() != want.len() || s.cells.iter().zip(&want).any(|(a, b)| a.case != b.case) {
        f.add(Kind::Cell, format!("{SUMMARY}: the cells are not one for each case of the manifest, in its order"));
        return;
    }
    for (got, want) in s.cells.iter().zip(&want) {
        let at = format!("{SUMMARY}: the cell {}", got.case);
        if (got.status, &got.reason, got.n, got.n_ok) != (want.status, &want.reason, want.n, want.n_ok) {
            f.add(
                Kind::Cell,
                format!(
                    "{at}: the summary says {} with n {} and n_ok {}; the trials give {} with n {} and n_ok {}{}",
                    got.status.name(),
                    got.n,
                    got.n_ok,
                    want.status.name(),
                    want.n,
                    want.n_ok,
                    want.reason.as_deref().map(|r| format!(" ({r})")).unwrap_or_default()
                ),
            );
        }
        let same_wall = match (&got.wall_ns, &want.wall_ns) {
            (Some(a), Some(b)) => stats::same(a, b),
            (None, None) => true,
            _ => false,
        };
        let same_metrics = got.metrics.len() == want.metrics.len()
            && got.metrics.iter().all(|(k, a)| want.metrics.get(k).is_some_and(|b| stats::same(a, b)));
        if !same_wall || !same_metrics {
            f.add(Kind::Stats, format!("{at}: a statistic is not the statistic of the ok trials"));
        }
    }
}
