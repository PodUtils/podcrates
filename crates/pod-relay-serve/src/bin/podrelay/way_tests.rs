//! The daemon's own fetches through a stand-in proxy of the host, with the
//! trust of `--ca-file`: the list of keys of a URL, as the feed of DERP keys
//! and ACME take the same client.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use clap::Parser as _;
use pod_core::Class;
use pod_relay_serve::ssh::Mint;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::super::mint::{self, Lists};
use super::{Vars, Way};

const LIMIT: Duration = Duration::from_secs(20);
const NAME: &str = "keys.test";

type Heads = Arc<Mutex<Vec<String>>>;

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(pod_tls::crypto::ring_hybrid())
}

/// A request's head, byte by byte, so that nothing after it is read.
async fn head_of<S: tokio::io::AsyncRead + Unpin>(io: &mut S) -> Option<String> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match tokio::time::timeout(LIMIT, io.read(&mut byte)).await {
            Ok(Ok(1)) if head.len() < 16 * 1024 => head.push(byte[0]),
            _ => return None,
        }
    }
    Some(String::from_utf8_lossy(&head).lines().next().unwrap_or_default().to_string())
}

/// A server of a list of keys on the loopback, with a certificate of
/// [`NAME`] and 127.0.0.1 whose PEM is in the file that it gives: its port,
/// the file, and the first line of each request that it took.
async fn list_server(dir: &std::path::Path) -> (u16, std::path::PathBuf, Heads) {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let mut params = rcgen::CertificateParams::new(vec![NAME.to_string()]).unwrap();
    params.subject_alt_names.push(rcgen::SanType::IpAddress([127, 0, 0, 1].into()));
    let cert = params.self_signed(&key).unwrap();
    let ca = dir.join("ca.pem");
    std::fs::write(&ca, cert.pem()).unwrap();
    let pair = pod_tls::server::certified(cert.pem().as_bytes(), key.serialize_pem().as_bytes()).unwrap();
    let served = pod_tls::server::Served::new(Some(pair));
    let acceptor = pod_tls::server::acceptor_for(provider(), served, &[pod_tls::server::HTTP1]).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let heads = Heads::default();
    let kept = heads.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (acceptor, kept) = (acceptor.clone(), kept.clone());
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else { return };
                let Some(line) = head_of(&mut tls).await else { return };
                kept.lock().unwrap().push(line);
                let body = "# no key yet\n";
                let answer =
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = tls.write_all(answer.as_bytes()).await;
                let _ = tls.shutdown().await;
            });
        }
    });
    (port, ca, heads)
}

/// A stand-in CONNECT proxy that carries each tunnel to `127.0.0.1:target`,
/// whatever host the CONNECT named: its URL and the first line of each
/// request that it took.
async fn proxy(target: u16) -> (String, Heads) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let heads = Heads::default();
    let kept = heads.clone();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            let kept = kept.clone();
            tokio::spawn(async move {
                let Some(line) = head_of(&mut tcp).await else { return };
                kept.lock().unwrap().push(line);
                if tcp.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await.is_err() {
                    return;
                }
                let Ok(mut far) = TcpStream::connect(("127.0.0.1", target)).await else { return };
                let _ = tokio::io::copy_bidirectional(&mut tcp, &mut far).await;
            });
        }
    });
    (url, heads)
}

