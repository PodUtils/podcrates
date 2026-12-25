//! A relay list for a long run (one list for the process). `open` writes the
//! pool file again after a mint (`spawn_pool_refresh`), and the pool is read
//! once by [`select_relays`]: this list reads the pool file again at the next
//! open, only when its time of change, its size or its inode changed (a
//! write of the cache is a new file and a rename). `open` puts the hosts in
//! the order of its record of failures (`crate::failures::order`) at each
//! open: this list gives only the members.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use super::{Relay, RelayList, default_relay_host, select_relays};
use crate::cache::Cache;

/// The hosts of a run: the hosts that the user named, which stay as they
/// are, or the default host and the alternates of its pool, read again when
/// the pool file changed. The clones share the last read.
#[derive(Debug, Clone)]
pub struct LiveList(Hosts);

#[derive(Debug, Clone)]
enum Hosts {
    Fixed(RelayList),
    Pool {
        /// The default host: always the first host of the list.
        first: Relay,
        live: Arc<Mutex<Read>>,
    },
}

/// The last read of the pool file.
#[derive(Debug)]
struct Read {
    stamp: Stamp,
    list: RelayList,
}

/// The time of change, the size and the inode of the pool file in each
/// directory of the cache: `None` for a directory with no file.
type Stamp = Vec<Option<(SystemTime, u64, u64)>>;

impl LiveList {
    /// The hosts of [`select_relays`]: the flag, else the consumer's
    /// variable (`env`), which stay as they are; else the default host and
    /// the alternates of its pool in `cache`, as the cache holds it now.
    pub fn select(flag: Option<&str>, env: Option<String>, cache: &Cache) -> Result<LiveList, String> {
        let named = select_relays(flag, env, &[])?;
        if named.explicit {
            return Ok(LiveList::fixed(named));
        }
        let first = Relay { host: default_relay_host().to_string(), port: 443 };
        let stamp = stamp(cache);
        let list = read(cache).unwrap_or(named);
        Ok(LiveList(Hosts::Pool { first, live: Arc::new(Mutex::new(Read { stamp, list })) }))
    }

    /// A list that stays as it is.
    pub fn fixed(list: RelayList) -> LiveList {
        LiveList(Hosts::Fixed(list))
    }

    /// The first host. The first host of a pool never changes.
    pub fn first(&self) -> &Relay {
        match &self.0 {
            Hosts::Fixed(list) => list.primary(),
            Hosts::Pool { first, .. } => first,
        }
    }

    /// The hosts to try now. A pool file that changed since the last read is
    /// read again; a list with another first host keeps the last list.
    pub fn current(&self, cache: &Cache) -> RelayList {
        let (first, live) = match &self.0 {
            Hosts::Fixed(list) => return list.clone(),
            Hosts::Pool { first, live } => (first, live),
        };
        let mut last = live.lock().unwrap_or_else(PoisonError::into_inner);
        let now = stamp(cache);
        if now != last.stamp {
            match read(cache) {
                Some(list) if list.primary() == first => {
                    if list != last.list {
                        tracing::info!(relay = %first.name(), hosts = list.hosts.len(), "the relay pool changed; the next open uses it");
                    }
                    last.list = list;
                }
                _ => {
                    tracing::warn!(relay = %first.name(), "the relay pool gives another first host; the last list stays")
                }
            }
            last.stamp = now;
        }
        last.list.clone()
    }
}

/// The default host and up to `MAX_ALTERNATES` hosts of its pool in `cache`
/// (the seed when no pool is cached).
fn read(cache: &Cache) -> Option<RelayList> {
    let pool = crate::pool::alternates(cache, default_relay_host());
    select_relays(None, None, &pool).ok()
}

/// The [`Stamp`] of the pool file of the default host in `cache`.
fn stamp(cache: &Cache) -> Stamp {
    let name = crate::pool::file_name(default_relay_host());
    cache
        .read_dirs()
        .iter()
        .map(|dir: &PathBuf| {
            let path = dir.join(&name);
            let meta = std::fs::metadata(&path).ok()?;
            Some((meta.modified().ok()?, meta.len(), inode(&path, &meta)))
        })
        .collect()
}

#[cfg(unix)]
fn inode(_: &Path, meta: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::ino(meta)
}

/// The number of the file: two writes in one tick of the clock of Windows
/// have the same time, and can have the same size.
#[cfg(windows)]
fn inode(path: &Path, _: &std::fs::Metadata) -> u64 {
    std::fs::File::open(path).and_then(|file| pod_core::files::file_index(&file)).unwrap_or(0)
}

/// No number of a file: the time of change and the size alone.
#[cfg(not(any(unix, windows)))]
fn inode(_: &Path, _: &std::fs::Metadata) -> u64 {
    0
}
