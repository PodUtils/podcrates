//! The tests of the isolation through the entry. A host that gives this
//! caller no namespace rung skips with a line that says so; the scripts of
//! CI fail on that line.

#[path = "../confine/image.rs"]
mod image;
#[allow(dead_code)]
#[path = "../confine/payload.rs"]
mod payload;
#[path = "probe.rs"]
mod probe;

use std::os::fd::IntoRawFd;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener};
use std::path::PathBuf;

use pod_confine::Deny;
use pod_enter::userland::Maps;
use pod_enter::{
    Child, Fds, IpcOutcome, Isolation, Names, Net, NetOutcome, Plan, RootDir, spawn, spawn_joined, spawn_namespace,
    spawn_userland,
};
use pod_hostprobe::sys as k;
use pod_testkit::host::skip_line;
use pod_testkit::nobody;

use payload::{Run, run};
use probe::{PROBE, field};

/// The first argument of the run again as uid 65534.
const LEG: &str = "leg";

pub fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some(PROBE) {
        std::process::exit(probe::probe(&args[2..]));
    }
    // Descriptors 3 and 4 stay taken: the root of an entry and the pipes of
    // `run` then take higher numbers, and the child passes the pipes onto
    // 3 and 4 (a pass onto the number of the root is refused).
    let null = k::CBuf::new("/dev/null").expect("no NUL");
    let _held = [0, 1].map(|_| k::open(&null, k::O_RDONLY | k::O_CLOEXEC, 0).expect("/dev/null"));
    let tests: [(&str, fn()); 7] = [
        (
            "an_isolated_payload_sees_lo_alone_and_no_socket_of_the_host",
            an_isolated_payload_sees_lo_alone_and_no_socket_of_the_host,
        ),
        (
            "the_opt_out_keeps_the_network_and_the_calls_of_the_host",
            the_opt_out_keeps_the_network_and_the_calls_of_the_host,
        ),
        ("a_join_enters_the_network_and_the_ipc_of_the_run", a_join_enters_the_network_and_the_ipc_of_the_run),
        (
            "the_filter_of_an_entry_with_no_capability_needs_no_new_privs",
            the_filter_of_an_entry_with_no_capability_needs_no_new_privs,
        ),
        ("the_chroot_rung_passes_no_other_descriptor", the_chroot_rung_passes_no_other_descriptor),
        (
            "a_join_that_cannot_read_the_namespaces_of_the_run_is_refused",
            a_join_that_cannot_read_the_namespaces_of_the_run_is_refused,
        ),
        ("the_tests_as_uid_65534", the_tests_as_uid_65534),
    ];
    let mut failed = 0;
    for (name, test) in tests {
        let ok = std::panic::catch_unwind(test).is_ok();
        println!("test {name} ... {}", if ok { "ok" } else { "FAILED" });
        failed += usize::from(!ok);
    }
    let ran = tests.len();
    println!("test result: {} passed; {failed} failed", ran - failed);
    if failed > 0 {
        std::process::exit(101);
    }
}

/// As root: each test again as uid 65534, a caller with no capability that
/// gets the user namespace of the rung. Another caller, and the run as uid
/// 65534 itself, ran each test as such a caller already.
fn the_tests_as_uid_65534() {
    if std::env::args().nth(1).as_deref() == Some(LEG) || !nobody::is_root() {
        return;
    }
    match nobody::again(&[LEG], &[]) {
        Ok(code) => assert_eq!(code, 0, "a test as uid 65534 failed"),
        Err(why) => skip_line(&format!("the tests as uid 65534: {why}")),
    }
}

/// The host side of a run: a listener on `127.0.0.1`, an abstract socket,
/// the network and the IPC namespaces of this process, and descriptors
/// with no close-on-exec flag that the plan does not pass.
struct Host {
    tcp: std::net::TcpListener,
    _unix: UnixListener,
    name: String,
    _leak: Leak,
}

/// Descriptors of the caller with no close-on-exec flag, as a caller
/// inherits them: a socket of the host connected to its listener, and a
/// directory of the host. The payload holds neither (T-4681).
struct Leak([i64; 2]);

