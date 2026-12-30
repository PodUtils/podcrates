//! Run the warm path in a child. A seccomp filter lasts until the thread exits.

use std::process::Command;

use pod_hostprobe::sys;

const CHILD: &str = "POD_TESTKIT_COMPUTE_CHILD";
const PASSED: i32 = 42;

pub(super) fn check<F: FnOnce() -> bool>(prepare: impl FnOnce() -> F) {
    let thread = std::thread::current();
    let name = thread.name().expect("the name of the test");
    if std::env::var(CHILD).as_deref() != Ok(name) {
        let exe = std::env::current_exe().unwrap();
        let args = ["--exact", name, "--nocapture"];
        let status = crate::nobody::leg(Command::new(exe).args(args).env(CHILD, name), &args).unwrap();
        assert_eq!(status.code(), Some(PASSED), "the computation failed ({status})");
        return;
    }

    let compute = prepare();
    let passed = match filter() {
        Ok(()) => compute(),
        Err(e) => {
            // Some hosts refuse seccomp. Keep the switch gate on them.
            eprintln!("could not filter system calls ({}), counting voluntary switches", e.name());
            let (passed, switches) = super::count(compute);
            assert_eq!(switches, Some(0), "voluntary switches in the computation");
            passed
        }
    };
    // The harness needs calls outside the filter. Return the result directly.
    sys::exit_group(if passed { PASSED } else { 1 })
}

fn filter() -> Result<(), sys::Errno> {
    let mut code = vec![sys::bpf_stmt(sys::BPF_LD_W_ABS, sys::SECCOMP_DATA_NR)];
    // The allocator can ask for memory or give it back during a record.
    for call in [
        libc::SYS_brk,
        libc::SYS_munmap,
        libc::SYS_mremap,
        libc::SYS_madvise,
        #[cfg(not(any(target_arch = "x86", target_arch = "arm")))]
        libc::SYS_mmap,
        #[cfg(any(target_arch = "x86", target_arch = "arm"))]
        libc::SYS_mmap2,
        libc::SYS_exit_group,
    ] {
        code.push(sys::bpf_jump(sys::BPF_JEQ_K, call as u32, 0, 1));
        code.push(sys::bpf_stmt(sys::BPF_RET_K, sys::SECCOMP_RET_ALLOW));
    }
    code.push(sys::bpf_stmt(sys::BPF_RET_K, libc::SECCOMP_RET_TRAP));
    sys::set_no_new_privs()?;
    sys::seccomp_set_filter(&code, 0)?;
    Ok(())
}
