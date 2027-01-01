use std::net::SocketAddr;
use std::sync::Mutex;

use pod_proxy::ProxyChoice;
use pod_proxy::env::Environment;
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;

use super::*;
use crate::testing::{Dir, Host, Served, TOKEN, client, login, route, settings, soon, way};

/// The name of a server that no resolver of the host knows.
const NAME: &str = "portal.test";

/// A certificate for [`NAME`] that nobody else signed, and its key.
fn certificate() -> (rcgen::Certificate, rcgen::KeyPair) {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    (rcgen::CertificateParams::new([NAME.to_string()]).unwrap().self_signed(&key).unwrap(), key)
}

/// TLS in front of the server at `to`, for [`NAME`]: its address, and the
/// protocol that each client offered.
async fn tls(dir: &Dir, to: SocketAddr) -> (SocketAddr, Arc<Mutex<Vec<Option<Vec<u8>>>>>) {
    let (certificate, key) = certificate();
    dir.file("ca.pem", &certificate.pem());
    let key = rustls::pki_types::PrivateKeyDer::try_from(key.serialize_der()).unwrap();
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let config = rustls::ServerConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap();
    let mut config = config.with_no_client_auth().with_single_cert(vec![certificate.der().clone()], key).unwrap();
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    let (acceptor, offered) = (TlsAcceptor::from(Arc::new(config)), Arc::new(Mutex::new(Vec::new())));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (at, seen) = (listener.local_addr().unwrap(), offered.clone());
    tokio::spawn(async move {
        while let Ok((near, _)) = listener.accept().await {
            let (acceptor, seen) = (acceptor.clone(), seen.clone());
            tokio::spawn(async move {
                let Ok(mut near) = acceptor.accept(near).await else { return };
                seen.lock().unwrap().push(near.get_ref().1.alpn_protocol().map(<[u8]>::to_vec));
                let mut far = TcpStream::connect(to).await.unwrap();
                let _ = tokio::io::copy_bidirectional(&mut near, &mut far).await;
            });
        }
    });
    (at, offered)
}

/// A proxy that takes CONNECT for [`NAME`] alone, and goes to `to`: its URL and
/// each target that a client asked for. It wants a user and a password.
async fn proxy(to: SocketAddr) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (at, asked) = (listener.local_addr().unwrap(), Arc::new(Mutex::new(Vec::new())));
    let seen = asked.clone();
    tokio::spawn(async move {
        while let Ok((near, _)) = listener.accept().await {
            let mut near = BufReader::new(near);
            let mut line = String::new();
            let mut head = Vec::new();
            while near.read_line(&mut line).await.unwrap() > 2 {
                head.push(std::mem::take(&mut line));
            }
            let head = head.concat();
            seen.lock().unwrap().push(head.split(' ').nth(1).unwrap().to_string());
            assert!(!head.contains(TOKEN), "the proxy got the token");
            // user:made-up-word
            if !head.contains("Proxy-Authorization: Basic dXNlcjptYWRlLXVwLXdvcmQ=\r\n") {
                near.write_all(b"HTTP/1.1 407 Who\r\nContent-Length: 0\r\n\r\n").await.unwrap();
                continue;
            }
            near.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
            tokio::spawn(async move {
                let mut far = TcpStream::connect(to).await.unwrap();
                let _ = tokio::io::copy_bidirectional(&mut near, &mut far).await;
            });
        }
    });
    (at.to_string(), asked)
}

fn at(dir: &Dir, json: &str, choice: ProxyChoice) -> (Target, crate::testing::Told) {
    let config = Config::parse(json.as_bytes(), &dir.0).unwrap();
    let (route, told) = route();
    (Target::new(Arc::new(config), "vm", Route { way: way(choice), ..route }).unwrap(), told)
}