impl Leak {
    fn new(tcp: &std::net::TcpListener) -> Leak {
        let port = tcp.local_addr().expect("the port").port();
        let sock = std::net::TcpStream::connect(("127.0.0.1", port)).expect("a socket of the host");
        let slash = k::CBuf::new("/").expect("no NUL");
        let dir = k::open(&slash, k::O_RDONLY | k::O_DIRECTORY, 0).expect("a directory of the host");
        let leak = Leak([i64::from(sock.into_raw_fd()), dir]);
        for fd in leak.0 {
            k::fcntl(fd, k::F_SETFD, 0).expect("no close-on-exec flag");
        }
        leak
    }
}

impl Drop for Leak {
    fn drop(&mut self) {
        for fd in self.0 {
            let _ = k::close(fd);
        }
    }
}

/// The payload holds 0, 1, 2 and the two passed descriptors alone.
fn holds_the_passes_alone(line: &str) {
    assert_eq!(field(line, "fds"), "0,1,2,3,4", "a descriptor of the caller reached the payload: {line}");
}

impl Host {
    fn new(tag: &str) -> Host {
        let tcp = std::net::TcpListener::bind("127.0.0.1:0").expect("a listener on 127.0.0.1");
        let name = format!("pod-enter-isolate-{tag}-{}", std::process::id());
        let addr = SocketAddr::from_abstract_name(name.as_bytes()).expect("an abstract name");
        let unix = UnixListener::bind_addr(&addr).expect("an abstract socket");
        let leak = Leak::new(&tcp);
        Host { tcp, _unix: unix, name, _leak: leak }
    }

    fn argv(&self) -> Vec<String> {
        let port = self.tcp.local_addr().expect("the port").port();
        [image::GUEST_EXE, PROBE].map(String::from).into_iter().chain([port.to_string(), self.name.clone()]).collect()
    }
}

/// The link of the namespace `kind` of this process.
fn own_ns(kind: &str) -> String {
    std::fs::read_link(format!("/proc/self/ns/{kind}")).expect("a namespace link").display().to_string()
}

/// The `Seccomp_filters` of this process, as the probe writes it.
fn own_filters() -> u32 {
    let status = std::fs::read_to_string("/proc/self/status").expect("the status");
    let value = status.lines().find_map(|l| l.strip_prefix("Seccomp_filters:")).expect("Seccomp_filters");
    value.trim().parse().expect("a number")
}

/// The image of this binary, with `/proc` for the probe.
fn image_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pod-enter-isolate-{tag}-{}", std::process::id()));
    image::build(&d);
    std::fs::create_dir_all(d.join("proc")).expect("/proc of the image");
    d
}

fn plan(argv: Vec<String>, net: Net, ipc: bool, seccomp: bool) -> Plan {
    Plan {
        argv: argv.into_iter().map(Into::into).collect(),
        env: Vec::new(),
        working_dir: "/".to_string(),
        fds: Fds::default(),
        banner: String::new(),
        path_dirs: Vec::new(),
        names: Names::DEFAULT,
        limits: Vec::new(),
        no_new_privs: false,
        die_with_parent: false,
        confine: None,
        hostname: None,
        volumes: Vec::new(),
        userns_ids: None,
        userns_range: None,
        pid_namespace: false,
        proc: Default::default(),
        proc_required: false,
        tmpfs: Vec::new(),
        relay_title: None,
        read_only_root: false,
        qemu: None,
        pts: pod_enter::PtsSource::New,
        umask: None,
        caps: None,
        net,
        ipc,
        seccomp: seccomp.then(Deny::isolation),
    }
}

