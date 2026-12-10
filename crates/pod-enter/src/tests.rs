use super::*;
use crate::status::signal_name;

#[test]
fn a_wait_status_becomes_dockers_exit_code() {
    // exited(0), exited(3), and SIGKILL(9).
    assert_eq!(exit_status(0), 0);
    assert_eq!(exit_status(3 << 8), 3);
    assert_eq!(exit_status(9), 137, "a SIGKILLed payload is 128+9");
    assert_eq!(exit_status(15), 143, "a SIGTERMed payload is 128+15");
}

#[test]
fn forwarded_signals_are_named_and_unknown_ones_numbered() {
    assert_eq!(signal_name(1), "SIGHUP");
    assert_eq!(signal_name(2), "SIGINT");
    assert_eq!(signal_name(15), "SIGTERM");
    for s in [sys::SIGQUIT, sys::SIGUSR1, sys::SIGUSR2, sys::SIGALRM, sys::SIGPWR] {
        assert!(signal_name(s as i64).starts_with("SIG"), "signal {s}");
    }
    assert_eq!(signal_name(9), "signal 9");
}

#[test]
fn the_shutdown_mask_holds_exactly_the_forwarded_signals() {
    // Signal number n is bit n-1: SIGHUP is bit 0 (value 1), SIGINT is
    // bit 1 (value 2) and SIGTERM is bit 14 (value 16384), so the word is
    // 16387. The similar
    // `(1 << SIGINT) | (1 << SIGTERM)` names bits 2 and 15 (SIGQUIT and
    // SIGSTKFLT): a mask with the wrong bits blocks no signal that
    // arrives, and the waiter dies on the real signal.
    assert_eq!(sys::SHUTDOWN_SIGNALS, 1 | 2 | 16384);
}

