//! The faults of the store of the data paths (T-869): a forget that a
//! writer holds off, the homes of two caches that overlap, a write that
//! fails, a replace that is not confirmed, a home that moves, and a restart.
//! What a reader counts is checked each time, as the next run orders its
//! hosts by it.

use std::io::{BufRead, BufReader};
use std::time::Instant;

use super::tests::{EGRESS, WAIT, file, temp_dir, writer, writer_in};
use super::*;
use crate::rank_path::{Credited, PathNote, pair};

const HOST: &str = "near.relay.test";

fn credit(cache: &Cache, host: &str, ms: u64) -> Credited {
    let note = PathNote::of_open(cache, host, Some(EGRESS)).unwrap();
    note.credit(Duration::from_millis(ms), crate::pool::now_ms()).expect("a receipt")
}

/// The data path that a reader of `cache` counts for `host`: what the next
/// run orders its hosts by.
fn counted(cache: &Cache, host: &str) -> Option<f64> {
    let kept = rank::load(cache)?;
    crate::rank_path::median(&kept.paths, host, EGRESS, crate::pool::now_ms())
}

/// The samples of `host` that the file of `dir` holds, counted or not.
fn held_in(dir: &Path, host: &str) -> usize {
    let Ok(text) = std::fs::read_to_string(dir.join(rank::FILE)) else { return 0 };
    let rank: Rank = serde_json::from_str(&text).unwrap();
    rank.paths.get(&pair(host, EGRESS)).map_or(0, Vec::len)
}

/// A writer process holds the lock between its read and its rename for
/// longer than a forget waits: the forget fails, says so, and the file
/// stays as it was. Once the writer is gone, the forget clears the file,
/// and a writer of another process after it writes nothing of before.
#[test]
fn a_forget_that_a_writer_holds_off_fails_and_keeps_the_file() {
    let dir = temp_dir("pod-relay-forget-held");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    credit(&cache, "old.relay.test", 20).confirm();
    let before = file(&dir);
    let mut stopped = writer("stop", &dir).spawn().unwrap();
    let mut lines = BufReader::new(stopped.stdout.take().unwrap()).lines();
    assert!(lines.any(|l| l.is_ok_and(|l| l.contains("staged "))), "the writer holds the lock");
    let started = Instant::now();
    let refused = rank::forget(&cache).expect_err("a forget with no lock");
    assert!(started.elapsed() >= LOCK_WAIT, "it waited its bound");
    assert!(refused.contains("the rank is kept"), "{refused}");
    assert_eq!(file(&dir), before, "the file stays");
    stopped.kill().unwrap();
    let _ = stopped.wait();
    rank::forget(&cache).expect("the lock is free");
    assert!(!dir.join(rank::FILE).exists());
    rank::forget(&cache).expect("again: nothing to do");
    let mut slow = writer("slow", &dir).spawn().unwrap();
    assert!(slow.wait().unwrap().success());
    assert_eq!(held_in(&dir, "old.relay.test"), 0, "the history of before is gone");
    let _ = std::fs::remove_dir_all(dir);
}

/// Two caches whose homes overlap: one has the places A and B, the other B
/// alone. A forget of the first takes the lock of each copy: while B is
/// held, it fails and keeps both files; then it removes both.
#[test]
fn a_forget_locks_each_home_of_overlapping_caches() {
    let (a, b) = (temp_dir("pod-relay-forget-a"), temp_dir("pod-relay-forget-b"));
    let both = Cache::in_dirs(vec![a.clone(), b.clone()]);
    let only_b = Cache::in_dirs(vec![b.clone()]);
    credit(&both, "a.relay.test", 20);
    credit(&only_b, "b.relay.test", 20);
    let (in_a, in_b) = (file(&a), file(&b));
    let held = FileLock::try_lock(&b.join(LOCK), Mode::Exclusive).unwrap().unwrap();
    assert!(rank::forget(&both).is_err(), "the home of the other cache is held");
    assert_eq!((file(&a), file(&b)), (in_a, in_b), "no copy goes");
    drop(held);
    rank::forget(&both).unwrap();
    assert!(!a.join(rank::FILE).exists() && !b.join(rank::FILE).exists());
    let _ = (std::fs::remove_dir_all(a), std::fs::remove_dir_all(b));
}

