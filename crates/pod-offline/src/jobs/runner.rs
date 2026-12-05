//! The runner: it takes each job of the queue one time and runs it with no
//! shell, with the environment of its allow list and a bounded output.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use pod_core::lock::{FileLock, Mode};
use pod_core::process::Stream;
use pod_core::process::capped::{Capped, Spec, run_capped};

use super::format::{Job, JobId, Outcome, Report};
use super::queue::{Queue, read_result};
use crate::Error;

/// The limits of each run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The most bytes of stdout, and of stderr, that a job keeps.
    pub output: u64,
    /// The time limit of a run.
    pub time: Duration,
}

/// The one runner of a queue. It holds the lock of the queue for its life.
#[derive(Debug)]
pub struct Runner {
    queue: Queue,
    allow: Vec<(String, OsString)>,
    limits: Limits,
    _lock: FileLock,
}

impl Runner {
    /// The runner of `queue`, with the variables of `allow` (a name and its
    /// value) and `limits`. A queue that another runner holds is
    /// [`Error::RunnerBusy`]. Each job that a stopped runner left with no
    /// result gets [`Outcome::Interrupted`], and each spool entry of a job
    /// that has a claim goes: no job runs again.
    pub fn open(queue: Queue, allow: Vec<(String, OsString)>, limits: Limits) -> Result<Runner, Error> {
        let path = queue.lock_path();
        let lock = FileLock::try_lock(&path, Mode::Exclusive)
            .map_err(|f| Error::Spool { path: path.clone(), why: f.to_string() })?
            .ok_or(Error::RunnerBusy { path })?;
        let runner = Runner { queue, allow, limits, _lock: lock };
        runner.recover()?;
        Ok(runner)
    }

    pub fn queue(&self) -> &Queue {
        &self.queue
    }

    /// Run the next job of the spool, and give its id and its report.
    /// `Ok(None)` when the spool has no job.
    pub fn run_next(&self) -> Result<Option<(JobId, Report)>, Error> {
        let spool = self.queue.spool();
        let (id, entry, dir) = loop {
            let Some(entry) = spool.receive()? else { return Ok(None) };
            let id = JobId { number: entry.sequence, sender: entry.sender };
            let dir = self.queue.job_dir(&id);
            // The claim. A directory that exists is a job that ran: the
            // entry is the copy that a crash before the consume left.
            match fs::create_dir(&dir) {
                Ok(()) => break (id, entry, dir),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => spool.consume(&entry)?,
                Err(e) => return Err(Error::file(&dir, e)),
            }
        };
        write_synced(&dir.join("job"), &entry.body)?;
        sync_dir(self.queue.jobs_dir())?;
        spool.consume(&entry)?;
        let report = match Job::parse(id.number, &entry.body) {
            Ok(job) => self.run(&job, &dir)?,
            Err(why) => refused(why),
        };
        write_result(&dir, &report)?;
        Ok(Some((id, report)))
    }

    /// Run each job of the spool, and give each id with its report: the
    /// work of one connection.
    pub fn run_pending(&self) -> Result<Vec<(JobId, Report)>, Error> {
        let mut done = Vec::new();
        while let Some(ran) = self.run_next()? {
            done.push(ran);
        }
        Ok(done)
    }

    fn run(&self, job: &Job, dir: &Path) -> Result<Report, Error> {
        if let Some(why) = job.fault() {
            return Ok(refused(why));
        }
        let mut env = Vec::with_capacity(job.env_names.len());
        for name in &job.env_names {
            match self.allow.iter().find(|(allowed, _)| allowed == name) {
                Some((name, value)) => env.push((OsString::from(name), value.clone())),
                None => return Ok(refused(format!("the runner does not allow the variable {name}"))),
            }
        }
        let argv: Vec<OsString> = job.argv.iter().map(OsString::from).collect();
        let spec = Spec {
            program: Path::new(&job.argv[0]),
            argv: &argv,
            env: &env,
            input: &job.stdin,
            keep: self.limits.output,
            limit: self.limits.time,
        };
        let stdout = create(&dir.join("stdout"))?;
        let stderr = create(&dir.join("stderr"))?;
        let report = match run_capped(&spec, stdout, stderr) {
            Ok(capped) => report(capped),
            Err(fault) => Report {
                outcome: Outcome::Failed(fault.to_string()),
                stdout: Stream::default(),
                stderr: Stream::default(),
            },
        };
        for name in ["stdout", "stderr"] {
            let path = dir.join(name);
            fs::File::open(&path).and_then(|f| f.sync_all()).map_err(|e| Error::file(&path, e))?;
        }
        Ok(report)
    }

    /// Close the work of a runner that stopped: a claim with no result is
    /// interrupted, and a spool entry of a claimed job goes.
    fn recover(&self) -> Result<(), Error> {
        let jobs = self.queue.jobs_dir();
        let listing = fs::read_dir(jobs).map_err(|e| Error::file(jobs, e))?;
        for item in listing {
            let dir: PathBuf = item.map_err(|e| Error::file(jobs, e))?.path();
            if !dir.is_dir() || read_result(&dir)?.is_some() {
                continue;
            }
            let size = |name: &str| fs::metadata(dir.join(name)).map(|m| m.len()).unwrap_or(0);
            let report = Report {
                outcome: Outcome::Interrupted,
                stdout: Stream { kept: size("stdout"), cut: 0 },
                stderr: Stream { kept: size("stderr"), cut: 0 },
            };
            write_result(&dir, &report)?;
        }
        let spool = self.queue.spool();
        for entry in spool.entries()? {
            let id = JobId { number: entry.sequence, sender: entry.sender };
            if self.queue.job_dir(&id).exists() {
                spool.consume(&entry)?;
            }
        }
        Ok(())
    }
}

fn report(capped: Capped) -> Report {
    let outcome = match (capped.timed_out, capped.code, capped.signal) {
        (true, _, _) => Outcome::TimedOut,
        (false, Some(code), _) => Outcome::Exited(code),
        (false, None, Some(signal)) => Outcome::Signaled(signal),
        (false, None, None) => Outcome::Failed("the program ended with no code and no signal".into()),
    };
    Report { outcome, stdout: capped.stdout, stderr: capped.stderr }
}

fn refused(why: String) -> Report {
    Report { outcome: Outcome::Refused(why), stdout: Stream::default(), stderr: Stream::default() }
}

fn create(path: &Path) -> Result<fs::File, Error> {
    fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| Error::file(path, e))
}

fn write_synced(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    use std::io::Write;
    let mut file = fs::File::create(path).map_err(|e| Error::file(path, e))?;
    file.write_all(bytes).and_then(|()| file.sync_all()).map_err(|e| Error::file(path, e))
}

/// Write the result of the job directory `dir` in one atomic replace: a
/// reader sees no result or a whole one. A result whose directory entry is
/// not on disk is an error, as a crash could lose it.
fn write_result(dir: &Path, report: &Report) -> Result<(), Error> {
    let result = dir.join("result");
    let commit = pod_core::files::replace(&result, &report.encode(), pod_core::files::Mode::Private)
        .map_err(|e| Error::file(&result, e))?;
    match commit {
        pod_core::files::Commit::Durable => Ok(()),
        pod_core::files::Commit::InstalledUnconfirmed(e) | pod_core::files::Commit::InPlace(e) => {
            Err(Error::file(&result, e))
        }
    }
}

fn sync_dir(dir: &Path) -> Result<(), Error> {
    fs::File::open(dir).and_then(|d| d.sync_all()).map_err(|e| Error::file(dir, e))
}
