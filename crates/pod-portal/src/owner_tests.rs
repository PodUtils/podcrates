//! The owner check over a planted `/proc`, one case for each code, and over
//! the `/proc` of this host with this process as the owner.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use super::linux::{Memory, check_at};
use super::*;
use crate::listeners::Order;

const PID: u32 = 4242;
const HEAD: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";
const V4_ANY: &str = "00000000:0000";
const V6_ANY: &str = "00000000000000000000000000000000:0000";

/// A `/proc` in a directory of its own, removed at the end.
struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// An address word as the kernel of this CPU prints it.
fn word(octets: [u8; 4]) -> String {
    format!("{:08X}", u32::from_ne_bytes(octets))
}

/// One line of a table: a listener, or a connection with `st` 01.
fn row(local: &str, any: &str, state: &str, inode: u64) -> String {
    format!("   0: {local} {any} {state} 00000000:00000000 00:00000000 00000000  1000        0 {inode} 1 0 100 0\n")
}

/// The process `PID` with the start 777, the descriptors `held` and the
/// two tables.
fn root(held: &[u64], v4: &str, v6: &str) -> Root {
    let dir = pod_core::files::new_temp_dir(&std::env::temp_dir(), "pod-portal-owner").unwrap();
    let root = Root(dir);
    let process = root.0.join(format!("proc/{PID}"));
    fs::create_dir_all(process.join("fd")).unwrap();
    fs::create_dir_all(root.0.join("proc/net")).unwrap();
    // Fields 3 to 24: the state, 18 numbers, the start and two more.
    let between = vec!["0"; 18].join(" ");
    fs::write(process.join("stat"), format!("{PID} (a (b) c) S {between} 777 0 0\n")).unwrap();
    std::os::unix::fs::symlink("/dev/null", process.join("fd/0")).unwrap();
    for (n, inode) in held.iter().enumerate() {
        std::os::unix::fs::symlink(format!("socket:[{inode}]"), process.join(format!("fd/{}", n + 3))).unwrap();
    }
    fs::write(root.0.join("proc/net/tcp"), format!("{HEAD}{v4}")).unwrap();
    fs::write(root.0.join("proc/net/tcp6"), format!("{HEAD}{v6}")).unwrap();
    root
}

fn owner() -> Owner {
    Owner { port: 2022, by: By::Process { pid: PID, start: "777".into() }, proof: Proof::default() }
}

fn loopback(inode: u64) -> String {
    row(&format!("{}:07E6", word([127, 0, 0, 1])), V4_ANY, "0A", inode)
}

fn check(root: &Root) -> Result<String, Code> {
    let whole = check_at(&root.0, &owner(), Order::Any, &Memory::default()).map(|(at, _)| at.to_string());
    let early = check_at(&root.0, &owner(), Order::ListenersFirst, &Memory::default()).map(|(at, _)| at.to_string());
    assert_eq!(whole, early, "a table with its listeners first gives one answer");
    whole
}

#[test]
fn a_listener_of_the_process_on_the_loopback_passes() {
    assert_eq!(check(&root(&[9, 11], &loopback(11), "")), Ok("127.0.0.1:2022".into()));
    let v6 = format!("{}{}{}{}:07E6", word([0; 4]), word([0; 4]), word([0; 4]), word([0, 0, 0, 1]));
    assert_eq!(check(&root(&[11], "", &row(&v6, V6_ANY, "0A", 11))), Ok("[::1]:2022".into()));
    let mapped = format!("{}{}{}{}:07E6", word([0; 4]), word([0; 4]), word([0, 0, 255, 255]), word([127, 0, 0, 1]));
    assert_eq!(check(&root(&[11], "", &row(&mapped, V6_ANY, "0A", 11))), Ok("127.0.0.1:2022".into()));
}

#[test]
fn a_host_with_no_ipv6_has_one_table() {
    let root = root(&[11], &loopback(11), "");
    fs::remove_file(root.0.join("proc/net/tcp6")).unwrap();
    assert_eq!(check(&root), Ok("127.0.0.1:2022".into()));
    fs::remove_file(root.0.join("proc/net/tcp")).unwrap();
    assert_eq!(check(&root), Err(Code::OwnerUnreadable), "no table at all");
}

