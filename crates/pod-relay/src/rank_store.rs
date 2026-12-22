//! The rank's file and each change of it (T-869). One directory holds the
//! file: the home, the first directory of the cache that is a private
//! directory of this user ([`home`]). Readers and writers find it by the
//! same rule. A writer locks `relay-rank.json.lock` there, reads the file
//! there again, changes it and replaces it there, all under the lock: no
//! writer loses the change of another process, and no writer moves to
//! another directory when the lock is busy.
//!
//! While the home has no file, the open samples, the ranks of the targets
//! and the time of the last background rank come from the file of another
//! place of the cache (an older version wrote them there). The data paths
//! never do: they are of the home alone, so a withdrawal in the home is a
//! withdrawal of each sample that a reader can see.
//!
//! A writer that cannot take the lock, cannot read the file that is there,
//! cannot fit the file in [`MOST_BYTES`] or cannot write changes nothing:
//! the relay still opens, with a colder order, and the file before it stays.
//! The replace is a private temporary file, a sync, a rename and a sync of
//! the directory.

#[cfg(unix)]
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use pod_core::lock::{FileLock, Mode};

use crate::cache::Cache;
use crate::rank::{self, Rank};

/// The lock of the rank's file, beside it.
pub const LOCK: &str = "relay-rank.json.lock";
/// The most time that a writer off the async workers waits for the lock.
pub const LOCK_WAIT: Duration = Duration::from_secs(2);
/// The most bytes of the file, as it is written (pretty JSON, as an older
/// version writes it too): below the most that a reader of the cache reads
/// ([`crate::cache::MAX_FILE`]). Above it the data paths seen least lately
/// go first, then the oldest open samples; a file that still does not fit
/// is not written.
pub const MOST_BYTES: usize = (crate::cache::MAX_FILE as usize) * 7 / 8;

/// How a writer waits for the lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// At most this long: for a writer on a thread that may block.
    Up(Duration),
    /// Not at all: a busy lock skips the change.
    Never,
}

/// What a change put on disk: the home, the file, and the rank as written.
#[derive(Debug)]
pub struct Committed {
    pub home: PathBuf,
    pub path: PathBuf,
    pub rank: Rank,
    /// The new file and its directory entry are on disk; false: the file is
    /// in place, and the sync of its directory failed (an unconfirmed
    /// replace, as `pod_core::files::Commit::InstalledUnconfirmed`).
    pub durable: bool,
    /// The identity (device, inode) of the lock file that the change held,
    /// in the directory that it wrote: a new directory at the name of the
    /// home has another one. None where the system gives none.
    pub lock_id: Option<(u64, u64)>,
}

/// The home of the rank's file in `dirs`: the first directory that is, or
/// can be made, a private directory of this user. Readers and writers use
/// it alike.
pub fn home(dirs: &[PathBuf]) -> Option<&PathBuf> {
    dirs.iter().find(|dir| crate::cache::private_dir(dir).is_ok())
}

/// The rank that a reader takes: the file of the [`home`] of `dirs`; while
/// the home has none, the first file of `read_dirs` that reads, with no
/// data paths. A file of the home that does not read gives none.
pub fn read(dirs: &[PathBuf], read_dirs: &[PathBuf]) -> Option<Rank> {
    let Some(home) = home(dirs) else { return without_paths(rank::load_from(read_dirs)) };
    match crate::cache::read_own(&home.join(rank::FILE), crate::cache::Others::NoAccess) {
        Ok(Some(text)) => serde_json::from_str(&text).ok(),
        Ok(None) => without_paths(rank::load_from(read_dirs)),
        Err(_) => None,
    }
}

/// A rank of another place: its data paths are not of the home.
fn without_paths(rank: Option<Rank>) -> Option<Rank> {
    rank.map(|r| Rank { paths: Default::default(), ..r })
}

/// Change the rank of `cache` with `change`, under the lock ([`update_in`]).
pub fn update(cache: &Cache, wait: Wait, change: impl FnOnce(&mut Rank)) -> Result<Committed, String> {
    update_in(cache.dirs(), &cache.read_dirs(), None, wait, change)
}

