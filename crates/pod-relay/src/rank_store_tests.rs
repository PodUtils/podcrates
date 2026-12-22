use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::Instant;

use super::*;
use crate::context::Context;
use crate::rank::{DIRECT, Probe};
use crate::rank_auto::{Run, with_probe};
use crate::rank_path::{PathNote, PathSample, pair, record};
use crate::relay::Relay;

/// The writes of each writer process.
const WRITES: usize = 16;
const TARGET: &str = "github.com:22";
/// The egress of the proxy of the tests.
pub(super) const EGRESS: &str = "0123456789abcdef";
/// The variable that makes this test binary a writer ([`child_writer`]).
const CHILD: &str = "POD_RELAY_RANK_CHILD";
pub(super) const WAIT: Wait = Wait::Up(LOCK_WAIT);

pub(super) fn temp_dir(tag: &str) -> PathBuf {
    pod_core::files::new_temp_dir(&std::env::temp_dir(), tag).unwrap()
}

fn relay(host: &str) -> Relay {
    Relay { host: host.to_string(), port: 443 }
}

pub(super) fn file(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(rank::FILE)).expect("the file reads")
}

/// This test binary as a writer of `role` on the cache `dir`
/// ([`child_writer`]).
pub(super) fn writer(role: &str, dir: &Path) -> Command {
    writer_in(role, &[dir])
}

/// [`writer`] on a cache of the places `dirs`, in order.
pub(super) fn writer_in(role: &str, dirs: &[&Path]) -> Command {
    let mut child = Command::new(std::env::current_exe().unwrap());
    child.args(["--exact", "rank_store::tests::child_writer", "--ignored", "--nocapture", "--test-threads=1"]);
    let dirs: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
    child.env(CHILD, format!("{role} {}", dirs.join(";"))).stdout(Stdio::piped()).stderr(Stdio::null());
    child
}

