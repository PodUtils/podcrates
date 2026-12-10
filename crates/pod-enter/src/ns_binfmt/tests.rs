use pod_hostprobe::sys::{self, CBuf};

use super::*;
use crate::binfmt::arch::ARCHES;
use crate::entry::NsMount;
use crate::{Fds, Names};

fn plan(qemu: Option<Qemu>) -> Plan {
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
        qemu,
        pts: crate::PtsSource::New,
        umask: None,
        caps: None,
        net: crate::Net::Host,
        ipc: false,
        seccomp: None,
    }
}

fn foreign() -> Arch {
    *ARCHES.iter().rev().find(|a| !a.selects(&SELF_HEADER)).expect("a foreign row")
}

fn native() -> Arch {
    *ARCHES.iter().find(|a| a.selects(&SELF_HEADER)).expect("the row of this process")
}

fn qemu(arch: Arch, path: &str) -> Option<Qemu> {
    Some(Qemu { arch, interpreter: path.into() })
}

/// An existing file of each host.
fn a_file() -> String {
    std::env::current_exe().unwrap().to_str().unwrap().to_string()
}

fn refusal(p: &Plan) -> String {
    prepare(p, "/").expect_err("refused").to_string()
}

/// A plan with no qemu registers nothing; a foreign row with a file
/// registers as `PRODUCT-qemu-NAME`.
#[test]
fn the_registration_takes_the_product_and_the_qemu_name() {
    assert!(prepare(&plan(None), "/").unwrap().is_none());
    let row = foreign();
    let p = prepare(&plan(qemu(row, &a_file())), "/").unwrap().expect("a registration");
    assert_eq!(p.name(), format!("{}-qemu-{}", Names::DEFAULT.product, row.qemu));
    assert!(p.line().ends_with(b":POF\n") || p.line().ends_with(b":POF"), "{:?}", String::from_utf8_lossy(p.line()));
}

/// The architecture of this process, a relative path, a missing file and
/// a directory are refused before the fork, by name.
#[test]
fn a_qemu_that_cannot_serve_is_refused_before_the_fork() {
    let e = refusal(&plan(qemu(native(), &a_file())));
    assert!(e.contains("the architecture of this process"), "{e}");
    let e = refusal(&plan(qemu(foreign(), "qemu-static")));
    assert!(e.contains("is not an absolute path"), "{e}");
    let e = refusal(&plan(qemu(foreign(), "/nonexistent/qemu-static")));
    assert!(e.contains("the interpreter /nonexistent/qemu-static:"), "{e}");
    let e = refusal(&plan(qemu(foreign(), "/")));
    assert!(e.contains("is not a regular file"), "{e}");
}

/// The chroot rung and the entry with no chroot refuse a qemu; a join and
/// the rung's own namespace take it.
#[test]
fn an_entry_with_no_user_namespace_refuses_a_qemu() {
    let with = plan(qemu(foreign(), &a_file()));
    assert!(refuse_without_namespace(&plan(None), None, "the chroot rung").is_ok());
    let e = refuse_without_namespace(&with, None, "the chroot rung").unwrap_err().to_string();
    assert!(e.contains("needs the namespace rung; the chroot rung has no user namespace"), "{e}");
    let e = refuse_fallback(&with, "the namespace rung refused").unwrap_err().to_string();
    assert!(e.contains("needs the namespace rung, and the namespace rung refused"), "{e}");
    assert!(refuse_fallback(&plan(None), "x").is_ok());
}

/// A refused registration stops the payload with the words of its step,
/// and is not a setup step of the rung: no fallback to chroot.
#[test]
fn a_refused_registration_names_its_step() {
    assert!(crate::entry::ns_setup_step(NS_BINFMT_STEP).is_none());
    let p = prepare(&plan(qemu(foreign(), &a_file())), "/").unwrap();
    let mount = NsMount {
        user: None,
        ranged: false,
        tmp_target: CBuf::new("/tmp").unwrap(),
        optional: Vec::new(),
        overlay: None,
        devices: None,
        caller_userns: false,
        binfmt: p,
        pts: crate::PtsSource::New,
        pid: false,
        bind_only: false,
        proc_required: false,
    };
    let own = Some(NsEntry::Own(&mount));
    let e = failure(own, NS_BINFMT_STEP, sys::EPERM, 0).expect("a refusal").to_string();
    assert!(e.contains("mount -t binfmt_misc") && e.contains("the payload did not run"), "{e}");
    let e = failure(own, NS_BINFMT_STEP, sys::Errno(0), 4).expect("a refusal").to_string();
    assert!(e.contains("is not enabled with the flag F"), "{e}");
    assert!(failure(own, NS_BINFMT_STEP - 1, sys::EPERM, 0).is_none());
    // The read back names the registration file.
    let e = failure(own, NS_BINFMT_STEP, sys::ENOENT, 3).expect("a refusal").to_string();
    assert!(e.contains("after the registration: ENOENT"), "{e}");
    // The mount of the instance in the tree, and a tree with no proc.
    let e = failure(own, NS_BINFMT_STEP, sys::ENOENT, HOLD).expect("a refusal").to_string();
    assert!(e.contains("holds the registration after the pivot: ENOENT"), "{e}");
    let e = failure(own, NS_BINFMT_STEP, sys::Errno(0), NO_PROC).expect("a refusal").to_string();
    assert!(e.contains("/proc of the tree is not a proc"), "{e}");
}