/// A sample counts only once its session confirms it: a failed session's
/// sample, whose withdrawal could not be written, counts for no reader of
/// this process or of the next. A failed write changes nothing; after the
/// storage recovers, the withdrawal and the confirm go through.
#[test]
fn a_sample_counts_only_once_confirmed_also_after_failed_writes() {
    let dir = temp_dir("pod-relay-held");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let failed = credit(&cache, HOST, 20);
    let healthy = credit(&cache, "other.relay.test", 30);
    assert_eq!(held_in(&dir, HOST), 1);
    assert_eq!(counted(&cache, HOST), None, "a held sample counts for nothing");
    let before = file(&dir);
    faults::WRITE.set(Some(28));
    assert!(!failed.withdraw(), "no space: the withdrawal is not written");
    assert!(!failed.withdraw(), "nor now");
    assert!(
        PathNote::of_open(&cache, "c.relay.test", Some(EGRESS)).unwrap().credit(Duration::from_millis(5), 0).is_err()
    );
    faults::WRITE.set(None);
    assert_eq!(file(&dir), before, "the failed writes changed nothing");
    // A restart: another reader of the same places, with no memory.
    let next = Cache::in_dirs(vec![dir.clone()]);
    assert_eq!(counted(&next, HOST), None, "the failed session's sample is not counted after a restart");
    assert!(failed.withdraw(), "the storage writes again");
    assert_eq!(held_in(&dir, HOST), 0);
    assert!(healthy.confirm(), "the healthy session ends");
    assert!(healthy.confirm(), "again");
    assert_eq!(counted(&next, "other.relay.test"), Some(30.0));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let late = credit(&cache, "late.relay.test", 40);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        if std::fs::write(dir.join("probe"), b"").is_err() {
            assert!(!late.confirm(), "a read-only cache: not confirmed");
            assert_eq!(counted(&next, "late.relay.test"), None);
        }
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(late.confirm());
        assert_eq!(counted(&next, "late.relay.test"), Some(40.0));
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// A replace whose directory entry was not synced is not a withdrawal: it
/// is tried again, and done once the sync passes.
#[cfg(unix)]
#[test]
fn an_unconfirmed_replace_is_no_withdrawal() {
    let dir = temp_dir("pod-relay-unsynced");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let receipt = credit(&cache, HOST, 20);
    faults::DIR_SYNC_FAILS.set(true);
    let committed = update(&cache, WAIT, |_| {}).unwrap();
    assert!(!committed.durable, "the replace is in place, not confirmed");
    assert!(!receipt.withdraw(), "an unconfirmed replace");
    faults::DIR_SYNC_FAILS.set(false);
    assert!(receipt.withdraw(), "the sync passed");
    assert_eq!(held_in(&dir, HOST), 0);
    let _ = std::fs::remove_dir_all(dir);
}

/// The home of a sample moved aside and a new directory made at its name:
/// no withdrawal and no confirm is done there (it has no file of the
/// sample), so nothing new counts. Back in place, the original home holds
/// the sample, still held, and the confirm goes through there.
#[test]
fn a_home_that_moves_takes_no_withdrawal_or_confirm() {
    let (a, b) = (temp_dir("pod-relay-move-a"), temp_dir("pod-relay-move-b"));
    let cache = Cache::in_dirs(vec![a.clone(), b.clone()]);
    let receipt = credit(&cache, HOST, 20);
    assert_eq!(receipt.home(), a.as_path());
    let aside = a.with_extension("aside");
    std::fs::rename(&a, &aside).unwrap();
    assert!(!receipt.confirm(), "a new directory at the name of the home");
    assert!(!receipt.withdraw(), "nor a withdrawal there");
    assert!(!a.join(rank::FILE).exists(), "nothing was written in the new directory");
    assert_eq!(counted(&cache, HOST), None);
    std::fs::remove_dir_all(&a).unwrap();
    std::fs::rename(&aside, &a).unwrap();
    assert_eq!(held_in(&a, HOST), 1, "the original home holds the sample");
    assert_eq!(counted(&cache, HOST), None, "still held");
    assert!(receipt.confirm());
    assert_eq!(counted(&cache, HOST), Some(20.0));
    let _ = (std::fs::remove_dir_all(a), std::fs::remove_dir_all(b));
}

/// A first write in the home A takes the open history of an old file in B
/// (a migration), and stops before its rename, holding the lock of A. A
/// forget waits for that lock, fails, and removes nothing. Once the writer
/// is gone, the forget clears B, and a new writer process finds no old
/// history to migrate.
#[test]
fn a_forget_waits_for_a_first_write_that_migrates() {
    let (a, b) = (temp_dir("pod-relay-migrate-a"), temp_dir("pod-relay-migrate-b"));
    let cache = Cache::in_dirs(vec![a.clone(), b.clone()]);
    let mut old = Rank { schema: rank::SCHEMA, ..Rank::default() };
    let sample = crate::rank_list::Sample { at_ms: crate::pool::now_ms(), egress: EGRESS.into(), open_ms: 300.0 };
    old.samples.insert("old.relay.test".into(), vec![sample]);
    rank::save_in(std::slice::from_ref(&b), &old).unwrap();
    let in_b = file(&b);
    let mut stopped = writer_in("stop", &[&a, &b]).spawn().unwrap();
    let mut lines = BufReader::new(stopped.stdout.take().unwrap()).lines();
    assert!(lines.any(|l| l.is_ok_and(|l| l.contains("staged "))), "the first write of A holds its lock");
    let refused = rank::forget(&cache).expect_err("the home of the first write is held");
    assert!(refused.contains("the rank is kept"), "{refused}");
    assert_eq!(file(&b), in_b, "nothing goes");
    stopped.kill().unwrap();
    let _ = stopped.wait();
    assert!(!a.join(rank::FILE).exists(), "the killed write did not land");
    rank::forget(&cache).expect("the locks are free");
    assert!(!b.join(rank::FILE).exists());
    let mut next = writer_in("opens", &[&a, &b]).spawn().unwrap();
    assert!(next.wait().unwrap().success());
    let kept: Rank = serde_json::from_str(&file(&a)).unwrap();
    assert!(!kept.samples.contains_key("old.relay.test"), "no old history came back");
    let _ = (std::fs::remove_dir_all(a), std::fs::remove_dir_all(b));
}

/// A forget removes the copy that is a private file of this user, keeps a
/// copy that is not (open to others), and says so.
#[test]
fn a_forget_keeps_a_copy_that_is_not_private() {
    use std::os::unix::fs::PermissionsExt as _;
    let (a, b) = (temp_dir("pod-relay-trust-a"), temp_dir("pod-relay-trust-b"));
    let cache = Cache::in_dirs(vec![a.clone(), b.clone()]);
    let rank = Rank { schema: rank::SCHEMA, background_ms: 1, ..Rank::default() };
    rank::save_in(std::slice::from_ref(&a), &rank).unwrap();
    rank::save_in(std::slice::from_ref(&b), &rank).unwrap();
    std::fs::set_permissions(b.join(rank::FILE), std::fs::Permissions::from_mode(0o644)).unwrap();
    let refused = rank::forget(&cache).expect_err("a copy that is not private");
    assert!(refused.contains("it stays"), "{refused}");
    assert!(!a.join(rank::FILE).exists(), "the private copy goes");
    assert!(b.join(rank::FILE).exists(), "the other stays");
    let _ = (std::fs::remove_dir_all(a), std::fs::remove_dir_all(b));
}

/// A withdrawal is reported only where it took the sample out of the file
/// of its home: a new directory at the name of the home, with a file of its
/// own, has no such sample, so the withdrawal is not reported; back in
/// place, the original home takes it.
#[test]
fn a_withdrawal_is_reported_only_where_it_took_the_sample_out() {
    let (a, b) = (temp_dir("pod-relay-receipt-a"), temp_dir("pod-relay-receipt-b"));
    let cache = Cache::in_dirs(vec![a.clone(), b.clone()]);
    let receipt = credit(&cache, HOST, 20);
    let aside = a.with_extension("aside");
    std::fs::rename(&a, &aside).unwrap();
    update(&cache, WAIT, |rank| rank.background_ms = 5).unwrap();
    assert!(a.join(rank::FILE).exists(), "a new home with a file of its own");
    assert!(!receipt.withdraw(), "its file never had the sample");
    std::fs::remove_dir_all(&a).unwrap();
    std::fs::rename(&aside, &a).unwrap();
    assert!(receipt.withdraw(), "the original home");
    assert_eq!(held_in(&a, HOST), 0);
    let _ = (std::fs::remove_dir_all(a), std::fs::remove_dir_all(b));
}

/// Held samples of new sessions are bounded apart from the confirmed ones:
/// four failed lanes evict no confirmed sample, and the next run orders its
/// hosts as before they came.
#[test]
fn held_samples_evict_no_confirmed_history() {
    let dir = temp_dir("pod-relay-held-bound");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    assert!(credit(&cache, "mw.relay.test", 300).confirm());
    assert!(credit(&cache, HOST, 20).confirm());
    let relay = |h: &str| crate::relay::Relay { host: h.into(), port: 443 };
    let hosts = [relay("mw.relay.test"), relay(HOST)];
    let first = |cache: &Cache| {
        let kept = rank::load(cache);
        crate::rank_list::adapted(&hosts, &[true, true], kept.as_ref(), EGRESS, Some(443), crate::pool::now_ms())
    };
    assert_eq!(first(&cache).map(|(i, _)| i), Some(1), "the confirmed challenger goes first");
    for ms in [900, 910, 920, 930] {
        assert!(credit(&cache, HOST, ms).withdraw(), "a lane that failed");
        let _ = credit(&cache, HOST, ms);
    }
    assert_eq!(counted(&cache, HOST), Some(20.0), "the confirmed sample stays");
    assert_eq!(first(&cache).map(|(i, _)| i), Some(1), "the same first dial after four failed lanes");
    let _ = std::fs::remove_dir_all(dir);
}

/// Old history in A alone; a forget of [A, B] and a first writer of [B, A]
/// (B made by the writer). While a forget holds A, the writer does not take
/// A's history and starts new in B. A writer that holds A first (it stops
/// before its rename) makes the forget fail with nothing removed; after it,
/// the forget clears A, and a new writer process finds no old history.
#[test]
fn a_first_write_in_another_home_takes_no_history_that_a_forget_holds() {
    let (a, parent) = (temp_dir("pod-relay-other-a"), temp_dir("pod-relay-other-b"));
    let b = parent.join("b");
    let forgetting = Cache::in_dirs(vec![a.clone(), b.clone()]);
    let mut old = Rank { schema: rank::SCHEMA, ..Rank::default() };
    let sample = crate::rank_list::Sample { at_ms: crate::pool::now_ms(), egress: EGRESS.into(), open_ms: 300.0 };
    old.samples.insert("old.relay.test".into(), vec![sample]);
    let with_old = || rank::save_in(std::slice::from_ref(&a), &old).unwrap();
    let history_in_b = || serde_json::from_str::<Rank>(&file(&b)).unwrap().samples.contains_key("old.relay.test");
    with_old();
    // A held as a forget holds it: the migration gives up.
    let held = FileLock::try_lock(&a.join(LOCK), Mode::Exclusive).unwrap().unwrap();
    assert!(writer_in("opens", &[&b, &a]).spawn().unwrap().wait().unwrap().success());
    drop(held);
    assert!(!history_in_b(), "no history of a held place");
    std::fs::remove_dir_all(&b).unwrap();
    // The writer holds A first (B is made by it).
    let mut stopped = writer_in("stop", &[&b, &a]).spawn().unwrap();
    let mut lines = BufReader::new(stopped.stdout.take().unwrap()).lines();
    assert!(lines.any(|l| l.is_ok_and(|l| l.contains("staged "))), "the first write of B holds A");
    let in_a = file(&a);
    assert!(rank::forget(&forgetting).is_err(), "A is held by the writer");
    assert_eq!(file(&a), in_a, "nothing goes");
    stopped.kill().unwrap();
    let _ = stopped.wait();
    rank::forget(&forgetting).expect("the locks are free");
    assert!(!a.join(rank::FILE).exists() && !b.join(rank::FILE).exists());
    assert!(writer_in("opens", &[&b, &a]).spawn().unwrap().wait().unwrap().success());
    assert!(!history_in_b(), "no old history came back");
    let _ = (std::fs::remove_dir_all(a), std::fs::remove_dir_all(parent));
}

/// A forget changes no mode of another place: a place that the group may
/// read keeps its mode, and a place that the group may write keeps its
/// mode and its copy, which the forget reports.
#[test]
fn a_forget_changes_no_mode_of_another_place() {
    use std::os::unix::fs::PermissionsExt as _;
    let (a, b, c) = (temp_dir("pod-relay-mode-a"), temp_dir("pod-relay-mode-b"), temp_dir("pod-relay-mode-c"));
    let mode = |d: &Path| std::fs::metadata(d).unwrap().permissions().mode() & 0o777;
    std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o750)).unwrap();
    rank::save_in(std::slice::from_ref(&a), &Rank { schema: rank::SCHEMA, ..Rank::default() }).unwrap();
    let cache = Cache::in_dirs(vec![a.clone(), b.clone()]);
    rank::forget(&cache).expect("a place that the group may read");
    assert_eq!(mode(&b), 0o750, "its mode stays");
    rank::save_in(std::slice::from_ref(&c), &Rank { schema: rank::SCHEMA, ..Rank::default() }).unwrap();
    std::fs::set_permissions(&c, std::fs::Permissions::from_mode(0o770)).unwrap();
    let shared = Cache::in_dirs(vec![a.clone(), c.clone()]);
    let refused = rank::forget(&shared).expect_err("a place that the group may write");
    assert!(refused.contains("it stays"), "{refused}");
    assert_eq!(mode(&c), 0o770, "its mode stays");
    assert!(c.join(rank::FILE).exists(), "its copy stays");
    for d in [a, b, c] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// A removal that was not confirmed, then a new directory with a file of
