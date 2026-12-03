//! The hostile hosts of the labs of `pod-lab`, on one thread of a test.

/// Refuse the system call `nr` with `EACCES` on this thread, as the labs
/// `listen-denied` (`listen`) and `bind-denied` (`bind`) do. A seccomp
/// filter with no `TSYNC` restricts this thread and its children alone.
/// False when the host refuses the filter.
pub fn refuse_on_this_thread(nr: libc::c_long) -> bool {
    #[cfg(target_arch = "x86_64")]
    const ARCH: u32 = 0xC000_003E;
    #[cfg(target_arch = "aarch64")]
    const ARCH: u32 = 0xC000_00B7;
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        let _ = nr;
        return false;
    }
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    {
        const LD_ABS: u16 = 0x20; // BPF_LD | BPF_W | BPF_ABS
        const JEQ: u16 = 0x15; // BPF_JMP | BPF_JEQ | BPF_K
        const RET: u16 = 0x06; // BPF_RET | BPF_K
        const ERRNO: u32 = 0x0005_0000;
        const ALLOW: u32 = 0x7FFF_0000;
        let op = |code: u16, jt: u8, jf: u8, k: u32| libc::sock_filter { code, jt, jf, k };
        // The arch at offset 4 of `struct seccomp_data`, the number at 0. A
        // jump counts from the next instruction.
        let program = [
            op(LD_ABS, 0, 0, 4),
            op(JEQ, 0, 3, ARCH),
            op(LD_ABS, 0, 0, 0),
            op(JEQ, 0, 1, nr as u32),
            op(RET, 0, 0, ERRNO | libc::EACCES as u32),
            op(RET, 0, 0, ALLOW),
        ];
        let prog = libc::sock_fprog { len: program.len() as u16, filter: program.as_ptr() as *mut _ };
        // SAFETY: prctl of this thread; the program lives for the call.
        unsafe {
            libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0
                && libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &raw const prog) == 0
        }
    }
}
