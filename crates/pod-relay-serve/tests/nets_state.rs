//! A restart of a relay that keeps its state in a directory: the serial of a
//! deleted list, the pairs that live nodes join again, a stop in the middle
//! of a write, a bad file of one net, the owners that the operator names, and
//! a second daemon on the same directory.

mod nets_harness;

use std::time::{Duration, Instant};

use nets_harness::reverse_harness::{LIMIT, Role};
use nets_harness::*;
use pod_relay_core::ssh::nets::Ask;
use pod_relay_core::ssh::nets::record::{Checked, Decided, Put, decide};
use pod_relay_core::ssh::pairs::Role as Token;
use pod_relay_serve::ssh::nets::{Admits, Limits};
use pod_relay_serve::ssh::now_ms;
use pod_relay_serve::ssh::state::State;
use serde_json::json;

/// One run of a relay in a runtime of its own, which ends with no Close, as a
/// process that is killed.
struct Run {
    role: Role,
    runtime: Option<tokio::runtime::Runtime>,
}

impl Run {
    /// A run on the state of `dir`, once the run before let it go.
    async fn start(dir: &Dir) -> Run {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let path = dir.0.clone();
        let role = runtime.spawn(Role::shaped(move |ssh| {
            let deadline = Instant::now() + LIMIT;
            while let Err(why) = keep_in(ssh, &path) {
                assert!(why.contains("another podrelay") && Instant::now() < deadline, "{why}");
                std::thread::sleep(Duration::from_millis(20));
            }
        }));
        Run { role: role.await.expect("the relay"), runtime: Some(runtime) }
    }

