use super::*;

#[test]
fn sockmark_refuses_a_bad_mark_or_device_and_keeps_none() {
    // (a device name, the kind of its refusal)
    let bad: &[(&str, io::ErrorKind)] = &[
        ("", io::ErrorKind::InvalidInput),
        ("a-name-of-16-byt", io::ErrorKind::InvalidInput),
        ("eth 0", io::ErrorKind::InvalidInput),
        ("a/b", io::ErrorKind::InvalidInput),
        ("a\0b", io::ErrorKind::InvalidInput),
    ];
    for (name, kind) in bad {
        assert_eq!(set_device(name).unwrap_err().kind(), *kind, "{name:?}");
    }
    assert_eq!(set(0).unwrap_err().kind(), io::ErrorKind::InvalidInput);
    // A refusal stores nothing: this process has no carrier mark.
    assert_eq!(mark(), None);
    assert_eq!(device(), None);
}

/// The env variable of the run in a namespace.
#[cfg(all(target_os = "linux", feature = "async"))]
const INNER: &str = "POD_CORE_SOCKMARK_INNER";

#[cfg(all(target_os = "linux", feature = "async"))]
fn read_opt(fd: i32, opt: i32) -> Vec<u8> {
    let mut buf = [0u8; 32];
    let mut len = buf.len() as libc::socklen_t;
    // SAFETY: getsockopt into a buffer that lives for the call.
    let rc = unsafe { libc::getsockopt(fd, libc::SOL_SOCKET, opt, buf.as_mut_ptr().cast(), &mut len) };
    assert_eq!(rc, 0, "getsockopt {opt}: {}", io::Error::last_os_error());
    buf[..len as usize].to_vec()
}

/// In a user and network namespace (CAP_NET_ADMIN there): the process mark
/// and device reach a TCP dial and the UDP socket of the system.
#[cfg(all(target_os = "linux", feature = "async"))]
fn in_namespace() {
    use std::os::fd::AsRawFd;
    // `lo` is the only device of a new namespace; bring it up.
    let up = std::process::Command::new("ip").args(["link", "set", "lo", "up"]).status();
    assert!(up.is_ok_and(|s| s.success()), "ip link set lo up");
    set(7).unwrap();
    set_device("lo").unwrap();
    set_device("lo").unwrap(); // the same device again is no error
    assert_eq!(set_device("eth0").unwrap_err().kind(), io::ErrorKind::AlreadyExists);
    assert_eq!((mark(), device().as_deref()), (Some(7), Some("lo")));
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let stream = tcp_connect(listener.local_addr().unwrap()).await.unwrap();
        let fd = stream.as_raw_fd();
        assert_eq!(read_opt(fd, libc::SO_MARK), 7u32.to_ne_bytes(), "the TCP dial has the mark");
        let dev = read_opt(fd, libc::SO_BINDTODEVICE);
        assert_eq!(dev.split(|&b| b == 0).next().unwrap(), b"lo", "the TCP dial has the device");
        let udp = crate::datagrams::SystemDatagrams::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
        assert_eq!(
            read_opt(udp.socket().as_raw_fd(), libc::SO_MARK),
            7u32.to_ne_bytes(),
            "the UDP socket has the mark"
        );
    });
}

/// The run in `unshare -rn`; a host that refuses the namespace skips it.
#[cfg(all(target_os = "linux", feature = "async"))]
#[test]
fn sockmark_reaches_the_dial_and_the_datagrams_in_a_namespace() {
    if std::env::var_os(INNER).is_some() {
        in_namespace();
        return;
    }
    let me = std::env::current_exe().unwrap();
    let run = std::process::Command::new("unshare")
        .arg("-rn")
        .arg(&me)
        .args(["--exact", "sockmark::tests::sockmark_reaches_the_dial_and_the_datagrams_in_a_namespace"])
        .args(["--nocapture", "--test-threads=1"])
        .env(INNER, "1")
        .output();
    let out = match run {
        Ok(out) => out,
        Err(e) => {
            eprintln!("skip: no unshare program ({e})");
            return;
        }
    };
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    if !out.status.success() && text.lines().any(|l| l.starts_with("unshare")) {
        eprintln!("skip: the host refuses a user and network namespace: {text}");
        return;
    }
    assert!(out.status.success(), "{text}");
    assert!(text.contains("1 passed"), "the inner test ran: {text}");
}
