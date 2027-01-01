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
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    if mode == "closed" {
        assert_eq!(unsafe { libc::close(0) }, 0);
        assert!(runtime.block_on(HeldStdin::run(Settings::default(), async |_| Ok(()))).is_err());
    } else if matches!(mode, "no-tee" | "kill-tee") {
        let strict = mode == "kill-tee";
        deny_tee(if strict { libc::SECCOMP_RET_KILL_PROCESS } else { libc::SECCOMP_RET_ERRNO | libc::EPERM as u32 });
        let settings = if strict { Settings { limit: 0, ..Settings::default() } } else { Settings::default() };
        let result = runtime.block_on(HeldStdin::run(settings, async |held| {
            assert_eq!(held.capability(), Capability::WaitForYes);
            Ok(())
        }));
        assert_eq!(result, Err(pod_core::Class::Protocol));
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

pub(super) fn eof_child(mode: &str, size: usize) -> i32 {
    use tokio::io::AsyncReadExt;
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let result = rt.block_on(HeldStdin::run(Settings { limit: size + 1, ..Settings::default() }, async |held| {
        let mut early = Vec::new();
        held.read_to_end(&mut early).await.unwrap();
        assert_eq!(early.len(), size);
        io::stdout().write_all(&early).unwrap();
        held.wrote(size);
        if mode == "eof-yes" {
            held.said_yes().unwrap();
        }
        Ok(())
    }));
    result.map_or_else(|e| i32::from(e.exit_code()), |()| 0)
}

pub(super) fn eof_processes() {
    use std::io::Read;
    use std::os::fd::AsRawFd;
    for (mode, size) in [
        ("eof-yes", 0),
        ("eof-yes", 1),
        ("eof-yes", 4095),
        ("eof-yes", 4096),
        ("eof-yes", 65536),
        ("eof-yes", 1048576),
        ("forgot", 0),
        ("forgot", 4096),
    ] {
        let (mut reader, mut writer) = io::pipe().unwrap();
        if unsafe { libc::fcntl(reader.as_raw_fd(), libc::F_SETPIPE_SZ, size.max(4096)) } < size {
            assert_eq!(io::Error::last_os_error().kind(), io::ErrorKind::PermissionDenied);
            eprintln!("cannot enlarge the pipe for {size} bytes");
            continue;
        }
        let bytes: Vec<_> = (0..=250u8).cycle().take(size as usize).collect();
        writer.write_all(&bytes).unwrap();
        drop(writer);
        let out = Command::new(std::env::current_exe().unwrap())
            .args([mode, &size.to_string()])
            .stdin(reader.try_clone().unwrap())
            .output()
            .unwrap();
        assert_eq!(out.stdout, bytes);
        let mut left = Vec::new();
        reader.read_to_end(&mut left).unwrap();
        if mode == "eof-yes" {
            assert!(out.status.success());
            assert!(left.is_empty());
        } else {
            assert_eq!(out.status.code(), Some(if size == 0 { 76 } else { 74 }));
            assert_eq!(left, bytes);
        }
    }
}
