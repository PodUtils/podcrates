//! The host of a test can refuse
//! `bind(AF_INET)`, have no loopback interface, have no resolution of
//! `localhost`, refuse a user and a mount namespace, or have no tool that a
//! test runs. A test that needs one of these skips on such a host, with a
//! line `skipping, REASON` on standard error. It does not fail, and it does
//! not wait for a time limit.
//!
//! Each probe of the host runs one time for each test binary.
//!
//! Use it at the start of a test: `pod_testkit::need_loopback!();`.

use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::OnceLock;
use std::time::Duration;

/// The time limit of each step of a probe.
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// `Err(reason)` when TCP or UDP on 127.0.0.1 does not work: a bind is
/// refused, or a connect or a datagram does not arrive (no loopback).
pub fn loopback() -> Result<(), String> {
    static PROBE: OnceLock<Result<(), String>> = OnceLock::new();
    PROBE.get_or_init(probe_loopback).clone()
}

/// `Err(reason)` when the system resolver gives no address for
/// `localhost`.
pub fn localhost() -> Result<(), String> {
    static PROBE: OnceLock<Result<(), String>> = OnceLock::new();
    PROBE.get_or_init(probe_localhost).clone()
}

/// The factor of a time bound under an emulator.
const EMULATOR_FACTOR: u32 = 5;

/// An emulator (`qemu-user`, by its variables or by `binfmt_misc`) runs
/// this test binary. Linux only: another target is never emulated here.
/// Each probe of the detection runs one time for each test binary.
pub fn emulated() -> bool {
    #[cfg(target_os = "linux")]
    {
        static PROBE: OnceLock<bool> = OnceLock::new();
        return *PROBE.get_or_init(|| {
            let set = |v: &str| std::env::var_os(v).is_some();
            pod_hostprobe::interp::detect(&set).is_emulated()
        });
    }
    #[allow(unreachable_code)]
    false
}

/// A time bound that measures speed, not correctness: `d` on a kernel,
/// five times `d` under an emulator. Do not use it for a timer that the
/// test checks (an idle limit): scale only the bound that guards a hang.
pub fn scaled(d: Duration) -> Duration {
    if emulated() { d * EMULATOR_FACTOR } else { d }
}

/// The longest directory path under which a test makes a socket: a socket
/// path holds at most 107 bytes (`sun_path`), and the longest leaf is 27.
const SOCKET_DIR_MAX: usize = 80;

/// A directory path for the Unix sockets of a test: `name` and the process
/// id under the temporary directory, or under `/tmp` when that path is too
/// long for a socket path. The caller makes the directory.
pub fn socket_dir(name: &str) -> std::path::PathBuf {
    let leaf = format!("{name}-{}", std::process::id());
    let dir = std::env::temp_dir().join(&leaf);
    if dir.as_os_str().len() > SOCKET_DIR_MAX { std::path::Path::new("/tmp").join(leaf) } else { dir }
}

/// A socket path that fits `sun_path`: `leaf` under the temporary
/// directory, or under `/tmp` when the temporary directory is long.
pub fn socket_path(leaf: &str) -> std::path::PathBuf {
    socket_path_in(&std::env::temp_dir(), leaf, if cfg!(target_vendor = "apple") { 104 } else { 108 })
}

fn socket_path_in(dir: &std::path::Path, leaf: &str, room: usize) -> std::path::PathBuf {
    let path = dir.join(leaf);
    if path.as_os_str().len() >= room { std::path::Path::new("/tmp").join(leaf) } else { path }
}

#[test]
fn a_socket_name_leaves_room_for_the_nul() {
    use std::path::Path;
    let dir = Path::new("/long");
    for room in [104, 108] {
        let leaf = "a".repeat(room - 1 - dir.as_os_str().len() - 1);
        assert_eq!(socket_path_in(dir, &leaf, room), dir.join(&leaf));
        let longer = format!("{leaf}b");
        assert_eq!(socket_path_in(dir, &longer, room), Path::new("/tmp").join(&longer));
    }
}

fn probe_loopback() -> Result<(), String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("this host denies bind(AF_INET) on 127.0.0.1 (TCP): {e}"))?;
    let addr = listener.local_addr().map_err(|e| format!("this host gives no address of a TCP socket: {e}"))?;
    TcpStream::connect_timeout(&addr, PROBE_TIMEOUT)
        .map_err(|e| format!("this host has no loopback: TCP connect to {addr}: {e}"))?;

    let bind_udp = || {
        UdpSocket::bind("127.0.0.1:0").map_err(|e| format!("this host denies bind(AF_INET) on 127.0.0.1 (UDP): {e}"))
    };
    let (sender, receiver) = (bind_udp()?, bind_udp()?);
    let to: SocketAddr =
        receiver.local_addr().map_err(|e| format!("this host gives no address of a UDP socket: {e}"))?;
    let no_loopback = |e: std::io::Error| format!("this host has no loopback: UDP to {to}: {e}");
    receiver.set_read_timeout(Some(PROBE_TIMEOUT)).map_err(no_loopback)?;
    sender.send_to(b"probe", to).map_err(no_loopback)?;
    let mut buf = [0u8; 8];
    receiver.recv_from(&mut buf).map_err(no_loopback)?;
    Ok(())
}

