# pod-trial

One versioned trial record of a measurement, a runner that writes it, and a
validator that checks the evidence again (PodUtils/podvm#730, T-2064). A
consumer runs the validator before it shows a cost: podvm for the cost of
each rung (PodUtils/podvm#715), podinit for its `bench`, and the
`RESULTS.md` of each measured crate of podcrates.

New code. No source.

## The manifest

A JSON file of the schema `pod-trial.manifest.v1`:

```json
{
  "schema": "pod-trial.manifest.v1",
  "name": "the cost of a rung",
  "runs": 5,
  "timeout_ms": 60000,
  "output_limit": 1048576,
  "work": "ops",
  "failure_markers": ["FAIL"],
  "cases": [
    {"id": "native", "argv": ["bench", "native"], "setup": [["prep"]], "cleanup": [["tidy"]], "oracle": "sum"},
    {"id": "vm", "argv": ["bench", "vm"], "oracle": "sum"},
    {"id": "kvm", "status": "unavailable", "reason": "the host has no /dev/kvm"}
  ]
}
```

* `runs`: the runs of each measured case. The runner runs run 1 of each
  case, then run 2 of each case, and so on.
* `timeout_ms`: the time limit of each process of a trial.
* `output_limit`: the byte limit of the stored stdout and stderr of a trial
  (default 1 MiB). More output fails the trial.
* `work`: the metric of the work of a trial. No such metric, or a value
  that is not above 0, fails the trial.
* `failure_markers`: a text in stdout or stderr that fails the trial, also
  with exit 0.
* `status`: `measured` (the default), `unavailable` or `not_applicable`; the
  last two need a `reason`, and the runner does not run the case.
* `oracle`: the cases of one group must give the same checksum.

A trial command writes its values on stdout, one line for each:
`metric NAME VALUE` and, in an oracle group, `checksum VALUE`. A name is
`[A-Za-z0-9_-]`, 1 to 64 bytes. A value that is not finite, a name two
times or a bad line fails the trial.

## The evidence

`run::run(manifest, dir)` writes into a new or empty directory:

| File | Record |
| --- | --- |
| `commands.jsonl` | one `record::Command` (`pod-trial.command.v1`) for each trial: the case, the run, the full argv; written and synced before the first process of the trial starts |
| `trials.jsonl` | one `record::Trial` (`pod-trial.trial.v1`) for each trial: the case, the run, the argv, each setup step, the trial step (exit, signal, time limit, monotonic wall time in nanoseconds), each cleanup step, the stored outputs with their SHA-256, size and cut, the leftover processes, the metrics, the checksum, `ok` and the reason |
| `out/CASE.RUN.stdout`, `out/CASE.RUN.stderr` | the stored output of the trial command, up to the byte limit |
| `summary.json` | the `record::Summary` (`pod-trial.summary.v1`): the SHA-256 of the manifest and of each other file, and one cell for each case |

No record holds a host name. A cell has a status `measured`, `failed`,
`unavailable` or `not_applicable`, a reason, `n` (the runs), `n_ok` (the ok
trials among all runs), and the median, the minimum, the maximum and the
nearest-rank p95 of the wall time and of each metric of the ok trials. One
trial that is not ok makes the cell `failed`; an oracle group that gives
two checksums makes each of its cells `failed`.

The runner on Unix:

* Each process runs in its own process group, with stdin from `/dev/null`.
  At the time limit the runner kills the group.
* The processes of one trial share a random mark, the variable
  `POD_TRIAL_MARK`. After the cleanup the runner finds each process that
  stays: in a process group of the trial, or with the mark (Linux,
  `/proc/PID/environ`; this finds a process that left its group with
  `setsid`), or with a pipe of the trial command open 2 s after its end.
  It kills each one, and the count is `leftover`.
* A setup command that fails stops the setup; the trial command does not
  run, and each cleanup command runs.

The runner on another host gives `Error::Unavailable`. The validator runs on
each target.

## The validator

`check(manifest, files)` (`evidence::load(dir)` reads the files) refuses
the evidence with each `Refusal` and its `Kind`:

| Kind | Fault |
| --- | --- |
| `Schema` | a record of another schema or version |
| `ManifestDigest` | the summary is of another manifest |
| `MissingFile`, `ExtraFile`, `FileDigest` | a file that is not there, a file that the summary does not name, a file with another SHA-256 |
| `Command`, `Trial` | a case and run with no record, with two, or a record that the manifest does not ask for |
| `Argv` | a recorded argv of a step that is not the argv of the manifest |
| `Output` | a stored output that is not the output of its record |
| `Metrics` | metrics that are not the metrics of the stored stdout |
| `Judgement` | an `ok` or a reason that is not the judgement of the stored output |
| `Setup` | a failed setup command |
| `Leftover` | a process that stayed after a trial |
| `Cell`, `Stats` | a cell or a statistic of the summary that all the trials do not give |

The check reads each trial of each run, not the first `n_ok`. It parses the
metrics again from the stored stdout, and computes each cell and each
statistic again. The test `forged` holds the negative table: seven forged
results (K1 to K7) and the holes H1 to H4 of PodUtils/podvm#730, each
refused with its own kind.

What the check cannot see: the exit, the signal and the time of a step are
the runner's words. A forger who writes a new stored output, its record and
the seal gives new evidence that the check takes; the manifest and its
digest are the consumer's.

## The command line

The feature `cli` builds the static binary `pod-trial`:

```sh
pod-trial run MANIFEST DIR     # run, and write the evidence
pod-trial check MANIFEST DIR   # check the evidence; one line for each cell
pod-trial man --no-pager       # the manual
```

Exit codes: 0 ok, 64 usage, 66 a file is not there, 69 a file cannot be
read or the host cannot run a trial, 73 a file cannot be written, 77 the
evidence does not hold (one line for each refusal), 78 the manifest cannot
be used or the directory is not empty. The help and the manual come from
`pod-manual`; `man/pod-trial.1` and `man/llms.txt` are generated.

## RESULTS.md

A row of a `RESULTS.md` names a trial in its Note: `trial: MANIFEST DIR`,
two paths relative to the crate. `scripts/check-results.py` checks the
digests of the summary, the column Runs and that no cell failed.

## Adoption map

| Consumer | Now | With pod-trial |
| --- | --- | --- |
| podvm | numbered experiments, no cost for each rung | a manifest for each rung; `pod-trial run`, then `pod_trial::check` before the probe shows a cost |
| podinit | `bench` (PodUtils/podinit#5) | the same records and the check |
