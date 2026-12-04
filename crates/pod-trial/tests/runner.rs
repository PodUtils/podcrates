//! The runner with real processes of `sh`: the command record before the
//! start, the time limit, the byte limit, a failed setup, the processes that
//! stay (in the group, and out of it by `setsid`), and a check of each run.

#![cfg(unix)]

use std::path::Path;
use std::time::{Duration, Instant};

use pod_trial::record::Status;
use pod_trial::{Error, Kind, check, evidence, run::run};

/// A manifest of one run of each case, `sh -c SCRIPT` for each.
fn manifest(timeout_ms: u64, output_limit: u64, cases: &[serde_json::Value]) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "schema": "pod-trial.manifest.v1",
        "name": "runner",
        "runs": 1,
        "timeout_ms": timeout_ms,
        "output_limit": output_limit,
        "work": "ops",
        "cases": cases,
    }))
    .unwrap()
}

fn sh(id: &str, script: &str) -> serde_json::Value {
    serde_json::json!({"id": id, "argv": ["sh", "-c", script]})
}

fn refused(m: &[u8], dir: &Path) -> Vec<Kind> {
    match check(m, &evidence::load(dir).unwrap()) {
        Err(Error::Refused(all)) => all.into_iter().map(|r| r.kind).collect(),
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn a_run_writes_evidence_that_the_check_takes() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("ev");
    let log = out.join("commands.jsonl");
    // The trial reads the command log: its own record is there before it
    // starts.
    let me = format!("cat '{}'; echo metric ops 7; echo checksum 1", log.display());
    let mut other = sh("other", "echo metric ops 9; echo checksum 1");
    other["oracle"] = "same".into();
    let mut first = sh("self", &me);
    first["oracle"] = "same".into();
    let m = manifest(10_000, 1 << 20, &[first, other]);
    let summary = run(&m, &out).expect("a run");
    assert_eq!(summary.cells.iter().map(|c| c.status).collect::<Vec<_>>(), [Status::Measured, Status::Measured]);
    let stdout = std::fs::read_to_string(out.join("out/self.1.stdout")).unwrap();
    assert!(stdout.contains(r#""case":"self","run":1"#), "{stdout}");
    let cells = check(&m, &evidence::load(&out).unwrap()).expect("the check holds");
    assert_eq!(cells[0].metrics["ops"].median, 7.0);
    assert!(cells[0].wall_ns.is_some());
    // A second run into the same directory is refused.
    assert!(matches!(run(&m, &out), Err(Error::Config(_))));
}

#[test]
fn a_trial_past_its_limit_is_killed_and_fails() {
    let dir = tempfile::tempdir().unwrap();
    let m = manifest(300, 1 << 20, &[sh("slow", "echo metric ops 1; sleep 30")]);
    let started = Instant::now();
    let summary = run(&m, dir.path()).expect("a run");
    assert!(started.elapsed() < Duration::from_secs(20), "the kill did not end the trial");
    let cell = &summary.cells[0];
    assert_eq!(cell.status, Status::Failed);
    assert!(cell.reason.as_deref().unwrap().contains("time limit"), "{cell:?}");
    check(&m, &evidence::load(dir.path()).unwrap()).expect("honest evidence of a failed trial holds");
}

#[test]
fn an_output_past_the_byte_limit_fails_and_is_cut() {
    let dir = tempfile::tempdir().unwrap();
    let m = manifest(10_000, 1000, &[sh("loud", "echo metric ops 1; head -c 5000 /dev/zero")]);
    let summary = run(&m, dir.path()).expect("a run");
    assert!(summary.cells[0].reason.as_deref().unwrap().contains("limit of 1000 bytes"), "{:?}", summary.cells);
    assert_eq!(std::fs::metadata(dir.path().join("out/loud.1.stdout")).unwrap().len(), 1000);
}

#[test]
fn a_failed_setup_stops_the_trial_and_the_check_refuses_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut case = sh("prep", "echo metric ops 1");
    case["setup"] = serde_json::json!([["sh", "-c", "exit 4"]]);
    let m = manifest(10_000, 1 << 20, &[case]);
    let summary = run(&m, dir.path()).expect("a run");
    assert!(summary.cells[0].reason.as_deref().unwrap().contains("setup command 1 failed"), "{:?}", summary.cells);
    assert!(refused(&m, dir.path()).contains(&Kind::Setup));
}

#[test]
fn a_process_that_stays_in_the_group_is_found_and_killed() {
    let dir = tempfile::tempdir().unwrap();
    let pid = dir.path().join("pid");
    let script = format!("sleep 30 & echo $! > '{}'; echo metric ops 1", pid.display());
    let m = manifest(10_000, 1 << 20, &[sh("bg", &script)]);
    let summary = run(&m, &dir.path().join("ev")).expect("a run");
    assert!(summary.cells[0].reason.as_deref().unwrap().contains("stayed"), "{:?}", summary.cells);
    assert!(refused(&m, &dir.path().join("ev")).contains(&Kind::Leftover));
    assert_gone(&pid);
}

#[test]
fn a_process_that_leaves_the_group_is_found_by_its_mark() {
    if !Path::new("/proc/self/environ").exists() || !Path::new("/usr/bin/setsid").exists() {
        eprintln!("skip: no /proc or no setsid");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let pid = dir.path().join("pid");
    // The process closes the pipes of the trial: only its mark finds it.
    let script = format!(
        "setsid sh -c 'echo $$ > \"{}\"; exec sleep 30' </dev/null >/dev/null 2>&1 & \
         while [ ! -s '{}' ]; do sleep 0.01; done; echo metric ops 1",
        pid.display(),
        pid.display()
    );
    let m = manifest(10_000, 1 << 20, &[sh("away", &script)]);
    let summary = run(&m, &dir.path().join("ev")).expect("a run");
    assert!(summary.cells[0].reason.as_deref().unwrap().contains("stayed"), "{:?}", summary.cells);
    assert_gone(&pid);
}

/// The process of the pid in `file` ended: it is not there, or a zombie.
fn assert_gone(file: &Path) {
    let pid = std::fs::read_to_string(file).unwrap().trim().to_string();
    let stat = Path::new("/proc").join(&pid).join("stat");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match std::fs::read_to_string(&stat) {
            Err(_) => return,
            Ok(text) if pod_core::proc_stat::after_name(&text).and_then(|f| f.first().copied()) == Some("Z") => return,
            Ok(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Ok(text) => panic!("the process {pid} stays: {text}"),
        }
    }
}
