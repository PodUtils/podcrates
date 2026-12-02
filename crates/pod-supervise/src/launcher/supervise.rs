use super::*;

use crate::end::End;
use crate::lock::Lock;

/// The launcher. It runs in the forked child and never returns to the code
/// of the caller: its value is the exit code of the process.
pub(super) fn supervise<X, F, E>(
    s: &Settings,
    container: &Container<X>,
    enter: F,
    log: std::fs::File,
    ready_w: i64,
) -> i32
where
    X: Clone + Serialize + DeserializeOwned,
    F: FnOnce(&Container<X>, Launch<'_>) -> std::result::Result<Payload, E>,
    E: Into<EntryFailure>,
{
    // From the first step: a signal of the list before the block does not
    // end the launcher, and reaches the payload after the block.
    catch::install();
    let say = |msg: &str| {
        let _ = sys::write(ready_w, msg.as_bytes());
    };

    // A session of its own, so that the launcher outlives the shell that
    // started it and has no controlling terminal.
    let _ = sys::setsid();

    // The child subreaper of the tree, before the payload exists: each
    // descendant whose parent ends comes here, not to init. A host that
    // refuses it gives the count `unknown` at the end.
    let subreaper = sys::set_child_subreaper().is_ok();

    // Its own stdio goes to /dev/null. A `clone` copies each descriptor and
    // this process never execs, so without this it holds the stdin, stdout
    // and stderr of the caller for the whole life of the container. The
    // caller then cannot read its own stdout to the end: `id=$(tool run -d
    // ...)` reads the pipe to its end, which comes when the last holder
    // closes it, so the command took as long as the payload ran.
    //
    // A launcher that cannot open /dev/null refuses: one that cannot let go
    // of the stdio of the caller makes it wait with no message.
    match sys::CBuf::new("/dev/null").ok_or(sys::Errno(2)).and_then(|c| {
        let fd = sys::open(&c, sys::O_RDWR, 0)?;
        for target in [0i64, 1, 2] {
            if fd != target {
                sys::dup2(fd, target)?;
            }
        }
        if fd > 2 {
            let _ = sys::close(fd);
        }
        Ok(0)
    }) {
        Ok(_) => {}
        Err(e) => {
            say(&format!(
                "err the launcher could not put its own stdio on /dev/null: {} ({}). It would hold the \
                 stdout of the caller open for the whole life of the container",
                e.name(),
                e.0
            ));
            return 1;
        }
    }

    // The lock before each write: this lock is the statement "a launcher is
    // alive for this container", and a reconcile reads it with a try to
    // take it. A lock taken after the write of `running` leaves a time in
    // which the table says running and nothing holds the lock.
    let lock_path = table::lock_path(s, &container.id);
    let lock = match Lock::try_exclusive(&lock_path) {
        Ok(Some(l)) => l,
        Ok(None) => {
            say(&format!("err another launcher already holds {}", lock_path.display()));
            return 1;
        }
        Err(e) => {
            say(&format!("err {e}"));
            return 1;
        }
    };

    // The control socket.
    let ctl_path = table::control_path(s, &container.id);
    let listener = match listen(s, &container.id) {
        Ok(l) => l,
        Err(e) => {
            say(&format!("err {e}"));
            return 1;
        }
    };

    // The stdio of the payload, opened before a root changes. Two copies of
    // the log, because the child closes each descriptor of the host after
    // its `dup2`.
    let null = std::fs::OpenOptions::new().read(true).open("/dev/null").ok();
    let mut pass = Vec::new();
    if let Some(n) = &null {
        pass.push((0i64, n.as_raw_fd() as i64));
    }
    let out = log.try_clone();
    let err_sink = log.try_clone();
    if let (Ok(o), Ok(e)) = (&out, &err_sink) {
        pass.push((1, o.as_raw_fd() as i64));
        pass.push((2, e.as_raw_fd() as i64));
    }

    let mut sink = std::io::sink();
    let mut entry_log = err_sink.as_ref().ok().and_then(|f| f.try_clone().ok());
    let log_for_entry: &mut dyn Write = match entry_log.as_mut() {
        Some(f) => f,
        None => &mut sink,
    };
    let payload = match enter(container, Launch { pass, log: log_for_entry }) {
        Ok(p) => p,
        Err(e) => {
            say(&e.into().line());
            return 1;
        }
    };
    drop(entry_log);
    drop(out);
    drop(err_sink);
    drop(null);
    // The list of the waiter is blocked and read from a signalfd, so a
    // signal to the launcher goes to the payload and does not end the
    // launcher. The block comes before the ready answer, so it holds when
    // `start` returns, and after the entry: the payload takes the mask of
    // its maker through `execve`. The mask stays until the launcher exits.
    // Until the block, the handler of `catch` kept each signal of the list.
    let mut old = 0u64;
    let sfd = sys::sigblock_proxied(&mut old).and_then(|_| sys::signalfd_proxied()).unwrap_or(-1);
    let caught = catch::release();
    let pid = payload.pid;
    let started = Instant::now();
    let wall = container.wall_ms.map(|ms| started + std::time::Duration::from_millis(ms));

    // A pidfd from the moment the child exists, and each wait below is on
    // it, not on a pid.
    let pidfd = match sys::pidfd_open(pid) {
        Ok(fd) => fd,
        Err(e) => {
            // Without a pidfd the launcher would fall back to a pid. The
            // payload is killed, not supervised badly.
            let _ = sys::kill(pid, 9);
            let mut st = 0i32;
            let _ = sys::wait4(pid, &mut st);
            say(&format!(
                "err pidfd_open on the payload failed: {} ({}). The launcher does not supervise a container \
                 by pid",
                e.name(),
                e.0
            ));
            return 1;
        }
    };

    // The signals before the block, by the rule of the waiter: each one
    // came from a process, because the launcher has no terminal.
    for signo in caught {
        if sys::proxied_forwards(signo, 0) {
            let _ = sys::kill(pid, i64::from(signo));
        }
    }

    let launcher_pid = sys::getpid();
    if let Err(e) = record::<X>(s, &container.id, |c| c.mark_running(pid, launcher_pid)) {
        say(&format!("err recording the container as running: {e}"));
        let _ = sys::kill(pid, 9);
        return 1;
    }

    // The payload runs, and the caller goes on from here.
    say(&format!("ok {launcher_pid} {pid}"));
    let _ = sys::close(ready_w);

    let served = serve(&listener, pidfd, sfd, pid, s.failed_code, wall);
    let _ = sys::close(pidfd);
    let run_ms = started.elapsed().as_millis() as u64;

    // The tree, then its use: the use counts each process that the kill
    // reaped. The record holds the end before a waiter gets the code.
    let residual = tree::end_tree(&s.proc, launcher_pid, subreaper, s.kill_tree);
    let usage = sys::rusage_children().unwrap_or_default();
    let end = End {
        reason: served.reason,
        run_ms,
        user_ms: usage.user_us / 1000,
        system_ms: usage.system_us / 1000,
        max_rss_kib: usage.max_rss_kib,
        residual_processes: residual,
    };
    record_end::<X>(s, &container.id, served.code, end);
    let _ = std::fs::remove_file(&ctl_path);
    for mut w in served.waiters {
        let _ = writeln!(w, "exit {}", served.code);
    }
    // `--rm`: the record and the tree go after each waiter has its code. The
    // flag is read again: it is the record's, not of the start.
    let rm = table::read::<X>(s).ok().and_then(|t| t.containers.iter().find(|c| c.id == container.id).map(|c| c.rm));
    if rm == Some(true) {
        let _ = table::update(s, |t: &mut table::Table<X>| {
            t.containers.retain(|c| c.id != container.id);
            Ok::<_, Failure>(())
        });
        if let Some(dir) = table::contained(s, &container.id) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    drop(payload.keep);
    drop(lock);
    0
}

/// The tries of the write of the end, and the pause between two.
const END_TRIES: u32 = 5;
const END_PAUSE: std::time::Duration = std::time::Duration::from_millis(200);

/// Write the end of the run into the record of `id`, with a few tries; where
/// each fails, beside the record (`end_note`), where the reconcile reads it.
/// A run never ends `Dead` only because one write of the table failed
/// (PodUtils/podvm#568).
pub(crate) fn record_end<X>(s: &Settings, id: &str, code: i32, end: End)
where
    X: Clone + Serialize + DeserializeOwned,
{
    for i in 0..END_TRIES {
        if i > 0 {
            std::thread::sleep(END_PAUSE);
        }
        let wrote = record::<X>(s, id, |c| {
            ended(c, code);
            c.end = Some(end);
        });
        if wrote.is_ok() {
            return;
        }
    }
    let _ = crate::end_note::write(s, id, &crate::end_note::Note { code, end: Some(end) });
}
