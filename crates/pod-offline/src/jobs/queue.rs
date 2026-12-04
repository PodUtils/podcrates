//! The queue: the submit of a job, and the collect of its result by id.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use pod_core::lock::{FileLock, Mode};
use pod_core::process::Stream;
use pod_identity::Identity;

use super::format::{Job, JobId, Outcome, Report};
use crate::Error;
use crate::spool::{Entry, Spool};

pub(super) const LOCK: &str = "runner.lock";

/// A queue of jobs in a directory (the layout is in [`super`]).
#[derive(Debug, Clone)]
pub struct Queue {
    dir: PathBuf,
    spool: Spool,
    jobs: PathBuf,
}

/// The result of a job, as [`Queue::collect`] read it. The job stays in
/// the queue until [`Queue::forget`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collected {
    pub id: JobId,
    pub job: Job,
    pub report: Report,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Queue {
    /// Take `dir` as a queue, and make its directories when they do not
    /// exist: the side that submits.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Queue, Error> {
        let dir = dir.into();
        let spool = Spool::open(dir.join("spool"))?;
        let jobs = dir.join("jobs");
        fs::create_dir_all(&jobs).map_err(|e| Error::file(&jobs, e))?;
        Ok(Queue { dir, spool, jobs })
    }

    /// Take `dir` as a queue, and make nothing: the side that runs and the
    /// side that collects. A queue whose directory or part is missing is
    /// [`Error::SpoolMissing`], never an empty queue.
    pub fn existing(dir: impl Into<PathBuf>) -> Result<Queue, Error> {
        let dir = dir.into();
        match fs::metadata(&dir) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(Error::SpoolNotDirectory { path: dir }),
            Err(_) => return Err(Error::SpoolMissing { path: dir }),
        }
        let spool = Spool::existing(dir.join("spool"))?;
        let jobs = Spool::existing(dir.join("jobs"))?.dir().to_path_buf();
        Ok(Queue { dir, spool, jobs })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub(super) fn spool(&self) -> &Spool {
        &self.spool
    }

    pub(super) fn lock_path(&self) -> PathBuf {
        self.dir.join(LOCK)
    }

    pub(super) fn job_dir(&self, id: &JobId) -> PathBuf {
        self.jobs.join(id.key())
    }

    pub(super) fn jobs_dir(&self) -> &Path {
        &self.jobs
    }

    /// Put `job` into the queue for the runner, as `sender`. A job that
    /// cannot run is [`Error::JobBad`]; a number of the sender that is in
    /// the queue already is [`Error::SequenceTaken`].
    pub fn submit(&self, sender: &Identity, job: &Job) -> Result<JobId, Error> {
        if let Some(why) = job.fault() {
            return Err(Error::JobBad { why });
        }
        let id = JobId { number: job.id, sender: sender.public() };
        if self.job_dir(&id).exists() {
            return Err(Error::SequenceTaken { sequence: job.id, sender: id.sender.hex() });
        }
        self.spool.put(sender, job.id, &job.encode())?;
        Ok(id)
    }

    /// The result of the job `id`. A job in the spool is
    /// [`Error::JobPending`] `queued`; a job that the runner runs now is
    /// `running`; a job with a claim and no result while no runner holds
    /// the lock is [`Outcome::Interrupted`]. An id that the queue does not
    /// hold is [`Error::NoSuchJob`].
    pub fn collect(&self, id: &JobId) -> Result<Collected, Error> {
        let dir = self.job_dir(id);
        if !dir.is_dir() {
            if self.entry(id)?.is_some() {
                return Err(Error::JobPending { id: id.to_string(), state: "queued" });
            }
            return Err(Error::NoSuchJob { id: id.to_string() });
        }
        let job_bytes = fs::read(dir.join("job")).map_err(|e| Error::file(dir.join("job"), e))?;
        let job = Job::parse(id.number, &job_bytes).map_err(|why| Error::Spool { path: dir.join("job"), why })?;
        let stdout = read_or_empty(&dir.join("stdout"))?;
        let stderr = read_or_empty(&dir.join("stderr"))?;
        let report = match read_result(&dir)? {
            Some(report) => report,
            None if self.runner_runs()? => return Err(Error::JobPending { id: id.to_string(), state: "running" }),
            None => Report {
                outcome: Outcome::Interrupted,
                stdout: Stream { kept: stdout.len() as u64, cut: 0 },
                stderr: Stream { kept: stderr.len() as u64, cut: 0 },
            },
        };
        Ok(Collected { id: id.clone(), job, report, stdout, stderr })
    }

    /// Delete the job of `collected`, after the collector took it. A second
    /// collect of the id is then [`Error::NoSuchJob`].
    pub fn forget(&self, collected: &Collected) -> Result<(), Error> {
        // A crash of the runner between its claim and its consume leaves the
        // entry in the spool: it goes first, so that no later run takes it.
        if let Some(entry) = self.entry(&collected.id)? {
            self.spool.consume(&entry)?;
        }
        let dir = self.job_dir(&collected.id);
        match fs::remove_dir_all(&dir) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(Error::NoSuchJob { id: collected.id.to_string() }),
            Err(e) => Err(Error::file(dir, e)),
        }
    }

    /// The spool entry of `id`, when it is in the spool.
    pub(super) fn entry(&self, id: &JobId) -> Result<Option<Entry>, Error> {
        Ok(self.spool.entries()?.into_iter().find(|e| e.sequence == id.number && e.sender == id.sender))
    }

    /// True when a runner holds the lock of the queue.
    fn runner_runs(&self) -> Result<bool, Error> {
        let path = self.lock_path();
        if !path.exists() {
            return Ok(false);
        }
        let lock = FileLock::try_lock_existing(&path, Mode::Exclusive)
            .map_err(|f| Error::Spool { path: path.clone(), why: f.to_string() })?;
        Ok(lock.is_none())
    }
}

/// The report of the job directory `dir`, when the runner wrote it.
pub(super) fn read_result(dir: &Path) -> Result<Option<Report>, Error> {
    let path = dir.join("result");
    match fs::read(&path) {
        Ok(bytes) => Report::parse(&bytes).map(Some).map_err(|why| Error::Spool { path, why }),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::file(path, e)),
    }
}

fn read_or_empty(path: &Path) -> Result<Vec<u8>, Error> {
    match fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(Error::file(path, e)),
    }
}
