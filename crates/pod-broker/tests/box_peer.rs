//! The control of the boxes checks the peer by `SO_PEERCRED` (T-1665): a
//! peer of another uid with no row is refused at the accept; a peer whose
//! primary gid has a row of the master tier adds a box that it owns. The
//! test changes the uid of one thread, so it runs as root alone.
#![cfg(target_os = "linux")]

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use common::*;
use pod_broker::{BoxSettings, Broker, Settings};
use pod_control::{Client, ClientSettings, Error, Tier};
use serde_json::json;

const NOBODY: u32 = 65534;
/// A made-up gid of the group of the broker (`pod-egress`).
const EGRESS_GID: u32 = 4242;

/// Run `work` on a new thread whose effective uid is `uid` and whose
/// effective gid is `gid`. The raw calls change the ids of this thread
/// alone; the kernel gives them to the peer at the connect.
fn as_ids<T: Send + 'static>(uid: u32, gid: u32, work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::spawn(move || {
        // SAFETY: setresgid and setresuid of the calling thread; -1 keeps an id.
        unsafe {
            assert_eq!(libc::syscall(libc::SYS_setresgid, -1i64, i64::from(gid), -1i64), 0, "setresgid");
            assert_eq!(libc::syscall(libc::SYS_setresuid, -1i64, i64::from(uid), -1i64), 0, "setresuid");
        }
        work()
    })
    .join()
    .unwrap()
}

fn call(path: PathBuf, method: &'static str, params: serde_json::Value) -> Result<serde_json::Value, String> {
    let mut client = Client::connect_unix(&path, ClientSettings::default()).map_err(|e| e.to_string())?;
    client.call(method, params).map_err(|e| match e {
        Error::Remote(fault) => format!("{}: {}", fault.code.name(), fault.detail),
        other => other.to_string(),
    })
}

#[test]
fn a_peer_is_checked_by_its_uid_and_its_primary_gid() {
    if !pod_testkit::nobody::is_root() {
        println!("skip: the test changes the uid of a thread, which takes root");
        return;
    }
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let dir = pod_testkit::host::socket_dir("pb-peer");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("boxes")).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (far, answers) = (Far::new(Kind::Echo), Answers::public());
    let broker = std::sync::Arc::new(
        Broker::new(Settings::default(), answers, far).with_boxes(BoxSettings::new(dir.join("boxes"))),
    );
    let path = dir.join("control.sock");
    let mut settings = pod_broker::control::settings("pod-broker-test", "1.0.0");
    // The mode lets each user in: the refusal comes from SO_PEERCRED.
    settings.mode = 0o666;
    settings.gids.push((EGRESS_GID, Tier::Master));
    let _server = {
        let _entered = rt.enter();
        pod_broker::control::serve_control(broker.clone(), &path, settings).unwrap()
    };
    let add = json!({"box": "p1", "ttl_s": 60, "policy": {"schema": 1, "mode": "open"}});
    let p = path.clone();
    let refused = as_ids(NOBODY, NOBODY, move || call(p, "list", json!({})));
    assert!(refused.is_err(), "a peer of another uid with no row is admitted: {refused:?}");
    let (p, a) = (path.clone(), add.clone());
    let added = as_ids(NOBODY, EGRESS_GID, move || call(p, "box-add", a)).unwrap();
    assert_eq!(added["job"], "box:p1");
    assert!(Path::new(added["egress"].as_str().unwrap()).exists());
    // The owner is the uid of the peer: another uid of the group cannot remove it.
    let p = path.clone();
    let other = as_ids(NOBODY - 1, EGRESS_GID, move || call(p, "box-remove", json!({"box": "p1"})));
    assert!(other.as_ref().is_err_and(|e| e.starts_with("refused")), "{other:?}");
    let p = path.clone();
    let removed = as_ids(NOBODY, EGRESS_GID, move || call(p, "box-remove", json!({"box": "p1"}))).unwrap();
    assert_eq!(removed["removed"], true);
    // The user of the broker has the operate tier: box-add is not there for it.
    let refused = call(path.clone(), "box-add", add).unwrap_err();
    assert!(refused.starts_with("unknown-method"), "{refused}");
    drop(_server);
    let _ = std::fs::remove_dir_all(&dir);
}
