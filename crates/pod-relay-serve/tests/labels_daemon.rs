//! Labelled pairs at the program `podrelay`, with the client of `pod-relay`
//! over TLS: a node and an operator, each a process of its own, a revoke while
//! bytes go, a restart with and with no state, a rotated and a replaced
//! secret, and a state that takes no write.
//!
//! A child runs the test [`child`] of this same file, by its environment. Its
//! output has the lines of the test runner before the mark [`MARK`]; the
//! bytes after it are the session's.
#![cfg(all(unix, feature = "cli"))]

mod relays_harness;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use pod_relay::Context;
use pod_relay::pair::label::{self, Asking, OwnerToken};
use pod_relay::pair::{self, OperatorPart, Pair, PairContext, PairError, given};
use pod_relay::relay::Relay;
use pod_relay::reverse::several::{Config, Place, Several};
use pod_relay::reverse::{self, NodeConfig, OperatorLimits, Wire};
use pod_ws::Trust;
use relays_harness::reverse_harness::{context, echo, pattern};
use relays_harness::{LIMIT, MIB, layer, sessions};

const ROLE: &str = "POD_LABELS_TEST_ROLE";
const FILE: &str = "POD_LABELS_TEST_FILE";
const ROOTS: &str = "POD_LABELS_TEST_ROOTS";
const MARK: &[u8] = b"\nthe bytes begin\n";
const NAME: &str = "labels.test";
/// The exit of an operator whose session ended by the relay's word.
const ENDED: i32 = 69;

/// A daemon with its files.
struct Podrelay {
    dir: PathBuf,
    port: u16,
    state: bool,
    child: Option<Child>,
}

impl Podrelay {
    fn new(tag: &str, state: bool) -> Podrelay {
        let dir = pod_testkit::scratch::dir(&format!("labels-{tag}"));
        std::fs::create_dir_all(&dir).unwrap();
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
        let mut params = rcgen::CertificateParams::new(vec![NAME.to_string()]).unwrap();
        params.subject_alt_names.push(rcgen::SanType::IpAddress([127, 0, 0, 1].into()));
        let cert = params.self_signed(&key).unwrap();
        std::fs::write(dir.join("cert"), cert.pem()).unwrap();
        private(&dir.join("key"), &key.serialize_pem());
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let mut relay = Podrelay { dir, port, state, child: None };
        relay.start(&["one"]);
        relay
    }

