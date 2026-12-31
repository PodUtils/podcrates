//! The runs of the command of one config: one at a time, with one result for
//! each caller that waits, and none after the command said that the user is
//! signed out.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use pod_ws::headers::Header;
use tokio::sync::watch;
use tokio::task::AbortHandle;
use tokio::time::Instant;

use crate::account::Account;
use crate::command::{self, For};
use crate::config::Command;
use crate::target::Variables;
use crate::{Error, secret};

/// The headers of one run, wiped when the last caller has done with them.
type Output = Result<Arc<Vec<Header>>, Error>;

pub(crate) struct Runs {
    pub(crate) command: Command,
    /// The task of a run has it until its program ended.
    turn: Arc<tokio::sync::Mutex<()>>,
    now: Mutex<Weak<Run>>,
    account: Arc<Account>,
    /// The start of the last run that succeeded, and the count of the changes
    /// then: a proof for each target of the config.
    proved: Mutex<Option<(Instant, u64)>>,
}

/// One run, which ends with the last caller that waits for it.
struct Run {
    why: For,
    /// The count of the changes at its start.
    changes: u64,
    done: watch::Receiver<Option<Output>>,
    task: AbortHandle,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl std::fmt::Debug for Runs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.command.fmt(f)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Runs {
    pub(crate) fn new(command: Command, account: Arc<Account>) -> Arc<Runs> {
        Arc::new(Runs { command, turn: Arc::default(), now: Mutex::default(), account, proved: Mutex::default() })
    }

    /// When the command last succeeded: a success that is younger than `fresh`,
    /// for whichever target, else a new run. So many targets ask one time.
    pub(crate) async fn prove(self: &Arc<Runs>, fresh: Duration, variables: &Arc<Variables>) -> Result<Instant, Error> {
        if let Some(e) = self.account.signed_out() {
            return Err(e);
        }
        let last = *lock(&self.proved);
        let changes = self.account.changes();
        if let Some((at, _)) = last.filter(|(at, then)| *then == changes && at.elapsed() < fresh) {
            return Ok(at);
        }
        let start = Instant::now();
        self.run(For::Proof, variables).await?;
        Ok(start)
    }

    /// The result of a run for `why`: of the one that runs now, where it serves,
    /// else of a new one after it. A drop of the future ends a run that nobody
    /// else waits for.
    pub(crate) async fn run(self: &Arc<Runs>, why: For, variables: &Arc<Variables>) -> Output {
        loop {
            if let Some(e) = self.account.signed_out() {
                return Err(e);
            }
            let run = {
                let mut now = lock(&self.now);
                // A run from before a change can give what was before it.
                let changes = self.account.changes();
                let there = now.upgrade().filter(|run| run.changes == changes && run.done.borrow().is_none());
                there.unwrap_or_else(|| {
                    let run = self.start(why, variables.clone());
                    *now = Arc::downgrade(&run);
                    run
                })
            };
            let mut done = run.done.clone();
            let ended = done.wait_for(Option::is_some).await.ok().and_then(|ended| ended.clone());
            if run.why.serves(why) {
                return ended.unwrap_or_else(|| Err(Error::lost("the runtime of the caller stopped")));
            }
        }
    }

    fn start(self: &Arc<Runs>, why: For, variables: Arc<Variables>) -> Arc<Run> {
        let (tell, done) = watch::channel(None);
        let (runs, changes) = (self.clone(), self.account.changes());
        let task = tokio::spawn(async move {
            let _turn = runs.turn.clone().lock_owned().await;
            // The user can sign in while the command runs.
            let (start, changes) = (Instant::now(), runs.account.changes());
            let ended = runs.once(why, &*variables).await;
            match &ended {
                Ok(_) => *lock(&runs.proved) = Some((start, changes)),
                Err(e) if e.signed_out() => runs.account.sign_out(changes, e),
                Err(_) => {}
            }
            tell.send_replace(Some(ended));
        });
        Arc::new(Run { why, changes, done, task: task.abort_handle() })
    }

    async fn once(&self, why: For, variables: &Variables) -> Output {
        let out = command::run(&self.command, why, variables).await?;
        let headers = if why == For::Proof { Vec::new() } else { secret::of_output(&self.command, &out)? };
        Ok(Arc::new(headers))
    }
}

#[cfg(all(test, unix))]
#[path = "runs_tests.rs"]
mod tests;