fn probe_localhost() -> Result<(), String> {
    match ("localhost", 0).to_socket_addrs() {
        Ok(addrs) if addrs.len() > 0 => Ok(()),
        Ok(_) => Err("this host resolves localhost to no address".into()),
        Err(e) => Err(format!("this host does not resolve localhost: {e}")),
    }
}

/// `Err(reason)` when this host has no route to `addr`: the bind of a UDP
/// socket or its connect to `addr` fails. No datagram leaves the host. The
/// probe runs each time, as each address has its own route.
pub fn route(addr: SocketAddr) -> Result<(), String> {
    let any: SocketAddr = ([0, 0, 0, 0], 0).into();
    let socket = UdpSocket::bind(any).map_err(|e| format!("this host denies bind(AF_INET) for a route probe: {e}"))?;
    socket.connect(addr).map_err(|e| format!("this host has no route to {addr}: {e}"))
}

/// `Err(reason)` when a TCP connection to `addr` gets through: a guest or a
/// container whose network answers each address itself has no silent one. An
/// error at once (no route) is `Ok`: the address gives no connection. The
/// probe runs each time and takes 0.5 s at most.
pub fn silent(addr: SocketAddr) -> Result<(), String> {
    match TcpStream::connect_timeout(&addr, SILENCE) {
        Ok(_) => Err(format!("the network of this host answers a connection to {addr}, which no host has")),
        Err(_) => Ok(()),
    }
}

/// The time in which a network that answers each address does so.
const SILENCE: Duration = Duration::from_millis(500);

/// Write `skipping, REASON` to the standard error of the process. The
/// test harness does not capture this write (it captures `eprintln!`), so
/// the line shows for a test that passes too.
pub fn skip_line(why: &str) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "skipping, {why}");
}

/// Skip the test (return from it) when [`loopback`] fails. Give a value
/// for a test that returns one: `need_loopback!(Ok(()))`.
#[macro_export]
macro_rules! need_loopback {
    () => {
        $crate::need_loopback!(())
    };
    ($ret:expr) => {
        if let Err(why) = $crate::host::loopback() {
            $crate::host::skip_line(&why);
            return $ret;
        }
    };
}

/// `Err(reason)` when this process cannot make a user and a mount namespace
/// and mount a tmpfs in them. The probe forks one child, which calls
/// `unshare(CLONE_NEWUSER | CLONE_NEWNS)`, maps its own ids to 0, mounts a
/// tmpfs on `/tmp` inside the new namespace and exits. No mount of the host
/// changes. On a target other than Linux it is always `Err`.
pub fn userns() -> Result<(), String> {
    static PROBE: OnceLock<Result<(), String>> = OnceLock::new();
    PROBE.get_or_init(probe_userns).clone()
}

/// `Err(reason)` when `tool` is not a file that can execute. A name with a
/// `/` (or a `\` on Windows) is a path; another name is looked up in
/// `PATH`, on Windows with each extension of `PATHEXT` too
/// (`pod_manual::program`).
pub fn tool(tool: &str) -> Result<(), String> {
    use pod_manual::program;
    let exts = program::extensions(cfg!(windows), std::env::var_os("PATHEXT"));
    let found = if program::is_path(tool, exts.as_deref()) {
        program::runnable(std::path::Path::new(tool))
    } else {
        program::find(tool, std::env::var_os("PATH"), exts.as_deref()).is_some()
    };
    if found { Ok(()) } else { Err(format!("this host has no {tool} that can execute")) }
}

/// `Err(reason)` when the effective user of this process is not root: a
/// test that starts a child as another user needs root. On a target other
/// than Linux it is always `Err`.
pub fn root() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let euid = unsafe { libc::geteuid() };
        if euid == 0 { Ok(()) } else { Err(format!("this test needs root, and the effective uid is {euid}")) }
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("this test needs root on Linux".into())
    }
}