    /// Start it with `secrets`, the current one first.
    fn start(&mut self, secrets: &[&str]) {
        self.stop();
        let lines: Vec<String> = secrets.iter().map(|s| format!("test-daemon-secret-0123456789abcdef-{s}")).collect();
        private(&self.dir.join("secret"), &lines.join("\n"));
        let mut command = Command::new(env!("CARGO_BIN_EXE_podrelay"));
        command.args(["serve", "--name", NAME, "--no-cover", "--http", "off", "--stun", "off", "--qad", "off"]);
        command.arg("--https").arg(format!("127.0.0.1:{}", self.port));
        for (flag, file) in [("--cert", "cert"), ("--key", "key"), ("--forward-secret", "secret")] {
            command.arg(flag).arg(self.dir.join(file));
        }
        if self.state {
            command.arg("--state").arg(self.dir.join("state"));
        }
        self.child = Some(command.stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("podrelay"));
        let until = Instant::now() + pod_testkit::host::scaled(LIMIT);
        while std::net::TcpStream::connect(("127.0.0.1", self.port)).is_err() {
            assert!(Instant::now() < until, "podrelay does not listen");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn relay(&self) -> Relay {
        Relay { host: "127.0.0.1".into(), port: self.port }
    }

    fn trust(&self) -> Trust {
        Trust::File(self.dir.join("cert"))
    }

    /// A child of this test with the file `file`, whose session's bytes come
    /// after the mark.
    fn child(&self, role: &str, file: &Path) -> Child {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args(["--exact", "child", "--ignored", "--nocapture", "--test-threads=1"]);
        command.env(ROLE, role).env(FILE, file).env(ROOTS, self.dir.join("cert"));
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().expect("a child")
    }

    /// A node of `pair` in a process of its own, once it is online: it gets
    /// the node's part of the pair alone.
    fn node(&self, pair: &Pair) -> Ended {
        let file = self.dir.join(format!("{}.node", pair.name));
        given::write_node_file(&file, pair).unwrap();
        let mut child = Ended(self.child("node", &file));
        let mut out = after_mark(&mut child.0);
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        assert_eq!(line, "online\n");
        child
    }

    fn operator(&self, pair: &Pair) -> Ended {
        let file = self.dir.join(format!("{}.operator", pair.name));
        // A new file each time: the writer replaces none.
        let _ = std::fs::remove_file(&file);
        pair::write_operator_file(&file, pair).unwrap();
        Ended(self.child("operator", &file))
    }
}

impl Drop for Podrelay {
    fn drop(&mut self) {
        self.stop();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A child that ends with its test.
struct Ended(Child);

impl Ended {
    fn code(&mut self) -> Option<i32> {
        let until = Instant::now() + pod_testkit::host::scaled(LIMIT);
        while Instant::now() < until {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status.code();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the child does not end");
    }
}

impl Drop for Ended {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn private(path: &Path, text: &str) {
    pod_core::files::replace_private(path, text.as_bytes(), 0o600, false).expect("a private file");
}

/// The output of `child` after the mark.
fn after_mark(child: &mut Child) -> BufReader<std::process::ChildStdout> {
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut seen = Vec::new();
    while !seen.ends_with(MARK) {
        let mut byte = [0u8];
        out.read_exact(&mut byte).unwrap_or_else(|e| panic!("{e}: {:?}", String::from_utf8_lossy(&seen)));
        seen.push(byte[0]);
    }
    out
}

/// The body of a node's process and of an operator's; no test by itself.
#[test]
#[ignore = "a process of the other tests"]
fn child() {
    let Ok(role) = std::env::var(ROLE) else { return };
    let file = PathBuf::from(std::env::var_os(FILE).unwrap());
    let trust = Trust::File(std::env::var_os(ROOTS).unwrap().into());
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let code = runtime.block_on(async {
        match role.as_str() {
            "node" => run_node(given::read_node_file(&file).unwrap(), trust).await,
            _ => run_operator(pair::read_operator_file(&file).unwrap(), trust).await,
        }
    });
    // Before the runner writes a line behind the bytes.
    std::process::exit(code);
}

async fn run_node(pair: Pair, trust: Trust) -> i32 {
    let ctx = context();
    let steps = reverse::Steps::new(|step| {
        if step == reverse::Step::Up {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(MARK).and_then(|()| out.write_all(b"online\n")).and_then(|()| out.flush());
        }
    });
    let mut config = NodeConfig {
        pair,
        label: None,
        trust: &trust,
        ctx: &ctx,
        timeout: LIMIT,
        settings: reverse::Settings { steps, ..Default::default() },
        repair: None,
        wire: Wire::Tls,
        say: None,
    };
    let exit =
        Box::pin(reverse::run(&mut config, Arc::new(sessions(echo(Arc::default()))), std::future::pending())).await;
    match exit {
        reverse::Exit::PairStopped | reverse::Exit::Forbidden(_) => 77,
        _ => 1,
    }
}

async fn run_operator(part: OperatorPart, trust: Trust) -> i32 {
    let places = vec![Place::from(part)];
    let config =
        Config { places, trust, ctx: context(), timeout: LIMIT, limits: OperatorLimits::default(), wire: Wire::Tls };
    let several = Several::new(config).unwrap();
    let settings = pod_session::Settings { half_close: true, ..layer() };
    let Ok(session) = several.start(settings).await else { return ENDED };
    {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(MARK).and_then(|()| out.flush());
    }
    let io = tokio::io::join(tokio::io::stdin(), tokio::io::stdout());
    match session.carry(io, |_| {}).await {
        pod_session::client::Outcome::Layer(ended)
            if matches!(ended.end, pod_session::End::LocalEnd | pod_session::End::Closed(_)) =>
        {
            0
        }
        _ => ENDED,
    }
}

struct Client {
    ctx: Context,
    relay: Relay,
    trust: Trust,
}

impl Client {
    fn of(daemon: &Podrelay) -> Client {
        Client { ctx: context(), relay: daemon.relay(), trust: daemon.trust() }
    }

    fn at(&self) -> PairContext<'_> {
        PairContext { ctx: &self.ctx, relay: &self.relay, trust: &self.trust, timeout: LIMIT }
    }

    async fn owner(&self) -> OwnerToken {
        label::owner_token(&self.at(), None, None, false).await.expect("a token of an owner")
    }

    async fn pair(&self, owner: &OwnerToken, name: &str) -> Pair {
        let asking = Asking { label: Some((owner, name)), life: Some(Duration::from_secs(3600)), ..Default::default() };
        label::create(&self.at(), &asking).await.expect("a labelled pair")
    }

    async fn count(&self, owner: &OwnerToken, name: &str) -> usize {
        label::list(&self.at(), owner, name).await.expect("a list").len()
    }
}

/// Bytes through the processes of an operator and of a node and back, then the
/// end of the input: each byte in order, and exit 0.
#[tokio::test(flavor = "multi_thread")]
async fn the_bytes_of_two_processes_are_whole_and_a_revoke_ends_them() {
    pod_testkit::need_loopback!();
    let daemon = Podrelay::new("bytes", false);
    let client = Client::of(&daemon);
    let owner = client.owner().await;
    let (pair, other) = (client.pair(&owner, "lease-1").await, client.pair(&owner, "lease-2").await);
    let (mut node, mut stays) = (daemon.node(&pair), daemon.node(&other));
    let rows = label::list(&client.at(), &owner, "lease-1").await.unwrap();
    assert!(rows.len() == 1 && rows[0].online && rows[0].fixed && rows[0].expires == pair.expires_ms, "{rows:?}");

    let mut operator = daemon.operator(&pair);
    let (mut input, mut output) = (operator.0.stdin.take().unwrap(), after_mark(&mut operator.0));
    let sent = pattern(16 * MIB, 5);
    let all = sent.clone();
    let writer = std::thread::spawn(move || input.write_all(&all).map(|()| drop(input)));
    let mut back = Vec::new();
    output.read_to_end(&mut back).unwrap();
    writer.join().unwrap().unwrap();
    assert!(back == sent, "{} bytes came back of {}", back.len(), sent.len());
    assert_eq!(operator.code(), Some(0));

    // A revoke while an operator holds a session with bytes on their way.
    let mut operator = daemon.operator(&pair);
    let (mut input, mut output) = (operator.0.stdin.take().unwrap(), after_mark(&mut operator.0));
    let writer = std::thread::spawn(move || while input.write_all(&[7u8; 65536]).is_ok() {});
    output.read_exact(&mut vec![0u8; MIB]).unwrap();
    let counted = label::labels(&client.at(), &owner).await.unwrap();
    assert_eq!((counted.len(), counted[0].sessions, counted[1].online), (2, 1, 1), "{counted:?}");
    let done = label::revoke(&client.at(), &owner, "lease-1").await.unwrap();
    assert_eq!((done.pairs, done.nodes, done.sessions), (1, 1, 1));
    let _ = std::io::copy(&mut output, &mut std::io::sink());
    assert_eq!(operator.code(), Some(ENDED), "the operator does not wait for a resume");
    assert_eq!(node.code(), Some(77));
    writer.join().unwrap();
    assert!(stays.0.try_wait().unwrap().is_none(), "the node of the other label runs");
    assert_eq!(client.count(&owner, "lease-2").await, 1);
}

/// A restart with a state keeps the labels, their nodes come back and the
/// token opens; a rotated secret keeps it too, a new one alone does not. A
/// restart with no state has no pair.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_keeps_the_labels_where_there_is_a_state() {
    pod_testkit::need_loopback!();
    let mut daemon = Podrelay::new("restart", true);
    let client = Client::of(&daemon);
    let owner = client.owner().await;
    let (kept, gone) = (client.pair(&owner, "kept").await, client.pair(&owner, "gone").await);
    let mut node = daemon.node(&kept);
    let ended = label::owner_token(&client.at(), Some(&owner), None, true).await.unwrap();
    label::revoke(&client.at(), &ended, "gone").await.unwrap();
    daemon.start(&["two", "one"]);
    let online = async {
        while !label::list(&client.at(), &ended, "kept").await.expect("the label")[0].online {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(2 * LIMIT, online).await.expect("the node comes back");
    assert!(node.0.try_wait().unwrap().is_none());
    assert_eq!(client.count(&ended, "gone").await, 0, "no restart brings a revoked pair back");
    assert!(matches!(pair::status(&client.at(), &OperatorPart::of(&gone)).await, Err(PairError::Forbidden { .. })));
    // The tokens that the owner ended stay ended.
    let old = label::labels(&client.at(), &owner).await.unwrap_err();
    assert!(old.to_string().contains("owner token ended by its owner"), "{old}");
    // The renewed one is of the new secret, which then stands alone.
    let next = label::owner_token(&client.at(), Some(&ended), None, false).await.unwrap();
    assert_eq!(next.owner, owner.owner);
    daemon.start(&["two"]);
    assert_eq!(client.count(&next, "kept").await, 1);
    let lost = label::list(&client.at(), &ended, "kept").await.unwrap_err();
    assert!(matches!(lost, PairError::OwnerRefused { .. }), "{lost}");
    // The pair does not depend on the secret: its stop token works.
    assert!(pair::stop(&client.at(), &kept).await.is_ok());
    assert_eq!(client.count(&next, "kept").await, 0);

    let mut bare = Podrelay::new("bare", false);
    let client = Client::of(&bare);
    let owner = client.owner().await;
    let mut node = bare.node(&client.pair(&owner, "l").await);
    bare.start(&["one"]);
    assert_eq!(client.count(&owner, "l").await, 0, "the token is good, and the pair is gone");
    assert_eq!(node.code(), Some(77));
}

/// A state that takes no write: a revoke and a stop say so, and the same request
/// again writes it; the tokens of an owner do not end.
#[tokio::test(flavor = "multi_thread")]
async fn a_state_that_takes_no_write_is_said() {
    use std::os::unix::fs::PermissionsExt as _;
    pod_testkit::need_loopback!();
    let mut daemon = Podrelay::new("full", true);
    let client = Client::of(&daemon);
    let owner = client.owner().await;
    client.pair(&owner, "l").await;
    let one = client.pair(&owner, "one").await;
    let state = daemon.dir.join("state");
    let allow = |mode| std::fs::set_permissions(&state, std::fs::Permissions::from_mode(mode)).unwrap();
    allow(0o500);
    if std::fs::write(state.join("probe"), b"x").is_ok() {
        allow(0o700);
        eprintln!("skipped: this user writes everywhere");
        return;
    }
    let failed = label::revoke(&client.at(), &owner, "l").await.unwrap_err();
    assert!(failed.to_string().contains("a restart can bring them back"), "{failed}");
    let failed = label::owner_token(&client.at(), Some(&owner), None, true).await.unwrap_err();
    assert!(failed.to_string().contains("no token ended"), "{failed}");
    assert_eq!(client.count(&owner, "l").await, 0, "ended here, and the token opens");
    for _ in 0..2 {
        let failed = pair::stop(&client.at(), &one).await.unwrap_err();
        assert!(matches!(failed, PairError::NotKept { .. }), "{failed}");
        assert!(failed.to_string().contains("a restart can bring it back"), "{failed}");
    }
    allow(0o700);
    assert!(pair::stop(&client.at(), &one).await.is_ok(), "the same stop writes it");
    assert!(matches!(pair::stop(&client.at(), &one).await, Err(PairError::Forbidden { .. })));
    daemon.start(&["one"]);
    assert_eq!(client.count(&owner, "one").await, 0);
    assert_eq!(label::revoke(&client.at(), &owner, "l").await.unwrap().pairs, 0);
    daemon.start(&["one"]);
    assert_eq!(client.count(&owner, "l").await, 0);
}

/// The token goes into a private file and comes back; it goes to its relay
/// alone.
#[tokio::test]
async fn an_owners_file_is_private_and_of_one_relay() {
    use std::os::unix::fs::PermissionsExt as _;
    pod_testkit::need_loopback!();
    let daemon = Podrelay::new("file", false);
    let client = Client::of(&daemon);
    let life = Some(Duration::from_secs(120));
    let owner = label::owner_token(&client.at(), None, life, false).await.unwrap();
    let file = daemon.dir.join("owner");
    owner.write_file(&file).unwrap();
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    let read = OwnerToken::read_file(&file).unwrap();
    assert_eq!((read.token(), read.expires_ms), (owner.token(), owner.expires_ms));
    assert!(!format!("{read:?}").contains(owner.token()));
    let next = label::owner_token(&client.at(), Some(&read), None, false).await.unwrap();
    next.write_file(&file).unwrap();
    assert_eq!(OwnerToken::read_file(&file).unwrap().token(), next.token(), "in the place of the one before");
    let other = Relay { host: "other.test".into(), port: 443 };
    let at = PairContext { relay: &other, ..client.at() };
    assert!(matches!(label::labels(&at, &next).await, Err(PairError::BadLabel(_))), "no request goes out");
}
