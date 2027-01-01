use pod_core::held_stdin::{Capability, HeldStdin, Settings};
use std::io::{self, Write};
use std::process::Command;

fn deny_tee(action: u32) {
    let rule = |code: u32, jf, k| libc::sock_filter { code: code as u16, jt: 0, jf, k };
    let mut rules = [
        rule(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, 0, 0),
        rule(libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K, 1, libc::SYS_tee as u32),
        rule(libc::BPF_RET | libc::BPF_K, 0, action),
        rule(libc::BPF_RET | libc::BPF_K, 0, libc::SECCOMP_RET_ALLOW),
    ];
    let program = libc::sock_fprog { len: rules.len() as u16, filter: rules.as_mut_ptr() };
    assert_eq!(unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) }, 0);
    assert_eq!(unsafe { libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &raw const program) }, 0);
}

pub(super) fn child(mode: &str) -> bool {
    if mode == "closed" {
        assert_eq!(unsafe { libc::close(0) }, 0);
        assert!(HeldStdin::open(Settings::default()).is_err());
    } else if matches!(mode, "no-tee" | "kill-tee") {
        let strict = mode == "kill-tee";
        deny_tee(if strict { libc::SECCOMP_RET_KILL_PROCESS } else { libc::SECCOMP_RET_ERRNO | libc::EPERM as u32 });
        let mut held =
            HeldStdin::open(if strict { Settings { limit: 0, ..Settings::default() } } else { Settings::default() })
                .unwrap();
        assert_eq!(held.capability(), Capability::WaitForYes);
        held.said_no().unwrap();
        assert!(!held.movement().taken);
    } else {
        return false;
    }
    true
}

pub(super) fn check() {
    for mode in ["closed", "no-tee", "kill-tee"] {
        let (reader, mut writer) = io::pipe().unwrap();
        writer.write_all(b"unread").unwrap();
        drop(writer);
        let status = Command::new(std::env::current_exe().unwrap())
            .arg(mode)
            .stdin(reader.try_clone().unwrap())
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(io::read_to_string(reader).unwrap(), "unread");
    }
}
