use super::*;

#[test]
fn the_word_of_each_kind() {
    assert_eq!((Kind::Tun.word(), Kind::Veth.word()), ("tun", "veth"));
}

#[test]
fn tunsetiff_is_the_write_of_an_int() {
    // On x86_64, arm and the others of the generic encoding.
    #[cfg(target_arch = "x86_64")]
    assert_eq!(TUNSETIFF, 0x4004_54ca);
    assert_eq!(TUNSETIFF & 0xffff, 0x54ca);
}

#[test]
fn the_newlink_request_has_its_length_first() {
    let msg = newlink_request("a0", "b0", 1500);
    assert_eq!(u32::from_ne_bytes(msg[0..4].try_into().unwrap()) as usize, msg.len());
    assert_eq!(msg.len() % 4, 0);
}

#[test]
fn an_acknowledgement_gives_its_code() {
    let mut ack = vec![0u8; 20];
    ack[4..6].copy_from_slice(&2u16.to_ne_bytes());
    ack[16..20].copy_from_slice(&(-1i32).to_ne_bytes());
    assert_eq!(netlink_error(&ack), Some(-1));
    assert_eq!(netlink_error(&ack[..19]), None);
}

#[test]
fn the_loopback_of_a_new_network_namespace_comes_up() {
    // A child: the new namespace must not reach the test process.
    // SAFETY: the child only issues system calls and exits.
    match unsafe { sys::clone_fork(sys::SIGCHLD) } {
        Ok(0) => {
            if sys::unshare(sys::CLONE_NEWUSER | sys::CLONE_NEWNET).is_err() {
                sys::exit_group(3);
            }
            let up = loopback_up();
            let mut ifr = [0u8; IFREQ];
            ifr[..2].copy_from_slice(b"lo");
            let sock = sys::socket(sys::AF_INET, sys::SOCK_DGRAM | sys::SOCK_CLOEXEC, 0).unwrap_or(-1);
            let read = sys::ioctl(sock, SIOCGIFFLAGS, &mut ifr);
            let flags = u16::from_ne_bytes([ifr[IFR_FLAGS], ifr[IFR_FLAGS + 1]]);
            // `IFF_LOOPBACK` (0x8) stays, and `IFF_UP` comes.
            let ok = up.is_ok() && read.is_ok() && flags & 0x9 == 0x9;
            sys::exit_group(if ok { 0 } else { 1 })
        }
        Ok(pid) => {
            let mut st = 0i32;
            let _ = sys::wait4(pid, &mut st);
            let code = (st >> 8) & 0xff;
            if code == 3 {
                println!("not seen here: no user and network namespaces");
                return;
            }
            assert_eq!(code, 0, "lo did not come up with its flags kept");
        }
        Err(e) => panic!("clone: {e:?}"),
    }
}
