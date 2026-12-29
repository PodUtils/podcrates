//! Three network namespaces: the node's, the client's, and between them the one
//! of the servers, with an address for the relay and one for DERP. A cut is a
//! rule of iptables that drops each packet of an address, with no reset.

use std::net::SocketAddr;
use std::os::fd::AsRawFd;
use std::process::Command;
use std::sync::Arc;

use pod_derp::standin::StandIn;
use pod_relay::pair::{self, OperatorPart};
use pod_relay::relay::Relay;
use pod_relay::reverse::Wire;
use pod_relay_serve::ssh::{self, Ssh};
use pod_ws::Trust;
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::oneshot;
use tokio_rustls::TlsAcceptor;

use super::run::{Rig, Way};
use super::{at, serve_derp, tcp};

const SPACES: [&str; 3] = ["ways-servers", "ways-node", "ways-client"];
const PORTS: [u16; 2] = [7443, 7444];

/// Run a command, whose failure fails the test.
fn sh(line: &str) {
    let out = Command::new("sh").args(["-c", line]).output().expect("sh");
    assert!(out.status.success(), "{line}: {}", String::from_utf8_lossy(&out.stderr));
}

/// The namespaces and the threads in them, until its drop.
pub struct Net(Vec<oneshot::Sender<()>>);

impl Drop for Net {
    fn drop(&mut self) {
        self.0.clear();
        for space in SPACES {
            let _ = Command::new("ip").args(["netns", "del", space]).output();
        }
    }
}

impl Net {
    /// A runtime whose threads, and so whose sockets, are in `space`.
    async fn runtime(&mut self, space: &'static str) -> Handle {
        let ((stop, stopped), (tell, handle)) = (oneshot::channel::<()>(), oneshot::channel());
        self.0.push(stop);
        std::thread::spawn(move || {
            let file = std::fs::File::open(format!("/var/run/netns/{space}")).expect("the namespace");
            // SAFETY: `file` is open for the call, which changes this thread alone.
            let entered = unsafe { libc::setns(file.as_raw_fd(), libc::CLONE_NEWNET) };
            assert_eq!(entered, 0, "{space}: {}", std::io::Error::last_os_error());
            let mut builder = tokio::runtime::Builder::new_multi_thread();
            let runtime = builder.worker_threads(2).enable_all().build().expect("a runtime");
            tell.send(runtime.handle().clone()).expect("the test runs");
            let _ = runtime.block_on(stopped);
            runtime.shutdown_background();
        });
        handle.await.expect("the runtime")
    }
}

/// The address of a way: of the relay, then of DERP.
fn address(six: bool, way: usize) -> String {
    if six { format!("fd77::{}", way + 1) } else { format!("10.77.0.{}", way + 1) }
}

/// The two ends of the path between the servers and the end `n`.
fn path(space: &str, n: u8) {
    let servers = SPACES[0];
    sh(&format!(
        "ip -n {servers} link add v{n} type veth peer name eth0 netns {space} && \
         ip -n {servers} addr add 10.77.{n}.1/24 dev v{n} && ip -n {space} addr add 10.77.{n}.2/24 dev eth0 && \
         ip -n {servers} addr add fd77:{n}::1/64 dev v{n} nodad && ip -n {space} addr add fd77:{n}::2/64 dev eth0 nodad && \
         ip -n {servers} link set v{n} up && ip -n {space} link set eth0 up && ip -n {space} link set lo up && \
         ip -n {space} route add default via 10.77.{n}.1 && ip -n {space} -6 route add default via fd77:{n}::1"
    ));
}

/// Drop each packet of `way`, or let it pass again.
fn cut(six: bool, way: Way, silent: bool) {
    let (n, servers) = (usize::from(way == Way::Derp), SPACES[0]);
    let (tables, addr, act) =
        (if six { "ip6tables" } else { "iptables" }, address(six, n), if silent { "-I" } else { "-D" });
    sh(&format!(
        "ip netns exec {servers} {tables} -w {act} INPUT -d {addr} -j DROP && \
         ip netns exec {servers} {tables} -w {act} OUTPUT -s {addr} -j DROP"
    ));
    // The proof: a new dial of each end gets no answer, and no reset.
    for space in &SPACES[1..] {
        let dial = format!("ip netns exec {space} timeout 1 bash -c 'exec 3<>/dev/tcp/{addr}/{}'", PORTS[n]);
        let code = Command::new("sh").args(["-c", &dial]).output().expect("sh").status.code();
        assert_eq!(code, Some(if silent { 124 } else { 0 }), "a dial of {way:?} from {space}, silent: {silent}");
    }
}

