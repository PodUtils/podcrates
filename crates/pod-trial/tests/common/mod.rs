//! The evidence of a measurement with no process: the records that a run
//! writes, from an output for each case and run. A forger edits them, and
//! seals the digests again as a runner would.

#![allow(dead_code)]

use pod_trial::evidence::{self, Files};
use pod_trial::manifest::Manifest;
use pod_trial::record::{
    COMMAND_SCHEMA, COMMANDS, Command, Output, SUMMARY, Step, Summary, TRIAL_SCHEMA, TRIALS, Trial, stderr_file,
    stdout_file,
};
use pod_trial::{judge, sha256_hex};

/// The manifest of the tests: two measured cases of one oracle group, with
/// a setup and a cleanup, and one case that the host cannot run.
pub fn manifest() -> serde_json::Value {
    serde_json::json!({
        "schema": "pod-trial.manifest.v1",
        "name": "the cost of a rung",
        "runs": 3,
        "timeout_ms": 10000,
        "work": "ops",
        "failure_markers": ["FAIL"],
        "cases": [
            {"id": "native", "argv": ["bench", "native"], "setup": [["prep"]], "cleanup": [["tidy"]], "oracle": "sum"},
            {"id": "vm", "argv": ["bench", "vm"], "oracle": "sum"},
            {"id": "kvm", "status": "unavailable", "reason": "the host has no /dev/kvm"}
        ]
    })
}

pub fn bytes(v: &serde_json::Value) -> Vec<u8> {
    serde_json::to_vec_pretty(v).unwrap()
}

/// What one trial gives: its stdout, its exit, its setup exit, its
/// leftover processes.
#[derive(Clone)]
pub struct Gives {
    pub stdout: String,
    pub exit: i32,
    pub setup_exit: i32,
    pub leftover: u32,
}

/// An ok trial: the work, the wall time from the run, the checksum.
pub fn ok_output(case: &str, run: u32) -> Gives {
    let ops = 100 + run * 10 + if case == "vm" { 1 } else { 0 };
    Gives { stdout: format!("bench {case}\nmetric ops {ops}\nchecksum c0ffee\n"), exit: 0, setup_exit: 0, leftover: 0 }
}

fn step(argv: &[String], exit: i32, wall_ns: u64) -> Step {
    Step { argv: argv.to_vec(), exit: Some(exit), signal: None, timed_out: false, wall_ns, error: None }
}

/// The evidence of `manifest` (its bytes) with the output of `gives`.
pub fn build(manifest: &[u8], gives: impl Fn(&str, u32) -> Gives) -> Files {
    let m = Manifest::parse(manifest).unwrap();
    let mut files = Files::new();
    let (mut commands, mut trials) = (Vec::new(), Vec::new());
    for run in 1..=m.runs {
        for case in m.cases.iter().filter(|c| c.runs()) {
            let g = gives(&case.id, run);
            commands.push(Command {
                schema: COMMAND_SCHEMA.into(),
                case: case.id.clone(),
                run,
                argv: case.argv.clone(),
            });
            let setup: Vec<Step> = case.setup.iter().map(|a| step(a, g.setup_exit, 1_000)).collect();
            let setup_ok = setup.iter().all(Step::ok);
            let stdout = if setup_ok { g.stdout.clone().into_bytes() } else { Vec::new() };
            let out = |file: String, bytes: &[u8]| Output {
                file,
                sha256: sha256_hex(bytes),
                bytes: bytes.len() as u64,
                truncated: false,
            };
            let mut t = Trial {
                schema: TRIAL_SCHEMA.into(),
                case: case.id.clone(),
                run,
                argv: case.argv.clone(),
                setup,
                trial: setup_ok.then(|| step(&case.argv, g.exit, 1_000_000 * u64::from(run))),
                cleanup: case.cleanup.iter().map(|a| step(a, 0, 1_000)).collect(),
                stdout: out(stdout_file(&case.id, run), &stdout),
                stderr: out(stderr_file(&case.id, run), b""),
                leftover: g.leftover,
                metrics: Default::default(),
                checksum: None,
                ok: false,
                reason: None,
            };
            let parsed = judge::parse(&stdout);
            (t.metrics, t.checksum) = (parsed.metrics, parsed.checksum);
            t.reason = judge::judge(&m, &t, &stdout, b"");
            t.ok = t.reason.is_none();
            files.insert(t.stdout.file.clone(), stdout);
            files.insert(t.stderr.file.clone(), Vec::new());
            trials.push(t);
        }
    }
    put_lines(&mut files, COMMANDS, &commands);
    put_lines(&mut files, TRIALS, &trials);
    let summary = evidence::seal(manifest, &m, &files, &trials);
    files.insert(SUMMARY.into(), evidence::summary_bytes(&summary));
    files
}

pub fn put_lines<T: serde::Serialize>(files: &mut Files, name: &str, records: &[T]) {
    let mut out = Vec::new();
    for r in records {
        out.extend(serde_json::to_vec(r).unwrap());
        out.push(b'\n');
    }
    files.insert(name.into(), out);
}

pub fn trials(files: &Files) -> Vec<Trial> {
    evidence::lines(&files[TRIALS]).unwrap()
}

pub fn commands(files: &Files) -> Vec<Command> {
    evidence::lines(&files[COMMANDS]).unwrap()
}

pub fn summary(files: &Files) -> Summary {
    serde_json::from_slice(&files[SUMMARY]).unwrap()
}

pub fn put_summary(files: &mut Files, s: &Summary) {
    files.insert(SUMMARY.into(), evidence::summary_bytes(s));
}

/// A forger's seal: the summary names the SHA-256 of each file again. The
/// cells stay as they are.
pub fn reseal(files: &mut Files) {
    let mut s = summary(files);
    s.files = files.iter().filter(|(n, _)| n.as_str() != SUMMARY).map(|(n, b)| (n.clone(), sha256_hex(b))).collect();
    put_summary(files, &s);
}

/// A forger's summary: the cells of the forged trials, then the seal.
pub fn recount(manifest: &[u8], files: &mut Files) {
    let m = Manifest::parse(manifest).unwrap();
    let mut s = summary(files);
    s.cells = pod_trial::summary::cells(&m, &trials(files));
    put_summary(files, &s);
    reseal(files);
}
