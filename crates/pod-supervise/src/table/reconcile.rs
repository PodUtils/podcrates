//! The reconcile of the table: each record that the table calls running and
//! whose launcher is gone becomes `Dead`, or the end that its launcher left.

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{Container, State, Table, lock_path, now, read, write};
use crate::Result;
use crate::Settings;
use crate::lock::{Lock, is_read_only};

/// Mark `Dead` each record that the table calls running and whose launcher
/// is gone, with the time of the notice. The reconciled table comes back,
/// with no output: whether it deserves a line is the question of the
/// caller.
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
    let guard = match Lock::exclusive(&s.table_lock) {
        Ok(g) => Some(g),
        Err(e) if is_read_only(&e) => None,
        Err(e) => return Err(e),
    };
    let mut table = read(s)?;
    let noted = mark_gone(s, &mut table);
    let (Some(_held), Some(noted)) = (guard.as_ref(), noted) else {
        return Ok(table);
    };
    match write(s, &table) {
        Ok(()) => {}
        Err(e) if is_read_only(&e) => return Ok(table),
        Err(e) => return Err(e),
    }
    // The end of each run is in the table on disk now: its side file goes.
    for id in noted {
        crate::end_note::remove(s, &id);
    }
    Ok(table)
}

/// Mark each record whose launcher is gone. `None` when no record changed,
/// else the ids whose end came from a side file (`end_note`).
fn mark_gone<X>(s: &Settings, table: &mut Table<X>) -> Option<Vec<String>> {
    let now = now();
    let mut changed = false;
    let mut noted = Vec::new();
    for c in table.containers.iter_mut() {
        if c.state != State::Running || !launcher_gone(s, &c.id) {
            continue;
        }
        changed = true;
        if gone(s, c, &now) {
            noted.push(c.id.clone());
        }
    }
    changed.then_some(noted)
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