/// A sample of `host`, tried again while the lock is busy (a credit does not
/// wait for it), at most 200 times.
fn credit_soon(cache: &Cache, host: &str) -> Option<crate::rank_path::Credited> {
    for _ in 0..200 {
        let note = PathNote::of_open(cache, host, Some(EGRESS)).unwrap();
        if let Ok(receipt) = note.credit(Duration::from_millis(20), crate::pool::now_ms()) {
            return Some(receipt);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    None
}

/// One writer process, as [`writer`] starts it: the open samples of the
/// races (`rank_list::keep`), the data paths of sessions
/// (`PathNote::credit`, which skips a busy lock, so it says what it wrote),
/// the background rank of a target (`rank_auto::with_probe` under
/// [`update`]), or a writer that stops between its temporary file and the
/// rename.
#[test]
#[ignore = "a writer process of rank_updates_survive_concurrent_processes"]
fn child_writer() {
    let Ok(spec) = std::env::var(CHILD) else { return };
    let (role, dirs) = spec.split_once(' ').unwrap();
    let cache = Cache::in_dirs(dirs.split(';').map(PathBuf::from).collect());
    let ctx = Context::new(crate::testing::way(), cache.clone());
    for i in 0..WRITES {
        match role {
            "opens" => {
                let samples = crate::rank_list::Samples::default();
                crate::rank_list::sample(&samples, &relay(&format!("open-{i}.relay.test")), Duration::from_millis(300));
                crate::rank_list::keep(&ctx, &samples);
            }
            "paths" => {
                if credit_soon(&cache, &format!("path-{i}.relay.test")).is_some() {
                    println!("credited {i}");
                }
            }
            "target" => {
                let run = Run { egress: DIRECT, target: TARGET, now_ms: crate::pool::now_ms() };
                let probe = Probe { open_ms: Some(200.0), ..Probe::default() };
                let host = format!("rank-{i}.relay.test");
                update(&cache, WAIT, |rank| *rank = with_probe(Some(std::mem::take(rank)), &run, &host, probe, true))
                    .unwrap();
            }
            "withdraw" => {
                if let Some(receipt) = credit_soon(&cache, &format!("gone-{i}.relay.test")) {
                    assert!(receipt.withdraw(), "a withdrawal with a bounded wait");
                    println!("withdrawn {i}");
                }
            }
            "slow" => {
                // Each sample until it is in, one at a time: a forget runs
                // between them.
                let host = format!("slow-{i}.relay.test");
                while PathNote::of_open(&cache, &host, Some(EGRESS))
                    .unwrap()
                    .credit(Duration::from_millis(20), crate::pool::now_ms())
                    .is_err()
                {
                    std::thread::sleep(Duration::from_millis(5));
                }
                println!("credited {i}");
                std::thread::sleep(Duration::from_millis(40));
            }
            "stop" => {
                faults::STOP_BEFORE_RENAME.set(true);
                let _ = update(&cache, WAIT, |rank| rank.background_ms = 99);
            }
            _ => panic!("no role {role}"),
        }
    }
}

/// Three writer processes start together: each change that one of them
/// committed is in the file at the end. A writer killed between its
/// temporary file and the rename leaves the file before it, a private
/// temporary file that the next writer removes, and a free lock.
#[test]
fn rank_updates_survive_concurrent_processes() {
    let dir = temp_dir("pod-relay-rank-processes");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let mut children: Vec<_> =
        ["opens", "paths", "target", "withdraw"].iter().map(|role| writer(role, &dir).spawn().unwrap()).collect();
    let credited: Vec<String> = {
        let out = children[1].stdout.take().unwrap();
        BufReader::new(out)
            .lines()
            .map_while(Result::ok)
            .filter_map(|l| l.split("credited ").nth(1).map(String::from))
            .collect()
    };
    let withdrawn: Vec<String> = {
        let out = children[3].stdout.take().unwrap();
        BufReader::new(out)
            .lines()
            .map_while(Result::ok)
            .filter_map(|l| l.split("withdrawn ").nth(1).map(String::from))
            .collect()
    };
    for child in &mut children {
        assert!(child.wait().unwrap().success());
    }
    assert!(!withdrawn.is_empty(), "the withdrawing writer wrote");
    let kept = rank::load(&cache).expect("the file reads");
    assert_eq!(kept.schema, rank::SCHEMA);
    assert_eq!(kept.samples.len(), WRITES, "each open sample");
    assert_eq!(kept.by_target[TARGET].hosts.len(), WRITES, "each host of the rank of the target");
    assert!(!credited.is_empty(), "the path writer wrote");
    for i in &credited {
        assert!(kept.paths.contains_key(&pair(&format!("path-{i}.relay.test"), EGRESS)), "path {i} survives");
    }
    assert_eq!(kept.paths.len(), credited.len(), "no withdrawn sample stays, and no other");

    let before = file(&dir);
    let mut stopped = writer("stop", &dir).spawn().unwrap();
    let mut lines = BufReader::new(stopped.stdout.take().unwrap()).lines();
    let staged = lines.find_map(|l| l.ok()?.split("staged ").nth(1).map(PathBuf::from)).expect("the writer staged");
    stopped.kill().unwrap();
    let _ = stopped.wait();
    assert!(staged.exists(), "the killed writer left its temporary file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(std::fs::metadata(&staged).unwrap().permissions().mode() & 0o777, 0o600);
    }
    assert_eq!(file(&dir), before, "the file before the kill");
    assert_eq!(rank::load(&cache), Some(kept), "and it reads");
    update(&cache, Wait::Never, |_| {}).expect("the lock of the killed writer is free");
    assert!(!staged.exists(), "the next writer removes the temporary file");
    let _ = std::fs::remove_dir_all(dir);
}

/// Two directories: the first takes the file and the lock. A busy lock
/// there skips the change, and the second directory stays as it was. A
/// file of the second directory is read only while the first has none.
#[test]
fn two_cache_directories_have_one_file() {
    let (a, b) = (temp_dir("pod-relay-rank-a"), temp_dir("pod-relay-rank-b"));
    let dirs = vec![a.clone(), b.clone()];
    let stale = Rank { schema: rank::SCHEMA, background_ms: 1, ..Rank::default() };
    rank::save_in(std::slice::from_ref(&b), &stale).unwrap();
    assert_eq!(read(&dirs, &dirs), Some(stale.clone()), "no file in the first: the second");
    let held = FileLock::try_lock(&a.join(LOCK), Mode::Exclusive).unwrap().unwrap();
    let started = Instant::now();
    assert!(update_in(&dirs, &dirs, None, Wait::Never, |_| {}).is_err(), "a busy lock skips the change");
    assert!(started.elapsed() < Duration::from_millis(500), "with no wait");
    assert!(update_in(&dirs, &dirs, None, Wait::Up(Duration::from_millis(100)), |_| {}).is_err(), "or a short one");
    assert!(!b.join(LOCK).exists(), "no writer moves to the second directory");
    drop(held);
    update_in(&dirs, &dirs, None, WAIT, |rank| rank.background_ms = 2).unwrap();
    assert!(a.join(rank::FILE).exists());
    assert_eq!(read(&dirs, &dirs).map(|r| r.background_ms), Some(2), "the file of the first directory");
    rank::save_in(std::slice::from_ref(&b), &Rank { background_ms: 3, ..stale }).unwrap();
    assert_eq!(read(&dirs, &dirs).map(|r| r.background_ms), Some(2), "a newer file of the second is no rank");
    let _ = (std::fs::remove_dir_all(a), std::fs::remove_dir_all(b));
}

/// A sample taken earlier and written later keeps its place: the time of
/// the write bounds the file, the time of each sample orders its pair.
#[test]
fn an_inverted_timestamp_and_commit_order_keeps_both() {
    let dir = temp_dir("pod-relay-rank-order");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let now = crate::pool::now_ms();
    let key = pair("a.relay.test", EGRESS);
    let put = |at_ms: i64, ms: f64| {
        update(&cache, WAIT, |rank| record(&mut rank.paths, &key, PathSample { at_ms, ms, id: ms as u64, held: false }))
            .unwrap()
    };
    put(now - 10, 2.0); // B: taken later, written first
    put(now - 20, 1.0); // A: taken first, written later
    put(now - 5, 3.0);
    put(now - 30, 0.5);
    put(now - 1, 4.0);
    let held: Vec<f64> = rank::load(&cache).unwrap().paths[&key].iter().map(|s| s.ms).collect();
    assert_eq!(held, [1.0, 2.0, 3.0, 4.0], "the newest four by the time of each, the oldest first");
    let _ = std::fs::remove_dir_all(dir);
}

/// No cache: no lock and no file; the caller goes on.
#[test]
fn no_cache_changes_nothing() {
    let err = update(&Cache::none(), WAIT, |_| panic!("no change runs with no cache")).unwrap_err();
    assert!(err.contains("no directory"), "{err}");
}

/// A file of another schema keeps its samples and its data paths alone.
#[test]
fn another_schema_keeps_the_samples_and_the_paths() {
    let dir = temp_dir("pod-relay-rank-schema");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let now = crate::pool::now_ms();
    let mut old = Rank { schema: 2, egress: "elsewhere".into(), background_ms: 7, ..Rank::default() };
    old.samples.insert("a.relay.test".into(), vec![crate::rank_list::Sample::default()]);
    old.paths.insert("k@e".into(), vec![PathSample { at_ms: now, ms: 1.0, id: 1, held: false }]);
    rank::save(&cache, &old).unwrap();
    update(&cache, WAIT, |_| {}).unwrap();
    let kept = rank::load(&cache).unwrap();
    assert_eq!((kept.schema, kept.egress.as_str(), kept.background_ms), (rank::SCHEMA, "", 0));
    assert_eq!((kept.samples, kept.paths), (old.samples, old.paths));
    let _ = std::fs::remove_dir_all(dir);
}

/// The open samples of a run go to the file off the async workers: while
/// another process holds the lock, a worker of a runtime with one thread
/// keeps its beat, and the samples arrive once the lock is free.
#[tokio::test(flavor = "current_thread")]
async fn a_busy_lock_stops_no_worker() {
    let dir = temp_dir("pod-relay-rank-beat");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    crate::cache::private_dir(&dir).unwrap();
    let held = FileLock::try_lock(&dir.join(LOCK), Mode::Exclusive).unwrap().unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1200));
        drop(held);
    });
    let ctx = Context::new(crate::testing::way(), cache.clone());
    let samples = crate::rank_list::Samples::default();
    crate::rank_list::sample(&samples, &relay("a.relay.test"), Duration::from_millis(300));
    let started = Instant::now();
    crate::rank_list::keep_later(&ctx, &samples);
    assert!(started.elapsed() < Duration::from_millis(100), "the run goes on at once");
    let (mut last, mut gap) = (Instant::now(), Duration::ZERO);
    while started.elapsed() < Duration::from_millis(1800) {
        tokio::time::sleep(Duration::from_millis(10)).await;
        gap = gap.max(last.elapsed());
        last = Instant::now();
    }
    assert!(gap < Duration::from_millis(300), "the beat stopped for {gap:?}");
    release.join().unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while rank::load(&cache).is_none_or(|r| r.samples.is_empty()) && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(rank::load(&cache).unwrap().samples.contains_key("a.relay.test"));
    let _ = std::fs::remove_dir_all(dir);
}

