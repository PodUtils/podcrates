//! The tests of the job queue (PodUtils/podnet#824): a job queued with no
//! runner runs at the next run and is collected by id, an output past the
//! limit is cut with the count recorded, a job never runs two times, and a
//! missing queue is an error.

#![cfg(unix)]

mod common;

mod jobs {
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use pod_identity::Identity;
    use pod_offline::jobs::{Job, Limits, Outcome, Queue, Runner, Stream};

    use super::common::Scratch;

    const RUNNER: &str = "POD_OFFLINE_JOB_RUNNER";
    const MARK: &str = "POD_OFFLINE_JOB_MARK";
    const LIMITS: Limits = Limits { output: 4096, time: Duration::from_secs(120) };

    /// The absolute path of a tool of the host: a job names no program by a
    /// search.
    fn tool(name: &str) -> String {
        ["/usr/bin", "/bin"]
            .iter()
            .map(|dir| Path::new(dir).join(name))
            .find(|path| path.exists())
            .unwrap_or_else(|| panic!("the host has no {name}"))
            .to_string_lossy()
            .into_owned()
    }

    fn allow(pairs: &[(&str, &str)]) -> Vec<(String, OsString)> {
        pairs.iter().map(|(k, v)| (k.to_string(), OsString::from(v))).collect()
    }