/// A connection on the port and a listener of another port are no listener
/// of the target.
#[test]
fn a_port_with_no_listener_is_told() {
    let connection = row(&format!("{}:07E6", word([127, 0, 0, 1])), V4_ANY, "01", 11);
    let other = row(&format!("{}:0016", word([127, 0, 0, 1])), V4_ANY, "0A", 11);
    assert_eq!(check(&root(&[11], &format!("{other}{connection}"), "")), Err(Code::NoListener));
}

/// One socket of another process on the port is enough, also beside one of
/// the process.
#[test]
fn a_listener_of_another_process_is_foreign() {
    assert_eq!(check(&root(&[9], &loopback(11), "")), Err(Code::ForeignListener));
    let both = format!("{}{}", loopback(9), row(&format!("{}:07E6", word([127, 0, 0, 2])), V4_ANY, "0A", 11));
    assert_eq!(check(&root(&[9], &both, "")), Err(Code::ForeignListener));
}

/// More than 8 MiB of sockets in TIME_WAIT: the check still has its answer,
/// with each order.
#[test]
fn a_host_with_many_sockets_has_its_answer() {
    let waits = row(&format!("{}:07E6", word([127, 0, 0, 1])), V4_ANY, "06", 0);
    let many = waits.repeat((9 << 20) / waits.len());
    assert_eq!(check(&root(&[11], &format!("{}{many}", loopback(11)), "")), Ok("127.0.0.1:2022".into()));
    assert_eq!(check(&root(&[9], &format!("{}{many}", loopback(11)), "")), Err(Code::ForeignListener));
}

/// What is remembered of IPv6 is a second listener alone. Each fact of IPv4 is
/// read for each check, and no refusal comes from the memory.
#[test]
fn the_memory_of_ipv6_refuses_nothing_and_hides_no_ipv4_listener() {
    let (memory, at) = (Memory::default(), Ok("127.0.0.1:2022".to_string()));
    let v6 = |inode| {
        let addr = format!("{}{}{}{}:07E6", word([0; 4]), word([0; 4]), word([0; 4]), word([0, 0, 0, 1]));
        format!("{HEAD}{}", row(&addr, V6_ANY, "0A", inode))
    };
    let root = root(&[11, 12], &loopback(11), "");
    let (tcp, tcp6) = (root.0.join("proc/net/tcp"), root.0.join("proc/net/tcp6"));
    let check = || check_at(&root.0, &owner(), Order::ListenersFirst, &memory).map(|(at, _)| at.to_string());
    fs::write(&tcp6, v6(12)).unwrap();
    assert_eq!(check(), at);
    // The process closed its second listener: the memory names an inode that
    // nobody holds, and the tables decide.
    fs::remove_file(root.0.join(format!("proc/{PID}/fd/4"))).unwrap();
    fs::write(&tcp6, HEAD).unwrap();
    assert_eq!(check(), at);
    // Seen some seconds late, as no connection to 127.0.0.1 goes there.
    fs::write(&tcp6, v6(99)).unwrap();
    assert_eq!(check(), at);
    assert!(memory.six.forget(2022));
    assert_eq!(check(), Err(Code::ForeignListener));
    fs::write(&tcp6, HEAD).unwrap();
    assert_eq!(check(), at);
    // The listener of IPv4 is another one, or none: at once.
    fs::write(&tcp, format!("{HEAD}{}", loopback(99))).unwrap();
    assert_eq!(check(), Err(Code::ForeignListener));
    fs::write(&tcp, format!("{HEAD}{}", loopback(11))).unwrap();
    assert_eq!(check(), at);
    fs::write(&tcp, HEAD).unwrap();
    assert_eq!(check(), Err(Code::NoListener));
    // With no listener of IPv4, the target is one of IPv6: no memory of it.
    fs::write(&tcp6, v6(11)).unwrap();
    assert_eq!(check(), Ok("[::1]:2022".into()));
    fs::write(&tcp6, v6(99)).unwrap();
    assert_eq!(check(), Err(Code::ForeignListener));
}