fn dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("podrelay-way-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The first line of the mint of `word` by `way`, or why it stopped the
/// start.
async fn first(word: &str, way: &Way) -> Result<String, pod_core::Failure> {
    let lists = Lists::of(word, None, None).unwrap();
    let mint = mint::mint_of(word, lists, None, way).unwrap();
    assert!(matches!(mint, Mint::Keys(_)), "{mint:?}");
    mint::first(&mint, Arc::new(|_: &str| {})).await
}

fn lines(heads: &Heads) -> Vec<String> {
    heads.lock().unwrap().clone()
}

#[tokio::test]
async fn the_list_of_a_url_comes_through_the_hosts_proxy_with_the_trust_of_ca_file() {
    let dir = dir("proxy");
    let (port, ca, served) = list_server(&dir).await;
    let (url, asked) = proxy(port).await;
    let vars = Vars::read(|name| (name == "https_proxy").then(|| url.clone()));
    let way = Way::of(&vars, Some(&ca), provider()).unwrap();
    let at = url.trim_start_matches("http://");
    let shown = format!(
        "its fetches through the http proxy {at} of https_proxy, but the loopback directly, with the trust of {} alone",
        ca.display()
    );
    assert_eq!(way.shown.as_deref(), Some(shown.as_str()));
    let line = first(&format!("keys:https://{NAME}:{port}/list?secret=1"), &way).await.unwrap();
    assert!(line.starts_with(&format!("the keys of the list at https://{NAME}:{port}/... (0 keys now")), "{line}");
    assert_eq!(lines(&asked), [format!("CONNECT {NAME}:{port} HTTP/1.1")], "the proxy is asked for the name");
    assert_eq!(lines(&served), ["GET /list?secret=1 HTTP/1.1"]);

    // The default roots do not trust the server's own CA: the first fetch
    // fails, which stops the start (78).
    let way = Way::of(&vars, None, provider()).unwrap();
    let failed = first(&format!("keys:https://{NAME}:{port}/list?secret=1"), &way).await.unwrap_err();
    assert_eq!(failed.class, Class::Config, "{failed}");
    let words = failed.to_string();
    assert!(words.contains(&format!("--mint keys:https://{NAME}:{port}/...: ")), "{words}");
    assert!(!words.contains("secret=1"), "no line names the path: {words}");
    assert_eq!(lines(&asked).len(), 2, "the second fetch went through the proxy too");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn the_loopback_and_what_no_proxy_names_go_directly() {
    let dir = dir("direct");
    let (port, ca, served) = list_server(&dir).await;
    let (url, asked) = proxy(port).await;
    let vars = Vars::read(|name| match name {
        "HTTPS_PROXY" => Some(url.clone()),
        "no_proxy" => Some(format!(".{NAME}")),
        _ => None,
    });
    let way = Way::of(&vars, Some(&ca), provider()).unwrap();
    let shown = way.shown.clone().unwrap_or_default();
    assert!(shown.contains("of HTTPS_PROXY, but the loopback and what NO_PROXY names directly"), "{shown}");
    first(&format!("keys:https://127.0.0.1:{port}/a"), &way).await.unwrap();
    assert_eq!(lines(&served), ["GET /a HTTP/1.1"]);
    assert!(lines(&asked).is_empty(), "the loopback went directly: {:?}", lines(&asked));
    // NO_PROXY sends the name directly: it does not resolve on this host,
    // and the proxy is not asked.
    let failed = first(&format!("keys:https://list.{NAME}:{port}/b"), &way).await.unwrap_err();
    assert_eq!(failed.class, Class::Config, "{failed}");
    assert!(lines(&asked).is_empty(), "NO_PROXY went directly: {:?}", lines(&asked));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_proxy_that_cannot_be_read_and_a_ca_file_with_no_root_stop_the_start() {
    let vars = Vars::read(|name| (name == "ALL_PROXY").then(|| "ftp://proxy.test:21".to_string()));
    let failed = Way::of(&vars, None, provider()).err().expect("a proxy of ftp://");
    assert_eq!(failed.class, Class::Config);
    assert!(failed.to_string().contains("the proxy of this host: ALL_PROXY: "), "{failed}");
    let dir = dir("ca");
    let empty = dir.join("empty.pem");
    std::fs::write(&empty, "no certificate\n").unwrap();
    let failed = Way::of(&Vars::default(), Some(&empty), provider()).err().expect("a CA file with no root");
    assert_eq!(failed.class, Class::Config);
    assert!(failed.to_string().starts_with("--ca-file: "), "{failed}");
    let way = Way::of(&Vars::default(), None, provider()).unwrap();
    assert_eq!(way.shown, None, "a direct way with the default roots says nothing");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ca_file_goes_with_a_fetch_alone() {
    let flags = |more: &[&str]| {
        let mut words = vec!["podrelay", "serve", "--name", "relay.test", "--cert", "c.pem", "--ca-file", "ca.pem"];
        words.extend(more);
        match crate::Cli::try_parse_from(words).unwrap().command {
            crate::Cmd::Serve { flags } => flags,
            _ => unreachable!("serve"),
        }
    };
    let failed = super::super::run::ca_file_used(&flags(&[])).unwrap_err();
    assert_eq!(failed.class, Class::Usage);
    assert!(failed.to_string().contains("--ca-file goes with serve only beside --acme"), "{failed}");
    for more in [&["--mint", "keys:https://keys.test/a"][..], &["--derp-keys-url", "https://keys.test/d"]] {
        assert!(super::super::run::ca_file_used(&flags(more)).is_ok(), "{more:?}");
    }
    let words = flags(&[]).words();
    assert!(words.windows(2).any(|w| w == ["--ca-file", "ca.pem"]), "{words:?}");
}
