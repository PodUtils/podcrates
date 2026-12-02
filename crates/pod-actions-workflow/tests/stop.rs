//! The end of one job with no run (PodUtils/podrunner#383): an error of
//! the evaluation of a job fails that job alone, as GitHub does, and a dry
//! run with no outputs skips the job that reads them. Each other job goes
//! on.

use std::sync::Arc;

use pod_actions_workflow::{Base, Called, Done, Ended, ErrorKind, JobResult, Outcome, Run, Workflow, parse};

fn workflow(text: &str) -> Workflow {
    parse(text).unwrap_or_else(|e| panic!("{e}")).workflow
}

/// Drive a run to its end: each job that runs ends with `success` and the
/// outputs that `outputs` gives; each job whose expansion fails ends with
/// `on_error`. The lines are `run JOB`, `skipped JOB` (a false condition)
/// and the line of [`Ended`].
fn drive<W: std::borrow::Borrow<Workflow>>(
    mut run: Run<W>,
    outputs: impl Fn(&str) -> Vec<(String, String)>,
    on_error: (JobResult, &str),
) -> (Run<W>, Vec<String>) {
    let mut lines = Vec::new();
    while let Some(id) = run.ready().into_iter().next() {
        match run.expand(&id) {
            Ok(Outcome::Run(_)) => {
                run.finish(&id, Done { result: JobResult::Success, outputs: outputs(&id) }).unwrap();
                lines.push(format!("run {id}"));
            }
            Ok(Outcome::Skipped(_)) => lines.push(format!("skipped {id}")),
            Ok(Outcome::Called(_)) => lines.push(format!("called {id}")),
            Err(e) => {
                assert!(!matches!(e.kind, ErrorKind::Usage(_)), "{e}");
                assert_eq!(run.ready().first(), Some(&id), "the failed expansion changed the run");
                let reason = if on_error.1.is_empty() { e.to_string() } else { on_error.1.to_string() };
                lines.push(run.stop(&id, on_error.0, reason).unwrap().to_string());
            }
        }
    }
    assert!(run.is_finished());
    (run, lines)
}

const BAD: &str = "
on: push
jobs:
  bad:
    if: ${{ fromJSON('{') }}
    runs-on: x
  after:
    needs: bad
    runs-on: x
  last:
    needs: after
    runs-on: x
  report:
    needs: bad
    if: always()
    runs-on: x
  on-failure:
    needs: bad
    if: failure()
    runs-on: x
  alone:
    runs-on: x
";

#[test]
fn an_error_of_one_job_fails_that_job_and_the_others_go_on() {
    let w = workflow(BAD);
    let (run, lines) = drive(Run::new(&w, Base::default()).unwrap(), |_| Vec::new(), (JobResult::Failure, ""));
    let failed = lines.iter().find(|l| l.starts_with("failure bad: ")).unwrap();
    assert!(failed.contains("jobs.bad.if"), "{failed}");
    for line in ["skipped after", "skipped last", "run report", "run on-failure", "run alone"] {
        assert!(lines.iter().any(|l| l == line), "{line} in {lines:?}");
    }
    assert_eq!(run.result("bad"), Some(JobResult::Failure));
    assert_eq!(run.result("after"), Some(JobResult::Skipped));
    assert_eq!(run.result("alone"), Some(JobResult::Success));
}

const OUTPUTS: &str = "
on: push
jobs:
  list:
    runs-on: x
    outputs:
      cells: ${{ steps.s.outputs.cells }}
  test:
    needs: list
    runs-on: x
    strategy:
      matrix:
        os: ${{ fromJSON(needs.list.outputs.cells) }}
  deploy:
    needs: test
    runs-on: x
  lint:
    runs-on: x
";

#[test]
fn a_dry_run_with_no_outputs_skips_the_job_that_reads_them() {
    let w = workflow(OUTPUTS);
    let on_error = (JobResult::Skipped, "a dry run has no outputs");
    let (run, lines) = drive(Run::new(&w, Base::default()).unwrap(), |_| Vec::new(), on_error);
    assert_eq!(lines, ["run list", "skipped test: a dry run has no outputs", "skipped deploy", "run lint"]);
    assert_eq!(run.result("test"), Some(JobResult::Skipped));

    // With the outputs, the same workflow runs each job.
    let cells = |id: &str| match id {
        "list" => vec![("cells".to_string(), "[\"a\",\"b\"]".to_string())],
        _ => Vec::new(),
    };
    let (_, lines) = drive(Run::new(&w, Base::default()).unwrap(), cells, on_error);
    assert_eq!(lines, ["run list", "run test", "run deploy", "run lint"]);
}