/// In the [`home`] of `dirs`, under its lock: the file read again (the
/// other fields from `read_dirs` while home has none), `change`, the data
/// paths bounded at the time of now under the lock, the file fitted and
/// replaced. With `only` (the change of one sample), a home that is not
/// `only`, or that has no file (a new directory at its name), changes
/// nothing. A file of another schema keeps its samples and its data paths
/// alone. A file that is there and cannot be read is not replaced.
pub fn update_in(
    dirs: &[PathBuf],
    read_dirs: &[PathBuf],
    only: Option<&Path>,
    wait: Wait,
    change: impl FnOnce(&mut Rank),
) -> Result<Committed, String> {
    let Some(home) = home(dirs) else {
        return Err(format!("no directory of the cache takes {}", rank::FILE));
    };
    if only.is_some_and(|only| only != home.as_path()) {
        return Err(format!("{} is not the directory of the sample", home.display()));
    }
    let held = lock(home, wait)?;
    let lock_id = lock_id(&held);
    if only.is_some() && !home.join(rank::FILE).exists() {
        return Err(format!("{} has no file of the sample", home.display()));
    }
    // The lock of the place of a first write's old file, while it is held.
    let (mut kept, _source) = read_for_update(home, read_dirs)?;
    if kept.schema != rank::SCHEMA {
        kept = Rank { schema: rank::SCHEMA, samples: kept.samples, paths: kept.paths, ..Rank::default() };
    }
    change(&mut kept);
    crate::rank_path::bound(&mut kept.paths, crate::pool::now_ms());
    let body = fitted(&mut kept)?;
    let (path, durable) = commit(home, &body, lock_id)?;
    Ok(Committed { home: home.clone(), path, rank: kept, durable, lock_id })
}

/// The identity (device, inode) of the lock file of `held`, from its open
/// file: the directory of the lock, not a name.
fn lock_id(held: &FileLock) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        held.file().metadata().ok().map(|m| (m.dev(), m.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = held;
        None
    }
}

/// Under the lock of `home`: true when its lock file is `id` (the same
/// directory as the lock with that identity) and it has no file of the
/// rank (a forget removed it). False for another lock file; an error for a
/// lock that is not free or a look that fails.
pub(crate) fn gone_in(home: &Path, id: (u64, u64)) -> Result<bool, String> {
    let held = lock(home, Wait::Up(LOCK_WAIT))?;
    if lock_id(&held) != Some(id) {
        return Ok(false);
    }
    match std::fs::symlink_metadata(home.join(rank::FILE)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Ok(_) => Ok(false),
        Err(e) => Err(pod_core::text::io_words(&e)),
    }
}

/// Forget the rank. First the locks of each directory where a writer can
/// be: the home of `cache` (a first write there reads the copy of another
/// place) and each place of `cache` that only this user can change
/// (`trusted_dir`, which changes no mode). The places are looked at again
/// under the locks: a place that a writer made meanwhile is locked too
/// (three looks at most). A lock that is not free within [`LOCK_WAIT`], a
/// lock that cannot be made, or a failed look at a place fails the forget,
/// and no file goes. Then, under all the locks, each copy that is a private
/// file of this user, in a place that is still trusted, goes. A copy in
/// another place, or that is not a private file, stays and fails the
/// forget with its reason; a copy that cannot be removed fails it too.
/// Again, it does nothing more. A first write that would take the old file
/// of a place that a forget holds does not take it (`read_for_update`).
pub fn forget(cache: &Cache) -> Result<(), String> {
    let home = home(cache.dirs()).cloned();
    let read_dirs = cache.read_dirs();
    let mut held: std::collections::BTreeMap<PathBuf, FileLock> = Default::default();
    let mut refused = Vec::new();
    for look in 0.. {
        let (trusted, others) = places(home.as_deref(), &read_dirs)?;
        let new: Vec<PathBuf> = trusted.into_iter().filter(|d| !held.contains_key(d)).collect();
        if new.is_empty() {
            refused = others;
            break;
        }
        if look == 3 {
            return Err("the places of the cache changed during the forget; the rank is kept".into());
        }
        for dir in new {
            let guard = lock(&dir, Wait::Up(LOCK_WAIT)).map_err(|why| format!("the rank is kept: {why}"))?;
            held.insert(dir, guard);
        }
    }
    for dir in held.keys() {
        let path = dir.join(rank::FILE);
        if Some(dir) != home.as_ref() && !trusted_dir(dir)? {
            refused.push(format!("{}: only this user may change it; it stays", dir.display()));
            continue;
        }
        match crate::cache::read_own(&path, crate::cache::Others::NoAccess) {
            Ok(None) => {}
            Ok(Some(_)) => match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    refused.push(format!("{}: {}", path.display(), pod_core::text::io_words(&e)))
                }
                _ => {}
            },
            Err(why) => refused.push(format!("{why}; it stays")),
        }
    }
    drop(held);
    match refused.is_empty() {
        true => Ok(()),
        false => Err(refused.join("; ")),
    }
}