/// its own at the name of the home: a durable replace there is no
/// withdrawal. Back in place, the original home confirms it.
#[test]
fn an_unconfirmed_removal_counts_only_in_its_own_directory() {
    let (a, b) = (temp_dir("pod-relay-gone-a"), temp_dir("pod-relay-gone-b"));
    let cache = Cache::in_dirs(vec![a.clone(), b.clone()]);
    let receipt = credit(&cache, HOST, 20);
    faults::DIR_SYNC_FAILS.set(true);
    assert!(!receipt.withdraw(), "taken out, not confirmed");
    faults::DIR_SYNC_FAILS.set(false);
    let aside = a.with_extension("aside");
    std::fs::rename(&a, &aside).unwrap();
    update(&cache, WAIT, |rank| rank.background_ms = 5).unwrap();
    assert!(!receipt.withdraw(), "another directory at the name of the home");
    std::fs::remove_dir_all(&a).unwrap();
    std::fs::rename(&aside, &a).unwrap();
    assert!(receipt.withdraw(), "the original directory");
    let _ = (std::fs::remove_dir_all(a), std::fs::remove_dir_all(b));
}

/// A file that a forget removed is a withdrawal only in the directory that
/// took the sample, by the identity of its lock file under the lock: a new
/// directory at the name of the home, with no file, is not; the original
/// one, back in place, is.
#[test]
fn a_gone_file_counts_only_in_its_own_directory() {
    let (a, b) = (temp_dir("pod-relay-gone-file-a"), temp_dir("pod-relay-gone-file-b"));
    let cache = Cache::in_dirs(vec![a.clone(), b.clone()]);
    let receipt = credit(&cache, HOST, 20);
    let aside = a.with_extension("aside");
    std::fs::rename(&a, &aside).unwrap();
    assert!(!receipt.withdraw(), "a new directory at the name of the home, with no file");
    std::fs::remove_dir_all(&a).unwrap();
    std::fs::rename(&aside, &a).unwrap();
    rank::forget(&cache).unwrap();
    assert!(!a.join(rank::FILE).exists());
    assert!(receipt.withdraw(), "its own directory, its file gone");
    assert!(receipt.withdraw(), "once true, true");
    let _ = (std::fs::remove_dir_all(a), std::fs::remove_dir_all(b));
}

