//! The sockets of the boxes (T-1665): two boxes get two tokens, two CAs and
//! two sockets of mode 0660; the secret of the host reaches the far end and
//! never the caller; a remove, a drop or the TTL ends the socket and its
//! directory; a box of another uid is refused at its remove; a bad id or a
//! long path is refused.
#![cfg(unix)]

mod common;
mod tls_common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use common::*;
use pod_broker::{BoxAdd, BoxSettings, Broker, Policy, Secrets, Settings, TlsEnd};
use pod_core::BoxedIo;
use serde_json::json;
use tls_common::*;
use tokio::io::AsyncWriteExt;
use tokio::net::UnixStream;

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn root(name: &str) -> Root {
    let dir = pod_testkit::host::socket_dir(&format!("pb-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Root(dir)
}

/// A broker with the TLS end and the boxes under `root`; the host holds the
/// secret `github` and one more that no box names.
fn box_broker(root: &Path, far: Arc<TlsFar>) -> (Arc<Broker>, Arc<Seen>) {
    let end = TlsEnd::new(provider(), trusting(far.ca.pem()));
    let audit = Arc::new(Seen::default());
    let mut boxes = BoxSettings::new(root);
    boxes.secrets = Secrets::new().with("github", SECRET).with("other", "made-up-other-secret-value");
    let broker = Broker::new(Settings::default(), Answers::public(), far)
        .with_audit(audit.clone())
        .with_tunnel_end(Arc::new(end))
        .with_boxes(boxes);
    (Arc::new(broker), audit)
}

fn add_params(id: &str, policy: &str) -> serde_json::Value {
    json!({"box": id, "ttl_s": 600, "policy": serde_json::from_str::<serde_json::Value>(policy).unwrap()})
}

/// A CONNECT with no `Proxy-Authorization`: the socket of a box needs none.
fn bare(target: &str) -> String {
    format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n")
}

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
}

/// The TLS of the box to [`HOST`] through its egress socket, with no token.
async fn box_tls(egress: &str, ca_pem: &str) -> BoxedIo {
    let mut stream = UnixStream::connect(egress).await.expect("connect");
    stream.write_all(bare(&format!("{HOST}:443")).as_bytes()).await.unwrap();
    let head = read_head(&mut stream).await;
    assert_eq!(status_of(&head), 200, "{head}");
    let words = pod_tls::Words::new("test");
    Box::new(pod_tls::tls_over(stream, HOST, trusting(ca_pem), Duration::from_secs(10), &words).await.unwrap())
}

async fn gone(path: &Path) -> bool {
    for _ in 0..200 {
        if !path.exists() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    false
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_boxes_get_their_own_token_ca_and_socket() {
    let root = root("two");
    let far = TlsFar::new(echo());
    let (broker, audit) = box_broker(&root.0, far.clone());
    let policy = policy("", "");
    let a = broker.control("box-add", &add_params("a1", &policy), Some(1000)).unwrap();
    let b = broker.control("box-add", &add_params("b2", &policy), Some(1000)).unwrap();
    assert_eq!((a["job"].as_str(), b["job"].as_str()), (Some("box:a1"), Some("box:b2")));
    assert_ne!(a["token"], b["token"]);
    assert!(a["token"].as_str().unwrap().len() >= 43);
    assert_ne!(a["ca_pem"], b["ca_pem"]);
    assert_ne!(a["egress"], b["egress"]);
    for answer in [&a, &b] {
        let egress = PathBuf::from(answer["egress"].as_str().unwrap());
        assert_eq!(mode(&egress), 0o660, "{}", egress.display());
        assert_eq!(mode(egress.parent().unwrap()), 0o750);
        assert!(!answer.to_string().contains(SECRET), "the answer holds no secret value");
    }
    // The secret of the host reaches the far end through the socket of box a1,
    // which sends no token.
    let mut tls = box_tls(a["egress"].as_str().unwrap(), a["ca_pem"].as_str().unwrap()).await;
    let answer =
        send(&mut tls, format!("GET / HTTP/1.1\r\nHost: {HOST}\r\nAuthorization: Bearer {PH}\r\n\r\n").as_bytes())
            .await;
    assert_eq!(answer.status, 200);
    assert!(far.seen().contains(SECRET));
    assert!(!answer.text().contains(SECRET));
    // The CA of box b2 does not hold for the leaves of box a1.
    let mut stream = UnixStream::connect(a["egress"].as_str().unwrap()).await.unwrap();
    stream.write_all(bare(&format!("{HOST}:443")).as_bytes()).await.unwrap();
    assert_eq!(status_of(&read_head(&mut stream).await), 200);
    let words = pod_tls::Words::new("test");
    let crossed =
        pod_tls::tls_over(stream, HOST, trusting(b["ca_pem"].as_str().unwrap()), Duration::from_secs(10), &words);
    assert!(crossed.await.is_err(), "the CA of another box holds");
    let added = audit.lines().into_iter().filter(|l| l.event == "broker.box.add").count();
    assert_eq!(added, 2);
    assert!(audit.lines().iter().all(|l| !serde_json::to_string(l).unwrap().contains(SECRET)));
    // A second add of a live box is refused.
    let again = broker.control("box-add", &add_params("a1", &policy), Some(1000)).unwrap_err();
    assert!(again.detail.contains("is there"), "{again}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_remove_a_drop_and_the_ttl_end_the_socket_and_its_directory() {
    let root = root("end");
    let (broker, _audit) = box_broker(&root.0, TlsFar::new(echo()));
    let added = broker.control("box-add", &add_params("r1", OPEN), Some(1000)).unwrap();
    let egress = PathBuf::from(added["egress"].as_str().unwrap());
    let mut open = UnixStream::connect(&egress).await.unwrap();
    open.write_all(bare("a.example:443").as_bytes()).await.unwrap();
    assert_eq!(status_of(&read_head(&mut open).await), 200);
    assert_eq!(broker.control("box-remove", &json!({"box": "r1"}), Some(1000)).unwrap()["removed"], true);
    assert!(!egress.parent().unwrap().exists(), "the directory of the box is gone");
    assert!(UnixStream::connect(&egress).await.is_err());
    assert_eq!(read_all(&mut open).await, "", "the open connection ended");
    assert_eq!(broker.control("box-remove", &json!({"box": "r1"}), Some(1000)).unwrap()["removed"], false);
    // A drop of the job of a box ends its socket too; the same id comes back.
    let added = broker.control("box-add", &add_params("r1", OPEN), Some(1000)).unwrap();
    assert!(broker.drop_job("box:r1"));
    assert!(gone(Path::new(added["egress"].as_str().unwrap())).await, "the socket stays after the drop");
    broker.control("box-add", &add_params("r1", OPEN), Some(1000)).unwrap();
    // The TTL ends a box.
    let short = json!({"box": "t1", "ttl_s": 1, "policy": {"schema": 1, "mode": "open"}});
    let added = broker.control("box-add", &short, None).unwrap();
    let dir = PathBuf::from(added["egress"].as_str().unwrap()).parent().unwrap().to_path_buf();
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert!(gone(&dir).await, "the directory stays after the TTL");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_box_of_another_uid_is_refused_at_its_remove() {
    let root = root("own");
    let (broker, _audit) = box_broker(&root.0, TlsFar::new(echo()));
    // Two uids that are not the user of the broker: a runner can be uid 1000 or 1001.
    let own = pod_core::files::euid();
    let (owner, other) = (own.wrapping_add(1), own.wrapping_add(2));
    broker.control("box-add", &add_params("o1", OPEN), Some(owner)).unwrap();
    let refused = broker.control("box-remove", &json!({"box": "o1"}), Some(other)).unwrap_err();
    assert_eq!(refused.code, pod_control::Code::Refused);
    assert!(broker.list().iter().any(|j| j.job == "box:o1"), "the refused remove ended the box");
    assert_eq!(broker.control("box-remove", &json!({"box": "o1"}), Some(owner)).unwrap()["removed"], true);
    // The user of the broker removes each box.
    broker.control("box-add", &add_params("o2", OPEN), Some(owner)).unwrap();
    assert_eq!(broker.control("box-remove", &json!({"box": "o2"}), Some(own)).unwrap()["removed"], true);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bad_id_a_long_path_and_a_secret_in_the_params_are_refused() {
    let root = root("bad");
    let (broker, _audit) = box_broker(&root.0, TlsFar::new(echo()));
    for id in ["", "../x", "a/b", "a.b", "a b", &"x".repeat(33)] {
        let fault = broker.control("box-add", &add_params(id, OPEN), None).unwrap_err();
        assert_eq!(fault.code, pod_control::Code::BadParams, "{id:?}");
    }
    let secret =
        json!({"box": "s1", "ttl_s": 60, "policy": {"schema": 1, "mode": "open"}, "secrets": {"github": SECRET}});
    let fault = broker.control("box-add", &secret, None).unwrap_err();
    assert!(fault.detail.contains("unknown field") && !fault.detail.contains(SECRET), "{fault}");
    let deep = root.0.join("d".repeat(100usize.saturating_sub(root.0.as_os_str().len())));
    std::fs::create_dir_all(&deep).unwrap();
    let (long, _) = box_broker(&deep, TlsFar::new(echo()));
    let fault = long.control("box-add", &add_params("l1", OPEN), None).unwrap_err();
    assert!(fault.detail.contains("more than 100"), "{fault}");
    assert!(long.list().is_empty(), "a refused box loads no job");
    // A broker with no box directory refuses each box.
    let (plain, _) = broker_with(Settings::default(), Far::new(Kind::Echo), Answers::public());
    let fault = plain.control("box-add", &add_params("n1", OPEN), None).unwrap_err();
    assert!(fault.detail.contains("no box directory"), "{fault}");
    let add =
        BoxAdd { id: "n1".into(), ttl: Duration::from_secs(60), policy: Policy::from_json(OPEN).unwrap(), owner: None };
    assert!(plain.add_box(add).is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_secrets_of_a_directory_are_read_without_their_line_end() {
    let root = root("creds");
    let write = |name: &str, body: &str, mode: u32| {
        let path = root.0.join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    write("github", &format!("{SECRET}\n"), 0o400);
    write("crlf", &format!("{SECRET}\r\n"), 0o600);
    let secrets = Secrets::read_dir(&root.0).unwrap();
    assert_eq!(format!("{secrets:?}"), r#"["crlf", "github"]"#);
    // A value with its line end is not a usable secret: the load of a box
    // that names it passes only when the line end is gone.
    let far = TlsFar::new(echo());
    let box_root = self::root("creds-boxes");
    let mut boxes = BoxSettings::new(&box_root.0);
    boxes.secrets = secrets;
    let end = TlsEnd::new(provider(), trusting(far.ca.pem()));
    let broker = Arc::new(
        Broker::new(Settings::default(), Answers::public(), far).with_tunnel_end(Arc::new(end)).with_boxes(boxes),
    );
    broker.control("box-add", &add_params("c1", &policy("", "")), None).unwrap();
    write("open", SECRET, 0o644);
    let e = Secrets::read_dir(&root.0).unwrap_err();
    assert!(e.contains("open") && !e.contains(SECRET), "{e}");
}
