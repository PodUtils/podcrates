//! The lifecycle of real payloads: start, the log, a stop with no grace, a
//! payload that exits by itself, a signal, and a launcher that was killed.
//!
//! The launcher forks from the test process. libtest runs each test in a
//! thread, and a fork from a process with more than one thread can stop in
//! a lock that another thread held. So this binary has no libtest
//! (`harness = false`): one thread runs each step in order.

#[cfg(target_os = "linux")]
fn main() {
    if let Err(why) = pod_testkit::host::tool("/bin/sh") {
        pod_testkit::host::skip_line(&why);
        return;
    }
    if let Err(why) = pod_testkit::host::tool("sleep") {
        pod_testkit::host::skip_line(&why);
        return;
    }
    let s = pod_supervise::Settings::new(
        std::env::temp_dir().join(format!("pod-supervise-lifecycle-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&s.root);
    steps::a_stop_with_no_grace_kills_the_payload(&s);
    steps::a_payload_that_exits_gives_its_code(&s);
    steps::a_signal_reaches_the_payload(&s);
    steps::a_signal_to_the_launcher_reaches_the_payload(&s);
    steps::a_signal_to_the_launcher_before_its_block_reaches_the_payload(&s);
    steps::a_caller_that_blocks_the_list_gives_no_block_to_the_payload(&s);
    steps::a_killed_launcher_leaves_a_dead_record(&s);
    steps::an_entry_that_fails_gives_its_text(&s);
    steps::a_run_with_rm_leaves_no_record_after_its_waiter(&s);
    steps::a_link_at_the_log_or_the_lock_is_refused(&s);
    let _ = std::fs::remove_dir_all(&s.root);
    println!("lifecycle: 10 steps passed");
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
mod steps {
    use std::os::fd::{BorrowedFd, OwnedFd};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use pod_hostprobe::sys;
    use pod_supervise::launcher::{EntryFailure, Launch, Payload};
    use pod_supervise::table::{Any, Container, State};
    use pod_supervise::{Settings, auto_remove, create, get, kill, logs, remove, start, stop, wait};

    /// The descriptor `n` of the payload, as a copy of the descriptor that
    /// the launcher passes.
    fn stdio(launch: &Launch<'_>, n: i64) -> Stdio {
        let (_, host) =
            launch.pass.iter().copied().find(|(child, _)| *child == n).expect("a descriptor for the payload");
        // SAFETY: the launcher holds `host` open for the whole entry.
        let fd: OwnedFd = unsafe { BorrowedFd::borrow_raw(host as i32) }.try_clone_to_owned().expect("dup");
        Stdio::from(fd)
    }

    /// The entry: run the argv of the record with `/bin/sh -c`.
    fn enter(c: &Container<Any>, launch: Launch<'_>) -> Result<Payload, String> {
        let _ = writeln!(launch.log, "entry: {}", c.name);
        let child = Command::new("/bin/sh")
            .arg("-c")
            .arg(c.argv.join(" "))
            .stdin(stdio(&launch, 0))
            .stdout(stdio(&launch, 1))
            .stderr(stdio(&launch, 2))
            .spawn()
            .map_err(|e| format!("spawning /bin/sh: {e}"))?;
        Ok(Payload { pid: child.id() as i64, keep: Box::new(child) })
    }

    fn made(s: &Settings, name: &str, script: &str) -> Container<Any> {
        let mut of = Any::new();
        of.insert("rung".into(), "test".into());
        create(s, Some(name), vec![script.to_string()], Vec::new(), "/".into(), of).expect("create")
    }

    /// Wait, with a bound, until `test` accepts the record.
    fn until(s: &Settings, name: &str, test: impl Fn(&Container<Any>) -> bool) -> Container<Any> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let c = get::<Any>(s, name).expect("get");
            if test(&c) {
                return c;
            }
            assert!(Instant::now() < deadline, "{name}: no change in 10 s: {:?}, {:?}", c.state, c.exit_code);
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn log_until(s: &Settings, name: &str, text: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let log = String::from_utf8_lossy(&logs::<Any>(s, name).expect("logs")).to_string();
            if log.contains(text) {
                return log;
            }
            assert!(Instant::now() < deadline, "{name}: the log has no {text:?} in 10 s: {log:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// `stop -t 0`: SIGTERM, a bound of zero, then SIGKILL; the stop
    /// reports the kill. The payload ignores SIGTERM, so that only SIGKILL
    /// ends it: a payload that ends at SIGTERM can end before the wait, and
    /// the stop then reports no kill.
    pub fn a_stop_with_no_grace_kills_the_payload(s: &Settings) {
        made(s, "nograce", "trap '' TERM; echo started; while :; do sleep 1; done");
        let c = start(s, "nograce", enter).expect("start");
        assert_eq!(c.state, State::Running);
        assert!(c.pid.is_some() && c.launcher_pid.is_some());
        assert_eq!(c.of.get("rung").and_then(|v| v.as_str()), Some("test"), "the fields of the caller went");
        assert_eq!(get::<Any>(s, "nograce").unwrap().state, State::Running);
        let log = log_until(s, "nograce", "started");
        assert!(log.contains("entry: nograce"), "{log}");
        let (_, killed) = stop::<Any>(s, "nograce", 0).expect("stop");
        assert!(killed, "a stop with no grace did not report the kill");
        let c = until(s, "nograce", |c| c.state == State::Exited);
        assert_eq!(c.exit_code, Some(137));
        assert!(c.finished_at.is_some() && c.pid.is_none() && c.launcher_pid.is_none());
        remove::<Any>(s, "nograce", false).expect("remove");
    }

    pub fn a_payload_that_exits_gives_its_code(s: &Settings) {
        made(s, "exits", "echo out; sleep 1; exit 3");
        start(s, "exits", enter).expect("start");
        let (_, code) = wait::<Any>(s, "exits", 10_000).expect("wait");
        let c = until(s, "exits", |c| c.state == State::Exited);
        assert_eq!(c.exit_code, Some(3));
        if let Some(code) = code {
            assert_eq!(code, 3);
        }
        assert!(log_until(s, "exits", "out").contains("out\n"));
        // An exited container answers a wait with its code at once.
        assert_eq!(wait::<Any>(s, "exits", 0).unwrap().1, Some(3));
        let e = start(s, "nosuch", enter).expect_err("a start of no container");
        assert_eq!(e.class, pod_core::Class::NotFound);
        remove::<Any>(s, "exits", false).expect("remove");
    }

    pub fn a_signal_reaches_the_payload(s: &Settings) {
        made(s, "signal", "exec sleep 30");
        start(s, "signal", enter).expect("start");
        let e = start(s, "signal", enter).expect_err("a second start");
        assert!(e.text().contains("already running"), "{e}");
        let e = remove::<Any>(s, "signal", false).expect_err("a remove of a running container");
        assert!(e.text().contains("Stop it first"), "{e}");
        kill::<Any>(s, "signal", 15).expect("kill");
        let c = until(s, "signal", |c| c.state == State::Exited);
        assert_eq!(c.exit_code, Some(143));
        assert!(c.end.is_some(), "the launcher wrote no end");
        // A start again: the record of the launcher has no end of the run
        // before (PodUtils/podvm#343).
        let back = start(s, "signal", enter).expect("a start again");
        let c = get::<Any>(s, "signal").expect("get");
        assert_eq!(c.state, State::Running);
        for (what, r) in [("the start", &back), ("the record", &c)] {
            assert_eq!(r.exit_code, None, "{what} of a running container keeps the exit code of the run before");
            assert!(r.finished_at.is_none() && r.end.is_none() && r.noticed.is_none(), "{what}: {r:?}");
        }
        kill::<Any>(s, "signal", 9).expect("kill");
        assert_eq!(until(s, "signal", |c| c.state == State::Exited).exit_code, Some(137));
        remove::<Any>(s, "signal", false).expect("remove");
    }

    /// A signal of the list of the waiter to the launcher by its pid
    /// reaches the payload, SIGHUP too, and the record gets the code of the
    /// payload: the launcher does not end and leave a `Dead` record.
    pub fn a_signal_to_the_launcher_reaches_the_payload(s: &Settings) {
        let script = "trap 'kill $! 2>/dev/null; exit 7' USR1; trap 'kill $! 2>/dev/null; exit 9' HUP; \
                      echo ready; sleep 30 & wait $!";
        for (name, sig, code) in [("relayed-usr1", sys::SIGUSR1, 7), ("relayed-hup", sys::SIGHUP, 9)] {
            made(s, name, script);
            let c = start(s, name, enter).expect("start");
            log_until(s, name, "ready");
            let _ = sys::kill(c.launcher_pid.expect("the launcher"), sig as i64);
            let after = until(s, name, |c| c.state != State::Running);
            if after.state == State::Dead {
                // The launcher ended, and its payload is no child of the test.
                let _ = sys::kill(c.pid.expect("the payload"), 9);
            }
            assert_eq!(
                (after.state, after.exit_code),
                (State::Exited, Some(code)),
                "{name}: the signal to the launcher did not reach the payload"
            );
            remove::<Any>(s, name, false).expect("remove");
        }
    }

    /// A signal of the list to the launcher before its block (here in the
    /// entry, before the payload exists) does not end the launcher: the
    /// payload gets it after the block (T-1032).
    pub fn a_signal_to_the_launcher_before_its_block_reaches_the_payload(s: &Settings) {
        made(s, "early", "exec sleep 30");
        let early = |c: &Container<Any>, launch: Launch<'_>| {
            let _ = sys::kill(sys::getpid(), sys::SIGTERM as i64);
            enter(c, launch)
        };
        let started = start(s, "early", early);
        assert!(started.is_ok(), "a signal before the block ended the launcher: {:?}", started.err());
        let c = until(s, "early", |c| c.state != State::Running);
        assert_eq!((c.state, c.exit_code), (State::Exited, Some(143)), "the payload did not get the signal");
        remove::<Any>(s, "early", false).expect("remove");
    }

    /// A caller whose thread blocks the list (as `pod_enter::block_forwarded`
    /// tells each thread to) gives no block to the payload of an entry with
    /// `std::process::Command`: a signal of the list ends the payload
    /// (T-1032; C862).
    pub fn a_caller_that_blocks_the_list_gives_no_block_to_the_payload(s: &Settings) {
        made(s, "blocked", "exec sleep 30");
        let mut old = 0u64;
        sys::sigblock_proxied(&mut old).expect("block");
        let started = start(s, "blocked", enter);
        let _ = sys::sigrestore(old);
        started.expect("start");
        kill::<Any>(s, "blocked", 15).expect("kill");
        let c = until(s, "blocked", |c| c.state == State::Exited);
        assert_eq!(c.exit_code, Some(143), "the payload took the block of the caller");
        remove::<Any>(s, "blocked", false).expect("remove");
    }

    /// A launcher that was killed leaves no exit code: the reconcile finds
    /// its lock free and writes `Dead`, with the time of the notice.
    pub fn a_killed_launcher_leaves_a_dead_record(s: &Settings) {
        made(s, "orphan", "exec sleep 30");
        let c = start(s, "orphan", enter).expect("start");
        let (launcher, payload) = (c.launcher_pid.unwrap(), c.pid.unwrap());
        let _ = pod_hostprobe::sys::kill(launcher, 9);
        let c = until(s, "orphan", |c| c.state == State::Dead);
        let _ = pod_hostprobe::sys::kill(payload, 9);
        assert!(c.exit_code.is_none() && c.noticed.is_some());
        assert_eq!((c.pid, c.launcher_pid), (None, None), "a dead record names a pid");
        assert!(c.status().contains("not watching"), "{}", c.status());
        let (_, code) = wait::<Any>(s, "orphan", 0).unwrap();
        assert_eq!(code, None, "a dead record made up an exit code");
        remove::<Any>(s, "orphan", true).expect("remove");
    }

    pub fn an_entry_that_fails_gives_its_text(s: &Settings) {
        made(s, "refused", "true");
        let e = start(s, "refused", |_: &Container<Any>, _: Launch<'_>| Err("no entry for this test".to_string()))
            .expect_err("a start whose entry failed");
        assert!(e.text().contains("no entry for this test"), "{e}");
        assert_eq!(EntryFailure::of(&e).map(|f| f.code), Some(None), "a text with no code: {e}");
        let c = get::<Any>(s, "refused").unwrap();
        assert_eq!(c.state, State::Created, "a failed entry changed the record");
        // PodUtils/podvm#692, ask 3: the exit code of a failed spawn of the
        // entry comes back as a value, as docker gives it: 127 for a program
        // that is not there, 126 for one that cannot run (a directory).
        for (program, want) in [("/nonexistent/program", 127), ("/", 126)] {
            let e = start(s, "refused", |_: &Container<Any>, _: Launch<'_>| -> Result<Payload, EntryFailure> {
                let e = Command::new(program).spawn().expect_err("no payload");
                let code = if e.kind() == std::io::ErrorKind::NotFound { 127 } else { 126 };
                Err(EntryFailure::coded(code, format!("exec {program}: {e}")))
            })
            .expect_err("a start whose spawn failed");
            assert_eq!(EntryFailure::of(&e).and_then(|f| f.code), Some(want), "{program}: {e}");
            assert!(e.text().starts_with(&format!("exec {program}: ")), "no code in the text: {e}");
            assert_eq!(get::<Any>(s, "refused").unwrap().state, State::Created);
        }
        remove::<Any>(s, "refused", false).expect("remove");
    }

    /// `run -d --rm` (PodUtils/podvm#568): a waiter gets the exit code, and
    /// then the record and the directory of the container are gone.
    pub fn a_run_with_rm_leaves_no_record_after_its_waiter(s: &Settings) {
        made(s, "rm", "sleep 1; exit 4");
        let c = auto_remove::<Any>(s, "rm").expect("auto_remove");
        assert!(c.rm);
        let dir = pod_supervise::table::dir(s, &c.id);
        start(s, "rm", enter).expect("start");
        let (_, code) = wait::<Any>(s, "rm", 10_000).expect("wait");
        assert_eq!(code, Some(4), "the waiter gets the code before the removal");
        let start = Instant::now();
        while get::<Any>(s, "rm").is_ok() && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let gone = get::<Any>(s, "rm").expect_err("the record of a run with rm stays");
        assert_eq!(gone.class, pod_core::Class::NotFound);
        assert!(!dir.exists(), "the directory of a run with rm stays: {}", dir.display());
    }

    /// A link at the log or at the lock of a container is refused: the
    /// output of the payload never goes to the target of a link, and the
    /// target stays as it was (PodUtils/podvm#569).
    pub fn a_link_at_the_log_or_the_lock_is_refused(s: &Settings) {
        let target = s.root.join("outside-target");
        for file in ["log", "lock"] {
            std::fs::write(&target, "kept").unwrap();
            let name = format!("link-{file}");
            let c = made(s, &name, "echo leaked");
            let dir = pod_supervise::table::dir(s, &c.id);
            std::fs::create_dir_all(&dir).unwrap();
            let _ = std::fs::remove_file(dir.join(file));
            std::os::unix::fs::symlink(&target, dir.join(file)).unwrap();
            let refused = start(s, &name, enter);
            assert!(refused.is_err(), "a run with a link at its {file} started");
            assert_eq!(
                std::fs::read_to_string(&target).unwrap(),
                "kept",
                "the target of the link at the {file} changed"
            );
            let _ = remove::<Any>(s, &name, true);
        }
    }
}
