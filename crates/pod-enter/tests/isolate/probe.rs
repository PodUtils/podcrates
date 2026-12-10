//! The payload of the tests: it looks at its descriptors, its network, its
//! IPC and its system calls, writes one line of results to descriptor 4,
//! and waits for the end of descriptor 3, so that a join finds it while it
//! runs.

use std::io::ErrorKind;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixStream};

use pod_hostprobe::sys as k;

/// The first argument of the binary as the payload.
pub const PROBE: &str = "probe";

/// 0, or the negative errno of `r`.
fn code(r: k::Sysres) -> i64 {
    match r {
        Ok(v) => v.min(0),
        Err(e) => -i64::from(e.0),
    }
}

/// 0, or the negative errno of an error of `std`.
fn io_code<T>(r: std::io::Result<T>) -> i64 {
    r.map_or_else(|e| -i64::from(e.raw_os_error().unwrap_or(0)), |_| 0)
}

/// The names of the interfaces of the network namespace, joined by `,`.
fn interfaces() -> String {
    let dev = std::fs::read_to_string("/proc/self/net/dev").unwrap_or_default();
    let names: Vec<&str> = dev.lines().skip(2).filter_map(|l| l.split(':').next()).map(str::trim).collect();
    names.join(",")
}

/// A listener on `127.0.0.1` of the namespace, and a connect to it: 0
/// where `lo` is up.
fn to_itself() -> i64 {
    let listener = match std::net::TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => return io_code::<()>(Err(e)),
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    io_code(std::net::TcpStream::connect(("127.0.0.1", port)))
}

/// The `Seccomp_filters` of this process.
fn filters() -> String {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status.lines().find_map(|l| l.strip_prefix("Seccomp_filters:")).unwrap_or("none").trim().to_string()
}

/// The open descriptors of this process below 4096, joined by `,`.
fn open_fds() -> String {
    let open = (0..4096).filter(|&fd| k::fcntl(fd, k::F_GETFD, 0).is_ok());
    open.map(|fd| fd.to_string()).collect::<Vec<_>>().join(",")
}

/// The payload: the port of a listener of the host and the name of an
/// abstract socket of the host. Exit 0 after the line, 2 on a usage fault.
pub fn probe(args: &[String]) -> i32 {
    // The first look: each later step opens descriptors of its own.
    let fds = open_fds();
    let [port, name] = args else { return 2 };
    let Ok(port) = port.parse::<u16>() else { return 2 };
    let host = io_code(std::net::TcpStream::connect(("127.0.0.1", port)));
    let abstract_socket = match SocketAddr::from_abstract_name(name.as_bytes()) {
        Ok(a) => io_code(UnixStream::connect_addr(&a)),
        Err(e) if e.kind() == ErrorKind::InvalidInput => return 2,
        Err(e) => io_code::<()>(Err(e)),
    };
    let ns = |kind: &str| {
        std::fs::read_link(format!("/proc/self/ns/{kind}")).map_or("none".into(), |p| p.display().to_string())
    };
    let mut params = [0u8; 120];
    // SAFETY: a buffer of the size of `struct io_uring_params` that lives past the call.
    let ring = unsafe { k::sys(k::SYS_IO_URING_SETUP, [1, params.as_mut_ptr() as u64, 0, 0, 0, 0]) };
    if let Ok(fd) = ring {
        let _ = k::close(fd);
    }
    // SAFETY: no pointer: a size of 0 is refused before a read.
    let clone3 = unsafe { k::sys(k::SYS_CLONE3, [0, 0, 0, 0, 0, 0]) };
    // SAFETY: a command that no kernel has, with no attribute.
    let bpf = unsafe { k::sys(k::SYS_BPF, [0x7fff_ffff, 0, 0, 0, 0, 0]) };
    let filters = filters();
    // The last call: with no filter it can succeed, and the process is then
    // in a user namespace of its own.
    let unshare = code(k::unshare(k::CLONE_NEWUSER));
    let line = format!(
        "ifs={} self={} host={host} abstract={abstract_socket} net={} ipc={} io_uring={} clone3={} bpf={} \
         filters={filters} unshare={unshare} fds={fds}\n",
        interfaces(),
        to_itself(),
        ns("net"),
        ns("ipc"),
        code(ring),
        code(clone3),
        code(bpf),
    );
    let _ = k::write(4, line.as_bytes());
    let _ = k::close(4);
    let mut b = [0u8; 1];
    while let Ok(1..) = k::read(3, &mut b) {}
    0
}

/// The value of `key` in a line of [`probe`].
pub fn field<'a>(line: &'a str, key: &str) -> &'a str {
    line.split_whitespace().find_map(|w| w.strip_prefix(key)?.strip_prefix('=')).unwrap_or("absent")
}
