use std::os::fd::{AsRawFd, IntoRawFd};

use super::*;

#[test]
fn a_descriptor_goes_over_the_socket_pair() {
    let (a, b) = socketpair().unwrap();
    let (r, w) = std::io::pipe().unwrap();
    send_fd(a.as_raw_fd(), w.as_raw_fd()).unwrap();
    drop(w);
    let got = recv_fd(b.as_raw_fd()).unwrap();
    write_all_fd(got.as_raw_fd(), b"held").unwrap();
    drop(got);
    let mut buf = [0u8; 8];
    assert_eq!(read_exact_fd(r.as_raw_fd(), &mut buf).unwrap(), 4);
    assert_eq!(&buf[..4], b"held");
}

// A message with no descriptor, or with two, is refused: the receiver
// keeps no descriptor that it did not ask for.
#[test]
fn a_message_with_no_descriptor_or_with_two_is_refused() {
    let (a, b) = socketpair().unwrap();
    write_all_fd(a.as_raw_fd(), b"x").unwrap();
    assert!(recv_fd(b.as_raw_fd()).unwrap_err().text().contains("no descriptor"));
    let (_r, w) = std::io::pipe().unwrap();
    let fds = [w.as_raw_fd(), w.as_raw_fd()];
    let mut byte = [0u8; 1];
    let mut iov = libc::iovec { iov_base: byte.as_mut_ptr() as *mut _, iov_len: 1 };
    let mut control = [0u64; 8];
    // SAFETY: a zeroed msghdr; the buffers live for the call.
    let sent = unsafe {
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = control.as_mut_ptr() as *mut _;
        msg.msg_controllen = libc::CMSG_SPACE(8) as _;
        let hdr = libc::CMSG_FIRSTHDR(&msg);
        (*hdr).cmsg_level = libc::SOL_SOCKET;
        (*hdr).cmsg_type = libc::SCM_RIGHTS;
        (*hdr).cmsg_len = libc::CMSG_LEN(8) as _;
        std::ptr::copy_nonoverlapping(fds.as_ptr().cast::<u8>(), libc::CMSG_DATA(hdr), 8);
        libc::sendmsg(a.as_raw_fd(), &msg, 0)
    };
    assert_eq!(sent, 1);
    assert!(recv_fd(b.as_raw_fd()).unwrap_err().text().contains("2 descriptors"));
    // The peer closed: no descriptor.
    drop(a);
    assert!(recv_fd(b.into_raw_fd()).is_err());
}

#[test]
fn podnets_tun_is_the_default() {
    let tun = Tun::default();
    assert_eq!(tun.name, "eth0");
    assert_eq!(tun.netmask(), std::net::Ipv4Addr::new(255, 255, 255, 254));
    assert_eq!(Tun { prefix: 0, ..Tun::default() }.netmask(), std::net::Ipv4Addr::UNSPECIFIED);
    assert_eq!(Tun { prefix: 32, ..Tun::default() }.netmask(), std::net::Ipv4Addr::BROADCAST);
    let long = Tun { name: "a-name-longer-than-ifnamsiz".into(), ..Tun::default() };
    assert_eq!(create_tun(&long).unwrap_err().class, Class::Usage);
    let ifr = ifreq_for("lo");
    assert_eq!(ifr.ifr_name[0] as u8, b'l');
    assert_eq!(ifr.ifr_name[2], 0);
}

// The parent reads the wire from the descriptor: a socket is the packet
// socket of the veth wire; another file is the TUN.
#[test]
fn the_wire_of_a_socket_is_the_veth_pair() {
    let (a, _b) = socketpair().unwrap();
    assert_eq!(Wire::of(a.as_raw_fd()).unwrap(), Wire::Veth);
    let (r, _w) = std::io::pipe().unwrap();
    assert_eq!(Wire::of(r.as_raw_fd()).unwrap(), Wire::Tun);
    assert!(Wire::of(-1).is_err());
    assert!(Wire::Tun.checks_checksums() && !Wire::Veth.checks_checksums());
    assert_eq!((Wire::Tun.word(), Wire::Veth.word()), ("tun", "veth"));
    assert_eq!(Wire::Tun.read_buffer(1500), 1500);
    assert!(Wire::Veth.read_buffer(1500) >= 65536 + ETH_HEADER);
    assert_eq!(WireChoice::default(), WireChoice::Auto);
}

// With no TUN and no veth wire, the failure names both. The empty name
// fails each before a system call, so the test makes no interface also as
// root in the namespace of the host.
#[test]
fn a_wire_that_fails_twice_names_both_failures() {
    let bad = Tun { name: String::new(), ..Tun::default() };
    let e = open_wire(&bad, WireChoice::Auto).unwrap_err();
    assert_eq!(e.class, Class::Usage);
    let chain = e.chain();
    assert!(chain.contains("no TUN (the TUN name") && chain.contains("no veth wire: the program end name"), "{chain}");
    assert!(open_wire(&bad, WireChoice::Tun).unwrap_err().text().contains("TUN"));
    assert!(open_wire(&bad, WireChoice::Veth).unwrap_err().text().contains("program end"));
}