/// Is this process in the initial user namespace? Its `/proc/self/uid_map`
/// maps each id to itself. Root of a container that maps a range (Incus,
/// LXD, a rootless engine) is not: there the kernel refuses a capability
/// that it checks against the initial namespace. A target other than Linux
/// has no user namespace and gives `true`.
pub fn initial_userns() -> bool {
    #[cfg(target_os = "linux")]
    {
        let map = std::fs::read_to_string("/proc/self/uid_map").expect("/proc/self/uid_map reads");
        pod_hostprobe::userns::is_initial_map(&map)
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

/// Does the user namespace of this process map the uid and the gid `id`?
/// Root of a container that maps 65536 ids has no id above 65535, and the
/// kernel refuses a change to it. A target other than Linux gives `false`.
pub fn maps_id(id: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        let read = |f: &str| std::fs::read_to_string(f).unwrap_or_default();
        ["/proc/self/uid_map", "/proc/self/gid_map"].iter().all(|f| pod_hostprobe::userns::maps_id(&read(f), id))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = id;
        false
    }
}

#[cfg(not(target_os = "linux"))]
fn probe_userns() -> Result<(), String> {
    Err("user and mount namespaces are Linux only".into())
}

#[cfg(target_os = "linux")]
fn probe_userns() -> Result<(), String> {
    use std::ffi::CString;
    // Each value that the child uses exists before the fork: between the
    // fork and the exit the child calls only async-signal-safe functions.
    let uid_map = format!("0 {} 1\n", unsafe { libc::getuid() });
    let gid_map = format!("0 {} 1\n", unsafe { libc::getgid() });
    let c = |s: &str| CString::new(s).expect("no NUL");
    let (uid_path, gid_path, groups_path) =
        (c("/proc/self/uid_map"), c("/proc/self/gid_map"), c("/proc/self/setgroups"));
    let (tmpfs, tmp) = (c("tmpfs"), c("/tmp"));
    let write = |path: &CString, text: &[u8]| -> bool {
        let fd = unsafe { libc::open(path.as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC) };
        if fd < 0 {
            return false;
        }
        let n = unsafe { libc::write(fd, text.as_ptr().cast(), text.len()) };
        unsafe { libc::close(fd) };
        n == text.len() as isize
    };
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        return Err(format!("this host refuses fork: {}", std::io::Error::last_os_error()));
    }
    if pid == 0 {
        let drive = || -> i32 {
            if unsafe { libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNS) } != 0 {
                return 1;
            }
            if !write(&uid_path, uid_map.as_bytes()) {
                return 2;
            }
            // `setgroups` must read `deny` before a write of `gid_map`; a
            // kernel with no such file needs no write.
            let _ = write(&groups_path, b"deny");
            if !write(&gid_path, gid_map.as_bytes()) {
                return 3;
            }
            if unsafe { libc::mount(tmpfs.as_ptr(), tmp.as_ptr(), tmpfs.as_ptr(), 0, std::ptr::null()) } != 0 {
                return 4;
            }
            0
        };
        let code = drive();
        unsafe { libc::_exit(code) };
    }
    let mut status = 0;
    if unsafe { libc::waitpid(pid, &mut status, 0) } != pid {
        return Err(format!("the probe child of the namespaces was lost: {}", std::io::Error::last_os_error()));
    }
    match (libc::WIFEXITED(status), libc::WEXITSTATUS(status)) {
        (true, 0) => Ok(()),
        (true, 1) => Err("this host refuses unshare(CLONE_NEWUSER | CLONE_NEWNS)".into()),
        (true, 2) => Err("this host refuses a write of /proc/self/uid_map in a new user namespace".into()),
        (true, 3) => Err("this host refuses a write of /proc/self/gid_map in a new user namespace".into()),
        (true, 4) => Err("this host refuses a tmpfs mount in a new user and mount namespace".into()),
        _ => Err(format!("the probe child of the namespaces ended with status {status}")),
    }
}

/// Skip the test (return from it) when [`localhost`] fails.
#[macro_export]
macro_rules! need_localhost {
    () => {
        if let Err(why) = $crate::host::localhost() {
            $crate::host::skip_line(&why);
            return;
        }
    };
}

/// Skip the test (return from it) when [`route`] fails for the address:
/// `need_route!("192.0.2.10:7777".parse().unwrap())`.
#[macro_export]
macro_rules! need_route {
    ($addr:expr) => {
        if let Err(why) = $crate::host::route($addr) {
            $crate::host::skip_line(&why);
            return;
        }
    };
}

/// Skip the test (return from it) when [`silent`] fails for the address:
/// `need_silent!("192.0.2.1:9".parse().unwrap())`.
#[macro_export]
macro_rules! need_silent {
    ($addr:expr) => {
        if let Err(why) = $crate::host::silent($addr) {
            $crate::host::skip_line(&why);
            return;
        }
    };
}

/// Skip the test (return from it) when [`userns`] fails: the test needs a
/// user and a mount namespace.
#[macro_export]
macro_rules! need_userns {
    () => {
        if let Err(why) = $crate::host::userns() {
            $crate::host::skip_line(&why);
            return;
        }
    };
}

/// Skip the test (return from it) when [`tool`] fails for the tool: a path
/// (`need_tool!("/bin/sh")`) or a name in `PATH` (`need_tool!("qemu-img")`).
#[macro_export]
macro_rules! need_tool {
    ($tool:expr) => {
        if let Err(why) = $crate::host::tool($tool) {
            $crate::host::skip_line(&why);
            return;
        }
    };
}

/// Skip the test (return from it) when [`root`] fails: the test needs root.
#[macro_export]
macro_rules! need_root {
    () => {
        if let Err(why) = $crate::host::root() {
            $crate::host::skip_line(&why);
            return;
        }
    };
}