/// A forget between the writes of another process: what that process
/// wrote before is gone, and no write after the forget brings it back.
#[test]
fn a_forget_between_writes_is_kept() {
    let dir = temp_dir("pod-relay-rank-forget");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let mut child = writer("slow", &dir).spawn().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert!(lines.any(|l| l.is_ok_and(|l| l.contains("credited 5"))), "six samples in");
    rank::forget(&cache).unwrap();
    rank::forget(&cache).unwrap();
    assert!(child.wait().unwrap().success());
    let kept = rank::load(&cache).expect("the file reads");
    for i in 0..=5 {
        assert!(!kept.paths.contains_key(&pair(&format!("slow-{i}.relay.test"), EGRESS)), "{i} came back");
    }
    assert!(kept.paths.contains_key(&pair(&format!("slow-{}.relay.test", WRITES - 1), EGRESS)));
    let _ = std::fs::remove_dir_all(dir);
}

/// The whole file stays below [`MOST_BYTES`]: the data paths go first,
/// then the oldest open samples; a rank that still does not fit is not
/// written, and the file before it stays.
#[test]
fn the_whole_file_stays_readable() {
    let dir = temp_dir("pod-relay-rank-bytes");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let now = crate::pool::now_ms();
    let mut big = Rank { schema: rank::SCHEMA, ..Rank::default() };
    for h in 0..400i64 {
        let each =
            (0..8).map(|s| crate::rank_list::Sample { at_ms: now - 1000 * h - s, egress: EGRESS.into(), open_ms: 1.0 });
        big.samples.insert(format!("host-{h:04}.relay.example.test"), each.collect());
    }
    for p in 0..128 {
        big.paths.insert(format!("{p:016x}@{EGRESS}"), vec![PathSample { at_ms: now, ms: 1.0, id: p, held: false }]);
    }
    rank::save_in(std::slice::from_ref(&dir), &Rank { samples: Default::default(), ..big.clone() }).unwrap();
    let committed = update(&cache, WAIT, |rank| *rank = big.clone()).expect("a file that fits");
    let size = std::fs::metadata(&committed.path).unwrap().len() as usize;
    assert!(size <= MOST_BYTES, "{size} bytes");
    let kept = rank::load(&cache).expect("and it reads");
    assert!(kept.paths.is_empty(), "the data paths went first");
    assert!(kept.samples.contains_key("host-0000.relay.example.test"), "the newest open samples stay");
    assert!(kept.samples.values().map(Vec::len).sum::<usize>() < 400 * 8, "the oldest open samples went");

    // Ranks of targets that alone do not fit: no write.
    let before = file(&dir);
    let wide = |t: usize| {
        let figures = (0..600)
            .map(|h| crate::rank::Figures { host: format!("h{h}-{t}.relay.example.test:443"), ..Default::default() });
        crate::rank::Entry { made_ms: now, hosts: figures.collect(), ..Default::default() }
    };
    let refused = update(&cache, WAIT, |rank| {
        for t in 0..crate::rank::MOST_TARGETS {
            rank.by_target.insert(format!("t{t}.example:22"), wide(t));
        }
    });
    assert!(refused.is_err(), "a rank that cannot fit");
    assert_eq!(file(&dir), before, "the file before it stays");
    let _ = std::fs::remove_dir_all(dir);
}