/// Another directory takes the name of the home between the read and the
/// rename: the change is refused, the file of the new directory stays as
/// it was, and so does the original.
#[test]
fn a_home_replaced_before_the_rename_is_not_written() {
    let (a, b) = (temp_dir("pod-relay-pin-a"), temp_dir("pod-relay-pin-b"));
    let cache = Cache::in_dirs(vec![a.clone(), b.clone()]);
    update(&cache, WAIT, |rank| rank.background_ms = 1).unwrap();
    let aside = a.with_extension("aside");
    let (from, to) = (a.clone(), aside.clone());
    let theirs = br#"{"schema":3,"background_ms":9}"#;
    faults::BEFORE_RENAME.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            std::fs::rename(&from, &to).unwrap();
            crate::cache::private_dir(&from).unwrap();
            std::fs::write(from.join(rank::FILE), theirs).unwrap();
        }))
    });
    let refused = update(&cache, WAIT, |rank| rank.background_ms = 2).expect_err("the home changed");
    assert!(refused.contains("another directory"), "{refused}");
    assert_eq!(std::fs::read(a.join(rank::FILE)).unwrap(), theirs, "the new directory's file stays");
    let original = rank::load_from(std::slice::from_ref(&aside)).unwrap();
    assert_eq!(original.background_ms, 1, "the original stays");
    let _ = (std::fs::remove_dir_all(a), std::fs::remove_dir_all(aside), std::fs::remove_dir_all(b));
}

