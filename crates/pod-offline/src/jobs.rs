//! A queue of jobs over the spool: a job that a peer submits while the
//! runner is away runs one time at the next run of the runner, with no
//! shell, and its sender collects the result by its id (PodUtils/podnet#824).
//!
//! The queue is a directory:
//!
//! ```text
//! DIR/spool/            the spool of the submitted jobs (crate::spool)
//! DIR/jobs/<KEY>/       the claim of one job: the directory exists
//!     job               the body of the job, as it was submitted
//!     stdout, stderr    the output, each at most the output limit
//!     result            how the run ended; written last, in one rename
//! DIR/runner.lock       the lock of the one runner of the queue
//! ```
//!
//! `KEY` is the stem of the spool file: `<number, 20 digits>-<sender>`.
//!
//! The rules:
//!
//! * **One run.** [`Runner::run_next`] makes the directory of the job
//!   before it removes the spool entry and before it starts the program.
//!   A directory that exists is a job that ran or that runs: the runner
//!   never runs that job again. A crash between the claim and the result
//!   leaves a job with no result; the next runner, and a collect while no
//!   runner holds the lock, give it as [`Outcome::Interrupted`].
//! * **No shell.** The first argument is an absolute path, and the runner
//!   gives the argument vector to `execve` as it is
//!   ([`pod_core::process::capped`]).
//! * **No environment of the sender.** A job names variables; the runner
//!   gives each from its own allow list, and refuses a job that names a
//!   variable that is not in the list.
//! * **A bounded output.** Each of stdout and stderr keeps at most the
//!   output limit of the runner. The rest is read and counted, and the
//!   result keeps the count ([`Report::stdout`]).
//! * **Collect, then forget.** [`Queue::collect`] reads the result and
//!   deletes nothing. [`Queue::forget`] deletes the job after the collector
//!   took it. A collect of an id that is not in the queue is
//!   [`crate::Error::NoSuchJob`].

mod format;
mod queue;
mod runner;

pub use format::{Job, JobId, Outcome, Report};
pub use pod_core::process::Stream;
pub use queue::{Collected, Queue};
pub use runner::{Limits, Runner};