/// `HTTPS_PROXY`, CONNECT with the name, TLS with the CA file of the config, no
/// HTTP/2, and the `Origin`.
#[tokio::test]
async fn a_login_goes_through_the_proxy_of_the_environment_and_tls() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("proxy"), Host::new().await);
    let origin = "https://portal.test".to_string();
    let served = Served::new(pod_portal::Settings { origins: vec![origin], ..settings(host.at) }).await;
    let (front, offered) = tls(&dir, served.at).await;
    let (proxy, asked) = proxy(front).await;
    dir.file("token", TOKEN);
    let through = |word: &str| {
        let url = format!("http://user:{word}@{proxy}");
        ProxyChoice::FromEnvironment(Environment::read(&|name| (name == "HTTPS_PROXY").then(|| url.clone().into())))
    };
    let json =
        |more: &str| format!(r#"{{"url": "wss://{NAME}/ws", "headers": {{"X-Token": {{"file": "token"}}}}{more}}}"#);
    let with = r#", "origin": "https://portal.test", "ca_file": "ca.pem""#;
    let (target, told) = at(&dir, &json(with), through("made-up-word"));
    login(&mut target.open().await.unwrap()).await;
    assert!(told.text().contains(&format!("dial.proxy vm: through the proxy http://{proxy}\n")), "{}", told.text());
    assert!(!format!("{} {target:?} {:?}", told.text(), target.0.route).contains("made-up"), "{}", told.text());
    assert_eq!(*asked.lock().unwrap(), [format!("{NAME}:443")]);
    assert_eq!(*offered.lock().unwrap(), [Some(b"http/1.1".to_vec())]);

    // With no CA file, the certificate is one that nobody signed.
    let e = at(&dir, &json(""), through("made-up-word")).0.open().await.unwrap_err();
    assert_eq!((e.word(), e.exit_code()), ("tls", 78), "{e}");
    let e = at(&dir, &json(with), through("made-up-other")).0.open().await.unwrap_err();
    assert_eq!((e.word(), e.exit_code(), e.other_way()), ("proxy_refused", 77, true), "{e}");
    assert!(!format!("{e} {e:?}").contains("made-up"), "{e:?}");
    let (target, told) = at(&dir, &json(with), ProxyChoice::Direct);
    let e = target.open().await.unwrap_err();
    assert_eq!((e.word(), e.exit_code()), ("network", 75), "no resolver knows the name: {e}");
    assert!(told.text().contains("through no proxy"), "{}", told.text());
}

/// The CA of a company comes beside the roots of the caller, and does not
/// replace them.
#[tokio::test]
async fn the_ca_file_adds_to_the_roots_of_the_route() {
    let dir = Dir::new("ca");
    dir.file("ca.pem", &certificate().0.pem());
    let (target, _) = at(&dir, r#"{"url": "wss://h/ws", "ca_file": "ca.pem"}"#, ProxyChoice::Direct);
    let tls = target.0.route.way.tls.clone();
    let alone = tls.roots_for(&Trust::Default).unwrap().count;
    assert!(alone > 50, "{alone}");
    let roots = both(&tls, &Trust::Default, &dir.0.join("ca.pem")).unwrap();
    assert_eq!(roots.roots.len(), alone + 1);
    let (target, _) = at(&dir, r#"{"url": "wss://h/ws", "ca_file": "none.pem"}"#, ProxyChoice::Direct);
    let e = target.open().await.unwrap_err();
    assert_eq!((e.word(), e.exit_code()), ("config", 78), "{e}");
}

/// A dial that is given up closes its connection.
#[tokio::test]
async fn a_dial_that_is_dropped_leaves_nothing() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("dropped");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (target, _) = client(&dir, listener.local_addr().unwrap());
    let dial = tokio::spawn(async move { target.open().await.map(drop) });
    let (mut tcp, _) = soon("the dial", listener.accept()).await.unwrap();
    let mut got = vec![0; 4096];
    assert!(soon("the request", tcp.read(&mut got)).await.unwrap() > 0);
    dial.abort();
    assert_eq!(soon("the end", tcp.read(&mut got)).await.unwrap_or(0), 0);
}

#[tokio::test]
async fn a_target_that_is_not_there_is_a_wrong_call() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("target"), Host::new().await);
    let served = Served::new(settings(host.at)).await;
    let (vm, _) = client(&dir, served.at);
    let config = vm.0.config.clone();
    let other = Target::new(config.clone(), "other", route().0).unwrap();
    let e = other.open().await.unwrap_err();
    assert_eq!((e.word(), e.exit_code()), ("unknown_target", 64), "{e}");
    for name in ["", "a/b", "a?b", "../vm", "a b"] {
        let e = Target::new(config.clone(), name, route().0).map(drop).expect_err(name);
        assert_eq!((e.word(), e.exit_code()), ("usage", 64), "{name:?}");
    }
}

