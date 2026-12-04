//! The binary `pod-trial` as a process: a run and its check, a changed
//! stored output, another manifest, and each exit code.

#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output};

const EXE: &str = env!("CARGO_BIN_EXE_pod-trial");

fn trial(args: &[&Path]) -> Output {
    Command::new(EXE).args(args).env_remove("PAGER").output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn manifest(dir: &Path, name: &str, runs: u32) -> std::path::PathBuf {
    let path = dir.join(format!("{name}.json"));
    let body = serde_json::json!({
        "schema": "pod-trial.manifest.v1",
        "name": name,
        "runs": runs,
        "timeout_ms": 10000,
        "work": "ops",
        "cases": [
            {"id": "a", "argv": ["sh", "-c", "echo metric ops 3"]},
            {"id": "b", "status": "not_applicable", "reason": "the case needs a guest"}
        ]
    });
    std::fs::write(&path, serde_json::to_vec(&body).unwrap()).unwrap();
    path
}

#[test]
fn a_run_and_its_check_pass_and_a_changed_output_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let m = manifest(dir.path(), "m", 2);
    let ev = dir.path().join("ev");
    let run = Command::new(EXE).arg("run").arg(&m).arg(&ev).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    let out = text(&run.stdout);
    assert!(out.starts_with("a measured 2/2 ops=3 wall_ms="), "{out}");
    assert!(out.contains("b not_applicable 0/0: the case needs a guest"), "{out}");

    let check = |m: &Path| Command::new(EXE).arg("check").arg(m).arg(&ev).output().unwrap();
    let ok = check(&m);
    assert_eq!(ok.status.code(), Some(0), "{}", text(&ok.stderr));
    assert!(text(&ok.stdout).contains("checked: 2 cases"), "{}", text(&ok.stdout));

    let other = manifest(dir.path(), "other", 2);
    let no = check(&other);
    assert_eq!(no.status.code(), Some(77));
    assert!(text(&no.stderr).starts_with("pod-trial: refused: summary.json: the summary is of the manifest"));

    std::fs::write(ev.join("out/a.1.stdout"), "metric ops 30\n").unwrap();
    let no = check(&m);
    assert_eq!(no.status.code(), Some(77));
    let lines: Vec<String> = text(&no.stderr).lines().map(str::to_string).collect();
    assert!(lines.iter().all(|l| l.starts_with("pod-trial: refused: ")), "{lines:?}");
    assert!(lines.iter().any(|l| l.contains("out/a.1.stdout: the SHA-256 is")), "{lines:?}");
}

#[test]
fn each_failure_has_its_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let m = manifest(dir.path(), "m", 1);
    let missing = dir.path().join("missing.json");
    assert_eq!(trial(&[Path::new("check"), &missing, dir.path()]).status.code(), Some(66));
    assert_eq!(trial(&[Path::new("check"), &m, &dir.path().join("none")]).status.code(), Some(66));
    // The directory holds the manifest: it is not empty.
    assert_eq!(trial(&[Path::new("run"), &m, dir.path()]).status.code(), Some(78));
    let bad = dir.path().join("bad.json");
    std::fs::write(&bad, "{}").unwrap();
    assert_eq!(trial(&[Path::new("run"), &bad, &dir.path().join("x")]).status.code(), Some(78));
    assert_eq!(trial(&[Path::new("frobnicate")]).status.code(), Some(64));
    let man = trial(&[Path::new("man"), Path::new("--no-pager")]);
    assert_eq!(man.status.code(), Some(0));
    assert!(text(&man.stdout).contains("pod-trial check"));
}
