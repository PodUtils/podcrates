//! The end of each process of a payload that has no PID namespace (T-3455,
//! PodUtils/podcrates#317, ask 3). `ProcMode::Bind` trades the PID namespace
//! for a bound `/proc`; the child then stays as the relay and the child
//! subreaper of the payload. A payload forks a sleeper twice (one of them
//! with `setsid`), and no process of it stays: not after `Child::end`, and
//! not after the payload ends by itself. A payload of host uid 0 keeps its PID
//! namespace, so it has nothing to test here. The image has a `/dev`
//! (`dev_of_the_image`): the shell opens `/dev/null` for a background command.

use pod_enter::{ProcMode, ProcOutcome, Reap};

use pod_testkit::watchdog::watchdog;

use super::pid::as_root_then_nobody;
use super::*;

/// Each pid with the command line `sleep TAG`.
fn sleepers(tag: u32) -> Vec<i64> {
    let want = format!("sleep\0{tag}\0").into_bytes();
    let Ok(dir) = fs::read_dir("/proc") else { return Vec::new() };
    let all = dir.flatten().filter_map(|e| e.file_name().to_str()?.parse::<i64>().ok());
    all.filter(|p| fs::read(format!("/proc/{p}/cmdline")).is_ok_and(|c| c.windows(want.len()).any(|w| w == want)))
        .collect()
}

/// Wait up to `ms` for `ok`.
fn until(ms: u64, ok: impl Fn() -> bool) -> bool {
    for _ in 0..ms / 20 {
        if ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    ok()
}

fn start(dir: &RootDir, script: &str) -> Option<pod_enter::Child> {
    let mut p = plan(script, None);
    p.pid_namespace = true;
    p.proc = ProcMode::Bind;
    let mut err = Vec::new();
    let guard = watchdog("the start of a run with no PID namespace", 30);
    let child = spawn_namespace(dir, &p, &mut err).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&err)));
    drop(guard);
    if child.proc != Some(ProcOutcome::Bound) {
        // A run left alive holds the output of the test.
        let _ = child.end();
        let _ = child.wait();
        panic!("the outcome of the proc step is {:?}: {}", child.proc, String::from_utf8_lossy(&err));
    }
    if let Reap::ChildOnly(why) = &child.reap {
        let _ = child.end();
        let _ = child.wait();
        skip_line(&format!("the entry cannot end the double-forked processes here: {why}"));
        return None;
    }
    eprintln!("the end of the run is {:?}", child.reap);
    Some(child)
}

pub fn forms(root: &Path) {
    if !nobody::is_root() && !no_capabilities() {
        return;
    }
    let initial = fs::read_to_string("/proc/self/uid_map").is_ok_and(|m| pod_hostprobe::userns::is_initial_map(&m));
    if nobody::is_root() && initial {
        return;
    }
    // The mount points of the devices, for the `/dev/null` of the shell.
    if nobody::is_root() {
        super::dev_of_the_image(root);
    }
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    // The caller ends the run while the payload and its sleepers live.
    let Some(run) = start(&dir, "(exec sleep 6101 &); (setsid sleep 6102 &); exec sleep 6100") else { return };
    let started = until(5000, || [6100, 6101, 6102].iter().all(|t| !sleepers(*t).is_empty()));
    if !started {
        let _ = run.end();
        let _ = run.wait();
        panic!("the sleepers did not start");
    }
    run.end().unwrap();
    assert_eq!(run.wait_bounded(10_000).map_err(|e| e.to_string()), Ok(pod_enter::Bounded::Exited(137)));
    for t in [6100, 6101, 6102] {
        assert!(until(2000, || sleepers(t).is_empty()), "a sleeper {t} outlived the end of the run ({:?})", run.reap);
    }
    // The payload ends by itself and leaves its sleepers.
    let Some(run) = start(&dir, "(exec sleep 6111 &); (setsid sleep 6112 &); exit 7") else { return };
    assert_eq!(run.wait_bounded(10_000).map_err(|e| e.to_string()), Ok(pod_enter::Bounded::Exited(7)));
    for t in [6111, 6112] {
        assert!(until(2000, || sleepers(t).is_empty()), "a sleeper {t} outlived its payload ({:?})", run.reap);
    }
}

#[test]
fn the_end_of_a_run_with_no_pid_namespace_ends_each_process_of_the_payload() {
    as_root_then_nobody("reap::the_end_of_a_run_with_no_pid_namespace_ends_each_process_of_the_payload", "reap", forms);
}
