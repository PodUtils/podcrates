//! The steps of a provision on an error, a drop, a panic and a commit, and
//! on each signal of the list in a child process.

#[cfg(unix)]
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::*;

/// A step that writes `name` into `log` when it runs.
fn note(log: &Arc<Mutex<Vec<&'static str>>>, name: &'static str) -> impl FnOnce() + Send + 'static {
    let log = Arc::clone(log);
    move || log.lock().unwrap().push(name)
}

#[test]
fn an_error_and_a_drop_remove_each_resource_the_last_first() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let run = || -> Result<(), &'static str> {
        let p = Provision::start().unwrap();
        p.make(|| Ok::<_, &str>(1), |_| note(&log, "one"))?;
        p.make(|| Ok::<_, &str>(2), |_| note(&log, "two"))?;
        assert_eq!(p.len(), 2);
        p.make(|| Err("the third failed"), |_: &u8| note(&log, "three"))?;
        p.commit();
        Ok(())
    };
    assert_eq!(run(), Err("the third failed"));
    assert_eq!(*log.lock().unwrap(), ["two", "one"]);
}

#[test]
fn a_commit_keeps_each_resource() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let p = Provision::start().unwrap();
    let n = p.make(|| Ok::<_, ()>(7), |n| note(&log, if *n == 7 { "seven" } else { "other" })).unwrap();
    assert_eq!(n, 7);
    assert!(!p.is_empty());
    p.commit();
    assert!(log.lock().unwrap().is_empty());
    let p = Provision::start().unwrap();
    p.make(|| Ok::<_, ()>(()), |_| note(&log, "aborted")).unwrap();
    p.abort();
    assert_eq!(*log.lock().unwrap(), ["aborted"]);
}

#[test]
fn a_step_that_panics_does_not_stop_the_others_and_a_panic_runs_the_steps() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let p = Provision::start().unwrap();
    p.make(|| Ok::<_, ()>(()), |_| note(&log, "first")).unwrap();
    p.make(|| Ok::<_, ()>(()), |_| || panic!("a step that fails")).unwrap();
    drop(p);
    assert_eq!(*log.lock().unwrap(), ["first"]);
    let caught = std::panic::catch_unwind(|| {
        let p = Provision::start().unwrap();
        p.make(|| Ok::<_, ()>(()), |_| note(&log, "made")).unwrap();
        p.make(|| -> Result<(), ()> { panic!("a make that fails") }, |_| note(&log, "never")).unwrap();
    });
    assert!(caught.is_err());
    assert_eq!(*log.lock().unwrap(), ["first", "made"]);
}

/// The variable that makes a test below a child of its parent test: it
/// names the directory of the parent.
#[cfg(unix)]
const CHILD: &str = "POD_CORE_PROVISION_CHILD";
/// With `commit`, the child commits before the signal.
#[cfg(unix)]
const MODE: &str = "POD_CORE_PROVISION_MODE";

/// The child: make a file and a directory, commit and write the state when
/// the mode says so, then wait for the signal of the parent.
#[cfg(unix)]
#[test]
fn child_of_a_signal() {
    let Some(dir) = std::env::var_os(CHILD) else { return };
    let dir = PathBuf::from(dir);
    let p = Provision::start().unwrap();
    let file = dir.join("disk.img");
    p.make(
        || std::fs::write(&file, b"disk"),
        |_| {
            let file = file.clone();
            move || {
                let _ = std::fs::remove_file(file);
            }
        },
    )
    .unwrap();
    let run = dir.join("run");
    p.make(
        || std::fs::create_dir(&run).and_then(|()| std::fs::write(run.join("socket"), b"")),
        |_| {
            let run = run.clone();
            move || {
                let _ = std::fs::remove_dir_all(run);
            }
        },
    )
    .unwrap();
    if std::env::var(MODE).as_deref() == Ok("commit") {
        p.commit();
        std::fs::write(dir.join("state.json"), b"{}").unwrap();
    }
    std::fs::write(dir.join("ready"), b"").unwrap();
    std::thread::sleep(std::time::Duration::from_secs(60));
}

/// Run the child in `mode`, send it `sig` when it is ready, and give the
/// signal that ended it.
#[cfg(unix)]
fn signal_the_child(dir: &Path, mode: &str, sig: i32) -> Option<i32> {
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "provision::tests::child_of_a_signal", "--nocapture", "--test-threads=1"])
        .env(CHILD, dir)
        .env(MODE, mode)
        .stdout(std::process::Stdio::null());
    // A job in the background of a shell ignores SIGINT, and a guard keeps
    // an ignored signal ignored: the child starts with the default action.
    // SAFETY: `signal` is async-signal-safe, as `pre_exec` asks.
    unsafe {
        command.pre_exec(|| {
            for sig in SIGNALS {
                libc::signal(sig, libc::SIG_DFL);
            }
            Ok(())
        });
    }
    let mut child = command.spawn().unwrap();
    let ready = dir.join("ready");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !ready.exists() {
        assert!(std::time::Instant::now() < deadline, "the child is not ready");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let pid = libc::pid_t::try_from(child.id()).unwrap();
    // SAFETY: `kill` has no precondition; `pid` is the child of this test,
    // which is not reaped before the wait below.
    assert_eq!(unsafe { libc::kill(pid, sig) }, 0);
    child.wait().unwrap().signal()
}

#[cfg(unix)]
#[test]
fn a_signal_during_a_provision_removes_each_resource_and_no_state_is_written() {
    for sig in SIGNALS {
        let dir = crate::files::new_temp_dir(&std::env::temp_dir(), "pod-provision-").unwrap();
        assert_eq!(signal_the_child(&dir, "stop", sig), Some(sig), "signal {sig}");
        for name in ["disk.img", "run", "state.json"] {
            assert!(!dir.join(name).exists(), "signal {sig}: {name} stays");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn a_signal_after_the_commit_keeps_each_resource_and_the_state() {
    let dir = crate::files::new_temp_dir(&std::env::temp_dir(), "pod-provision-").unwrap();
    assert_eq!(signal_the_child(&dir, "commit", libc::SIGTERM), Some(libc::SIGTERM));
    for name in ["disk.img", "run/socket", "state.json"] {
        assert!(dir.join(name).exists(), "{name} is gone");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
