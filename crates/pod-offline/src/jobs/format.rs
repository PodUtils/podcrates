//! The text forms of a job and of its result. A person can read each one
//! and repair it with a text editor.
//!
//! A job (the body of its spool entry):
//!
//! ```text
//! pod-offline job 1
//! arg: /usr/bin/env
//! arg: a value with \n a new line and \\ a backslash
//! env: LANG
//! stdin: 3
//!
//! abc
//! ```
//!
//! A result:
//!
//! ```text
//! pod-offline job result 1
//! outcome: exited 0
//! stdout: <kept> <cut>
//! stderr: <kept> <cut>
//! ```

use std::fmt;
use std::path::Path;

use pod_core::process::Stream;
use pod_identity::PublicKey;

const JOB: &str = "pod-offline job 1\n";
const RESULT: &str = "pod-offline job result 1\n";

/// A job: an argument vector, the names of the variables that it takes
/// from the allow list of the runner, and the bytes of its stdin. `id` is
/// the number of the job for its sender.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub id: u64,
    pub argv: Vec<String>,
    pub env_names: Vec<String>,
    pub stdin: Vec<u8>,
}

impl Job {
    /// A job with no variable and no stdin.
    pub fn new(id: u64, argv: impl IntoIterator<Item = impl Into<String>>) -> Job {
        Job { id, argv: argv.into_iter().map(Into::into).collect(), env_names: Vec::new(), stdin: Vec::new() }
    }

    /// The fault of a job that cannot run: no argument, a first argument
    /// that is not an absolute path, a NUL byte, or a bad variable name.
    pub fn fault(&self) -> Option<String> {
        let Some(program) = self.argv.first() else { return Some("the job has no argument".into()) };
        if !Path::new(program).is_absolute() {
            return Some(format!("the program {program:?} is not an absolute path"));
        }
        if self.argv.iter().any(|a| a.contains('\0')) {
            return Some("an argument has a NUL byte".into());
        }
        self.env_names.iter().find(|n| !variable_name(n)).map(|n| format!("{n:?} is not a variable name"))
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut text = String::from(JOB);
        for arg in &self.argv {
            text.push_str(&format!("arg: {}\n", escape(arg)));
        }
        for name in &self.env_names {
            text.push_str(&format!("env: {name}\n"));
        }
        text.push_str(&format!("stdin: {}\n\n", self.stdin.len()));
        let mut bytes = text.into_bytes();
        bytes.extend_from_slice(&self.stdin);
        bytes
    }

    pub(crate) fn parse(id: u64, bytes: &[u8]) -> Result<Job, String> {
        let (header, body) = split(bytes, JOB)?;
        let mut job = Job { id, argv: Vec::new(), env_names: Vec::new(), stdin: Vec::new() };
        let mut length = None;
        for (key, value) in header {
            match key {
                "arg" => job.argv.push(unescape(value)?),
                "env" => job.env_names.push(value.to_string()),
                "stdin" => length = Some(value.parse::<usize>().map_err(|_| "a bad stdin length".to_string())?),
                other => return Err(format!("a job line names {other:?}")),
            }
        }
        if length != Some(body.len()) {
            return Err(format!("the stdin is {} bytes, and the header says {length:?}", body.len()));
        }
        job.stdin = body.to_vec();
        Ok(job)
    }
}

/// The id of a job in a queue: its number and the key of its sender. Its
/// text is `<number>-<sender hex>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobId {
    pub number: u64,
    pub sender: PublicKey,
}

impl JobId {
    /// The name of the spool file and of the job directory, with no
    /// extension.
    pub(crate) fn key(&self) -> String {
        format!("{:020}-{}", self.number, self.sender.hex())
    }

    /// Read the text of an id.
    pub fn parse(text: &str) -> Option<JobId> {
        let (number, sender) = text.split_once('-')?;
        Some(JobId { number: number.parse().ok()?, sender: PublicKey::parse(sender)? })
    }
}

impl fmt::Display for JobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.number, self.sender.hex())
    }
}

/// How a job ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The program ended with this code.
    Exited(i32),
    /// A signal ended the program.
    Signaled(i32),
    /// The time limit of the runner ended the program.
    TimedOut,
    /// The runner did not start the job: the job is bad, or it names a
    /// variable that the runner does not allow.
    Refused(String),
    /// The program did not start, or its wait failed.
    Failed(String),
    /// The runner stopped between the claim and the result. The job does
    /// not run again.
    Interrupted,
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Outcome::Exited(code) => write!(f, "exited {code}"),
            Outcome::Signaled(signal) => write!(f, "signal {signal}"),
            Outcome::TimedOut => f.write_str("timeout"),
            Outcome::Refused(why) => write!(f, "refused {}", one_line(why)),
            Outcome::Failed(why) => write!(f, "failed {}", one_line(why)),
            Outcome::Interrupted => f.write_str("interrupted"),
        }
    }
}

