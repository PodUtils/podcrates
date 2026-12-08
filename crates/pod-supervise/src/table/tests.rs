use super::*;

use crate::tests::{Fields, scratch};

fn c(id: &str, name: &str, state: State) -> Container<Fields> {
    Container {
        id: id.to_string(),
        name: name.to_string(),
        argv: vec!["true".into()],
        env: Vec::new(),
        working_dir: "/".into(),
        created_at: "now".into(),
        started_at: None,
        finished_at: None,
        state,
        pid: None,
        launcher_pid: None,
        exit_code: None,
        noticed: None,
        wall_ms: None,
        end: None,
        rm: false,
        of: Fields { manifest_digest: "sha256:0".into(), userland_exec: Vec::new() },
    }
}

#[test]
fn a_name_a_full_id_and_a_prefix_all_resolve() {
    let s = Settings::new("/nonexistent");
    let t = Table { version: TABLE_VERSION, containers: vec![c("abcdef0123", "one", State::Created)] };
    assert_eq!(find(&s, &t, "one").unwrap().id, "abcdef0123");
    assert_eq!(find(&s, &t, "abcdef0123").unwrap().id, "abcdef0123");
    assert_eq!(find(&s, &t, "abc").unwrap().id, "abcdef0123");
    assert!(find(&s, &t, "nope").is_err());
}

/// Never the first match: a caller that gets the wrong container from a
/// prefix of two ids cannot find out.
#[test]
fn an_ambiguous_prefix_is_an_error_and_names_the_candidates() {
    let s = Settings::new("/nonexistent");
    let t = Table {
        version: TABLE_VERSION,
        containers: vec![c("abcdef0123", "one", State::Created), c("abcff09999", "two", State::Created)],
    };
    let e = find(&s, &t, "abc").unwrap_err().text().to_string();
    assert!(e.contains("names 2 containers"), "{e}");
    assert!(e.contains("abcdef0123"), "{e}");
    // An exact name still wins over a prefix of two ids.
    assert_eq!(find(&s, &t, "two").unwrap().id, "abcff09999");
}

#[test]
fn the_status_column_never_invents_an_exit_code() {
    let mut x = c("a", "n", State::Dead);
    assert!(x.status().contains("not watching"), "{}", x.status());
    x.state = State::Exited;
    assert_eq!(x.status(), "Exited");
    x.exit_code = Some(3);
    assert_eq!(x.status(), "Exited (3)");
}

/// The version goes under the key of the settings, first; a file with no
/// version under that key does not parse.
#[test]
fn the_table_file_keeps_its_version_under_the_key_of_the_settings() {
    let mut s = Settings::new("/nonexistent");
    s.table_key = "tool_containers".into();
    let t = Table { version: TABLE_VERSION, containers: vec![c("abc", "one", State::Created)] };
    let bytes = encode(&s, &t).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.trim_start().starts_with("{\n  \"tool_containers\": 1,"), "{text}");
    let back: Table<Fields> = decode(&s, &bytes).unwrap();
    assert_eq!(back.containers.len(), 1);
    assert_eq!(back.containers[0].manifest_digest, "sha256:0");
    s.table_key = "other".into();
    let e = decode::<Fields>(&s, &bytes).unwrap_err();
    assert_eq!(e.class, Class::Protocol);
    assert!(e.text().contains("no version under \"other\""), "{e}");
}

/// A record with only the fields of the crate parses, with the defaults of
/// the fields of the caller.
#[test]
fn a_table_without_the_userland_drive_still_parses() {
    let s = Settings::new("/nonexistent");
    let bytes = serde_json::to_vec(&serde_json::json!({
        "pod_supervise": TABLE_VERSION,
        "containers": [{
            "id": "abc",
            "name": "one",
            "argv": ["true"],
            "env": [],
            "working_dir": "/",
            "created_at": "now",
            "started_at": null,
            "finished_at": null,
            "state": "created",
            "pid": null,
            "launcher_pid": null,
            "exit_code": null,
            "noticed": null,
            "rung": "chroot"
        }]
    }))
    .unwrap();
    let t: Table<Fields> = decode(&s, &bytes).unwrap();
    assert!(t.containers[0].userland_exec.is_empty());
}