/// The relay over TLS and the stand-in DERP server, each at its address.
async fn servers(six: bool, tls: Arc<rustls::ServerConfig>, road: Arc<Ssh>) {
    let bind = |n: usize| SocketAddr::new(address(six, n).parse().expect("an address"), PORTS[n]);
    let (relay, derp) = (TcpListener::bind(bind(0)).await, TcpListener::bind(bind(1)).await);
    tokio::spawn(serve_derp(derp.expect("the port of DERP"), StandIn::new(0)));
    let (relay, tls) = (relay.expect("the port of the relay"), TlsAcceptor::from(tls));
    tokio::spawn(async move {
        while let Ok((tcp, peer)) = relay.accept().await {
            ssh::dial::bound(&tcp);
            let (tls, road) = (tls.clone(), road.clone());
            tokio::spawn(async move {
                if let Ok(stream) = tls.accept(tcp).await {
                    ssh::request::serve_connection(stream, road, None, Some(peer.ip())).await;
                }
            });
        }
    });
}

/// Both ways over real paths. As root.
pub async fn rig(six: bool) -> (Net, Rig) {
    let mut net = Net(Vec::new());
    for space in SPACES {
        let _ = Command::new("ip").args(["netns", "del", space]).output();
        sh(&format!("ip netns add {space}"));
    }
    let of = SPACES[0];
    sh(&format!("ip -n {of} link set lo up"));
    for (n, v4, v6) in [(0, address(false, 0), address(true, 0)), (1, address(false, 1), address(true, 1))] {
        sh(&format!("ip -n {of} addr add {v4}/32 dev lo && ip -n {of} addr add {v6}/128 dev lo nodad # {n}"));
    }
    path(SPACES[1], 1);
    path(SPACES[2], 2);
    let on = net.runtime(of).await;
    let (node, client) = (net.runtime(SPACES[1]).await, net.runtime(SPACES[2]).await);

    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("a key");
    let host = address(six, 0);
    let mut params = rcgen::CertificateParams::new(Vec::new()).expect("a certificate");
    params.subject_alt_names.push(rcgen::SanType::IpAddress(host.parse().expect("an address")));
    let cert = params.self_signed(&key).expect("a certificate");
    let file = std::env::temp_dir().join(format!("ways-roads-{}-{six}.pem", std::process::id()));
    std::fs::write(&file, cert.pem()).expect("the file of the certificate");
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let tls = rustls::ServerConfig::builder_with_provider(provider).with_safe_default_protocol_versions();
    let tls = tls.expect("versions").with_no_client_auth();
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into());
    let tls = Arc::new(tls.with_single_cert(vec![cert.der().clone()], key).expect("the certificate"));

    let road = Arc::new(Ssh::new(Vec::new(), Arc::new(pod_core::NoEvents)).expect("random bytes"));
    let made = road.pairs.make(ssh::now_ms()).expect("a pair");
    on.spawn(servers(six, tls, road)).await.expect("the servers");
    let body = serde_json::json!({
        "name": made.name, "node_token": made.node, "connect_token": made.connect,
        "stop_token": made.stop, "expires": made.expires_ms,
    });
    let relay = Relay { host, port: PORTS[0] };
    let pair = pair::parse(&relay, body.to_string().as_bytes(), ssh::now_ms() as i64).expect("the pair");
    let to = SocketAddr::new(address(six, 1).parse().expect("an address"), PORTS[1]).to_string();
    let paths = at(Wire::Tls, Trust::File(file), tcp(to));
    let parts = [(); 3].map(|()| OperatorPart::of(&pair));
    let silent = Arc::new(move |way, silent| cut(six, way, silent));
    (net, Rig { node, client, pair, parts, paths, silent })
}