/// The places of a forget: `home` and each place of `read_dirs` that is a
/// [`trusted_dir`], and the words for each other place that holds a copy.
fn places(home: Option<&Path>, read_dirs: &[PathBuf]) -> Result<(Vec<PathBuf>, Vec<String>), String> {
    let mut trusted: Vec<PathBuf> = home.map(Path::to_path_buf).into_iter().collect();
    let mut others = Vec::new();
    for dir in read_dirs.iter().filter(|d| Some(d.as_path()) != home) {
        if trusted_dir(dir)? {
            trusted.push(dir.clone());
        } else if exists(&dir.join(rank::FILE))? {
            others.push(format!("{}: only this user may change it; it stays", dir.display()));
        }
    }
    trusted.sort();
    trusted.dedup();
    Ok((trusted, others))
}

/// Whether there is an entry at `path`; a failed look is an error.
fn exists(path: &Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => Ok(false),
        Err(e) => Err(format!("{}: {}", path.display(), pod_core::text::io_words(&e))),
    }
}

/// Whether `dir` is a directory that only this user can change, by a look
/// alone (no mode or access list changes): a real directory, no link; on
/// Unix of this user, with no write for the group or others. Off Unix a
/// look cannot prove the owner or the access list, so no other directory is
/// trusted: a forget keeps its copy and says so. No entry there: false. A
/// failed look is an error.
fn trusted_dir(dir: &Path) -> Result<bool, String> {
    let meta = match std::fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => {
            return Ok(false);
        }
        Err(e) => return Err(format!("{}: {}", dir.display(), pod_core::text::io_words(&e))),
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        Ok(meta.is_dir() && meta.uid() == pod_core::files::euid() && meta.mode() & 0o022 == 0)
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        Ok(false)
    }
}

/// The lock of `home`, as `wait` says. A lock that cannot be made (a
/// directory at its name, no right to write) is a refusal too.
fn lock(home: &Path, wait: Wait) -> Result<FileLock, String> {
    let path = home.join(LOCK);
    let held = match wait {
        Wait::Up(bound) => FileLock::lock_within(&path, Mode::Exclusive, bound).map(Some),
        Wait::Never => FileLock::try_lock(&path, Mode::Exclusive),
    };
    match held {
        Ok(Some(held)) => Ok(held),
        Ok(None) => Err(format!("{}: another process holds its lock; the change is skipped", path.display())),
        Err(f) => Err(f.chain()),
    }
}

