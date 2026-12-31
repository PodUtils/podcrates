//! What the targets of one config know together: that something changed for the
//! user, that the command said "signed out", and which targets the server
//! refused a moment ago.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::Instant;

use crate::Error;

/// The time in which a target whose credentials were refused is not dialed
/// again: the first one, and the most, as it doubles with each refusal.
const BRAKE: Duration = Duration::from_secs(5);
const BRAKE_MOST: Duration = Duration::from_secs(300);

/// The most targets whose refusals are kept.
const BRAKES: usize = 1024;

#[derive(Debug, Default)]
pub(crate) struct Account {
    state: watch::Sender<State>,
    brakes: Mutex<BTreeMap<String, Brake>>,
}

#[derive(Debug, Clone, Default)]
struct State {
    /// How often something changed for the user.
    changes: u64,
    signed_out: Option<Error>,
}

#[derive(Debug)]
struct Brake {
    error: Error,
    until: Instant,
    next: Duration,
}

impl Account {
    fn brakes(&self) -> MutexGuard<'_, BTreeMap<String, Brake>> {
        self.brakes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The count of the changes: what was made before the last one is of
    /// another sign-in.
    pub(crate) fn changes(&self) -> u64 {
        self.state.borrow().changes
    }

    pub(crate) fn changed(&self) {
        self.brakes().clear();
        self.state.send_modify(|state| *state = State { changes: state.changes + 1, signed_out: None });
    }

    /// A run that started after `changes` changes said "signed out". A user who
    /// signed in meanwhile is not signed out.
    pub(crate) fn sign_out(&self, changes: u64, e: &Error) {
        self.state.send_if_modified(|state| {
            let now = state.changes == changes;
            if now {
                state.signed_out = Some(e.clone());
            }
            now
        });
    }

    pub(crate) fn signed_out(&self) -> Option<Error> {
        self.state.borrow().signed_out.clone()
    }

    /// Why a connection that was opened after `changes` changes is not for its
    /// user any more.
    pub(crate) fn over(&self, changes: u64) -> Option<Error> {
        let state = self.state.borrow();
        let other = || Error::lost("something changed for the user after the connection was opened");
        state.signed_out.clone().or_else(|| (state.changes != changes).then(other))
    }

    /// Until [`Account::over`] gives an error.
    pub(crate) async fn until_over(&self, changes: u64) -> Error {
        let mut state = self.state.subscribe();
        loop {
            if let Some(e) = self.over(changes) {
                return e;
            }
            // The sender is `self`, so there is one.
            let _ = state.changed().await;
        }
    }

    /// The refusal of `target` a moment ago, with the time that is left: a caller
    /// that comes again at once must not ask the service again and again.
    pub(crate) fn braked(&self, target: &str) -> Option<Error> {
        let brakes = self.brakes();
        let brake = brakes.get(target)?;
        let left = brake.until.checked_duration_since(Instant::now())?;
        Some(brake.error.clone().waiting(left))
    }

    /// The server refused fresh credentials for `target`.
    pub(crate) fn refused(&self, target: &str, e: &Error) {
        let mut brakes = self.brakes();
        let time = brakes.get(target).map_or(BRAKE, |brake| brake.next);
        if brakes.len() >= BRAKES && !brakes.contains_key(target) {
            brakes.pop_first();
        }
        let next = (2 * time).min(BRAKE_MOST);
        brakes.insert(target.to_string(), Brake { error: e.clone(), until: Instant::now() + time, next });
    }

    /// The server took the credentials for `target`.
    pub(crate) fn took(&self, target: &str) {
        self.brakes().remove(target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The time doubles to its most, another target has none, and a change or a
    /// success ends it.
    #[tokio::test(start_paused = true)]
    async fn a_refused_target_waits_longer_each_time() {
        let account = Account::default();
        let e = Error::lost("refused");
        let mut total = Duration::ZERO;
        for want in [5, 10, 20, 40, 80, 160, 300, 300] {
            assert_eq!(account.braked("vm"), None);
            account.refused("vm", &e);
            assert_eq!(account.braked("vm").unwrap().wait(), Some(Duration::from_secs(want)));
            assert_eq!(account.braked("host"), None, "one target does not stop another one");
            total += Duration::from_secs(want);
            tokio::time::advance(Duration::from_secs(want) + Duration::from_millis(1)).await;
        }
        assert!(total > Duration::from_secs(900));
        account.refused("vm", &e);
        account.changed();
        assert_eq!(account.braked("vm"), None);
        account.refused("vm", &e);
        account.took("vm");
        assert_eq!(account.braked("vm"), None);
        for n in 0..2 * BRAKES {
            account.refused(&n.to_string(), &e);
        }
        assert_eq!(account.brakes().len(), BRAKES);
    }
}