/// Run the probe on the namespace rung; `None` with a skip line where the
/// rung is not open to this caller.
fn on_the_rung(root: &RootDir, p: &mut Plan) -> Option<(Run, Option<Isolation>)> {
    let mut outcome = None;
    let mut banner = Vec::new();
    let r = run(p, 0, |p| spawn_namespace(root, p, &mut banner).inspect(|c: &Child| outcome = c.isolation));
    match r {
        Err(e) if e.contains("needs the namespace rung") => {
            skip_line(&format!("the namespace rung is not open here: {e}"));
            None
        }
        Err(e) => panic!("the entry refused: {e}"),
        Ok(_) if String::from_utf8_lossy(&banner).contains("entered chroot instead") => {
            skip_line(&format!("the namespace rung fell back: {}", String::from_utf8_lossy(&banner).trim_end()));
            None
        }
        Ok(r) => Some((r, outcome)),
    }
}

/// The plan of the ask: the payload has `lo` up alone, reaches no listener
/// of the host on `127.0.0.1` and no abstract socket of the host, has an
/// IPC namespace of its own, and the filter refuses io_uring, a user
/// namespace, `clone3` and `bpf`, with no `no_new_privs`.
fn an_isolated_payload_sees_lo_alone_and_no_socket_of_the_host() {
    let host = Host::new("on");
    let d = image_dir("on");
    let root = RootDir::open(d.to_str().expect("a UTF-8 path")).expect("the root");
    let mut p = plan(host.argv(), Net::Loopback, true, true);
    let Some((r, outcome)) = on_the_rung(&root, &mut p) else { return };
    let line = r.line.trim_end();
    for (key, want) in
        [("ifs", "lo"), ("self", "0"), ("host", "-111"), ("abstract", "-111"), ("io_uring", "-1"), ("unshare", "-1")]
    {
        assert_eq!(field(line, key), want, "{key}: {line}");
    }
    assert_eq!((field(line, "clone3"), field(line, "bpf")), ("-38", "-1"), "{line}");
    assert_ne!(field(line, "net"), own_ns("net"), "{line}");
    assert_ne!(field(line, "ipc"), own_ns("ipc"), "{line}");
    assert_eq!(field(line, "filters"), (own_filters() + 1).to_string(), "{line}");
    holds_the_passes_alone(line);
    assert!(r.status.iter().any(|l| l == "NoNewPrivs:\t0"), "the filter needs no no_new_privs: {:?}", r.status);
    let want = Isolation { net: NetOutcome::Loopback, ipc: IpcOutcome::Private, seccomp: true };
    assert_eq!(outcome, Some(want));
    assert_eq!(outcome.map(|o| o.to_string()).as_deref(), Some("net none, ipc private, seccomp on"));
    assert_eq!(r.code, 0);
    let _ = std::fs::remove_dir_all(d);
}

/// With the opt-out the payload reaches the listener and the abstract
/// socket of the host, shares the namespaces of the host, and has no
/// filter of the entry.
fn the_opt_out_keeps_the_network_and_the_calls_of_the_host() {
    let host = Host::new("off");
    let d = image_dir("off");
    let root = RootDir::open(d.to_str().expect("a UTF-8 path")).expect("the root");
    let mut p = plan(host.argv(), Net::Host, false, false);
    let Some((r, outcome)) = on_the_rung(&root, &mut p) else { return };
    let line = r.line.trim_end();
    assert_eq!((field(line, "host"), field(line, "abstract")), ("0", "0"), "{line}");
    assert_eq!((field(line, "net"), field(line, "ipc")), (own_ns("net").as_str(), own_ns("ipc").as_str()));
    assert_eq!(field(line, "clone3"), "-22", "a clone3 with no arguments is EINVAL with no filter: {line}");
    assert_eq!(field(line, "filters"), own_filters().to_string(), "{line}");
    holds_the_passes_alone(line);
    assert_eq!(outcome.map(|o| o.to_string()).as_deref(), Some("net host, ipc host, seccomp off"));
    let _ = std::fs::remove_dir_all(d);
}

