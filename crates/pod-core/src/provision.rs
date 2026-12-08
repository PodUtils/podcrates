//! A provision that removes what it made when it does not end in a commit:
//! on an error, a drop, a panic, and on `SIGINT`, `SIGTERM` or `SIGHUP`
//! (GitHub #309).
//!
//! [`Provision::start`] arms the guard before the first resource. Each
//! resource comes from [`Provision::make`], which holds the guard while it
//! makes the resource and records its undo step: a signal waits for that
//! step, so no resource is made and not recorded. [`Provision::commit`]
//! ends the guard: the resources then belong to the caller, and the
//! signals have their earlier actions again. With no commit, the undo
//! steps run once, the last first, and a step that panics does not stop
//! the others.
//!
//! On a signal of [`SIGNALS`], a thread of this module runs the undo steps
//! of each live provision of the process, the last provision first, then
//! puts the default action of the signal back and sends it again: the
//! process ends with the status of the signal. A thread that then calls
//! [`Provision::start`] or [`Provision::make`] waits for that end, so it
//! makes no new resource. A signal that is ignored when the first live
//! guard starts stays ignored (a run under `nohup` continues on `SIGHUP`).
//! On a system that is not Unix, only an error, a drop and a panic run the
//! steps. No guard survives `SIGKILL`.
//!
//! A caller writes its state after [`Provision::commit`], so a stopped
//! provision leaves no state and no resource.

use std::io;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[cfg(unix)]
mod signal;
#[cfg(unix)]
pub use signal::SIGNALS;

/// One undo step.
type Step = Box<dyn FnOnce() + Send>;

/// The undo steps of one provision.
#[derive(Default)]
struct Steps {
    list: Vec<Step>,
    /// A signal ran the steps: the process ends soon.
    ended: bool,
}

/// The lock of `steps`. A panic of a step or of a make poisons nothing
/// that matters: the list stays whole.
fn hold(steps: &Mutex<Steps>) -> MutexGuard<'_, Steps> {
    steps.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Run each step once, the last first.
fn undo(steps: &mut Steps) {
    while let Some(step) = steps.list.pop() {
        let _ = std::panic::catch_unwind(AssertUnwindSafe(step));
    }
}

/// Wait for the end of the process that a signal started.
fn wait_for_the_end() -> ! {
    loop {
        std::thread::park();
    }
}

/// The guard of one provision. Keep it in a named value until the commit:
/// a guard that is dropped at once removes each resource at once.
#[must_use = "a dropped provision removes what it made"]
pub struct Provision {
    steps: Arc<Mutex<Steps>>,
}

impl Provision {
    /// Arm a guard: from now, a signal of [`SIGNALS`] runs its undo steps.
    /// An error comes only from the first live guard of the process, when
    /// the system gives no pipe or no thread for the signals.
    pub fn start() -> io::Result<Provision> {
        let steps = Arc::new(Mutex::new(Steps::default()));
        #[cfg(unix)]
        signal::enter(&steps)?;
        Ok(Provision { steps })
    }

    /// Make one resource with `create`, and record the step that removes
    /// it, which `undo` gives from the resource. An error of `create`
    /// records no step: `create` removes its own part.
    pub fn make<T, E, U>(&self, create: impl FnOnce() -> Result<T, E>, undo: impl FnOnce(&T) -> U) -> Result<T, E>
    where
        U: FnOnce() + Send + 'static,
    {
        let mut steps = hold(&self.steps);
        if steps.ended {
            drop(steps);
            wait_for_the_end();
        }
        let made = create()?;
        steps.list.push(Box::new(undo(&made)));
        Ok(made)
    }

    /// The count of the resources that the guard holds.
    pub fn len(&self) -> usize {
        hold(&self.steps).list.len()
    }

    /// True when the guard holds no resource.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// End the guard and keep each resource. Write the state after this.
    pub fn commit(self) {
        hold(&self.steps).list.clear();
    }

    /// End the guard and remove each resource, the last first: the same as
    /// a drop, by name.
    pub fn abort(self) {}
}

impl Drop for Provision {
    fn drop(&mut self) {
        undo(&mut hold(&self.steps));
        #[cfg(unix)]
        signal::leave(&self.steps);
    }
}

#[cfg(test)]
mod tests;
