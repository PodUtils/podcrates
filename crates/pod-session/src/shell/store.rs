//! The records of a directory: one file for each name, under one lock.

use std::path::{Path, PathBuf};

use pod_core::lock::{FileLock, Mode};

use super::{MAX_RECORDS, Record, Refused, parse};

/// The suffix of a record's file.
const SUFFIX: &str = ".session";
/// The file of the lock.
const LOCK: &str = "store.lock";

/// A directory of records that this process holds. The lock is an `flock`:
/// it ends with the process, so a reboot leaves no stale lock.
#[derive(Debug)]
pub struct Store {
    dir: PathBuf,
    _lock: FileLock,
}

/// A record that was read, with what the caller needs to start its shell.
#[derive(Debug, PartialEq, Eq)]
pub struct Restored {
    pub record: Record,
    /// Whether the working directory is still there. When it is not, the
    /// caller starts the shell in another directory.
    pub cwd_found: bool,
}

/// What [`Store::adopt`] read: the records, and one line for each file that
/// it refused. A refused file does not stop the others.
#[derive(Debug, Default)]
pub struct Adopted {
    pub restored: Vec<Restored>,
    pub refused: Vec<(String, Refused)>,
}

fn file_error(path: &Path, e: &std::io::Error) -> Refused {
    Refused::File(format!("{}: {}", path.display(), pod_core::text::io_words(e)))
}

impl Store {
    /// Open the private directory `dir` (made when it is missing) and lock
    /// it. Another process that holds the lock gives [`Refused::Locked`].
    pub fn open(dir: &Path) -> Result<Store, Refused> {
        pod_core::files::private_dir(dir).map_err(|e| file_error(dir, &e))?;
        match FileLock::try_lock(&dir.join(LOCK), Mode::Exclusive) {
            Ok(Some(lock)) => Ok(Store { dir: dir.to_path_buf(), _lock: lock }),
            Ok(None) => Err(Refused::Locked),
            Err(f) => Err(Refused::File(f.to_string())),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}{SUFFIX}"))
    }

    /// Write `record` over the file of its name: durable and private
    /// (`pod_core::files::replace_private`). A reader sees the old file or
    /// the new one, whole.
    pub fn save(&self, record: &Record) -> Result<(), Refused> {
        let body = record.encode()?;
        let path = self.path(&record.name);
        // A directory sync that fails leaves the file in place: the next
        // save writes it again.
        pod_core::files::replace_private(&path, &body, 0o600, false).map(drop).map_err(|e| file_error(&path, &e))
    }

    /// The record `name`. A file that others can open, a file of another
    /// version and a file that is cut short are refused.
    pub fn load(&self, name: &str) -> Result<Record, Refused> {
        let path = self.path(name);
        let text = pod_core::files::read_private_up_to(&path, parse::MAX_FILE).map_err(Refused::File)?;
        let record = Record::decode(text.as_bytes())?;
        if record.name != name {
            return Err(Refused::Damaged("name is not the name of the file"));
        }
        Ok(record)
    }

    /// Remove the record `name`. A missing record is no error.
    pub fn remove(&self, name: &str) -> Result<(), Refused> {
        let path = self.path(name);
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(file_error(&path, &e)),
            _ => Ok(()),
        }
    }

    /// The names of the files of records, sorted, [`MAX_RECORDS`] at most.
    pub fn list(&self) -> Result<Vec<String>, Refused> {
        let entries = std::fs::read_dir(&self.dir).map_err(|e| file_error(&self.dir, &e))?;
        let mut names: Vec<String> = entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter_map(|file| file.strip_suffix(SUFFIX).map(str::to_owned))
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort();
        names.truncate(MAX_RECORDS);
        Ok(names)
    }

    /// Read each record, for a start of `serve` or `node` after a reboot.
    pub fn adopt(&self) -> Result<Adopted, Refused> {
        let mut out = Adopted::default();
        for name in self.list()? {
            match self.load(&name) {
                Ok(record) => {
                    let cwd_found = record.cwd.is_dir();
                    out.restored.push(Restored { record, cwd_found });
                }
                Err(why) => out.refused.push((name, why)),
            }
        }
        Ok(out)
    }
}