/// A join of an isolated run enters its network and its IPC namespaces, in
/// the one `setns` of the join, and installs the filter of its plan.
fn a_join_enters_the_network_and_the_ipc_of_the_run() {
    let host = Host::new("join");
    let d = image_dir("join");
    let root = RootDir::open(d.to_str().expect("a UTF-8 path")).expect("the root");
    let pipe = || {
        let mut p = [0i32; 2];
        k::pipe2(&mut p, k::O_CLOEXEC).expect("a pipe");
        (i64::from(p[0]), i64::from(p[1]))
    };
    let (wait_r, wait_w) = pipe();
    let (line_r, line_w) = pipe();
    let mut first = plan(host.argv(), Net::Loopback, true, true);
    first.fds.pass = vec![(3, wait_r), (4, line_w)];
    let held = spawn_namespace(&root, &first, &mut std::io::sink());
    let _ = (k::close(wait_r), k::close(line_w));
    let held = match held {
        Ok(c) => c,
        Err(e) => {
            let _ = (k::close(wait_w), k::close(line_r));
            return skip_line(&format!("the namespace rung is not open here: {e}"));
        }
    };
    let mut line = Vec::new();
    let mut buf = [0u8; 256];
    while !line.ends_with(b"\n") {
        match k::read(line_r, &mut buf) {
            Ok(n @ 1..) => line.extend_from_slice(&buf[..n as usize]),
            _ => break,
        }
    }
    let ran = String::from_utf8_lossy(&line).into_owned();
    let pidfd = k::pidfd_open(held.pid).expect("a pidfd of the run");
    let mut p = plan(host.argv(), Net::Loopback, true, true);
    let (mut outcome, mut fell) = (None, Vec::new());
    let r = run(&mut p, 0, |p| spawn_joined(&root, p, pidfd, &mut fell).inspect(|c: &Child| outcome = c.isolation));
    let refused = refused_join(&root, &host, pidfd);
    let _ = (k::close(wait_w), k::close(line_r), k::close(pidfd));
    assert_eq!(held.wait().expect("the run"), 0);
    assert_eq!(refused, 0, "a refused join with the network of the caller: 0 refused, 1 ran, 2 another error");
    let r = r.expect("the join");
    assert!(fell.is_empty(), "the join fell back: {}", String::from_utf8_lossy(&fell));
    let joined = r.line.trim_end();
    assert_eq!(field(joined, "net"), field(&ran, "net"), "{joined} / {ran}");
    assert_eq!(field(joined, "ipc"), field(&ran, "ipc"), "{joined} / {ran}");
    assert_eq!((field(joined, "ifs"), field(joined, "host"), field(joined, "abstract")), ("lo", "-111", "-111"));
    assert_eq!((field(joined, "io_uring"), field(joined, "clone3")), ("-1", "-38"), "{joined}");
    holds_the_passes_alone(joined);
    holds_the_passes_alone(&ran);
    assert_eq!(outcome.map(|o| o.to_string()).as_deref(), Some("net joined, ipc joined, seccomp on"));
    let _ = std::fs::remove_dir_all(d);
}

/// A refused join of the isolated run `pidfd` does not fall back to the
/// network of the caller: in a fork with a filter that refuses `setns`, a
/// join with a plan of `Net::Host` is refused. 0 where it is refused, 1
/// where the payload ran, 2 for another error.
fn refused_join(root: &RootDir, host: &Host, pidfd: i64) -> i32 {
    let filter = pod_confine::deny::program(&[Deny::call("setns", k::SYS_SETNS, 1)]).expect("the program");
    // SAFETY: this process has one thread, so the child can allocate.
    match unsafe { k::clone_fork(k::SIGCHLD) } {
        Ok(0) => {
            if k::set_no_new_privs().and_then(|_| k::seccomp_set_filter(&filter, 0)).is_err() {
                k::exit_group(3);
            }
            let mut p = plan(host.argv(), Net::Host, false, false);
            let r = run(&mut p, 0, |p| spawn_joined(root, p, pidfd, &mut std::io::sink()));
            k::exit_group(match r {
                Err(e) if e.contains("network namespace of the caller") => 0,
                Ok(_) => 1,
                Err(_) => 2,
            })
        }
        Ok(pid) => {
            let mut st = 0i32;
            let _ = k::wait4(pid, &mut st);
            (st >> 8) & 0xff
        }
        Err(e) => panic!("fork: {e:?}"),
    }
}