/// A file that does not decode (no JSON, a field of another type) is kept
/// byte for byte, and the change is refused; a reader orders with no rank.
#[test]
fn a_file_that_does_not_decode_is_kept() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = temp_dir("pod-relay-undecoded");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    for body in [&b"{not json"[..], br#"{"schema":3,"background_ms":"soon"}"#] {
        std::fs::write(dir.join(rank::FILE), body).unwrap();
        std::fs::set_permissions(dir.join(rank::FILE), std::fs::Permissions::from_mode(0o600)).unwrap();
        let refused = update(&cache, WAIT, |rank| rank.background_ms = 2).expect_err("not decoded");
        assert!(refused.contains("not replaced"), "{refused}");
        assert_eq!(std::fs::read(dir.join(rank::FILE)).unwrap(), body, "byte for byte");
        assert!(rank::load(&cache).is_none());
        assert!(credit_of(&cache).is_err(), "no sample either");
    }
    let _ = std::fs::remove_dir_all(dir);
}

fn credit_of(cache: &Cache) -> Result<Credited, String> {
    PathNote::of_open(cache, HOST, Some(EGRESS)).unwrap().credit(Duration::from_millis(5), crate::pool::now_ms())
}

/// A file of beta.27 (no data paths) with a field that this version does
/// not know decodes: a write keeps its history and adds a sample, and the
/// file that it writes decodes too.
#[test]
fn a_file_of_before_with_an_unknown_field_keeps_its_history() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = temp_dir("pod-relay-before");
    let cache = Cache::in_dirs(vec![dir.clone()]);
    let now = crate::pool::now_ms();
    let before = format!(
        r#"{{"schema":3,"egress":"direct","by_target":{{"t:22":{{"made_ms":{now}}}}},"samples":{{"a.relay.test":[{{"at_ms":{now},"egress":"e","open_ms":2.0}}]}},"background_ms":7,"a_later_field":{{"x":1}}}}"#
    );
    std::fs::write(dir.join(rank::FILE), &before).unwrap();
    std::fs::set_permissions(dir.join(rank::FILE), std::fs::Permissions::from_mode(0o600)).unwrap();
    credit_of(&cache).expect("a receipt");
    let kept = rank::load(&cache).expect("the file of this version decodes");
    assert!(kept.by_target.contains_key("t:22"), "its targets stay");
    assert_eq!(kept.samples.get("a.relay.test").map(Vec::len), Some(1), "its samples stay");
    assert_eq!(kept.background_ms, 7);
    assert_eq!(kept.paths.len(), 1, "the new sample");
    let _ = std::fs::remove_dir_all(dir);
}
