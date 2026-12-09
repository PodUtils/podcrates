//! A guard for a call that a leak of a descriptor can block with no end.
//!
//! The start of a run waits for the end of file of its readiness pipe, so
//! an init that keeps a copy of the pipe holds the start for the life of the
//! payload. The guard ends the test binary with a message after a limit, so
//! that the defect fails the run at once instead of holding it to the limit
//! of the job.

use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

/// The guard: it ends the process unless it is dropped in time.
pub struct Watchdog(Sender<()>);

/// Guard the next `secs` s: if the guard still lives after that, print
/// `what` and end the process with code 101.
pub fn watchdog(what: &'static str, secs: u64) -> Watchdog {
    let (tx, rx) = channel::<()>();
    std::thread::spawn(move || {
        if rx.recv_timeout(Duration::from_secs(secs)).is_err_and(|e| e == std::sync::mpsc::RecvTimeoutError::Timeout) {
            eprintln!("{what}: no end in {secs} s: the init held a pipe of the caller");
            std::process::exit(101);
        }
    });
    Watchdog(tx)
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}