    fn kill(mut self) {
        self.runtime.take().unwrap().shutdown_background();
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// The file of the net of `seed` with the end `end`.
fn file(dir: &Dir, seed: u8, end: &str) -> std::path::PathBuf {
    dir.0.join("nets").join(format!("{}{end}", owner_id(seed).hex()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_serial_of_a_deleted_list_survives_a_restart() {
    let dir = Dir::new("serial");
    let run = Run::start(&dir).await;
    let old = list(OWNER, 7, &[LAPTOP, LAB]);
    taken(&run.role, OWNER, &old).await;
    taken(&run.role, OWNER, &deletion(OWNER, 8)).await;
    run.kill();

    let run = Run::start(&dir).await;
    let refused = put(&run.role, OWNER, &old).await;
    assert_eq!((code(&refused), &refused.1["serial"]), ((409, "old_serial"), &json!(8)));
    assert_eq!(refused.1["deleted"], true);
    let (_, owner) = ask(&run.role, OWNER, Ask::Get, OWNER, json!({})).await;
    assert_eq!((&owner["serial"], &owner["held"]), (&json!(8), &json!(false)), "the owner learns the serial");
    taken(&run.role, OWNER, &list(OWNER, 9, &[LAB])).await;
}

/// The relay is killed with a live node: the node joins the next run with its
/// old pair, and a member draws a leg to it. A pair of no net comes back too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_live_node_joins_again_with_its_old_pair_after_a_restart() {
    let dir = Dir::new("again");
    let run = Run::start(&dir).await;
    taken(&run.role, OWNER, &list(OWNER, 1, &[LAPTOP, LAB])).await;
    let (pair, first) = node(&run.role, OWNER, LAB).await;
    let (member, id) = leg(&run.role, OWNER, LAPTOP, LAB, &first).await;
    carries(&member, &first, &id).await;
    let plain = run.role.ssh.pairs.make(now_ms()).unwrap();
    run.kill();
    assert!(first.read_frame().await.is_err(), "the socket of the first run is gone");

    let run = Run::start(&dir).await;
    let again = join(&run.role, &pair).await;
    let (member, id) = leg(&run.role, OWNER, LAPTOP, LAB, &again).await;
    carries(&member, &again, &id).await;
    let found = run.role.ssh.pairs.find(&plain.name, Token::Connect, Some(&plain.connect), now_ms());
    assert!(found.is_some(), "a pair of no net");
}

/// A stop in the middle of a write leaves the old file whole, and a part of a
/// new one, which the start removes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_restart_in_the_middle_of_a_write_reads_the_old_list() {
    let dir = Dir::new("half");
    let run = Run::start(&dir).await;
    taken(&run.role, OWNER, &list(OWNER, 7, &[LAPTOP])).await;
    run.kill();
    let whole = std::fs::read(file(&dir, OWNER, ".json")).unwrap();
    let part = dir.0.join("nets").join(format!(".{}.json-0123abcd.tmp", owner_id(OWNER).hex()));
    std::fs::write(&part, &whole[..whole.len() / 2]).unwrap();
    let pairs = dir.0.join(".pairs.json-0123abcd.tmp");
    std::fs::write(&pairs, b"{").unwrap();

    let run = Run::start(&dir).await;
    assert!(!part.exists() && !pairs.exists(), "the parts are gone");
    let (status, got) = ask(&run.role, OWNER, Ask::Get, LAPTOP, json!({})).await;
    assert_eq!((status, &got["serial"]), (200, &json!(7)));
    run.kill();
}

/// The record of one net is cut and its pairs are a large file: the relay
/// starts, and each other net goes on. The net itself takes no list from
/// before the file was written, also after one more start, until its owner
/// signs a new one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bad_file_of_one_net_stops_no_other_and_brings_no_old_list_back() {
    let dir = Dir::new("bad");
    let run = Run::start(&dir).await;
    let then = now_ms() / 1000 - 2_000;
    let old = list_at(OWNER, 7, &[LAPTOP, LAB], b"old", then);
    taken(&run.role, OWNER, &old).await;
    taken(&run.role, OWNER, &list_at(OWNER, 8, &[LAPTOP], b"new", then + 1)).await;
    taken(&run.role, OTHER, &list(OTHER, 1, &[PHONE, LAB])).await;
    let (pair, _node) = node(&run.role, OTHER, LAB).await;
    run.kill();
    let record = file(&dir, OWNER, ".json");
    let whole = std::fs::read(&record).unwrap();
    std::fs::write(&record, &whole[..whole.len() / 2]).unwrap();
    // The file was written 1000 s ago: what it held was issued before that.
    let written = std::time::SystemTime::now() - Duration::from_secs(1_000);
    std::fs::File::options().write(true).open(&record).unwrap().set_modified(written).unwrap();
    std::fs::write(file(&dir, OWNER, ".pairs.json"), vec![b' '; 300 * 1024]).unwrap();
    // The size alone decides for a large file, whatever its mode.

    for start in ["the first start", "the next one"] {
        let run = Run::start(&dir).await;
        let other = join(&run.role, &pair).await;
        let (member, id) = leg(&run.role, OTHER, PHONE, LAB, &other).await;
        carries(&member, &other, &id).await;
        let member = ask(&run.role, OWNER, Ask::Get, LAPTOP, json!({})).await;
        assert_eq!(code(&member), (403, "not_listed"), "{start}");
        assert_eq!(code(&put(&run.role, OWNER, &old).await), (422, "clock"), "{start}");
        let (status, owner) = ask(&run.role, OWNER, Ask::Get, OWNER, json!({})).await;
        assert_eq!((status, &owner["unknown"], &owner["serial"]), (200, &json!(true), &json!(null)), "{start}");
        assert!(file(&dir, OWNER, ".json.bad").exists() && !record.exists(), "{start}: the file is set aside");
        assert!(file(&dir, OWNER, ".pairs.json.bad").exists(), "{start}");
        run.kill();
    }
    let run = Run::start(&dir).await;
    taken(&run.role, OWNER, &list(OWNER, 9, &[LAPTOP])).await;
    assert!(record.exists() && !file(&dir, OWNER, ".json.bad").exists(), "the record is known again");
}

/// An operator copies the directory, and each file has another mode: the
/// relay does not start, names a file and the repair, and sets nothing aside.
/// After the repair each net is there.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_with_a_wrong_mode_stops_the_start_and_loses_no_net() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = Dir::new("copied");
    let run = Run::start(&dir).await;
    taken(&run.role, OWNER, &list(OWNER, 7, &[LAPTOP, LAB])).await;
    let (pair, _node) = node(&run.role, OWNER, LAB).await;
    run.kill();
    let files = [file(&dir, OWNER, ".json"), file(&dir, OWNER, ".pairs.json")];
    let set = |path: &std::path::Path, mode| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    for path in &files {
        set(path, 0o644);
        let deadline = Instant::now() + LIMIT;
        let why = loop {
            let mut ssh = pod_relay_serve::ssh::Ssh::new(Vec::new(), std::sync::Arc::new(pod_core::NoEvents)).unwrap();
            let why = keep_in(&mut ssh, &dir.0).expect_err("a start with a file that others can read");
            if !why.contains("another podrelay") {
                break why;
            }
            assert!(Instant::now() < deadline, "{why}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        assert!(why.contains(&path.display().to_string()) && why.contains("chmod 600"), "{why}");
        assert!(files.iter().all(|path| path.exists()), "nothing is set aside: {why}");
        set(path, 0o600);
    }
    let run = Run::start(&dir).await;
    let (status, got) = ask(&run.role, OWNER, Ask::Get, LAPTOP, json!({})).await;
    assert_eq!((status, &got["serial"]), (200, &json!(7)));
    join(&run.role, &pair).await;
}

/// The operator names its owners after lists of others came: the start drops
/// those lists and their pairs, and keeps the floors.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_with_named_owners_drops_the_lists_of_the_others() {
    let dir = Dir::new("named");
    let run = Run::start(&dir).await;
    for owner in [OWNER, OTHER] {
        taken(&run.role, owner, &list(owner, 1, &[LAB])).await;
    }
    let (theirs, _node) = node(&run.role, OTHER, LAB).await;
    run.kill();
    let deadline = Instant::now() + LIMIT;
    let state = loop {
        match State::open(&dir.0, std::sync::Arc::new(pod_core::NoEvents)) {
            Ok(state) => break state,
            Err(why) => assert!(Instant::now() < deadline, "{why}"),
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let admits: Admits = std::sync::Arc::new(|owner: &[u8; 32]| Ok(*owner == key(OWNER)));
    let (pairs, held) = state.read(u64::MAX, Some((Limits::default(), Some(admits))), now_ms()).unwrap();
    assert_eq!(held.unwrap().counts(), (1, 1));
    assert!(pairs.named(theirs["name"].as_str().unwrap()).is_none(), "the pair of the list that went");
}

/// The relay stops between the write of a list and the end of the pairs of
/// the key that left: the start ends them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_pair_whose_key_left_during_a_stop_does_not_come_back() {
    let dir = Dir::new("between");
    let run = Run::start(&dir).await;
    taken(&run.role, OWNER, &list(OWNER, 1, &[LAPTOP, LAB])).await;
    let (gone, _lab) = node(&run.role, OWNER, LAB).await;
    let (stays, _laptop) = node(&run.role, OWNER, LAPTOP).await;
    run.kill();
    let record = |list: Put| match decide(None, Checked::of(list, &owner_id(OWNER)).unwrap(), now_ms()).unwrap() {
        Decided::Taken(record) => record.to_file(&owner_id(OWNER)),
        Decided::Same => panic!("no list was there"),
    };
    std::fs::write(file(&dir, OWNER, ".json"), record(list(OWNER, 2, &[LAPTOP]))).unwrap();

    let run = Run::start(&dir).await;
    let named = |pair: &serde_json::Value| run.role.ssh.pairs.named(pair["name"].as_str().unwrap()).is_some();
    assert!(!named(&gone) && named(&stays));
    let kept = std::fs::read_to_string(file(&dir, OWNER, ".pairs.json")).unwrap();
    assert!(!kept.contains(gone["name"].as_str().unwrap()), "the file has it no more");
    assert!(!kept.contains(stays["node_token"].as_str().unwrap()), "and no token");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_relay_on_the_directory_does_not_start() {
    let dir = Dir::new("lock");
    let _run = Run::start(&dir).await;
    let mut ssh = pod_relay_serve::ssh::Ssh::new(Vec::new(), std::sync::Arc::new(pod_core::NoEvents)).unwrap();
    let why = keep_in(&mut ssh, &dir.0).expect_err("two relays on one directory");
    assert!(why.contains("another podrelay uses this directory"), "{why}");
}

/// Each file is private, and the directories too.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_state_is_closed_to_other_users() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = Dir::new("modes");
    let run = Run::start(&dir).await;
    taken(&run.role, OWNER, &list(OWNER, 1, &[LAB])).await;
    let (_pair, _node) = node(&run.role, OWNER, LAB).await;
    run.role.ssh.pairs.make(now_ms()).unwrap();
    let mode = |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&dir.0), mode(&dir.0.join("nets"))), (0o700, 0o700));
    for path in [file(&dir, OWNER, ".json"), file(&dir, OWNER, ".pairs.json"), dir.0.join("pairs.json")] {
        assert_eq!(mode(&path), 0o600, "{}", path.display());
    }
}