#[test]
fn stop_takes_only_a_ready_job_and_no_success() {
    let w = workflow(BAD);
    let mut run = Run::new(&w, Base::default()).unwrap();
    let usage = |r: Result<Ended, pod_actions_workflow::Error>| match r {
        Err(e) if matches!(e.kind, ErrorKind::Usage(_)) => e.to_string(),
        other => panic!("{other:?}"),
    };
    assert!(usage(run.stop("nothing", JobResult::Failure, "x")).contains("no job `nothing`"));
    assert!(usage(run.stop("after", JobResult::Failure, "x")).contains("are not done"));
    assert!(usage(run.stop("bad", JobResult::Success, "x")).contains("cannot end with success"));
    assert!(matches!(run.expand("alone").unwrap(), Outcome::Run(_)));
    assert!(usage(run.stop("alone", JobResult::Failure, "x")).contains("expanded already"));
    let ended = run.stop("bad", JobResult::Cancelled, "the run is cancelled").unwrap();
    assert_eq!(ended.to_string(), "cancelled bad: the run is cancelled");
    assert!(usage(run.stop("bad", JobResult::Failure, "x")).contains("expanded already"));
}

struct One(&'static str);

impl Called for One {
    fn text(&self, _: &str, _: Option<&str>) -> Result<String, String> {
        Ok(self.0.to_string())
    }
}

#[test]
fn a_stopped_job_of_a_called_workflow_ends_its_call() {
    let caller = workflow(
        "on: push\njobs:\n  call:\n    uses: ./.github/workflows/c.yml\n  after:\n    needs: call\n    if: always()\n    runs-on: x\n",
    );
    // The stopped job is the last of its scope: its end ends the call.
    let called = "on: workflow_call\njobs:\n  inner:\n    needs: free\n    if: ${{ fromJSON('{') }}\n    runs-on: x\n  \
                  free:\n    runs-on: x\n";
    let run = Run::new(&caller, Base::default()).unwrap().with_called(Arc::new(One(called)));
    let (run, lines) = drive(run, |_| Vec::new(), (JobResult::Failure, ""));
    assert_eq!(lines[0], "called call");
    let failed = lines.iter().find(|l| l.starts_with("failure call/inner: ")).unwrap();
    assert!(failed.contains("./.github/workflows/c.yml"), "the error names its `uses`: {failed}");
    assert_eq!(lines[1], "run call/free");
    assert_eq!(run.result("call"), Some(JobResult::Failure));
    assert_eq!(lines.last().unwrap(), "run after");
}

#[test]
fn an_output_of_a_call_that_does_not_evaluate_fails_the_call_and_the_run_goes_on() {
    let caller = workflow(
        "on: push\njobs:\n  call:\n    uses: ./.github/workflows/c.yml\n  next:\n    needs: call\n    runs-on: x\n  \
         after:\n    needs: call\n    if: always()\n    runs-on: x\n",
    );
    let called = "on:\n  workflow_call:\n    outputs:\n      v:\n        value: ${{ fromJSON('{') }}\njobs:\n  \
                  inner:\n    runs-on: x\n";
    let mut run = Run::new(&caller, Base::default()).unwrap().with_called(Arc::new(One(called)));
    assert!(matches!(run.expand("call").unwrap(), Outcome::Called(_)));
    assert!(matches!(run.expand("call/inner").unwrap(), Outcome::Run(_)));
    assert!(run.take_ended().is_empty());
    run.finish("call/inner", Done::of(JobResult::Success)).unwrap();
    assert_eq!(run.result("call"), Some(JobResult::Failure));
    let ended = run.take_ended();
    assert_eq!(ended.len(), 1, "{ended:?}");
    let line = ended[0].to_string();
    assert!(line.starts_with("failure call: in the called workflow `./.github/workflows/c.yml`: "), "{line}");
    assert!(run.take_ended().is_empty(), "each end is given once");
    let (run, lines) = drive(run, |_| Vec::new(), (JobResult::Failure, ""));
    assert_eq!(lines, ["skipped next", "run after"]);
    assert_eq!(run.result("next"), Some(JobResult::Skipped));
}