/// The rank of `home`, or a new one. A file of `home` that cannot be read,
/// or does not decode (no JSON, a field of another type), is kept, and the
/// change is refused: a write never takes the history of a file that it
/// could not read. Fields that this version does not know, and fields that
/// it has and the file does not (a file of before), decode.
/// While `home` has no file (a first write), the other fields of the first
/// file of `read_dirs`, read again under the lock of its place, which the
/// write keeps until its end (the second element): a forget that holds that
/// lock, or a lock that is busy, gives no old history, and the first write
/// starts new.
fn read_for_update(home: &Path, read_dirs: &[PathBuf]) -> Result<(Rank, Option<FileLock>), String> {
    let fresh = || Rank { schema: rank::SCHEMA, ..Rank::default() };
    match crate::cache::read_own(&home.join(rank::FILE), crate::cache::Others::NoAccess) {
        Ok(Some(text)) => {
            let kept = serde_json::from_str(&text).map_err(|e| format!("{e}; the file is not replaced"))?;
            return Ok((kept, None));
        }
        Ok(None) => {}
        Err(why) => return Err(format!("{why}; the file is not replaced")),
    }
    let source =
        read_dirs.iter().filter(|d| d.as_path() != home).find(|d| rank::load_from(std::slice::from_ref(d)).is_some());
    let Some(source) = source else { return Ok((fresh(), None)) };
    let Ok(guard) = lock(source, Wait::Never) else {
        tracing::debug!(place = %source.display(), "the old rank is busy; a first write starts new");
        return Ok((fresh(), None));
    };
    let old = without_paths(rank::load_from(std::slice::from_ref(source))).unwrap_or_else(fresh);
    Ok((old, Some(guard)))
}

/// The body of `kept`, at most [`MOST_BYTES`]: while it is larger, the data
/// paths seen least lately go, then the oldest open samples. When neither
/// is left and it is still larger, no body: the file before it stays.
fn fitted(kept: &mut Rank) -> Result<Vec<u8>, String> {
    loop {
        let body = serde_json::to_vec_pretty(kept).map_err(|e| e.to_string())?;
        if body.len() <= MOST_BYTES {
            return Ok(body);
        }
        if !crate::rank_path::drop_oldest(&mut kept.paths) && !crate::rank_list::drop_oldest(&mut kept.samples) {
            return Err(format!("the rank of {} bytes does not fit in {MOST_BYTES}; the file stays", body.len()));
        }
    }
}

/// The name of a temporary file of `commit`: the prefix, 16 hexadecimal
/// digits, the suffix.
pub const TEMP_PREFIX: &str = ".relay-rank.json.";
pub const TEMP_SUFFIX: &str = ".tmp";