/// A valid sample beside four samples from the future of an older writer
/// is kept: the write leaves out what does not hold before it keeps the
/// newest four. A receipt comes only for a sample that the file kept.
#[test]
fn a_valid_sample_beside_future_history_is_kept() {
    let dir = temp_dir("pod-relay-rank-future");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let now = crate::pool::now_ms();
    let key = pair("a.relay.test", EGRESS);
    let mut seeded = Rank { schema: rank::SCHEMA, ..Rank::default() };
    seeded.paths.insert(
        key.clone(),
        (1..=4).map(|i| PathSample { at_ms: now + 3_600_000 * i, ms: 1.0, id: i as u64, held: false }).collect(),
    );
    rank::save_in(std::slice::from_ref(&dir), &seeded).unwrap();
    let note = PathNote::of_open(&cache, "a.relay.test", Some(EGRESS)).unwrap();
    let receipt = note.credit(Duration::from_millis(25), now).expect("a receipt");
    let held = rank::load(&cache).unwrap().paths[&key].clone();
    assert_eq!(held.iter().map(|s| s.ms).collect::<Vec<_>>(), [25.0]);
    assert!(receipt.withdraw());
    let old = PathNote::of_open(&cache, "a.relay.test", Some(EGRESS)).unwrap();
    assert!(old.credit(Duration::from_millis(25), now - 2 * 24 * 3_600_000).is_err(), "a sample too old: no receipt");
    let _ = std::fs::remove_dir_all(dir);
}