/// The entry with no chroot of a caller with no capability takes the
/// filter only with `no_new_privs`, and refuses it with no such flag: the
/// payload never runs with no filter. Root holds `CAP_SYS_ADMIN` and takes
/// it with no flag.
fn the_filter_of_an_entry_with_no_capability_needs_no_new_privs() {
    let host = Host::new("userland");
    let d = image_dir("userland");
    let guest = std::fs::canonicalize(d.join(image::GUEST_EXE.trim_start_matches('/'))).expect("the binary");
    let mut argv = host.argv();
    argv[0] = guest.to_str().expect("a UTF-8 path").to_string();
    let m = Maps::of_root(d.to_str().expect("a UTF-8 path"));
    let root = RootDir::open(m.rootfs()).expect("the root");
    let entry = |p: &mut Plan| {
        let words = argv.iter().map(Into::into).collect();
        run(p, 0, |p| spawn_userland(&root, p, &m, words, "userland", None, &mut std::io::sink()))
    };
    let mut p = plan(argv.clone(), Net::Host, false, true);
    let r = entry(&mut p);
    if nobody::is_root() {
        let r = r.expect("root takes the filter");
        assert_eq!(field(r.line.trim_end(), "clone3"), "-38", "{r:?}");
        holds_the_passes_alone(r.line.trim_end());
    } else {
        let e = r.expect_err("a filter with no capability and no no_new_privs");
        assert!(e.contains("seccomp(SECCOMP_SET_MODE_FILTER): EACCES (13)"), "{e}");
    }
    p.no_new_privs = true;
    let r = entry(&mut p).expect("the filter with no_new_privs");
    assert_eq!((field(r.line.trim_end(), "clone3"), field(r.line.trim_end(), "io_uring")), ("-38", "-1"), "{r:?}");
    assert!(r.status.iter().any(|l| l == "NoNewPrivs:\t1"), "{:?}", r.status);
    holds_the_passes_alone(r.line.trim_end());
    let _ = std::fs::remove_dir_all(d);
}

/// The chroot rung (root alone: a caller with no capability has no
/// `chroot`) passes no other descriptor of the caller either.
fn the_chroot_rung_passes_no_other_descriptor() {
    if !nobody::is_root() {
        return;
    }
    let host = Host::new("chroot");
    let d = image_dir("chroot");
    let root = RootDir::open(d.to_str().expect("a UTF-8 path")).expect("the root");
    let mut p = plan(host.argv(), Net::Host, false, false);
    let r = run(&mut p, 0, |p| spawn(&root, p, &mut std::io::sink())).expect("the chroot rung");
    holds_the_passes_alone(r.line.trim_end());
    assert_eq!(r.code, 0, "{r:?}");
    let _ = std::fs::remove_dir_all(d);
}

/// A join of a run whose network namespace this caller cannot read (pid 1
/// of the host, as a caller that is not root) is refused with the cause,
/// before the fork: no join that misses the namespace, and no fallback to
/// the network of the caller. Root reads each link: the run as uid 65534
/// tests it.
fn a_join_that_cannot_read_the_namespaces_of_the_run_is_refused() {
    if nobody::is_root() || std::fs::metadata("/proc/1/ns/net").is_ok() {
        return;
    }
    let d = image_dir("unread");
    let root = RootDir::open(d.to_str().expect("a UTF-8 path")).expect("the root");
    let pidfd = k::pidfd_open(1).expect("a pidfd of pid 1");
    let argv = [image::GUEST_EXE, PROBE, "1", "none"].map(String::from).to_vec();
    let mut fell = Vec::new();
    let r = spawn_joined(&root, &plan(argv, Net::Host, false, false), pidfd, &mut fell);
    let _ = k::close(pidfd);
    let e = match r {
        Ok(c) => panic!("the join ran (exit {:?}): {}", c.wait(), String::from_utf8_lossy(&fell)),
        Err(e) => e.to_string(),
    };
    let want = "the join cannot tell whether the run has a network namespace of its own: /proc/1/ns/net";
    assert!(e.contains(want), "{e}");
    assert!(fell.is_empty(), "{}", String::from_utf8_lossy(&fell));
    let _ = std::fs::remove_dir_all(d);
}