/// Nobody listens behind the server: 69. Nobody is at the server: 75.
#[tokio::test]
async fn nobody_there_and_no_network_are_two_codes() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("nobody");
    let gone = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let nobody = gone.local_addr().unwrap();
    drop(gone);
    let served = Served::new(settings(nobody)).await;
    let e = client(&dir, served.at).0.open().await.unwrap_err();
    assert_eq!((e.word(), e.exit_code()), ("refused", 69), "{e}");
    let e = client(&dir, nobody).0.open().await.unwrap_err();
    assert_eq!((e.word(), e.exit_code()), ("network", 75), "{e}");
}

/// A gate that quotes the credential in its refusal.
#[tokio::test]
async fn no_error_and_no_event_has_a_secret() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("quoted");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (target, told) = client(&dir, listener.local_addr().unwrap());
    let gate = tokio::spawn(async move {
        let (mut tcp, _) = listener.accept().await.unwrap();
        let mut head = vec![0; 4096];
        let n = tcp.read(&mut head).await.unwrap();
        assert!(String::from_utf8_lossy(&head[..n]).contains(TOKEN), "the gate got the token");
        let body = format!("no: {TOKEN}");
        let answer = format!("HTTP/1.1 403 Forbidden\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        tcp.write_all(answer.as_bytes()).await.unwrap();
    });
    let e = soon("the refusal", target.open()).await.unwrap_err();
    gate.await.unwrap();
    assert_eq!((e.word(), e.exit_code(), told.count(event::REFUSED)), ("forbidden", 77, 1), "{e}");
    let shown = format!("{e} {e:?} {} {target:?} {:?} {:?}", told.text(), target.0.config, target.0.route);
    assert!(!shown.contains(TOKEN) && shown.contains("not shown"), "{shown}");
}

/// A server that answers wrongly, slowly, with a huge head or with a redirect:
/// each dial ends soon, follows nothing, and shows no secret.
#[tokio::test]
async fn a_wrong_answer_ends_the_dial() {
    pod_testkit::need_loopback!();
    let huge = format!("HTTP/1.1 101 X\r\nX-Fill: {}", "a".repeat(1 << 20));
    let answers = [
        (huge.as_str(), "http"),
        ("\u{0}\u{1}\u{2} no HTTP\r\n\r\n", "http"),
        ("HTTP/1.1 101 X\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: wrong\r\n\r\n", "http"),
        ("", "http"),
        ("HTTP/1.1 302 X\r\nLocation: http://127.0.0.1:9/login?back=made-up-query\r\n\r\n", "sign_in"),
        ("HTTP/1.1 408 X\r\nContent-Length: 0\r\n\r\n", "http"),
    ];
    for (n, (answer, word)) in answers.into_iter().enumerate() {
        let dir = Dir::new(&format!("wrong-{n}"));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (target, told) = client(&dir, listener.local_addr().unwrap());
        let answer = answer.to_string();
        let server = tokio::spawn(async move {
            let (mut tcp, _) = listener.accept().await.unwrap();
            let _ = tcp.read(&mut vec![0; 4096]).await;
            let _ = tcp.write_all(answer.as_bytes()).await;
        });
        let e = soon("the end of the dial", target.open()).await.unwrap_err();
        assert_eq!(e.word(), word, "{n}: {e}");
        assert!(e.to_string().len() <= 300 && !format!("{e} {}", told.text()).contains("made-up"), "{n}: {e}");
        let _ = server.await;
    }

    // One byte for each part of the limit, with no end.
    let (dir, listener) = (Dir::new("wrong-slow"), TcpListener::bind("127.0.0.1:0").await.unwrap());
    let (mut target, _) = client(&dir, listener.local_addr().unwrap());
    Arc::get_mut(&mut target.0).unwrap().route.limit = Duration::from_millis(600);
    tokio::spawn(async move {
        let (mut tcp, _) = listener.accept().await.unwrap();
        while tcp.write_all(b"H").await.is_ok() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    let start = std::time::Instant::now();
    let e = soon("the limit", target.open()).await.unwrap_err();
    assert_eq!((e.word(), e.exit_code()), ("network", 75), "{e}");
    assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
}

/// A gate that quotes the value of a cookie, and not its name.
#[test]
fn a_part_of_a_secret_is_masked_too() {
    let value = "session=a-made-up-value; b=\"another-made-up\"".to_string();
    let e = Error::lost("no session a-made-up-value, nor another-made-up here");
    let e = e.masked(&[("Cookie", zeroize::Zeroizing::new(value))]);
    assert!(!e.to_string().contains("made-up"), "{e}");
}

/// A dialer that writes down where it goes.
struct Noting(Arc<dyn pod_core::Dial>, Arc<Mutex<Vec<String>>>, Option<String>);

impl pod_core::Dial for Noting {
    fn label(&self) -> String {
        self.0.label()
    }

    fn proxy_label(&self, _: &Far) -> Option<String> {
        self.2.clone()
    }

    fn dial<'a>(
        &'a self,
        target: &'a Far,
        deadline: Instant,
    ) -> pod_core::dial::BoxFuture<'a, Result<pod_core::Connected, pod_core::Failure>> {
        self.1.lock().unwrap().push(target.to_string());
        self.0.dial(target, deadline)
    }
}