/// A running record whose lock no launcher holds is `Dead`, with the time
/// of the notice and no exit code; a record whose lock is held stays
/// `Running`.
#[test]
fn a_running_record_with_a_free_lock_is_dead_and_a_held_lock_keeps_it_running() {
    let s = scratch("reconcile");
    std::fs::create_dir_all(&s.root).unwrap();
    let t = Table {
        version: TABLE_VERSION,
        containers: vec![
            c("aaa1", "free", State::Running),
            c("bbb2", "held", State::Running),
            c("ccc3", "nolock", State::Running),
        ],
    };
    update(&s, |x: &mut Table<Fields>| {
        *x = t.clone();
        Ok::<_, Failure>(())
    })
    .unwrap();
    std::fs::create_dir_all(dir(&s, "aaa1")).unwrap();
    std::fs::write(lock_path(&s, "aaa1"), b"").unwrap();
    let held = Lock::try_exclusive(&lock_path(&s, "bbb2")).unwrap().expect("a free lock");
    let r: Table<Fields> = reconcile(&s).unwrap();
    let by = |n: &str| r.containers.iter().find(|c| c.name == n).unwrap().clone();
    assert_eq!(by("free").state, State::Dead);
    assert!(by("free").noticed.is_some() && by("free").exit_code.is_none());
    assert_eq!(by("held").state, State::Running);
    assert_eq!(by("nolock").state, State::Dead);
    assert!(by("free").status().contains("not watching"), "{}", by("free").status());
    drop(held);
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A record that runs again has no end of the run before, and a `Dead`
/// record names no pid: a pid is used again (PodUtils/podvm#343).
#[test]
fn a_new_run_clears_the_end_and_a_dead_record_names_no_pid() {
    let mut x = c("a", "n", State::Exited);
    x.exit_code = Some(143);
    x.finished_at = Some("then".into());
    x.noticed = Some("then".into());
    x.end = Some(crate::end::End {
        reason: crate::end::Reason::Signal,
        run_ms: 1,
        user_ms: 0,
        system_ms: 0,
        max_rss_kib: 0,
        residual_processes: crate::end::Residual::Count(0),
    });
    x.mark_running(20, 10);
    assert_eq!((x.state, x.pid, x.launcher_pid), (State::Running, Some(20), Some(10)));
    assert!(x.started_at.is_some(), "a run has no start time");
    assert_eq!(x.exit_code, None, "a running record keeps the exit code of the run before");
    assert!(x.finished_at.is_none() && x.end.is_none() && x.noticed.is_none(), "{x:?}");

    let s = scratch("deadpid");
    std::fs::create_dir_all(&s.root).unwrap();
    let mut free = c("aaa1", "free", State::Running);
    free.mark_running(20, 10);
    let mut nolock = c("ccc3", "nolock", State::Running);
    nolock.mark_running(21, 11);
    update(&s, |t: &mut Table<Fields>| {
        *t = Table { version: TABLE_VERSION, containers: vec![free.clone(), nolock.clone()] };
        Ok::<_, Failure>(())
    })
    .unwrap();
    std::fs::create_dir_all(dir(&s, "aaa1")).unwrap();
    std::fs::write(lock_path(&s, "aaa1"), b"").unwrap();
    let r: Table<Fields> = reconcile(&s).unwrap();
    for d in &r.containers {
        assert_eq!(d.state, State::Dead, "{}", d.name);
        assert_eq!((d.pid, d.launcher_pid), (None, None), "the dead record {} names a pid", d.name);
        assert!(d.noticed.is_some() && d.finished_at.is_some() && d.exit_code.is_none(), "{d:?}");
    }
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A crafted id cannot name a directory out of the directory of the
/// containers.
#[test]
fn a_crafted_id_names_no_directory_outside_the_containers() {
    let s = scratch("contain");
    std::fs::create_dir_all(dir(&s, "good")).unwrap();
    std::fs::create_dir_all(s.root.join("outside")).unwrap();
    assert!(contained(&s, "good").is_some());
    assert!(contained(&s, "../outside").is_none());
    assert!(contained(&s, "").is_none());
    assert!(contained(&s, "absent").is_none());
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The temp file of a write is under its lock from its create: a sweep that
/// asks for the lock does not get it (PodUtils/podvm#568).
#[test]
fn the_temp_file_of_a_write_is_locked() {
    let s = scratch("locked");
    std::fs::create_dir_all(&s.root).unwrap();
    let (tmp, file) = create_locked(&s.root).expect("a new file");
    let other = std::fs::File::open(&tmp).unwrap();
    let fd = std::os::fd::AsRawFd::as_raw_fd(&other) as i64;
    let op = pod_hostprobe::sys::LOCK_EX | pod_hostprobe::sys::LOCK_NB;
    assert!(pod_hostprobe::sys::flock(fd, op).is_err(), "a sweep got the lock of a live temp file");
    drop(file);
    assert!(pod_hostprobe::sys::flock(fd, op).is_ok(), "the lock goes with the writer");
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Two temp files of one directory have two new names that a sweep finds
/// (`containers.json-RANDOM.partial`), and a temp file of another writer
/// (a name of the pid of before) stays.
#[test]
fn each_temp_file_of_a_write_is_new() {
    let s = scratch("temp-names");
    std::fs::create_dir_all(&s.root).unwrap();
    let other = s.root.join(format!("{TABLE_FILE}.{}.0.partial", std::process::id()));
    std::fs::write(&other, b"another writer").unwrap();
    let ((a, _fa), (b, _fb)) = (create_locked(&s.root).unwrap(), create_locked(&s.root).unwrap());
    assert_ne!(a, b);
    for tmp in [&a, &b] {
        let name = tmp.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with(&format!("{TABLE_FILE}-")) && name.ends_with(".partial"), "{name}");
    }
    assert_eq!(std::fs::read(&other).unwrap(), b"another writer");
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A launcher that could not write the end of its run leaves it beside the
/// record: the reconcile gives the record its exit code, not `Dead`.
#[test]
fn the_reconcile_reads_the_end_that_a_launcher_left_beside_the_record() {
    let s = scratch("end-note");
    std::fs::create_dir_all(&s.root).unwrap();
    update(&s, |x: &mut Table<Fields>| {
        x.containers = vec![c("ddd4", "noted", State::Running)];
        Ok::<_, Failure>(())
    })
    .unwrap();
    std::fs::create_dir_all(dir(&s, "ddd4")).unwrap();
    crate::end_note::write(&s, "ddd4", &crate::end_note::Note { code: 7, end: None }).unwrap();
    let r: Table<Fields> = reconcile(&s).unwrap();
    assert_eq!((r.containers[0].state, r.containers[0].exit_code), (State::Exited, Some(7)));
    assert!(!dir(&s, "ddd4").join(crate::end_note::END_FILE).exists(), "the note goes once read");
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A record of `--rm` whose launcher is gone (killed with SIGKILL) goes with
/// its tree, also one whose end the launcher left beside it; a record with
/// no `--rm` stays `Dead`, and one whose launcher lives stays
/// (PodUtils/podvm#742).
#[test]
fn the_reconcile_removes_a_record_of_rm_whose_launcher_is_gone_with_its_tree() {
    let s = scratch("rm-gone");
    std::fs::create_dir_all(&s.root).unwrap();
    let rm = |id: &str, name: &str| Container { rm: true, ..c(id, name, State::Running) };
    update(&s, |x: &mut Table<Fields>| {
        x.containers =
            vec![rm("aaa1", "gone"), rm("bbb2", "held"), rm("ddd4", "noted"), c("ccc3", "kept", State::Running)];
        Ok::<_, Failure>(())
    })
    .unwrap();
    for id in ["aaa1", "bbb2", "ccc3", "ddd4"] {
        std::fs::create_dir_all(dir(&s, id)).unwrap();
        std::fs::write(dir(&s, id).join("log"), b"x").unwrap();
    }
    let held = Lock::try_exclusive(&lock_path(&s, "bbb2")).unwrap().expect("a free lock");
    crate::end_note::write(&s, "ddd4", &crate::end_note::Note { code: 7, end: None }).unwrap();
    let r: Table<Fields> = reconcile(&s).unwrap();
    let names = |t: &Table<Fields>| t.containers.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&r), ["held", "kept"], "the answer of the reconcile");
    assert_eq!(names(&read::<Fields>(&s).unwrap()), ["held", "kept"], "the table on disk");
    assert!(!dir(&s, "aaa1").exists() && !dir(&s, "ddd4").exists(), "the tree of a record of --rm stays");
    assert!(dir(&s, "bbb2").exists() && dir(&s, "ccc3").exists(), "the reconcile removed a tree that it must keep");
    assert_eq!(r.containers[1].state, State::Dead);
    drop(held);
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The reconcile gives each record of `--rm` that it removed, with the
/// fields of the consumer, so that the consumer removes its own state of
/// it; the next reconcile gives none (PodUtils/podvm#789).
#[test]
fn the_reconcile_gives_each_record_of_rm_that_it_removed() {
    let s = scratch("rm-given");
    std::fs::create_dir_all(&s.root).unwrap();
    let rm = |id: &str, name: &str| {
        let mut x = Container { rm: true, ..c(id, name, State::Running) };
        x.of.manifest_digest = format!("sha256:{id}");
        x
    };
    update(&s, |x: &mut Table<Fields>| {
        x.containers =
            vec![rm("aaa1", "gone"), rm("bbb2", "held"), rm("ddd4", "noted"), c("ccc3", "kept", State::Running)];
        Ok::<_, Failure>(())
    })
    .unwrap();
    let held = Lock::try_exclusive(&lock_path(&s, "bbb2")).unwrap().expect("a free lock");
    std::fs::create_dir_all(dir(&s, "ddd4")).unwrap();
    crate::end_note::write(&s, "ddd4", &crate::end_note::Note { code: 7, end: None }).unwrap();
    let r: Reconciled<Fields> = reconcile_removed(&s).unwrap();
    let names = |cs: &[Container<Fields>]| cs.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&r.table.containers), ["held", "kept"], "the table of the answer");
    assert_eq!(names(&r.removed), ["gone", "noted"], "the removed records");
    let of = |n: &str| r.removed.iter().find(|c| c.name == n).unwrap().clone();
    assert_eq!(of("gone").of.manifest_digest, "sha256:aaa1", "the fields of the consumer");
    assert_eq!(of("gone").state, State::Dead);
    assert_eq!((of("noted").state, of("noted").exit_code), (State::Exited, Some(7)));
    assert!(reconcile_removed::<Fields>(&s).unwrap().removed.is_empty(), "a second reconcile gave a record again");
    drop(held);
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Make the table lock of `s` one that the caller cannot open for a write:
/// the store in mode 0555 with no lock file (a caller that is not root),
/// else a lock on sysfs, which refuses each create (root). `None` when
/// neither refuses.
fn unwritable_lock(s: &mut Settings) -> Option<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let _ = std::fs::remove_file(&s.table_lock);
    std::fs::set_permissions(&s.root, std::fs::Permissions::from_mode(0o555)).unwrap();
    if !matches!(Lock::try_exclusive(&s.table_lock), Err(ref e) if crate::lock::is_read_only(e)) {
        std::fs::set_permissions(&s.root, std::fs::Permissions::from_mode(0o700)).unwrap();
        s.table_lock = PathBuf::from(format!("/sys/kernel/pod-supervise-{}.lock", std::process::id()));
    }
    matches!(Lock::try_exclusive(&s.table_lock), Err(ref e) if crate::lock::is_read_only(e)).then_some(())
}

/// A store that the caller cannot write lists each record with no lock and
/// no write: a gone launcher reads `Dead` or its end in the answer, and the
/// file and the end note stay (PodUtils/podvm#709).
#[test]
fn a_store_that_the_caller_cannot_write_lists_with_no_lock() {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    let mut s = scratch("read-only");
    std::fs::create_dir_all(&s.root).unwrap();
    update(&s, |x: &mut Table<Fields>| {
        x.containers = vec![
            c("aaa1", "free", State::Running),
            c("bbb2", "held", State::Running),
            c("ddd4", "noted", State::Running),
        ];
        Ok::<_, Failure>(())
    })
    .unwrap();
    std::fs::create_dir_all(dir(&s, "aaa1")).unwrap();
    std::fs::write(lock_path(&s, "aaa1"), b"").unwrap();
    let held = Lock::try_exclusive(&lock_path(&s, "bbb2")).unwrap().expect("a free lock");
    std::fs::create_dir_all(dir(&s, "ddd4")).unwrap();
    crate::end_note::write(&s, "ddd4", &crate::end_note::Note { code: 7, end: None }).unwrap();
    let before = std::fs::metadata(table_path(&s)).unwrap();
    if unwritable_lock(&mut s).is_none() {
        eprintln!("skipped: each open of the table lock for a write succeeds on this host");
        drop(held);
        let _ = std::fs::remove_dir_all(&s.root);
        return;
    }
    let r: Table<Fields> = reconcile(&s).unwrap();
    let by = |n: &str| r.containers.iter().find(|c| c.name == n).unwrap().clone();
    assert_eq!(by("free").state, State::Dead);
    assert_eq!(by("held").state, State::Running);
    assert_eq!((by("noted").state, by("noted").exit_code), (State::Exited, Some(7)));
    let listed = crate::list::<Fields>(&s, true).unwrap();
    assert_eq!(listed.len(), 3, "{listed:?}");
    let after = std::fs::metadata(table_path(&s)).unwrap();
    assert_eq!((before.ino(), before.mtime()), (after.ino(), after.mtime()), "a read-only reconcile wrote the table");
    assert!(dir(&s, "ddd4").join(crate::end_note::END_FILE).exists(), "the note went with no table that holds it");
    drop(held);
    std::fs::set_permissions(&s.root, std::fs::Permissions::from_mode(0o700)).unwrap();
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A reconcile that changes no record writes nothing: the table keeps its
/// inode.
#[test]
fn a_reconcile_that_changes_nothing_writes_nothing() {
    use std::os::unix::fs::MetadataExt as _;
    let s = scratch("no-change");
    std::fs::create_dir_all(&s.root).unwrap();
    update(&s, |x: &mut Table<Fields>| {
        x.containers = vec![c("bbb2", "held", State::Running), c("eee5", "made", State::Created)];
        Ok::<_, Failure>(())
    })
    .unwrap();
    let held = Lock::try_exclusive(&lock_path(&s, "bbb2")).unwrap().expect("a free lock");
    let before = std::fs::metadata(table_path(&s)).unwrap().ino();
    let r: Table<Fields> = reconcile(&s).unwrap();
    assert_eq!(r.containers.len(), 2);
    assert_eq!(std::fs::metadata(table_path(&s)).unwrap().ino(), before, "a reconcile with no change wrote the table");
    drop(held);
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A word of the argv and a value of the environment that are not UTF-8
/// come back from the file with each byte; a UTF-8 word stays a JSON
/// string, so a record of an earlier version still reads.
#[test]
fn a_word_that_is_not_utf8_comes_back_with_the_same_bytes() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let s = Settings::new("/nonexistent");
    let mut one = c("abc", "one", State::Created);
    let word = OsString::from_vec(b"caf\xe9\x80".to_vec());
    let value = OsString::from_vec(b"X=\xff=\xfe".to_vec());
    one.argv = vec!["sh".into(), word.clone(), "".into()];
    one.env = vec!["PATH=/bin".into(), value.clone()];
    let t = Table { version: TABLE_VERSION, containers: vec![one] };
    let bytes = encode(&s, &t).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let rec = &json["containers"][0];
    assert_eq!(rec["argv"], serde_json::json!(["sh", [99, 97, 102, 233, 128], ""]), "{rec}");
    assert_eq!(rec["env"], serde_json::json!(["PATH=/bin", [88, 61, 255, 61, 254]]), "{rec}");
    let back: Table<Fields> = decode(&s, &bytes).unwrap();
    assert_eq!(back.containers[0].argv, vec![OsString::from("sh"), word, OsString::new()]);
    assert_eq!(back.containers[0].env, vec![OsString::from("PATH=/bin"), value]);
}