#[test]
fn the_handshake_maps_a_user_namespace() {
    let (child, parent) = socketpair().unwrap();
    // Not a user namespace: no maps, no answer.
    write_all_fd(child.as_raw_fd(), b"n").unwrap();
    assert!(!answer(parent.as_raw_fd(), 0, 0, 0).unwrap());
    drop(child);
    assert!(answer(parent.as_raw_fd(), 0, 0, 0).is_err(), "the child died");
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("pod-hold-maps-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn the_default_map_is_one_id_with_setgroups_denied() {
    let files = plan(&default_maps(1000, 100));
    assert_eq!(
        files,
        [("setgroups", b"deny".to_vec()), ("uid_map", b"1000 1000 1\n".to_vec()), ("gid_map", b"100 100 1\n".to_vec()),]
    );
}

#[test]
fn a_map_of_ranges_leaves_setgroups_allowed() {
    let maps = Maps::of_lines(b"0 0 1\n1 100000 65536\n".to_vec(), b"0 0 1\n1 200000 10\n".to_vec());
    let files = plan(&maps);
    assert_eq!(files.iter().map(|f| f.0).collect::<Vec<_>>(), ["uid_map", "gid_map"]);
    assert_eq!(files[0].1, b"0 0 1\n1 100000 65536\n");
    assert_eq!(files[1].1, b"0 0 1\n1 200000 10\n");
    let full = plan(&Maps::identity());
    assert_eq!(full[0].1, b"0 0 4294967295\n");
}

#[test]
fn the_direct_write_puts_each_file_in_order() {
    let dir = scratch("direct");
    for f in ["setgroups", "uid_map", "gid_map"] {
        std::fs::write(dir.join(f), "").unwrap();
    }
    write_in(&dir, &default_maps(7, 8)).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("setgroups")).unwrap(), "deny");
    assert_eq!(std::fs::read_to_string(dir.join("uid_map")).unwrap(), "7 7 1\n");
    write_in(&dir, &Maps::of_lines(b"0 0 2\n".to_vec(), b"0 0 3\n".to_vec())).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("setgroups")).unwrap(), "deny", "an allowed map writes no setgroups");
    assert_eq!(std::fs::read_to_string(dir.join("gid_map")).unwrap(), "0 0 3\n");
    let missing = write_in(&dir.join("absent"), &default_maps(1, 1)).unwrap_err();
    assert_eq!(missing.class, Class::NotFound);
}

#[test]
fn the_tools_of_a_map_write_it_with_the_pid_and_the_words_of_each_line() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("tools");
    let out = dir.join("out");
    let tool = |name: &str, code: i32| {
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\necho \"{name} $*\" >> {}\nexit {code}\n", out.display())).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    };
    let range = |start, count| pod_hostprobe::subid::Range { start, count };
    let maps = |code| {
        Maps::of_range(
            (1000, 1000),
            [range(100000, 65536), range(200000, 10)],
            [tool("uidtool", 0), tool("gidtool", code)],
        )
    };
    write_maps(4242, &maps(0)).unwrap();
    let text = std::fs::read_to_string(&out).unwrap();
    assert_eq!(text, "uidtool 4242 0 1000 1 1 100000 65536\ngidtool 4242 0 1000 1 1 200000 10\n");
    let refused = write_maps(1, &maps(1)).unwrap_err();
    assert_eq!(refused.class, Class::Permission);
}

#[test]
fn a_user_namespace_is_named_by_its_pid() {
    assert_eq!(userns_path(4242), "/proc/4242/ns/user");
    assert_ne!(UsernsRef::Fd(3), UsernsRef::Pid(3));
}

// A refused join leaves the namespaces of the caller as they are: each
// case fails at the open or at `setns`, before `unshare`.
#[test]
fn a_join_that_fails_names_the_call() {
    let bad_fd = enter_in(UsernsRef::Fd(-1)).unwrap_err();
    assert!(bad_fd.text().contains("setns(CLONE_NEWUSER) (EBADF)"), "{}", bad_fd.text());
    let (r, _w) = std::io::pipe().unwrap();
    let not_ns = enter_in(UsernsRef::Fd(r.as_raw_fd())).unwrap_err();
    assert!(not_ns.text().contains("setns(CLONE_NEWUSER)"), "{}", not_ns.text());
    let gone = enter_in(UsernsRef::Pid(u32::MAX)).unwrap_err();
    assert_eq!(gone.class, Class::NotFound);
    assert!(gone.text().contains("/proc/4294967295/ns/user"), "{}", gone.text());
}

// The own user namespace is not joined again.
#[test]
fn the_own_user_namespace_is_refused() {
    let own = std::fs::File::open("/proc/self/ns/user").unwrap();
    let e = enter_in(UsernsRef::Fd(own.as_raw_fd())).unwrap_err();
    assert!(e.text().contains("setns(CLONE_NEWUSER)"), "{}", e.text());
}

// A join that has no map step: the parent reads `n`, writes nothing and
// answers false.
#[test]
fn a_joined_namespace_has_no_map_step() {
    let (child, parent) = socketpair().unwrap();
    announce(child.as_raw_fd(), false).unwrap();
    let maps = Maps::of_lines(b"0 0 1\n".to_vec(), b"0 0 1\n".to_vec());
    assert!(!answer_with(parent.as_raw_fd(), 0, &maps).unwrap());
}

/// The words of the wire are the words of the row `netns wire`, and the
/// ioctl number is the one that the probe uses.
#[test]
fn the_wire_words_and_the_tun_ioctl_are_the_probes() {
    use pod_hostprobe::wire::Kind;
    assert_eq!(Wire::Tun.word(), Kind::Tun.word());
    assert_eq!(Wire::Veth.word(), Kind::Veth.word());
    assert_eq!(u64::from(crate::abi::TUNSETIFF), pod_hostprobe::wire::TUNSETIFF);
}