/// `ws://` sends the token in cleartext. A name of the loopback goes to no
/// resolver, which could name another host, and no dial goes to a proxy.
#[tokio::test]
async fn cleartext_goes_to_this_host_whatever_a_resolver_says() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("near"), Host::new().await);
    let served = Served::new(settings(host.at)).await;
    dir.file("token", TOKEN);
    let port = served.at.port();
    for name in ["portal.localhost", "localhost", "LOCALHOST.", "127.0.0.1"] {
        for proxy in [None, Some("http://proxy.example:3128".to_string())] {
            let json = format!(r#"{{"url": "ws://{name}:{port}/ws", "headers": {{"X-Token": {{"file": "token"}}}}}}"#);
            let config = Config::parse(json.as_bytes(), &dir.0).unwrap();
            let (mut route, _) = route();
            let went = Arc::new(Mutex::new(Vec::new()));
            route.way.dial = Arc::new(Noting(route.way.dial.clone(), went.clone(), proxy.clone()));
            let target = Target::new(Arc::new(config), "vm", route).unwrap();
            if proxy.is_none() {
                login(&mut target.open().await.unwrap()).await;
                assert_eq!(*went.lock().unwrap(), [format!("127.0.0.1:{port}")], "{name}");
            } else {
                let e = target.open().await.unwrap_err();
                assert_eq!((e.word(), e.exit_code(), went.lock().unwrap().len()), ("config", 78, 0), "{name}: {e}");
            }
        }
    }
}

/// Whoever can write the file of a certificate authority reads each secret.
#[cfg(unix)]
#[tokio::test]
async fn a_ca_file_that_each_user_can_change_is_refused() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = Dir::new("ca-open");
    let path = dir.file("ca.pem", &certificate().0.pem());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o646)).unwrap();
    let (target, _) = at(&dir, r#"{"url": "wss://h.invalid/ws", "ca_file": "ca.pem"}"#, ProxyChoice::Direct);
    let e = target.open().await.unwrap_err();
    assert_eq!((e.word(), e.exit_code()), ("config", 78), "{e}");
    assert!(e.to_string().contains("each user"), "{e}");
}

/// A mux has many of them at one time.
#[test]
fn the_futures_of_a_caller_are_small() {
    let dir = Dir::new("small");
    let (target, _) = client(&dir, "127.0.0.1:9".parse().unwrap());
    let sizes = (size_of_val(&target.open()), size_of_val(&target.dial()));
    assert!(sizes.0 <= 512 && sizes.1 <= 512, "{sizes:?}");
}

/// The credentials of a command.
#[cfg(unix)]
mod command {
    use super::*;
    use crate::testing::{Told, of};