/// The kernel gives a connection to 127.0.0.1 to the listener there, and never
/// to one of IPv6 on the same port, with each option that lets both listen.
#[test]
fn no_listener_of_ipv6_gets_a_connection_to_an_ipv4_one() {
    use socket2::{Domain, Socket, Type};
    pod_testkit::need_loopback!();
    let listens = |domain, at: std::net::SocketAddr, only: Option<bool>, reuse: bool| -> std::io::Result<TcpListener> {
        let socket = Socket::new(domain, Type::STREAM, None)?;
        only.map_or(Ok(()), |only| socket.set_only_v6(only))?;
        socket.set_reuse_address(true)?;
        socket.set_reuse_port(reuse)?;
        socket.bind(&at.into())?;
        socket.listen(64)?;
        Ok(socket.into())
    };
    let mut beside = 0;
    for reuse in [false, true] {
        let target = listens(Domain::IPV4, "127.0.0.1:0".parse().unwrap(), None, reuse).unwrap();
        let at = target.local_addr().unwrap();
        for (addr, only) in [("::1", true), ("::", true), ("::", false), ("::ffff:127.0.0.1", false)] {
            let addr = std::net::SocketAddr::new(addr.parse().unwrap(), at.port());
            // Not beside the IPv4 one, or a host with no IPv6.
            let Ok(other) = listens(Domain::IPV6, addr, Some(only), reuse) else { continue };
            beside += 1;
            other.set_nonblocking(true).unwrap();
            for _ in 0..20 {
                let _client = std::net::TcpStream::connect(at).unwrap();
                target.accept().unwrap();
                assert!(other.accept().is_err(), "{addr} (only v6: {only}, SO_REUSEPORT: {reuse}) got it");
            }
        }
    }
    if beside == 0 {
        pod_testkit::host::skip_line("this host has no IPv6");
    }
}

/// Where the kernel does not list the listeners first, one of another process
/// after a connection is found. A line that does not parse gives no answer.
#[test]
fn a_foreign_listener_behind_a_connection_is_found() {
    let waits = row(&format!("{}:0050", word([127, 0, 0, 1])), V4_ANY, "06", 0);
    let behind = root(&[9], &format!("{}{waits}{}", loopback(9), loopback(11)), "");
    assert_eq!(check_at(&behind.0, &owner(), Order::Any, &Memory::default()), Err(Code::ForeignListener));
    let cut = root(&[11], &format!("{}   1: 0100", loopback(11)), "");
    assert_eq!(check(&cut), Err(Code::OwnerUnreadable));
}

#[test]
fn a_listener_on_each_address_is_beyond_the_loopback() {
    let any = row(&format!("{}:07E6", word([0; 4])), V4_ANY, "0A", 11);
    assert_eq!(check(&root(&[11], &any, "")), Err(Code::BeyondLoopback));
    let any = row(&V6_ANY.replace(":0000", ":07E6"), V6_ANY, "0A", 12);
    assert_eq!(check(&root(&[11, 12], &loopback(11), &any)), Err(Code::BeyondLoopback));
}

#[test]
fn a_process_that_started_again_or_ended_is_told() {
    let root = root(&[11], &loopback(11), "");
    let stat = root.0.join(format!("proc/{PID}/stat"));
    let text = fs::read_to_string(&stat).unwrap();
    fs::write(&stat, text.replace(" 777 ", " 778 ")).unwrap();
    assert_eq!(check(&root), Err(Code::OwnerChanged), "another start");
    fs::write(&stat, text.replace(") S ", ") Z ")).unwrap();
    assert_eq!(check(&root), Err(Code::OwnerChanged), "a process that nobody reaped");
    fs::write(&stat, "4242").unwrap();
    assert_eq!(check(&root), Err(Code::OwnerChanged), "no fields");
    fs::remove_file(&stat).unwrap();
    assert_eq!(check(&root), Err(Code::OwnerChanged), "no process");
}