/// An id that the pair has is not taken again, and a withdrawal takes its
/// own sample alone.
#[test]
fn a_forced_id_reuse_takes_another_id() {
    let dir = temp_dir("pod-relay-rank-ids");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let now = crate::pool::now_ms();
    let key = pair("a.relay.test", EGRESS);
    let mut seeded = Rank { schema: rank::SCHEMA, ..Rank::default() };
    seeded.paths.insert(key.clone(), vec![PathSample { at_ms: now - 1000, ms: 40.0, id: 7, held: false }]);
    rank::save_in(std::slice::from_ref(&dir), &seeded).unwrap();
    crate::rank_path::forced::IDS.with(|ids| ids.borrow_mut().extend([7, 9]));
    let receipt = PathNote::of_open(&cache, "a.relay.test", Some(EGRESS))
        .unwrap()
        .credit(Duration::from_millis(25), now)
        .unwrap();
    let ids: Vec<u64> = rank::load(&cache).unwrap().paths[&key].iter().map(|s| s.id).collect();
    assert_eq!(ids, [7, 9]);
    assert!(receipt.withdraw());
    let ids: Vec<u64> = rank::load(&cache).unwrap().paths[&key].iter().map(|s| s.id).collect();
    assert_eq!(ids, [7], "the other session keeps its sample");
    let _ = std::fs::remove_dir_all(dir);
}