    /// A client whose command gives the token `first` for a dial, and `second`
    /// after a refusal. Each run is one line in `runs`.
    fn with(dir: &Dir, at: SocketAddr, first: &str, second: &str) -> (Target, Told) {
        let script = format!(
            r#"echo $POD_DIAL_FOR >> runs
            t={first}; [ $POD_DIAL_FOR = refused ] && t={second}
            printf '{{"headers": {{"X-Token": "%s"}}}}' $t"#
        );
        let script = serde_json::to_string(&script).unwrap();
        let run = format!(r#"{{"run": ["/bin/sh", "-c", {script}], "headers": ["X-Token"]}}"#);
        of(dir, &format!(r#"{{"url": "ws://{at}/ws", "command": {run}}}"#))
    }

    fn runs(dir: &Dir) -> String {
        std::fs::read_to_string(dir.0.join("runs")).unwrap()
    }

    /// A host with no network: the tries after the first one run no command.
    #[tokio::test]
    async fn a_server_out_of_reach_costs_one_run() {
        pod_testkit::need_loopback!();
        let (dir, host) = (Dir::new("dark"), Host::new().await);
        let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = gone.local_addr().unwrap();
        drop(gone);
        let (target, _) = with(&dir, at, TOKEN, TOKEN);
        for _ in 0..5 {
            assert_eq!(target.open().await.unwrap_err().word(), "network");
        }
        assert_eq!(runs(&dir), "dial\n");
        let served = Served::at(at, settings(host.at));
        login(&mut target.open().await.unwrap()).await;
        assert_eq!((runs(&dir).as_str(), served.portal.status().opened_total), ("dial\ndial\n", 1));
    }

    /// A try to come back that is given up before it fails, as the layer does with a
    /// line that stands still: the next ones run no command while the line is dead.
    #[tokio::test]
    async fn a_try_that_was_given_up_costs_one_run() {
        pod_testkit::need_loopback!();
        let dir = Dir::new("given-up");
        let mute = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (target, _) = with(&dir, mute.local_addr().unwrap(), TOKEN, TOKEN);
        let given_up = async {
            tokio::select! {
                _ = target.0.dial(Asks::Resume) => panic!("nobody answered"),
                tcp = mute.accept() => tcp.unwrap().0.readable().await.unwrap(),
            }
        };
        soon("the request", given_up).await;
        drop(mute);
        for _ in 0..3 {
            assert_eq!(target.0.dial(Asks::Resume).await.map(drop).unwrap_err().word(), "network");
        }
        assert_eq!(runs(&dir), "dial\n");
    }

    /// A line break in the output is refused before a byte goes out.
    #[tokio::test]
    async fn an_output_cannot_write_a_header_of_its_own() {
        pod_testkit::need_loopback!();
        let dir = Dir::new("inject");
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        for value in ["made-up\\u000d\\u000aX-Evil:1", "made-up\\u0000", "made-up\\u000a"] {
            let (target, _) = with(&dir, listener.local_addr().unwrap(), &format!("'{value}'"), "x");
            let e = target.open().await.unwrap_err();
            assert_eq!((e.word(), e.exit_code()), ("config", 78), "{value}: {e}");
            assert!(!e.to_string().contains("made-up"), "{e}");
        }
        let quiet = tokio::time::timeout(Duration::from_millis(100), listener.accept()).await;
        assert!(quiet.is_err(), "a connection came");
    }

    /// A cookie ended between two dials: the command gives another one. A
    /// second refusal is the end, with no third run.
    #[tokio::test]
    async fn a_refused_credential_is_one_more_run_of_the_command() {
        pod_testkit::need_loopback!();
        let (dir, host) = (Dir::new("rerun"), Host::new().await);
        let served = Served::new(settings(host.at)).await;
        let (target, told) = with(&dir, served.at, "made-up-old", TOKEN);
        login(&mut target.open().await.unwrap()).await;
        assert_eq!((runs(&dir).as_str(), told.count(event::REFUSED)), ("dial\nrefused\n", 1));

        let dir = Dir::new("rerun-twice");
        let (target, _) = with(&dir, served.at, "made-up-old", "made-up-too");
        let e = target.open().await.unwrap_err();
        assert_eq!((e.word(), e.exit_code(), runs(&dir).as_str()), ("forbidden", 77, "dial\nrefused\n"));
        let mut held = target.hold();
        let ended = soon("the end", held.ended()).await;
        assert_eq!((ended.word(), ended.exit_code()), ("forbidden", 77), "a refusal ends the wait");
        // A caller in a loop asks nobody: not the command, and not the server.
        let refused = || served.portal.status().refused.values().sum::<u64>();
        let before = refused();
        for _ in 0..50 {
            let e = target.open().await.unwrap_err();
            assert!(e.word() == "forbidden" && e.wait().is_some_and(|wait| wait > Duration::ZERO), "{e:?}");
        }
        assert_eq!((runs(&dir).as_str(), refused()), ("dial\nrefused\n", before));
        target.0.config.changed();
        assert_eq!(target.open().await.unwrap_err().word(), "forbidden");
        assert_eq!(runs(&dir), "dial\nrefused\n".repeat(2), "a change is a new try at once");
    }
}
