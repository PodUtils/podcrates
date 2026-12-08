//! The reconcile of the table: each record that the table calls running and
//! whose launcher is gone becomes `Dead`, or the end that its launcher left.
//! A record of `--rm` whose launcher is gone goes, with its tree: no
//! launcher is left to remove it.

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{Container, State, Table, lock_path, now, read, write};
use crate::Result;
use crate::Settings;
use crate::lock::{Lock, is_read_only};

/// The answer of [`reconcile_removed`].
#[derive(Debug, Clone)]
pub struct Reconciled<X> {
    /// The reconciled table, as on disk after the reconcile.
    pub table: Table<X>,
    /// Each record of `--rm` that the reconcile removed from the table, as
    /// it was marked: the consumer removes its own state of each one.
    /// Empty when the store refused the write.
    pub removed: Vec<Container<X>>,
}

/// Mark `Dead` each record that the table calls running and whose launcher
/// is gone, with the time of the notice. The reconciled table comes back,
/// with no output: whether it deserves a line is the question of the
/// caller.
///
/// A record of `--rm` ([`crate::auto_remove`]) whose launcher is gone is
/// not in the table that comes back: the reconcile removes it and its
/// directory, as the launcher does at the end of a run (PodUtils/podvm#742).
/// A consumer that keeps state of its own for a record calls
/// [`reconcile_removed`], which gives each removed record.
///
/// A store that the caller cannot write (`EROFS`, `EACCES`; a read-only
/// mount or a mode) gives the reconciled table with no lock and no write
/// (PodUtils/podvm#709). The read needs no lock: a write replaces the table
/// with a rename, so a reader sees a whole table. A reconcile that changes
/// no record writes nothing.
pub fn reconcile<X>(s: &Settings) -> Result<Table<X>>
where
    X: Clone + Serialize + DeserializeOwned,
{
    Ok(reconcile_removed(s)?.table)
}

/// [`reconcile`], and each record of `--rm` that it removed
/// (PodUtils/podvm#789): only the reconcile that writes the table knows
/// which records it removed.
pub fn reconcile_removed<X>(s: &Settings) -> Result<Reconciled<X>>
where
    X: Clone + Serialize + DeserializeOwned,
{
    let guard = match Lock::exclusive(&s.table_lock) {
        Ok(g) => Some(g),
        Err(e) if is_read_only(&e) => None,
        Err(e) => return Err(e),
    };
    let mut table = read(s)?;
    let marked = mark_gone(s, &mut table);
    let kept = |table| Ok(Reconciled { table, removed: Vec::new() });
    let (Some(_held), Some(Marked { noted, removed })) = (guard.as_ref(), marked) else {
        return kept(table);
    };
    // A store that refuses the write keeps each record: the answer is the
    // table on disk, reconciled.
    let (gone, kept_records): (Vec<_>, Vec<_>) =
        table.containers.iter().cloned().partition(|c| removed.contains(&c.id));
    let written = Table { version: table.version, containers: kept_records };
    match write(s, &written) {
        Ok(()) => {}
        Err(e) if is_read_only(&e) => return kept(table),
        Err(e) => return Err(e),
    }
    // The end of each run is in the table on disk now: its side file goes.
    for id in noted {
        crate::end_note::remove(s, &id);
    }
    // The tree goes after the record, as at the end of a run of `--rm`.
    for id in removed {
        if let Some(dir) = super::contained(s, &id) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    Ok(Reconciled { table: written, removed: gone })
}

/// The records that a reconcile changed.
struct Marked {
    /// The ids whose end came from a side file (`end_note`).
    noted: Vec<String>,
    /// The ids of `--rm`: the record and its tree go.
    removed: Vec<String>,
}

/// Mark each record whose launcher is gone. `None` when no record changed.
fn mark_gone<X>(s: &Settings, table: &mut Table<X>) -> Option<Marked> {
    let now = now();
    let mut changed = false;
    let mut marked = Marked { noted: Vec::new(), removed: Vec::new() };
    for c in table.containers.iter_mut() {
        if c.state != State::Running || !launcher_gone(s, &c.id) {
            continue;
        }
        changed = true;
        if gone(s, c, &now) {
            marked.noted.push(c.id.clone());
        }
        if c.rm {
            marked.removed.push(c.id.clone());
        }
    }
    changed.then_some(marked)
}

/// True when the launcher of `id` is gone. The whole test: a launcher holds
/// the lock of its container for its whole life.
fn launcher_gone(s: &Settings, id: &str) -> bool {
    let path = lock_path(s, id);
    if !path.exists() {
        return true;
    }
    let probe = match Lock::try_exclusive(&path) {
        Err(e) if is_read_only(&e) => Lock::try_exclusive_existing(&path),
        r => r,
    };
    match probe {
        Ok(Some(_free)) => true,
        // Held: the launcher is alive and the record is true.
        Ok(None) => false,
        // The question failed. That is no answer, so the record stays as
        // it is.
        Err(_) => false,
    }
}

/// The record of a launcher that is gone: its end where it left one in a
/// side file (`end_note`), else `Dead`. True when the end came from the
/// side file.
fn gone<X>(s: &Settings, c: &mut Container<X>, now: &str) -> bool {
    match crate::end_note::read(s, &c.id) {
        Some(note) => {
            crate::launcher::ended(c, note.code);
            c.end = note.end;
            true
        }
        None => {
            c.mark_dead(now);
            false
        }
    }
}
