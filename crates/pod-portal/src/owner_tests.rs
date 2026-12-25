//! The owner check over a planted `/proc`, one case for each code, and over
//! the `/proc` of this host with this process as the owner.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use super::linux::check_at;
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
    Owner { port: 2022, pid: PID, start: "777".into() }
}

fn loopback(inode: u64) -> String {
    row(&format!("{}:07E6", word([127, 0, 0, 1])), V4_ANY, "0A", inode)
}

fn check(root: &Root) -> Result<String, Code> {
    let whole = check_at(&root.0, &owner(), Order::Any).map(|at| at.to_string());
    let early = check_at(&root.0, &owner(), Order::ListenersFirst).map(|at| at.to_string());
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

/// Where the kernel does not list the listeners first, one of another process
/// after a connection is found. A line that does not parse gives no answer.
#[test]
fn a_foreign_listener_behind_a_connection_is_found() {
    let waits = row(&format!("{}:0050", word([127, 0, 0, 1])), V4_ANY, "06", 0);
    let behind = root(&[9], &format!("{}{waits}{}", loopback(9), loopback(11)), "");
    assert_eq!(check_at(&behind.0, &owner(), Order::Any), Err(Code::ForeignListener));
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
    let own = Owner { port: at.port(), pid: std::process::id(), start: start_of(std::process::id()) };
    assert_eq!(own.check(), Ok(at));
    let init = Owner { pid: 1, start: start_of(1), ..own.clone() };
    let told = init.check().unwrap_err();
    assert!(matches!(told, Code::ForeignListener | Code::OwnerUnreadable), "{told}");
    drop(listener);
    assert_eq!(own.check(), Err(Code::NoListener));
}