/// Whether `name` is a temporary file of [`commit`], and only that.
#[cfg(unix)]
fn ours(name: &str) -> bool {
    name.strip_prefix(TEMP_PREFIX)
        .and_then(|rest| rest.strip_suffix(TEMP_SUFFIX))
        .is_some_and(|hex| hex.len() == 16 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The file `home/relay-rank.json` replaced with `body`, and whether the
/// replace is on disk for sure. On Unix: a private temporary file that
/// this call makes, written and synced, renamed over it, then the directory
/// synced (a failed sync leaves the new file in place, unconfirmed). On
/// Windows: `pod_core::files::replace_private`, which tells an unconfirmed
/// replace apart. A temporary file of this form that a stopped writer left
/// goes first: the lock is held, so no writer of this form writes one now.
/// A failure removes the temporary file of this call alone and leaves the
/// file as it was.
#[cfg(not(unix))]
fn commit(home: &Path, body: &[u8], _pin: Option<(u64, u64)>) -> Result<(PathBuf, bool), String> {
    let target = home.join(rank::FILE);
    let shown = |e: std::io::Error| format!("{}: {}", target.display(), pod_core::text::io_words(&e));
    faults::write().map_err(shown)?;
    let done = pod_core::files::replace_private(&target, body, 0o600, false).map_err(shown)?;
    Ok((target, done.unconfirmed().is_none()))
}

#[cfg(unix)]
fn commit(home: &Path, body: &[u8], pin: Option<(u64, u64)>) -> Result<(PathBuf, bool), String> {
    let target = home.join(rank::FILE);
    let shown = |e: std::io::Error| format!("{}: {}", target.display(), pod_core::text::io_words(&e));
    remove_stale(home);
    let tmp = home.join(format!("{TEMP_PREFIX}{:016x}{TEMP_SUFFIX}", crate::rank_path::random()));
    let file = crate::cache::create_new_private(&tmp).map_err(shown)?;
    if let Err(e) = staged(file, body, &tmp, &target, || pinned(home, pin)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(shown(e));
    }
    Ok((target, sync_dir(home)))
}

/// `body` into `file` (the temporary file `tmp`), synced and closed, then
/// renamed to `target`, only while `pinned` (the directory is the one of
/// the lock).
#[cfg(unix)]
fn staged(
    mut file: std::fs::File,
    body: &[u8],
    tmp: &Path,
    target: &Path,
    pinned: impl Fn() -> bool,
) -> std::io::Result<()> {
    faults::write()?;
    file.write_all(body)?;
    file.sync_all()?;
    drop(file);
    faults::before_rename(tmp);
    if !pinned() {
        return Err(std::io::Error::other("another directory took the name of the home; the file is not replaced"));
    }
    std::fs::rename(tmp, target)
}

/// Whether the lock file at the name `home` is still `pin` (the lock that
/// the change holds): the name still gives the directory that the change
/// locked and read.
#[cfg(unix)]
fn pinned(home: &Path, pin: Option<(u64, u64)>) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let now = std::fs::symlink_metadata(home.join(LOCK)).ok().map(|m| (m.dev(), m.ino()));
    pin.is_some() && now == pin
}

/// The sync of the entry of a renamed file: whether it is on disk for sure.
#[cfg(unix)]
fn sync_dir(dir: &Path) -> bool {
    !faults::dir_sync_fails() && std::fs::File::open(dir).and_then(|dir| dir.sync_all()).is_ok()
}

#[cfg(unix)]
fn remove_stale(home: &Path) {
    let Ok(entries) = std::fs::read_dir(home) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_str().is_some_and(ours) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The faults that a test puts in the writer of this thread: a failed
/// write (ENOSPC), a copy of the temporary file, a stop between the
/// temporary file and the rename.
#[cfg(test)]
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) mod faults {
    use std::cell::{Cell, RefCell};

    thread_local! {
        pub(crate) static WRITE: Cell<Option<i32>> = const { Cell::new(None) };
        pub(crate) static STOP_BEFORE_RENAME: Cell<bool> = const { Cell::new(false) };
        pub(crate) static STAGED: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
        pub(crate) static DIR_SYNC_FAILS: Cell<bool> = const { Cell::new(false) };
        pub(crate) static BEFORE_RENAME: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    }

    pub(super) fn dir_sync_fails() -> bool {
        DIR_SYNC_FAILS.get()
    }

    pub(super) fn write() -> std::io::Result<()> {
        match WRITE.get() {
            Some(code) => Err(std::io::Error::from_raw_os_error(code)),
            None => Ok(()),
        }
    }

    /// The bytes of the temporary file go to [`STAGED`]; with
    /// [`STOP_BEFORE_RENAME`], the writer says so and waits to be killed.
    pub(super) fn before_rename(tmp: &std::path::Path) {
        STAGED.with(|staged| *staged.borrow_mut() = std::fs::read(tmp).ok());
        if let Some(hook) = BEFORE_RENAME.with(|hook| hook.borrow_mut().take()) {
            hook();
        }
        if STOP_BEFORE_RENAME.get() {
            println!("staged {}", tmp.display());
            std::thread::sleep(std::time::Duration::from_secs(120));
        }
    }
}

#[cfg(not(test))]
mod faults {
    pub(super) fn write() -> std::io::Result<()> {
        Ok(())
    }
    #[cfg(unix)]
    pub(super) fn before_rename(_tmp: &std::path::Path) {}
    #[cfg(unix)]
    pub(super) fn dir_sync_fails() -> bool {
        false
    }
}

#[cfg(all(test, unix))]
#[path = "rank_store_tests.rs"]
mod tests;

#[cfg(all(test, unix))]
#[path = "rank_store_fault_tests.rs"]
mod fault_tests;