impl Outcome {
    fn parse(text: &str) -> Result<Outcome, String> {
        let (word, rest) = text.split_once(' ').unwrap_or((text, ""));
        let number = || rest.parse::<i32>().map_err(|_| format!("a bad outcome {text:?}"));
        Ok(match word {
            "exited" => Outcome::Exited(number()?),
            "signal" => Outcome::Signaled(number()?),
            "timeout" => Outcome::TimedOut,
            "refused" => Outcome::Refused(rest.to_string()),
            "failed" => Outcome::Failed(rest.to_string()),
            "interrupted" => Outcome::Interrupted,
            _ => return Err(format!("a bad outcome {text:?}")),
        })
    }
}

/// The result of a job: its outcome, and what the runner kept and cut of
/// each output stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub outcome: Outcome,
    pub stdout: Stream,
    pub stderr: Stream,
}

impl Report {
    pub(crate) fn encode(&self) -> Vec<u8> {
        let stream = |s: &Stream| format!("{} {}", s.kept, s.cut);
        format!(
            "{RESULT}outcome: {}\nstdout: {}\nstderr: {}\n",
            self.outcome,
            stream(&self.stdout),
            stream(&self.stderr)
        )
        .into_bytes()
    }

    pub(crate) fn parse(bytes: &[u8]) -> Result<Report, String> {
        let text = std::str::from_utf8(bytes).map_err(|_| "the result is not UTF-8 text".to_string())?;
        let rest = text.strip_prefix(RESULT).ok_or_else(|| format!("no line {RESULT:?}"))?;
        let (mut outcome, mut stdout, mut stderr) = (None, None, None);
        for line in rest.lines().filter(|l| !l.is_empty()) {
            let (key, value) = line.split_once(": ").ok_or_else(|| format!("a bad result line {line:?}"))?;
            match key {
                "outcome" => outcome = Some(Outcome::parse(value)?),
                "stdout" => stdout = Some(stream(value)?),
                "stderr" => stderr = Some(stream(value)?),
                other => return Err(format!("a result line names {other:?}")),
            }
        }
        match (outcome, stdout, stderr) {
            (Some(outcome), Some(stdout), Some(stderr)) => Ok(Report { outcome, stdout, stderr }),
            _ => Err("a result field is missing".into()),
        }
    }
}

fn stream(value: &str) -> Result<Stream, String> {
    let bad = || format!("a bad stream {value:?}");
    let (kept, cut) = value.split_once(' ').ok_or_else(bad)?;
    Ok(Stream { kept: kept.parse().map_err(|_| bad())?, cut: cut.parse().map_err(|_| bad())? })
}

/// The keys and the values of the header lines.
type Lines<'a> = Vec<(&'a str, &'a str)>;

/// The header lines as keys and values, and the body after the first empty
/// line.
fn split<'a>(bytes: &'a [u8], first: &str) -> Result<(Lines<'a>, &'a [u8]), String> {
    let rest = bytes.strip_prefix(first.as_bytes()).ok_or_else(|| format!("no line {first:?}"))?;
    let end = rest.windows(2).position(|w| w == b"\n\n").map(|at| at + 1);
    let (header, body) = match end {
        Some(at) => (&rest[..at], &rest[at + 1..]),
        None if rest == b"\n" => (&rest[..0], &rest[1..]),
        None => return Err("no empty line after the header".into()),
    };
    let header = std::str::from_utf8(header).map_err(|_| "the header is not UTF-8 text".to_string())?;
    let lines = header
        .lines()
        .map(|line| line.split_once(": ").ok_or_else(|| format!("a bad job line {line:?}")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((lines, body))
}

fn variable_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n")
}

fn unescape(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            _ => return Err(format!("a bad escape in {text:?}")),
        }
    }
    Ok(out)
}

fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_round_trips_with_new_lines_and_binary_stdin() {
        let job = Job {
            id: 9,
            argv: vec!["/bin/x".into(), "a\nb\\c".into(), String::new()],
            env_names: vec!["LANG".into()],
            stdin: vec![0, 10, 10, 255],
        };
        assert_eq!(Job::parse(9, &job.encode()), Ok(job));
        let empty = Job::new(1, ["/bin/true"]);
        assert_eq!(Job::parse(1, &empty.encode()), Ok(empty));
    }

    #[test]
    fn a_report_round_trips() {
        for outcome in [Outcome::Exited(3), Outcome::Signaled(9), Outcome::Refused("no\nway".into())] {
            let report = Report { outcome, stdout: Stream { kept: 5, cut: 7 }, stderr: Stream::default() };
            let back = Report::parse(&report.encode()).expect("a report");
            assert_eq!(back.stdout, report.stdout);
            assert_eq!(back.outcome.to_string(), report.outcome.to_string());
        }
    }

    #[test]
    fn a_job_that_cannot_run_names_its_fault() {
        assert!(Job::new(1, ["env"]).fault().unwrap().contains("absolute"));
        assert!(Job::new(1, Vec::<String>::new()).fault().is_some());
        let mut job = Job::new(1, ["/bin/env"]);
        job.env_names.push("A=B".into());
        assert!(job.fault().unwrap().contains("variable name"));
    }
}