    struct Row {
        argv: Vec<String>,
        env: &'static [&'static str],
        stdin: &'static [u8],
        outcome: Outcome,
        stdout: &'static [u8],
    }

    #[test]
    fn a_job_queued_with_no_runner_runs_at_the_next_run_and_is_collected_by_id() {
        let scratch = Scratch::new("jobs-table");
        let dir = scratch.join("queue");
        let sender = Identity::from_seed(&[31; 32]);
        let rows = [
            // The environment is the allow list of the runner, and only the
            // names that the job asks for.
            Row {
                argv: vec![tool("env")],
                env: &["GREETING"],
                stdin: b"",
                outcome: Outcome::Exited(0),
                stdout: b"GREETING=hello\n",
            },
            Row { argv: vec![tool("env")], env: &[], stdin: b"", outcome: Outcome::Exited(0), stdout: b"" },
            // The arguments go to the program as they are: no shell reads
            // the `$` and the `;`.
            Row {
                argv: vec![tool("echo"), "$HOME; x".into()],
                env: &[],
                stdin: b"",
                outcome: Outcome::Exited(0),
                stdout: b"$HOME; x\n",
            },
            Row {
                argv: vec![tool("cat")],
                env: &[],
                stdin: b"in\0put",
                outcome: Outcome::Exited(0),
                stdout: b"in\0put",
            },
            Row { argv: vec![tool("false")], env: &[], stdin: b"", outcome: Outcome::Exited(1), stdout: b"" },
            Row {
                argv: vec![tool("env")],
                env: &["HOME"],
                stdin: b"",
                outcome: Outcome::Refused("the runner does not allow the variable HOME".into()),
                stdout: b"",
            },
        ];
        let queue = Queue::open(&dir).expect("a queue");
        let mut ids = Vec::new();
        for (n, row) in rows.iter().enumerate() {
            let job = Job {
                id: n as u64 + 1,
                argv: row.argv.clone(),
                env_names: row.env.iter().map(|s| s.to_string()).collect(),
                stdin: row.stdin.to_vec(),
            };
            ids.push(queue.submit(&sender, &job).expect("a submit with no runner"));
        }
        let missing = Job::new(99, ["/nonexistent/program"]);
        let missing_id = queue.submit(&sender, &missing).expect("a submit");
        assert_eq!(queue.collect(&ids[0]).expect_err("no run yet").name(), "job-pending");
        drop(queue);

        // The next connection: the runner comes up and runs each job.
        let queue = Queue::existing(&dir).expect("the queue");
        let runner = Runner::open(queue.clone(), allow(&[("GREETING", "hello")]), LIMITS).expect("a runner");
        let ran = runner.run_pending().expect("the runs");
        assert_eq!(ran.len(), rows.len() + 1);
        drop(runner);

        for (row, id) in rows.iter().zip(&ids) {
            let got = queue.collect(id).expect("a collect by id");
            assert_eq!(got.report.outcome, row.outcome, "{:?}", row.argv);
            assert_eq!(got.stdout, row.stdout, "{:?}", row.argv);
            assert_eq!(got.report.stdout, Stream { kept: row.stdout.len() as u64, cut: 0 });
            assert_eq!(got.job.argv, row.argv);
            queue.forget(&got).expect("the forget");
        }
        let failed = queue.collect(&missing_id).expect("a collect").report.outcome;
        assert!(matches!(failed, Outcome::Failed(ref why) if why.contains("did not start")), "{failed:?}");
    }

    #[test]
    fn a_job_that_cannot_run_is_refused_at_the_submit() {
        let scratch = Scratch::new("jobs-bad");
        let queue = Queue::open(scratch.join("queue")).expect("a queue");
        let sender = Identity::from_seed(&[32; 32]);
        let error = queue.submit(&sender, &Job::new(1, ["sh", "-c", "true"])).expect_err("a search");
        assert_eq!(error.name(), "job-bad");
        queue.submit(&sender, &Job::new(2, [tool("true")])).expect("a submit");
        let again = queue.submit(&sender, &Job::new(2, [tool("true")])).expect_err("a number two times");
        assert_eq!(again.name(), "sequence-taken");
    }

    #[test]
    fn an_output_of_one_gib_stops_at_the_limit_with_the_cut_recorded() {
        const GIB: u64 = 1 << 30;
        let scratch = Scratch::new("jobs-gib");
        let queue = Queue::open(scratch.join("queue")).expect("a queue");
        let sender = Identity::from_seed(&[33; 32]);
        let job = Job::new(1, [tool("head"), "-c".into(), GIB.to_string(), "/dev/zero".into()]);
        let id = queue.submit(&sender, &job).expect("a submit");
        let runner = Runner::open(queue.clone(), Vec::new(), LIMITS).expect("a runner");
        runner.run_next().expect("a run").expect("a job");
        let got = queue.collect(&id).expect("a collect");
        assert_eq!(got.report.outcome, Outcome::Exited(0));
        assert_eq!(got.report.stdout, Stream { kept: LIMITS.output, cut: GIB - LIMITS.output });
        assert!(got.report.stdout.truncated());
        assert_eq!(got.stdout.len() as u64, LIMITS.output);
        let file = std::fs::metadata(scratch.join("queue").join("jobs")).expect("the jobs");
        assert!(file.is_dir());
    }

    #[test]
    fn a_second_collect_of_the_same_id_is_no_such_job() {
        let scratch = Scratch::new("jobs-collect");
        let queue = Queue::open(scratch.join("queue")).expect("a queue");
        let sender = Identity::from_seed(&[34; 32]);
        let id = queue.submit(&sender, &Job::new(5, [tool("true")])).expect("a submit");
        Runner::open(queue.clone(), Vec::new(), LIMITS).expect("a runner").run_pending().expect("the runs");
        let got = queue.collect(&id).expect("the first collect");
        // A collect that the collector did not confirm deletes nothing.
        assert_eq!(queue.collect(&id).expect("the same result"), got);
        queue.forget(&got).expect("the forget");
        let error = queue.collect(&id).expect_err("the job is gone");
        assert_eq!(error.name(), "no-such-job");
        assert_eq!(queue.forget(&got).expect_err("gone").name(), "no-such-job");
    }

    #[test]
    fn a_spool_entry_that_a_crash_before_the_consume_left_does_not_run_again() {
        let scratch = Scratch::new("jobs-twice");
        let queue = Queue::open(scratch.join("queue")).expect("a queue");
        let sender = Identity::from_seed(&[35; 32]);
        let id = queue.submit(&sender, &Job::new(7, [tool("true")])).expect("a submit");
        let spool = scratch.join("queue").join("spool");
        let saved: Vec<(PathBuf, Vec<u8>)> = std::fs::read_dir(&spool)
            .expect("the spool")
            .map(|e| e.expect("an entry").path())
            .map(|p| (p.clone(), std::fs::read(p).expect("the file")))
            .collect();
        assert_eq!(saved.len(), 1);
        let runner = Runner::open(queue.clone(), Vec::new(), LIMITS).expect("a runner");
        runner.run_next().expect("a run").expect("a job");
        // The entry again, as a runner that died after its claim leaves it.
        std::fs::write(&saved[0].0, &saved[0].1).expect("the entry again");
        assert_eq!(runner.run_next().expect("no second run"), None, "the job ran two times");
        assert_eq!(std::fs::read_dir(&spool).expect("the spool").count(), 0, "the copy stayed");
        assert_eq!(queue.collect(&id).expect("a collect").report.outcome, Outcome::Exited(0));
    }

    #[test]
    fn a_crash_between_the_claim_and_the_result_does_not_run_the_job_again() {
        if std::env::var_os(RUNNER).is_some() || std::env::var_os(MARK).is_some() {
            return;
        }
        let scratch = Scratch::new("jobs-crash");
        let dir = scratch.join("queue");
        let mark = scratch.join("runs");
        let queue = Queue::open(&dir).expect("a queue");
        let sender = Identity::from_seed(&[36; 32]);
        let exe = std::env::current_exe().expect("the test binary").to_string_lossy().into_owned();
        let job = Job {
            id: 1,
            argv: vec![exe.clone(), "--exact".into(), "jobs::kill_the_runner".into(), "--nocapture".into()],
            env_names: vec![MARK.into()],
            stdin: Vec::new(),
        };
        let id = queue.submit(&sender, &job).expect("a submit");

        // The runner is a child process; the job kills it in the middle of
        // the run, after the claim and before the result.
        let status = std::process::Command::new(&exe)
            .args(["--exact", "jobs::runner_child", "--nocapture"])
            .env(RUNNER, &dir)
            .env(MARK, &mark)
            .status()
            .expect("the runner child");
        assert!(!status.success(), "the runner was not killed");
        assert_eq!(std::fs::read_to_string(&mark).expect("the mark"), "run\n");

        // No runner holds the lock: the job has a claim and no result.
        let got = queue.collect(&id).expect("a collect");
        assert_eq!(got.report.outcome, Outcome::Interrupted);

        // The next runner does not run it again.
        let mark_text = mark.to_string_lossy().into_owned();
        let runner = Runner::open(queue.clone(), allow(&[(MARK, &mark_text)]), LIMITS).expect("a runner");
        assert!(runner.run_pending().expect("the runs").is_empty(), "the job ran again");
        drop(runner);
        assert_eq!(std::fs::read_to_string(&mark).expect("the mark"), "run\n", "the job ran two times");
        let got = queue.collect(&id).expect("a collect");
        assert_eq!(got.report.outcome, Outcome::Interrupted);
        queue.forget(&got).expect("the forget");
        assert_eq!(queue.collect(&id).expect_err("gone").name(), "no-such-job");
    }

    /// The child runner of the crash test. It runs only with the variable
    /// of the parent.
    #[test]
    fn runner_child() {
        let Some(dir) = std::env::var_os(RUNNER) else { return };
        let mark = std::env::var(MARK).expect("the mark");
        let queue = Queue::existing(dir).expect("the queue");
        let runner = Runner::open(queue, allow(&[(MARK, &mark)]), LIMITS).expect("a runner");
        runner.run_next().expect("a run");
        // The job kills this process before the run ends.
        std::process::exit(0);
    }

    /// The job of the crash test: it marks one run, then kills the runner.
    #[test]
    fn kill_the_runner() {
        if std::env::var_os(RUNNER).is_some() {
            return;
        }
        let Some(mark) = std::env::var_os(MARK) else { return };
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(mark).expect("the mark");
        file.write_all(b"run\n").expect("the mark");
        let parent = std::os::unix::process::parent_id() as libc::pid_t;
        // SAFETY: kill(2) of the runner that started this job.
        unsafe { libc::kill(parent, libc::SIGKILL) };
        std::thread::sleep(Duration::from_secs(5));
    }

    #[test]
    fn a_missing_queue_is_an_error_and_a_second_runner_is_busy() {
        let scratch = Scratch::new("jobs-missing");
        let dir = scratch.join("queue");
        assert_eq!(Queue::existing(&dir).expect_err("no queue").name(), "spool-missing");
        assert!(!dir.exists(), "the reader made the directory");
        std::fs::create_dir_all(dir.join("spool")).expect("a part");
        assert_eq!(Queue::existing(&dir).expect_err("no jobs").name(), "spool-missing");
        let queue = Queue::open(&dir).expect("a queue");
        let first = Runner::open(queue.clone(), Vec::new(), LIMITS).expect("a runner");
        let second = Runner::open(queue.clone(), Vec::new(), LIMITS).expect_err("one runner");
        assert_eq!(second.name(), "runner-busy");
        drop(first);
        Runner::open(queue, Vec::new(), LIMITS).expect("a runner after the first");
    }
}
