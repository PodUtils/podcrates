//! The runs of the command of one config: one at a time, with one result for
//! each caller that waits, and none after the command said that the user is
//! signed out.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use pod_ws::headers::Header;
use tokio::sync::watch;
use tokio::task::AbortHandle;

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
    signed_out: Mutex<Option<Error>>,
}

/// One run, which ends with the last caller that waits for it.
struct Run {
    why: For,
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
    pub(crate) fn new(command: Command) -> Arc<Runs> {
        Arc::new(Runs { command, turn: Arc::default(), now: Mutex::default(), signed_out: Mutex::default() })
    }

    /// Something changed for the user: the command can run again.
    pub(crate) fn changed(&self) {
        *lock(&self.signed_out) = None;
    }

    /// The result of a run for `why`: of the one that runs now, where it serves,
    /// else of a new one after it. A drop of the future ends a run that nobody
    /// else waits for.
    pub(crate) async fn run(self: &Arc<Runs>, why: For, variables: &Arc<Variables>) -> Output {
        loop {
            if let Some(e) = &*lock(&self.signed_out) {
                return Err(e.clone());
            }
            let run = {
                let mut now = lock(&self.now);
                let there = now.upgrade().filter(|run| run.done.borrow().is_none());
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
        let runs = self.clone();
        let task = tokio::spawn(async move {
            let _turn = runs.turn.clone().lock_owned().await;
            let ended = runs.once(why, &*variables).await;
            if let Err(e) = &ended
                && e.signed_out()
            {
                *lock(&runs.signed_out) = Some(e.clone());
            }
            tell.send_replace(Some(ended));
        });
        Arc::new(Run { why, done, task: task.abort_handle() })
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
