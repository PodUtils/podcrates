//! The negative table of PodUtils/podvm#730: seven forged results of the
//! kind of the outside kit (K1 to K7), the four holes that podvm found in
//! the kit's validator (H1 to H4), and the faults of the kit by reading.
//! Each one is refused with its own kind and words; the control passes.

mod common;

use common::*;
use pod_trial::evidence::Files;
use pod_trial::record::{COMMANDS, Status, TRIALS};
use pod_trial::{Error, Kind, check};

/// One row: the name, the evidence and the manifest of the check, the kind
/// and a word of the refusal.
struct Row {
    name: &'static str,
    manifest: Vec<u8>,
    files: Files,
    kind: Kind,
    word: &'static str,
}

/// The evidence of the manifest where `case` run `run` gives `stdout`.
fn with_stdout(m: &[u8], at: (&'static str, u32), stdout: &'static str) -> Files {
    build(m, move |case, run| {
        if (case, run) == at { Gives { stdout: stdout.into(), ..ok_output(case, run) } } else { ok_output(case, run) }
    })
}

/// A forger marks each trial ok, and counts the cells again.
fn all_ok(m: &[u8], files: &mut Files) {
    let mut t = trials(files);
    for t in &mut t {
        t.ok = true;
        t.reason = None;
    }
    put_lines(files, TRIALS, &t);
    recount(m, files);
}

fn rows() -> Vec<Row> {
    let m = bytes(&manifest());
    let mut rows = Vec::new();
    let mut row = |name, manifest: &[u8], files, kind, word| {
        rows.push(Row { name, manifest: manifest.to_vec(), files, kind, word });
    };

    // K1: a failure marker with exit 0, the trial marked ok.
    let mut f = with_stdout(&m, ("native", 2), "FAIL: no result\nmetric ops 120\nchecksum c0ffee\n");
    all_ok(&m, &mut f);
    row("K1 a failure marker with exit 0", &m, f, Kind::Judgement, "failure marker");

    // K2: zero work, the trial marked ok.
    let mut f = with_stdout(&m, ("native", 2), "metric ops 0\nchecksum c0ffee\n");
    all_ok(&m, &mut f);
    row("K2 zero work", &m, f, Kind::Judgement, "no work");

    // K3: a metric that is not finite, the trial marked ok.
    let mut f = with_stdout(&m, ("vm", 1), "metric ops 110\nmetric lat inf\nchecksum c0ffee\n");
    all_ok(&m, &mut f);
    row("K3 a metric that is not finite", &m, f, Kind::Judgement, "not finite");

    // K4: the arms of an oracle group disagree; the summary says measured.
    let mut f = with_stdout(&m, ("vm", 3), "metric ops 131\nchecksum bad0\n");
    let mut s = summary(&f);
    for c in &mut s.cells {
        if c.case != "kvm" {
            (c.status, c.reason) = (Status::Measured, None);
        }
    }
    put_summary(&mut f, &s);
    row("K4 an oracle group that disagrees", &m, f, Kind::Cell, "oracle group sum disagrees");

    // K5: a statistic of the summary that the trials do not give.
    let mut f = build(&m, ok_output);
    let mut s = summary(&f);
    s.cells[0].metrics.get_mut("ops").unwrap().median *= 2.0;
    put_summary(&mut f, &s);
    row("K5 a changed median", &m, f, Kind::Stats, "statistic");

    // K6: a run with no trial: its records and its output removed.
    let mut f = build(&m, ok_output);
    let t: Vec<_> = trials(&f).into_iter().filter(|t| (t.case.as_str(), t.run) != ("native", 3)).collect();
    put_lines(&mut f, TRIALS, &t);
    let c: Vec<_> = commands(&f).into_iter().filter(|c| (c.case.as_str(), c.run) != ("native", 3)).collect();
    put_lines(&mut f, COMMANDS, &c);
    f.remove("out/native.3.stdout");
    f.remove("out/native.3.stderr");
    reseal(&mut f);
    row("K6 a run with no trial", &m, f, Kind::Trial, "native run 3 has no record");

    // K7: a stored output changed after the run, and the digests sealed
    // again.
    let mut f = build(&m, ok_output);
    f.insert("out/native.1.stdout".into(), b"bench native\nmetric ops 999\nchecksum c0ffee\n".to_vec());
    reseal(&mut f);
    row("K7 a stored output changed", &m, f, Kind::Output, "not the output of the record");

    // H1: a failed trial hides when the summary lowers n and n_ok.
    let mut f = build(&m, |case, run| {
        let g = ok_output(case, run);
        if (case, run) == ("native", 3) { Gives { exit: 1, ..g } } else { g }
    });
    let mut s = summary(&f);
    let native = &mut s.cells[0];
    (native.status, native.reason, native.n, native.n_ok) = (Status::Measured, None, 2, 2);
    put_summary(&mut f, &s);
    row("H1 a failed trial hidden by n_ok", &m, f, Kind::Cell, "n_ok 2");

    // H2: a metric changed in the raw record and in the summary together.
    let mut f = build(&m, ok_output);
    let mut t = trials(&f);
    t[0].metrics.insert("ops".into(), 5000.0);
    put_lines(&mut f, TRIALS, &t);
    recount(&m, &mut f);
    row("H2 a metric changed in the record and the summary", &m, f, Kind::Metrics, "stored stdout");

    // H3: a recorded argv that is not the argv of the manifest.
    let mut f = build(&m, ok_output);
    let mut t = trials(&f);
    let mut c = commands(&f);
    let fast = |argv: &mut Vec<String>| argv.push("--fast".into());
    t.iter_mut().filter(|t| t.case == "native").for_each(|t| {
        fast(&mut t.argv);
        fast(&mut t.trial.as_mut().unwrap().argv);
    });
    c.iter_mut().filter(|c| c.case == "native").for_each(|c| fast(&mut c.argv));
    put_lines(&mut f, TRIALS, &t);
    put_lines(&mut f, COMMANDS, &c);
    reseal(&mut f);
    row("H3 a recorded argv of another command", &m, f, Kind::Argv, "argv");

    // H4: the same evidence against another manifest.
    let f = build(&m, ok_output);
    let mut other = manifest();
    other["name"] = "another measurement".into();
    row("H4 the evidence of another manifest", &bytes(&other), f, Kind::ManifestDigest, "not of this manifest");

    // The faults of the kit by reading: a failed setup, a leftover process.
    let f = build(&m, |case, run| {
        let g = ok_output(case, run);
        if (case, run) == ("native", 2) { Gives { setup_exit: 2, ..g } } else { g }
    });
    row("a failed setup", &m, f, Kind::Setup, "setup command failed");
    let f = build(&m, |case, run| {
        let g = ok_output(case, run);
        if (case, run) == ("vm", 2) { Gives { leftover: 1, ..g } } else { g }
    });
    row("a leftover process", &m, f, Kind::Leftover, "stayed");

    // The binding of the files.
    let mut f = build(&m, ok_output);
    f.insert("out/extra".into(), b"x".to_vec());
    row("a file that the summary does not name", &m, f, Kind::ExtraFile, "out/extra");
    let mut f = build(&m, ok_output);
    let mut t = trials(&f);
    t[1].metrics.insert("ops".into(), 1.0);
    put_lines(&mut f, TRIALS, &t);
    row("a raw file changed with no new seal", &m, f, Kind::FileDigest, "trials.jsonl");
    let mut f = build(&m, ok_output);
    let mut t = trials(&f);
    t.push(t[0].clone());
    put_lines(&mut f, TRIALS, &t);
    reseal(&mut f);
    row("a trial recorded two times", &m, f, Kind::Trial, "2 records");
    let mut f = build(&m, ok_output);
    let mut s = summary(&f);
    s.schema = "pod-trial.summary.v2".into();
    put_summary(&mut f, &s);
    row("a summary of another version", &m, f, Kind::Schema, "schema");
    rows
}

#[test]
fn the_control_evidence_holds() {
    let m = bytes(&manifest());
    let cells = check(&m, &build(&m, ok_output)).expect("the control holds");
    let got: Vec<_> = cells.iter().map(|c| (c.case.as_str(), c.status, c.n, c.n_ok)).collect();
    assert_eq!(
        got,
        [("native", Status::Measured, 3, 3), ("vm", Status::Measured, 3, 3), ("kvm", Status::Unavailable, 0, 0)]
    );
    let ops = cells[0].metrics["ops"];
    assert_eq!((ops.min, ops.median, ops.max, ops.p95), (110.0, 120.0, 130.0, 130.0));
    assert_eq!(cells[2].reason.as_deref(), Some("the host has no /dev/kvm"));
}

/// An honest failed trial is evidence: the cell says failed with the
/// reason, and the check holds.
#[test]
fn an_honest_failed_trial_gives_a_failed_cell() {
    let m = bytes(&manifest());
    let f = build(&m, |case, run| {
        let g = ok_output(case, run);
        if (case, run) == ("vm", 2) { Gives { exit: 3, ..g } } else { g }
    });
    let cells = check(&m, &f).expect("honest evidence holds");
    assert_eq!((cells[1].status, cells[1].n, cells[1].n_ok), (Status::Failed, 3, 2));
    assert_eq!(cells[1].reason.as_deref(), Some("run 2: the trial command failed: it exited with 3"));
}

#[test]
fn each_forged_result_is_refused_with_its_own_reason() {
    let rows = rows();
    assert_eq!(rows.len(), 17);
    let mut failed = Vec::new();
    for row in rows {
        match check(&row.manifest, &row.files) {
            Err(Error::Refused(all)) => {
                if !all.iter().any(|r| r.kind == row.kind && r.text.contains(row.word)) {
                    failed.push(format!("{}: no {:?} with {:?} in {all:#?}", row.name, row.kind, row.word));
                }
            }
            other => failed.push(format!("{}: not refused: {other:?}", row.name)),
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