/// A directory of descriptors that this user cannot read: its own code, not
/// a foreign listener. Root reads each directory.
#[test]
fn descriptors_that_cannot_be_read_have_their_own_code() {
    use std::os::unix::fs::PermissionsExt as _;
    if pod_core::files::euid() == 0 {
        pod_testkit::host::skip_line("root reads a directory of mode 0000");
        return;
    }
    let root = root(&[11], &loopback(11), "");
    let fd = root.0.join(format!("proc/{PID}/fd"));
    fs::set_permissions(&fd, fs::Permissions::from_mode(0o000)).unwrap();
    let told = check(&root);
    fs::set_permissions(&fd, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(told, Err(Code::OwnerUnreadable));
}

#[test]
fn an_owner_file_that_is_not_valid_is_told() {
    assert_eq!(Owner::parse(br#"{"port":2022,"pid":4242,"start":"777","more":1}"#), Ok(owner()));
    for bad in [
        &b""[..],
        b"{",
        b"[]",
        br#"{"port":2022,"pid":4242}"#,
        br#"{"port":0,"pid":4242,"start":"777"}"#,
        br#"{"port":70000,"pid":4242,"start":"777"}"#,
        br#"{"port":2022,"pid":0,"start":"777"}"#,
        br#"{"port":2022,"pid":4242,"start":""}"#,
        br#"{"port":2022,"pid":4242,"start":"7 7"}"#,
        br#"{"port":2022,"pid":4242,"start":777}"#,
        br#"{"port":2022,"pid":4242,"exe":"/bin/sh","uid":7}"#,
        br#"{"port":2022}"#,
        br#"{"port":2022,"exe":"/bin/sh"}"#,
        br#"{"port":2022,"exe":"bin/sh","uid":7}"#,
        br#"{"port":2022,"exe":"/bin/sh","uid":-7}"#,
        br#"{"port":2022,"exe":"/bin/sh","uid":"7"}"#,
        br#"{"port":2022,"exe":["/bin/sh"],"uid":7}"#,
        br#"{"port":2022,"exe_sha256":"00"}"#,
    ] {
        assert_eq!(Owner::parse(bad), Err(Code::OwnerFileBad), "{}", String::from_utf8_lossy(bad));
    }
    let root = root(&[], "", "");
    let file = root.0.join("owner.json");
    assert_eq!(Owner::read(&file), Err(Code::OwnerFileMissing));
    fs::write(&file, vec![b' '; MOST as usize + 1]).unwrap();
    assert_eq!(Owner::read(&file), Err(Code::OwnerFileBad), "a file over the bound");
    assert_eq!(Owner::read(&root.0), Err(Code::OwnerFileBad), "a directory");
}

/// The forms of an owner by its program. The first form has priority: what is
/// beside it is another field.
#[test]
fn an_owner_file_can_name_a_program() {
    let by = |text: &str| Owner::parse(text.as_bytes()).map(|owner| owner.by);
    let digest = "0a".repeat(32);
    let of = |uid| Ok(By::Digest { sha256: [10; 32], uid });
    assert_eq!(by(r#"{"port":1,"exe":"/bin/sh","uid":7}"#), Ok(By::File { exe: "/bin/sh".into(), uid: 7 }));
    assert_eq!(by(&format!(r#"{{"port":1,"exe_sha256":"{digest}"}}"#)), of(pod_core::files::euid()));
    assert_eq!(by(&format!(r#"{{"port":1,"exe_sha256":"{digest}","uid":7}}"#)), of(7));
    let both = format!(r#"{{"port":1,"exe":"/bin/sh","uid":7,"exe_sha256":"{digest}"}}"#);
    assert_eq!(by(&both), Err(Code::OwnerFileBad), "one form alone");
    assert_eq!(by(r#"{"port":2022,"pid":4242,"start":"777","exe":1,"uid":"x"}"#), Ok(owner().by));
}

/// A process under `root` that runs `exe` as the user `uid`.
fn runs(root: &Root, pid: u32, exe: &Path, uid: u32) {
    let process = root.0.join(format!("proc/{pid}"));
    if pid != PID {
        fs::create_dir_all(process.join("fd")).unwrap();
        fs::write(process.join("stat"), fs::read(root.0.join(format!("proc/{PID}/stat"))).unwrap()).unwrap();
    }
    let _ = fs::remove_file(process.join("exe"));
    std::os::unix::fs::symlink(exe, process.join("exe")).unwrap();
    fs::write(process.join("status"), format!("Name:\tx\nUid:\t{uid}\t{uid}\t{uid}\t{uid}\n")).unwrap();
}

/// The program is the open file of the process: another file at the path, or
/// none, is another program, and so is the same file of another user.
#[test]
fn a_program_is_the_file_that_the_process_runs() {
    let root = root(&[9, 11], &loopback(11), "");
    let (exe, other, gone) = (root.0.join("prog"), root.0.join("other"), root.0.join("prog (deleted)"));
    fs::write(&exe, "one").unwrap();
    fs::write(&other, "one").unwrap();
    runs(&root, PID, &exe, 7);
    let memory = Memory::default();
    let at = Ok("127.0.0.1:2022".to_string());
    let check = |exe: &Path, uid| {
        let owner = Owner { port: 2022, by: By::File { exe: exe.into(), uid }, proof: Proof::default() };
        check_at(&root.0, &owner, Order::Any, &memory).map(|(at, _)| at.to_string())
    };
    assert_eq!(check(&exe, 7), at);
    assert_eq!(check(&exe, 8), Err(Code::ForeignListener), "another user");
    assert_eq!(check(&other, 7), Err(Code::ForeignListener), "the same bytes at another path");
    let status = root.0.join(format!("proc/{PID}/status"));
    fs::write(&status, "Uid:\t8\t7\t7\t7\n").unwrap();
    assert_eq!(check(&exe, 7), Err(Code::ForeignListener), "a program that another user started");
    // The kernel names an open file that is gone so.
    fs::rename(&exe, &gone).unwrap();
    runs(&root, PID, &gone, 7);
    assert_eq!(check(&exe, 7), Err(Code::OwnerChanged), "a file that was deleted");
    fs::write(&exe, "one").unwrap();
    assert_eq!(check(&exe, 7), Err(Code::OwnerChanged), "a file that was replaced");
    // A new process of the program at the path has the port.
    fs::remove_dir_all(root.0.join(format!("proc/{PID}/fd"))).unwrap();
    runs(&root, PID + 1, &exe, 7);
    std::os::unix::fs::symlink("socket:[11]", root.0.join(format!("proc/{}/fd/3", PID + 1))).unwrap();
    assert_eq!(check(&exe, 7), at);
    let two = format!("{}{}", loopback(11), row(&format!("{}:07E6", word([127, 0, 0, 2])), V4_ANY, "0A", 12));
    fs::write(root.0.join("proc/net/tcp"), format!("{HEAD}{two}")).unwrap();
    assert_eq!(check(&exe, 7), Err(Code::ForeignListener), "a second listener of another process");
}

/// The digest is the one of the file that the process runs, at each path, and a
/// file that is written again has another one.
#[test]
fn a_program_can_be_named_by_its_digest() {
    use sha2::{Digest as _, Sha256};
    let root = root(&[11], &loopback(11), "");
    let exe = root.0.join("prog (deleted)");
    fs::write(&exe, "one").unwrap();
    runs(&root, PID, &exe, 7);
    let memory = Memory::default();
    let check = |text: &str, uid| {
        let by = By::Digest { sha256: Sha256::digest(text).into(), uid };
        check_at(&root.0, &Owner { port: 2022, by, proof: Proof::default() }, Order::Any, &memory).map(drop)
    };
    for _ in 0..2 {
        assert_eq!(check("one", 7), Ok(()));
    }
    assert_eq!(check("two", 7), Err(Code::ForeignListener));
    assert_eq!(check("one", 8), Err(Code::ForeignListener), "another user");
    fs::write(&exe, "two").unwrap();
    assert_eq!((check("one", 7), check("two", 7)), (Err(Code::ForeignListener), Ok(())));
}

/// The proofs of a process: its name, its program at one of several paths, and a
/// directory of its root. Each one is read again, and one that is not true, or
/// is gone, is another process.
#[test]
fn a_process_can_have_more_proofs() {
    let root = root(&[11], &loopback(11), "");
    let process = root.0.join(format!("proc/{PID}"));
    // One directory in the root of the process and here, as a mount makes it.
    let (lease, router) = (process.join("root/workspace/lease"), root.0.join("workspace/lease-1/in/router"));
    fs::create_dir_all(lease.join("in")).unwrap();
    fs::create_dir_all(root.0.join("workspace")).unwrap();
    std::os::unix::fs::symlink(&lease, root.0.join("workspace/lease-1")).unwrap();
    fs::write(&router, "one").unwrap();
    fs::write(process.join("comm"), "sshd\n").unwrap();
    std::os::unix::fs::symlink(&router, process.join("exe")).unwrap();
    // The links of the guest: one that stays inside, and one with a path of here.
    std::os::unix::fs::symlink("/workspace/../workspace/lease", process.join("root/inside")).unwrap();
    std::os::unix::fs::symlink(&lease, process.join("root/workspace/outside")).unwrap();
    std::os::unix::fs::symlink("circle", process.join("root/circle")).unwrap();
    let check = |more: &str| {
        let text = format!(r#"{{"lease":"env-1","port":2022,"pid":{PID},"birth":"777",{more}}}"#);
        let owner = Owner::parse(text.as_bytes()).unwrap_or_else(|code| panic!("{code}: {text}"));
        check_at(&root.0, &owner, Order::Any, &Memory::default()).map(drop)
    };
    let runs = r#""runs":["/workspace/lease-1/vm/bin/none","/workspace/lease-1/in/router"]"#;
    let has = r#""root_has":{"at":"/workspace/lease","is":"/workspace/lease-1"}"#;
    let by_link = r#""root_has":{"at":"/../inside","is":"/workspace/lease-1"}"#;
    for good in [r#""comm":"sshd""#, runs, has, by_link, &format!("{runs},{has}")] {
        assert_eq!(check(good), Ok(()), "{good}");
    }
    for bad in [
        r#""comm":"ssh""#,
        r#""runs":["/workspace/lease-1/in"]"#,
        r#""root_has":{"at":"/workspace/none","is":"/workspace/lease-1"}"#,
        r#""root_has":{"at":"/workspace/lease","is":"/workspace"}"#,
        r#""root_has":{"at":"/workspace/lease","is":"/none"}"#,
        r#""root_has":{"at":"/workspace/outside","is":"/workspace/lease-1"}"#,
        r#""root_has":{"at":"/circle","is":"/workspace/lease-1"}"#,
    ] {
        assert_eq!(check(bad), Err(Code::OwnerChanged), "{bad}");
    }
    // The file at the path is another one now.
    fs::rename(&router, root.0.join("old")).unwrap();
    fs::write(&router, "one").unwrap();
    assert_eq!(check(runs), Ok(()), "the link of this test follows the path");
    fs::remove_file(process.join("exe")).unwrap();
    std::os::unix::fs::symlink(root.0.join("old"), process.join("exe")).unwrap();
    assert_eq!(check(runs), Err(Code::OwnerChanged));
    let by = |text: &str| Owner::parse(text.as_bytes());
    for bad in [
        r#"{"port":1,"pid":2,"start":"3","comm":""}"#,
        r#"{"port":1,"pid":2,"start":"3","comm":7}"#,
        r#"{"port":1,"pid":2,"start":"3","birth":"3"}"#,
        r#"{"port":1,"pid":2,"start":"3","runs":["bin/x"]}"#,
        r#"{"port":1,"pid":2,"start":"3","runs":"/bin/x"}"#,
        r#"{"port":1,"pid":2,"start":"3","root_has":{"at":"/a"}}"#,
        r#"{"port":1,"pid":2,"start":"3","root_has":{"at":"a","is":"/b"}}"#,
        r#"{"port":1,"exe":"/bin/sh","uid":7,"comm":"sh"}"#,
    ] {
        assert_eq!(by(bad), Err(Code::OwnerFileBad), "{bad}");
    }
}

/// The start time of this process, as a supervisor reads it.
fn start_of(pid: u32) -> String {
    let stat = fs::read_to_string(Path::new("/proc").join(pid.to_string()).join("stat")).unwrap();
    pod_core::proc_stat::after_name(&stat).unwrap()[19].to_string()
}

#[test]
fn this_process_owns_its_listener_and_init_does_not() {
    pod_testkit::need_loopback!();
    if pod_testkit::host::emulated() {
        pod_testkit::host::skip_line("qemu-user writes a /proc/PID/stat of its own");
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    let of = |pid| Owner { port: at.port(), by: By::Process { pid, start: start_of(pid) }, proof: Proof::default() };
    let own = of(std::process::id());
    assert_eq!(own.check(), Ok(at));
    let told = of(1).check().unwrap_err();
    assert!(matches!(told, Code::ForeignListener | Code::OwnerUnreadable), "{told}");
    drop(listener);
    assert_eq!(own.check(), Err(Code::NoListener));
}
