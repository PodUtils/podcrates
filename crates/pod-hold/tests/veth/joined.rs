//! The net namespace inside a user namespace that the caller owns
//! (T-3459): a holder task makes the user namespace and waits; the test
//! writes its maps (a range map as root, else the map of one id); a child
//! joins the namespace with `wire_in`, makes only the net namespace and the
//! veth wire, and the flow of `veth_wire_carries_a_tcp_flow` passes over it.

use std::os::fd::AsRawFd;

use pod_hold::netns::{self, Maps, Tun, UsernsRef, Wire, WireChoice};

use super::{NO_NAMESPACE, NO_VETH, VETH_FAILED, after_wire, check_range_map, host_refuses, run, wait};

/// The child: join, make the wire, check the map, run the flow.
pub fn joined_child(sock: std::os::fd::RawFd, ranged: bool, pid: u32, tun: &Tun) -> i32 {
    match netns::wire_in(sock, UsernsRef::Pid(pid), tun, WireChoice::Veth) {
        Ok((Wire::Veth, _)) => {}
        Ok((wire, _)) => {
            eprintln!("joined: the wire is {}", wire.word());
            return VETH_FAILED;
        }
        Err(e) => {
            eprintln!("joined: {}", e.chain());
            return if host_refuses(&e) { NO_VETH } else { VETH_FAILED };
        }
    }
    if ranged && let Err(code) = check_range_map() {
        return code;
    }
    // The user namespace is the holder's, not the one of the parent.
    let own = std::fs::read_link("/proc/self/ns/user").ok();
    let held = std::fs::read_link(format!("/proc/{pid}/ns/user")).ok();
    if own.is_none() || own != held {
        return NO_NAMESPACE;
    }
    after_wire(sock, tun)
}

pub fn a_joined_namespace_carries_a_flow() {
    const NAME: &str = "a_joined_namespace_carries_a_flow";
    // SAFETY: getuid, getgid and geteuid do not fail.
    let (uid, gid, root) = unsafe { (libc::getuid(), libc::getgid(), libc::geteuid() == 0) };
    let maps = if root {
        let line = b"0 0 1\n1 1 1000\n".to_vec();
        Maps::of_lines(line.clone(), line)
    } else {
        netns::default_maps(uid, gid)
    };
    let (parent, holder_end) = netns::socketpair().expect("a pair");
    // SAFETY: this process has one thread here; the holder exits with _exit.
    let holder = unsafe { libc::fork() };
    assert!(holder >= 0, "fork");
    if holder == 0 {
        drop(parent);
        let code = match pod_hostprobe::sys::unshare(pod_hostprobe::sys::CLONE_NEWUSER) {
            Ok(_) if netns::announce(holder_end.as_raw_fd(), true).is_ok() => {
                // The parent closes its end when the test is over.
                let mut byte = [0u8; 1];
                let _ = netns::read_exact_fd(holder_end.as_raw_fd(), &mut byte);
                0
            }
            _ => NO_NAMESPACE,
        };
        // SAFETY: the end of the holder.
        unsafe { libc::_exit(code) };
    }
    drop(holder_end);
    match netns::answer_with(parent.as_raw_fd(), holder as u32, &maps) {
        Ok(true) => run(NAME, None, Some((holder as u32, root))),
        Ok(false) => panic!("{NAME}: the holder made no user namespace"),
        Err(e) => {
            let code = wait(holder);
            println!("SKIP: {NAME}: the host refuses a user namespace (holder exit {code}): {}", e.chain());
            return;
        }
    }
    drop(parent);
    assert_eq!(wait(holder), 0, "the exit of the holder");
}
