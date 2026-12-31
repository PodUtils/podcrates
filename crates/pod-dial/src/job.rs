//! The job of a run on Windows: the command with each program that it starts.

use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

use tokio::process::Child;
use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject};

/// The close of its handle ends no program: what a command that ended left
/// behind is its own.
pub(crate) struct Job(OwnedHandle);

impl Job {
    /// The job of `child`, which started just now. A program that it started
    /// before this call is not in it. None: the system gives no job, and the
    /// command alone ends.
    pub(crate) fn of(child: &Child) -> Option<Job> {
        let process = child.raw_handle()?;
        // SAFETY: no name and no attributes; a handle that comes is owned below.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return None;
        }
        // SAFETY: the handle is new, and nobody else has it.
        let job = Job(unsafe { OwnedHandle::from_raw_handle(job) });
        // SAFETY: both handles are open: `child` is borrowed, and `job` is ours.
        (unsafe { AssignProcessToJobObject(job.0.as_raw_handle(), process) } != 0).then_some(job)
    }

    pub(crate) fn end(&self) {
        // SAFETY: the handle is open.
        unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) };
    }
}