#[test]
fn a_symlinked_rootfs_is_refused_and_names_its_target() {
    let dir = std::env::temp_dir().join(format!("pod-enter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("real")).unwrap();
    let link = dir.join("link");
    std::os::unix::fs::symlink(dir.join("real"), &link).unwrap();

    let e = RootDir::open(link.to_str().unwrap()).unwrap_err();
    let text = format!("{e}");
    assert!(text.contains("is a symlink"), "{text}");
    assert!(text.contains("did not choose"), "{text}");
    // The real directory is accepted, so the check is about the link and
    // not about the path.
    assert!(RootDir::open(dir.join("real").to_str().unwrap()).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_rootfs_that_is_not_a_directory_is_refused() {
    let dir = std::env::temp_dir().join(format!("pod-enter-f-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("file");
    std::fs::write(&f, b"x").unwrap();
    let e = RootDir::open(f.to_str().unwrap()).unwrap_err();
    assert!(format!("{e}").contains("not a directory"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The entered rung follows the selection: namespace enters namespace,
/// interpose enters userland, and each other selection the chroot
/// sequence.
#[test]
fn the_entered_rung_follows_the_selection() {
    use pod_hostprobe::select::Rung as R;
    assert_eq!(entered_rung(R::Namespace), R::Namespace);
    assert_eq!(entered_rung(R::Interpose), R::Userland);
    assert_eq!(entered_rung(R::Chroot), R::Chroot);
    assert_eq!(entered_word(R::Namespace), "namespace");
    assert_eq!(entered_word(R::Chroot), "chroot");
}

/// The /tmp mount point is a real directory. Missing, a file, or a link
/// (whose target is outside the image) is no mount point, and the entry
/// falls back.
#[test]
fn the_tmp_mount_point_is_a_real_directory() {
    let dir = std::env::temp_dir().join(format!("pod-enter-ns-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let root = dir.to_str().unwrap();
    assert!(ns_tmp_target(root).is_none(), "no /tmp yet");
    std::fs::create_dir_all(dir.join("tmp")).unwrap();
    assert_eq!(ns_tmp_target(root), Some(format!("{root}/tmp")));
    std::fs::remove_dir(dir.join("tmp")).unwrap();
    std::fs::write(dir.join("tmp"), b"x").unwrap();
    assert!(ns_tmp_target(root).is_none(), "a file is no mount point");
    std::fs::remove_file(dir.join("tmp")).unwrap();
    std::os::unix::fs::symlink("/tmp", dir.join("tmp")).unwrap();
    assert!(ns_tmp_target(root).is_none(), "a link is no mount point");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The /proc mount point follows the rule of /tmp: a real directory.
#[test]
fn the_proc_mount_point_is_a_real_directory() {
    let dir = std::env::temp_dir().join(format!("pod-enter-proc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let root = dir.to_str().unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    assert!(ns_proc_target(root).is_none(), "no /proc yet");
    std::fs::create_dir_all(dir.join("proc")).unwrap();
    assert_eq!(ns_proc_target(root), Some(format!("{root}/proc")));
    std::fs::remove_dir(dir.join("proc")).unwrap();
    std::fs::write(dir.join("proc"), b"x").unwrap();
    assert!(ns_proc_target(root).is_none(), "a file is no mount point");
    std::fs::remove_file(dir.join("proc")).unwrap();
    std::os::unix::fs::symlink("/proc", dir.join("proc")).unwrap();
    assert!(ns_proc_target(root).is_none(), "a link is no mount point");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The /dev/pts mount point follows the rule of /tmp, under `dev/`.
#[test]
fn the_pts_mount_point_is_a_real_directory() {
    let dir = std::env::temp_dir().join(format!("pod-enter-pts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let root = dir.to_str().unwrap();
    std::fs::create_dir_all(dir.join("dev")).unwrap();
    assert!(ns_pts_target(root).is_none(), "no /dev/pts yet");
    std::fs::create_dir_all(dir.join("dev/pts")).unwrap();
    assert_eq!(ns_pts_target(root), Some(format!("{root}/dev/pts")));
    std::fs::remove_dir(dir.join("dev/pts")).unwrap();
    std::os::unix::fs::symlink("/dev/pts", dir.join("dev/pts")).unwrap();
    assert!(ns_pts_target(root).is_none(), "a link is no mount point");
    let line = ns_refused_line(&Names::DEFAULT, "/dev/pts", NS_PTS_STEP);
    assert_eq!(
        line,
        "pod-enter: the namespace rung runs with no /dev/pts: binding /dev/pts on /dev/pts failed with errno "
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A refused proc mount names the product, the step and the errno.
#[test]
fn a_refused_proc_mount_names_its_step_and_errno() {
    let mut line = ns_proc_refused(&Names::DEFAULT).into_bytes();
    let mut digits = [0u8; 10];
    line.extend_from_slice(decimal(1, &mut digits));
    let line = String::from_utf8(line).unwrap();
    assert_eq!(line, "pod-enter: the namespace rung runs with no /proc: mounting proc on /proc failed with errno 1");
    assert_eq!(decimal(0, &mut digits), b"0");
    assert_eq!(decimal(u32::MAX, &mut digits), b"4294967295");
}

/// The fallback names the cause and the rung that the entry entered.
#[test]
fn the_fallback_line_names_the_cause_and_the_rung() {
    let line = ns_fallback_line(&Names::DEFAULT, "the namespace rung refused at unshare(CLONE_NEWNS) (EPERM (1))");
    assert!(line.contains("unshare(CLONE_NEWNS)"), "{line}");
    assert!(line.contains("entered chroot instead"), "{line}");
    assert!(line.starts_with("pod-enter: "), "{line}");
}

/// Each setup step has a name for the fallback line, and no other byte
/// reads as one. The parent maps
/// through this function, so a step it cannot name cannot arrive
/// unnamed on the banner.
#[test]
fn the_setup_steps_name_themselves() {
    assert_eq!(ns_setup_step(7), Some("unshare(CLONE_NEWNS)"));
    assert_eq!(ns_setup_step(8), Some("remounting / recursively private"));
    assert_eq!(ns_setup_step(9), Some("mounting tmpfs on /tmp"));
    assert_eq!(ns_setup_step(10), Some("verifying the chroot landed on the opened rootfs"));
    assert_eq!(ns_setup_step(0), None);
    assert_eq!(ns_setup_step(1), None);
    assert_eq!(ns_setup_step(2), None);
    assert_eq!(ns_setup_step(11), None);
    assert_eq!(ns_setup_step(NS_PROC_STEP), Some("mounting proc on /proc"));
    assert_eq!(ns_setup_step(NS_JOIN_STEP), Some("setns(pidfd, CLONE_NEWNS)"));
    assert_eq!(ns_setup_step(NS_PTS_STEP), Some("binding /dev/pts on /dev/pts"));
    let line = ns_join_fallback_line(&Names::DEFAULT, "setns(pidfd, CLONE_NEWNS) (ESRCH (3))");
    assert!(line.starts_with("pod-enter: the entry does not share the mounts of the payload: setns"), "{line}");
    assert!(line.ends_with("; entered a mount namespace of its own"), "{line}");
}

/// The guard compares the device and the inode.
/// Same device and file lands; either differing refuses.
#[test]
fn the_chroot_guard_compares_device_and_file() {
    let landed = sys::Stat { st_dev: 2096, st_ino: 39833, ..Default::default() };
    assert!(chroot_landed(&landed, &landed));
    let elsewhere = sys::Stat { st_dev: 2096, st_ino: 39834, ..Default::default() };
    assert!(!chroot_landed(&landed, &elsewhere));
    let other_fs = sys::Stat { st_dev: 146, st_ino: 39833, ..Default::default() };
    assert!(!chroot_landed(&landed, &other_fs));
}

/// A missing working directory is refused with the path and the image:
/// docker creates it, and the entry refuses it instead.
#[test]
fn a_missing_workdir_is_a_sentence_naming_path_and_image() {
    let dir = std::env::temp_dir().join(format!("pod-enter-workdir-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tmp")).unwrap();
    let root = dir.to_str().unwrap();
    let e = check_workdir(root, "/no/such/dir", "img").unwrap_err();
    let text = format!("{e}");
    assert!(text.contains("/no/such/dir"), "{text}");
    assert!(text.contains("img"), "{text}");
    assert!(text.contains("docker creates"), "{text}");
    assert!(text.contains("the entry refuses"), "{text}");
    assert_eq!(e.payload_code(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `docker run -w` makes a missing directory, and `docker exec -w` fails on
/// it: the clause "docker creates it" is only for the first.
#[test]
fn the_docker_creates_clause_is_said_for_run_only() {
    let dir = std::env::temp_dir().join(format!("pod-enter-workdir-made-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tmp")).unwrap();
    let root = dir.to_str().unwrap();
    let run = check_workdir_as(root, "/gone", "img", WorkdirMade::ByDocker).unwrap_err().to_string();
    assert!(run.contains("docker creates it, and the entry refuses it instead"), "{run}");
    assert_eq!(run, check_workdir(root, "/gone", "img").unwrap_err().to_string());
    let exec = check_workdir_as(root, "/gone", "img", WorkdirMade::NotMade).unwrap_err().to_string();
    assert!(!exec.contains("docker"), "{exec}");
    assert!(exec.contains("\"/gone\"") && exec.contains("for image \"img\" is not a directory in the image"), "{exec}");
    // An escape is not a missing directory: no clause in any form.
    let e = check_workdir_as(root, "/../outside", "img", WorkdirMade::ByDocker).unwrap_err().to_string();
    assert!(!e.contains("docker creates"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file where the working directory should be: `docker run -w` fails on
/// it as `docker exec -w` does, so no form says "docker creates it" (T-1428).
#[test]
fn a_file_as_the_workdir_has_no_docker_clause_in_each_form() {
    let dir = std::env::temp_dir().join(format!("pod-enter-workdir-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tmp")).unwrap();
    std::fs::write(dir.join("f"), "file").unwrap();
    let root = dir.to_str().unwrap();
    for made in [WorkdirMade::ByDocker, WorkdirMade::NotMade] {
        let e = check_workdir_as(root, "/f", "img", made).unwrap_err().to_string();
        assert!(!e.contains("docker"), "{made:?}: {e}");
        assert!(e.contains("\"/f\" for image \"img\" is not a directory in the image"), "{made:?}: {e}");
    }
    let plan = Plan { working_dir: "/f/".to_string(), ..plain_plan() };
    let e = crate::ns_volume::check_workdir(&RootDir::open(root).unwrap(), &plan, None).unwrap_err().to_string();
    assert!(e.contains("is not a directory in the image") && !e.contains("docker"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The control that passes. `/`, the empty default
/// and an image-held `/tmp` all pass, so the refusal above is about the
/// missing directory rather than about the flag.
#[test]
fn root_empty_and_tmp_workdirs_pass() {
    let dir = std::env::temp_dir().join(format!("pod-enter-workdir-ok-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tmp")).unwrap();
    let root = dir.to_str().unwrap();
    assert!(check_workdir(root, "/", "img").is_ok());
    assert!(check_workdir(root, "", "img").is_ok());
    assert!(check_workdir(root, "/tmp", "img").is_ok());
    assert!(check_workdir(root, "/tmp/", "img").is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file where a directory belongs refuses like
/// a missing one, and a `..` escaping the image refuses as an escape
/// rather than resolving onto the host.
#[test]
fn a_file_and_an_escape_are_no_workdir() {
    let dir = std::env::temp_dir().join(format!("pod-enter-workdir-escape-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tmp")).unwrap();
    std::fs::write(dir.join("file"), b"x").unwrap();
    let root = dir.to_str().unwrap();
    let e = check_workdir(root, "/file", "img").unwrap_err();
    assert!(format!("{e}").contains("/file"), "{e}");
    let e = check_workdir(root, "/../outside", "img").unwrap_err();
    let text = format!("{e}");
    assert!(text.contains("escapes"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A link to a directory inside the image resolves
/// the way the guest kernel resolves it, so it passes.
#[test]
#[cfg(unix)]
fn a_link_to_a_directory_passes() {
    let dir = std::env::temp_dir().join(format!("pod-enter-workdir-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("real")).unwrap();
    std::os::unix::fs::symlink("real", dir.join("link")).unwrap();
    let root = dir.to_str().unwrap();
    assert!(check_workdir(root, "/link", "img").is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A NUL byte is its own refusal rather than a
/// workdir sentence, because it never reaches the kernel.
#[test]
fn a_nul_workdir_is_its_own_refusal() {
    let dir = std::env::temp_dir().join(format!("pod-enter-workdir-nul-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tmp")).unwrap();
    let root = dir.to_str().unwrap();
    let e = check_workdir(root, "/tmp\0x", "img").unwrap_err();
    assert!(format!("{e}").contains("NUL"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A missing working directory inside a volume names the volume
/// (`HOST:GUEST`), and one in the image names the image.
#[test]
fn a_missing_workdir_in_a_volume_names_the_volume() {
    use crate::userland::{Maps, Volume};
    let dir = std::env::temp_dir().join(format!("pod-enter-workdir-vol-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("rootfs/tmp")).unwrap();
    std::fs::create_dir_all(dir.join("vol/there")).unwrap();
    let host = dir.join("vol").to_str().unwrap().to_string();
    let volume = Volume { guest: "/data".to_string(), host: host.clone() };
    let maps = Maps::new(&Names::DEFAULT, dir.join("rootfs").to_str().unwrap(), &[volume]).unwrap();
    assert!(check_workdir(&maps, "/data/there", "img").is_ok());
    let text = format!("{}", check_workdir(&maps, "/data/gone", "img").unwrap_err());
    // The message cuts each side of the volume to 64 bytes: a long
    // temporary directory gives a cut host.
    let shown = if host.len() > 64 { format!("{}...", &host[..host.floor_char_boundary(64)]) } else { host.clone() };
    assert!(text.contains(&format!("in the volume {shown}:/data is not a directory in the volume")), "{text}");
    assert!(!text.contains("img"), "{text}");
    let text = format!("{}", check_workdir(&maps, "/data/../nowhere", "img").unwrap_err());
    assert!(text.contains("img") && text.contains("in the image"), "{text}");
    let text = format!("{}", check_workdir(&maps, "/nowhere", "img").unwrap_err());
    assert!(text.contains("for image \"img\" is not a directory in the image"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A pipe whose write end is close-on-exec on a number of two digits: `>&N`
/// of dash takes one digit only, and under the load of the workspace's
/// tests the pipe gets such a number. The path takes each number.
pub(crate) fn pipe_on_two_digits() -> (i64, i64) {
    let mut pipe = [0i32; 2];
    sys::pipe2(&mut pipe, sys::O_CLOEXEC).unwrap();
    let (r, w) = (i64::from(pipe[0]), i64::from(pipe[1]));
    let moved = sys::fcntl(w, sys::F_DUPFD_CLOEXEC, 40).unwrap();
    let _ = sys::close(w);
    assert!(moved >= 10, "the write end is not on a number of two digits: {moved}");
    (r, moved)
}

/// Start `/bin/sh -c script` by the userland entry with the root of the
/// host, and pass each descriptor of `pass` onto its own number.
pub(crate) fn spawn_sh(dir: &std::path::Path, script: String, pass: &[i64]) -> Child {
    spawn_sh_with(dir, script, Fds { pass: pass.iter().map(|&fd| (fd, fd)).collect(), ctty: None })
}

/// [`spawn_sh`] with the descriptors `fds`.
pub(crate) fn spawn_sh_with(dir: &std::path::Path, script: String, fds: Fds) -> Child {
    let argv = vec!["/bin/sh".to_string(), "-c".to_string(), script];
    let plan = Plan {
        argv: argv.iter().map(Into::into).collect(),
        env: vec!["PATH=/bin:/usr/bin".into()],
        working_dir: "/".to_string(),
        fds,
        banner: String::new(),
        path_dirs: vec!["/bin".into()],
        names: Names::DEFAULT,
        limits: Vec::new(),
        no_new_privs: false,
        die_with_parent: false,
        confine: None,
        hostname: None,
        volumes: Vec::new(),
        userns_ids: None,
        userns_range: None,
        pid_namespace: false,
        proc: Default::default(),
        proc_required: false,
        tmpfs: Vec::new(),
        relay_title: None,
        read_only_root: false,
        qemu: None,
        pts: crate::PtsSource::New,
        umask: None,
        caps: None,
        net: crate::Net::Host,
        ipc: false,
        seccomp: None,
    };
    let maps = crate::userland::Maps::of_root(dir.to_str().unwrap());
    let root = RootDir::open(maps.rootfs()).unwrap();
    spawn_userland(
        &root,
        &plan,
        &maps,
        argv.into_iter().map(Into::into).collect(),
        "userland",
        None,
        &mut std::io::sink(),
    )
    .unwrap()
}

/// Each byte of the pipe `r` to its end.
pub(crate) fn read_to_end(r: i64) -> Vec<u8> {
    let mut got = Vec::new();
    let mut buf = [0u8; 64];
    while let Ok(n @ 1..) = sys::read(r, &mut buf) {
        got.extend_from_slice(&buf[..n as usize]);
    }
    got
}

/// A descriptor passed onto its own number reaches the payload, also when
/// it is close-on-exec: no `dup2` clears the flag for it.
#[test]
fn a_descriptor_passed_onto_its_own_number_reaches_the_payload() {
    pod_testkit::need_tool!("/bin/sh");
    let dir = std::env::temp_dir().join(format!("pod-enter-same-fd-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (r, w) = pipe_on_two_digits();
    let child = spawn_sh(&dir, format!("echo passed >/proc/self/fd/{w}"), &[w]);
    let _ = sys::close(w);
    let got = read_to_end(r);
    let _ = sys::close(r);
    assert_eq!(child.wait().unwrap(), 0);
    assert_eq!(got, b"passed\n", "the payload did not hold descriptor {w}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The child of an entry names the rung that it entered: the fallback to
/// chroot enters with the word of [`ENTERED_RUNG`], so a caller that
/// selected the namespace rung sees `Chroot` (PodUtils/podvm#569).
#[test]
fn the_child_names_the_rung_that_it_entered() {
    use pod_hostprobe::select::Rung;
    for r in [Rung::Namespace, Rung::Supervise, Rung::Chroot, Rung::Userland, Rung::Interpose, Rung::Unsupported] {
        assert_eq!(crate::rung_of(r.word()), Some(r), "{r:?}");
    }
    assert_eq!(crate::rung_of(ENTERED_RUNG.word()), Some(Rung::Chroot));
    assert_eq!(crate::rung_of("no-such-rung"), None);
    assert_eq!(Child::of(7).entered, None);
}

/// A plan of `/bin/true` with no environment, no limit and no namespace:
/// the base of the tests that change one field.
pub(crate) fn plain_plan() -> Plan {
    Plan {
        argv: vec!["/bin/true".into()],
        env: Vec::new(),
        working_dir: "/".to_string(),
        fds: Fds::default(),
        banner: String::new(),
        path_dirs: vec!["/bin".into()],
        names: Names::DEFAULT,
        limits: Vec::new(),
        no_new_privs: false,
        die_with_parent: false,
        confine: None,
        hostname: None,
        volumes: Vec::new(),
        userns_ids: None,
        userns_range: None,
        pid_namespace: false,
        proc: Default::default(),
        proc_required: false,
        tmpfs: Vec::new(),
        relay_title: None,
        read_only_root: false,
        qemu: None,
        pts: crate::PtsSource::New,
        umask: None,
        caps: None,
        net: crate::Net::Host,
        ipc: false,
        seccomp: None,
    }
}
