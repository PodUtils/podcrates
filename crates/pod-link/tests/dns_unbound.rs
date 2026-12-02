//! The DNS carrier through `unbound` (T-1169, PodUtils/podssh#349): a
//! resolver that podcrates did not write, with its default settings, on the
//! loopback. By default it minimises the query names (RFC 9156) with
//! queries of type A, sends a query again when the answer is late, and
//! keeps answers and failures in its cache: the stand-ins of
//! `tests/dns_resolver.rs` do none of these.
//!
//! The settings that differ from the defaults are the ones that a test on
//! the loopback needs: the port, no change of user and no chroot, the files
//! in a scratch directory, the log on the standard error,
//! `do-not-query-localhost: no` (the listener is on 127.0.0.1) and the stub
//! zone of the carrier. The zone is under `example.`: `test.` is a local
//! zone of unbound by default, and it answers NXDOMAIN.
//!
//! unbound is the program `POD_LINK_TEST_UNBOUND_BIN`, else `unbound` on
//! the path. A host with neither skips each test with the reason, unless
//! `POD_LINK_TEST_UNBOUND=required`, which `scripts/ci/unbound-tests.sh`
//! sets with the pinned package.

#![cfg(feature = "dns")]

mod common;

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use common::dns::{carrier, cross, dial_via, relay, resolver_arq};
use common::tcp::id;
use pod_link::BoxIo;
use pod_link::dns::{Dns, DnsListener};

/// The zone of the carrier, out of the local zones of unbound.
const ZONE: &str = "l.pod-link.example";

/// The type A of a query: unbound asks each minimised name with it.
const TYPE_A: u16 = 1;

/// `POD_LINK_TEST_UNBOUND=required`: a skip is a failure.
fn required() -> bool {
    std::env::var("POD_LINK_TEST_UNBOUND").is_ok_and(|v| v == "required")
}

/// The program of unbound that this host has.
fn program() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("POD_LINK_TEST_UNBOUND_BIN").filter(|n| !n.is_empty()) {
        return Some(PathBuf::from(named)).filter(|p| p.is_file());
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|dir| dir.join("unbound")).find(|p| p.is_file())
}

/// unbound on 127.0.0.1, with the stub zone [`ZONE`] at `server`.
struct Unbound {
    port: u16,
    child: Child,
    dir: PathBuf,
}

impl Unbound {
    /// unbound started, or `None` when this host has none.
    fn start(server: std::net::SocketAddr) -> Option<Unbound> {
        let Some(program) = program() else {
            let why = "no unbound here (set POD_LINK_TEST_UNBOUND_BIN, or put unbound on the path)";
            assert!(!required(), "POD_LINK_TEST_UNBOUND=required: {why}");
            eprintln!("did not run: {why}");
            return None;
        };
        let dir = common::scratch("unbound");
        let started = pod_testkit::listener::start(common::limit(), |port| {
            let conf = format!(
                "server:\n  interface: 127.0.0.1\n  port: {port}\n  username: \"\"\n  chroot: \"\"\n  \
                 directory: \"{dir}\"\n  pidfile: \"{dir}/unbound.pid\"\n  use-syslog: no\n  logfile: \"\"\n  \
                 do-not-query-localhost: no\nstub-zone:\n  name: \"{ZONE}\"\n  stub-addr: {ip}@{server_port}\n",
                dir = dir.display(),
                ip = server.ip(),
                server_port = server.port(),
            );
            std::fs::write(dir.join("unbound.conf"), conf).unwrap();
            Command::new(&program)
                .arg("-d")
                .arg("-c")
                .arg(dir.join("unbound.conf"))
                .current_dir(&dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(std::fs::File::create(dir.join("unbound.err")).unwrap())
                .spawn()
                .expect("unbound starts")
        });
        match started {
            Ok((child, port)) => Some(Unbound { port, child, dir }),
            Err(why) => {
                panic!("unbound: {why}: {}", std::fs::read_to_string(dir.join("unbound.err")).unwrap_or_default())
            }
        }
    }

    fn addr(&self) -> std::net::SocketAddr {
        ([127, 0, 0, 1], self.port).into()
    }

    /// What unbound wrote, for a message.
    fn said(&self) -> String {
        std::fs::read_to_string(self.dir.join("unbound.err")).unwrap_or_default()
    }
}

impl Drop for Unbound {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A carrier of the identity `n` under [`ZONE`], with the ARQ of a link
/// through a resolver.
fn under_zone(n: u8, clients: &[u8]) -> Dns {
    let keys: Vec<_> = clients.iter().map(|c| id(*c).public()).collect();
    let mut dns = carrier(n, &keys).zone(ZONE);
    dns.arq = resolver_arq();
    dns
}

/// The dial address of the listener of the identity 1 under [`ZONE`].
fn address() -> String {
    format!("{}@{ZONE}", id(1).public().hex())
}

/// The type of the question of the query `msg`.
fn query_type(msg: &[u8]) -> u16 {
    let mut at = 12;
    while msg[at] != 0 {
        at += 1 + usize::from(msg[at]);
    }
    u16::from_be_bytes([msg[at + 1], msg[at + 2]])
}

/// One link through unbound: the dialer asks unbound, which asks the
/// listener through `door`.
async fn link(door: &mut DnsListener, unbound: &Unbound) -> (BoxIo, BoxIo) {
    dial_via(door, under_zone(2, &[]).to(unbound.addr()), &address()).await
}

/// Two links in turn through one unbound with its defaults, each with data
/// both ways, whole and in order. unbound asks the listener for the
/// minimised names with type A, and the listener answers each one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn links_through_unbound_with_its_defaults_carry_data_both_ways() {
    pod_testkit::need_loopback!();
    let mut door = under_zone(1, &[2]).bind("127.0.0.1:0".parse().unwrap()).await.expect("bind on the loopback");
    let (front, kept) = relay(door.local_addr()).await;
    let Some(unbound) = Unbound::start(front) else { return };

    let (near, far) = link(&mut door, &unbound).await;
    cross(near, far, 32 << 10).await;
    println!("unbound: a link carried 32 KiB each way");

    let (near, far) = link(&mut door, &unbound).await;
    cross(near, far, 8 << 10).await;
    println!("unbound: a second link through the same resolver carried 8 KiB each way");

    let queries = kept.lock().unwrap().clone();
    let minimised = queries.iter().filter(|q| query_type(q) == TYPE_A).count();
    assert!(minimised > 0, "unbound sent no query of type A: {} queries; {}", queries.len(), unbound.said());
    println!("unbound: the listener answered the queries of the minimised names");
}
