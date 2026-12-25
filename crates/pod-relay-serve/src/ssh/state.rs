//! The directory of `podrelay serve --state DIR` (T-4529, T-2048): the pairs
//! of the reverse road and the nets, which a restart reads. Each file is
//! private (mode 0600, in a directory of mode 0700), and each write is whole
//! and durable: a file of its own, synced, renamed over the old one, and the
//! directory synced. So a stop in the middle of a write leaves the old file,
//! and a part of a new one that the next start removes.
//!
//! * `lock`: held while the daemon runs: a second one on the same directory
//!   would write over the first.
//! * `pairs.json`: the pairs of no net, with the digests of their tokens.
//! * `nets/OWNER.json`: the record of one net: its list, or the floor of its
//!   serial (`pod_relay_core::ssh::nets::record`).
//! * `nets/OWNER.pairs.json`: the pairs of that net.
//!
//! A file that cannot be read stops the start: a net whose serial is not
//! known would take an old list. No error names an owner to a client.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use pod_core::files::{self, Others};
use pod_core::lock::{FileLock, Mode};
use pod_core::{Event, Events};
use pod_relay_core::ssh::nets::OwnerId;
use pod_relay_core::ssh::nets::record::{FILE_MOST as RECORD_MOST, Record};
use pod_relay_core::ssh::pairs::{self, FILE_MOST as PAIRS_MOST, Keep, KeepNet, NET_FILE_MOST};

use super::EVENT;
use super::nets::{self, Admits, Limits, Nets};
use super::reverse::Pairs;
use super::reverse::link::system;

/// The directory of the nets.
const NETS: &str = "nets";
/// The ends of the names of the two files of a net.
const RECORD_END: &str = ".json";
const PAIRS_END: &str = ".pairs.json";

/// A directory of the state, held by this process.
pub struct State {
    dir: PathBuf,
    events: Arc<dyn Events>,
    _lock: FileLock,
}

/// What the files of the nets hold.
#[derive(Default)]
struct Files {
    records: Vec<(OwnerId, Record)>,
    /// The owner, the name of the file and its text.
    pairs: Vec<([u8; 32], String, String)>,
}

impl State {
    /// The directory `dir`, made when it is missing, closed to others, and
    /// locked.
    pub fn open(dir: &Path, events: Arc<dyn Events>) -> Result<Arc<State>, String> {
        let shown = dir.display();
        files::private_dir(dir).map_err(|e| format!("{shown}: {}", pod_core::text::io_words(&e)))?;
        let lock = FileLock::try_lock(&dir.join("lock"), Mode::Exclusive).map_err(|e| e.chain())?;
        let lock = lock.ok_or_else(|| format!("{shown}: another podrelay uses this directory"))?;
        Ok(Arc::new(State { dir: dir.to_path_buf(), events, _lock: lock }))
    }

    /// The pairs of before, each session with a cap of `session_bytes`, and
    /// with `served` the nets of before. A pair whose key its net does not
    /// name ends here: the daemon stopped between the two writes.
    pub fn read(
        self: &Arc<State>,
        session_bytes: u64,
        served: Option<(Limits, Option<Admits>)>,
        now_ms: u64,
    ) -> Result<(Pairs, Option<Arc<Nets>>), String> {
        let path = self.dir.join("pairs.json");
        let kept = text(&path, PAIRS_MOST)?;
        let (state, random) = (self.clone(), system());
        let keep: Keep = Arc::new(move |body: &[u8]| state.write(&state.dir.join("pairs.json"), Some(body)));
        let table = pairs::Pairs::open(random.clone(), kept.as_deref(), keep, &path.display().to_string(), now_ms)?;
        let Some((limits, admits)) = served else {
            return Ok((Pairs::of(table, random).with_session_bytes(session_bytes), None));
        };
        let dir = self.dir.join(NETS);
        files::private_dir(&dir).map_err(|e| format!("{}: {}", dir.display(), pod_core::text::io_words(&e)))?;
        let found = scan(&dir)?;
        let state = self.clone();
        let keep: KeepNet = Arc::new(move |owner: &[u8; 32], body: Option<&[u8]>| {
            state.write(&state.net(&OwnerId(*owner), PAIRS_END), body)
        });
        let table = table.with_nets(keep, &found.pairs, now_ms)?;
        let live = table.owners();
        for (owner, _, _) in found.pairs.iter().filter(|(owner, _, _)| !live.contains(owner)) {
            // Each of its pairs expired.
            self.write(&self.net(&OwnerId(*owner), PAIRS_END), None)?;
        }
        let state = self.clone();
        let keep: nets::Keep =
            Arc::new(move |owner: &OwnerId, body: Option<&[u8]>| state.write(&state.net(owner, RECORD_END), body));
        let started = Instant::now();
        let clock = Arc::new(move || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX));
        let held = Arc::new(Nets::open(found.records, keep, admits, limits, clock));
        let pairs = Pairs::of(table, random).with_session_bytes(session_bytes);
        for owner in live {
            nets::part(&held, &pairs, &OwnerId(owner));
        }
        Ok((pairs, Some(held)))
    }

    fn net(&self, owner: &OwnerId, end: &str) -> PathBuf {
        self.dir.join(NETS).join(format!("{}{end}", owner.hex()))
    }

    /// Write the file at `path` whole and durably, or remove it. The error
    /// can reach a client: it has the cause, and no path.
    fn write(&self, path: &Path, body: Option<&[u8]>) -> Result<(), String> {
        let failed = |e: io::Error| format!("the relay could not write its state: {}", e.kind());
        let Some(body) = body else {
            return match std::fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(failed(e)),
                _ => Ok(()),
            };
        };
        let commit = files::replace(path, body, files::Mode::Exact(0o600)).map_err(failed)?;
        if let Some(e) = commit.unconfirmed() {
            // The new file is in place: its name may not survive a power cut.
            let line = format!("the state is written, and its directory is not synced: {}", e.kind());
            self.events.event(Event::warn(EVENT, line));
        }
        Ok(())
    }
}

/// The text of the private file at `path`, `most` bytes at most; none where
/// there is no file.
fn text(path: &Path, most: u64) -> Result<Option<String>, String> {
    let Some(bytes) = files::read_own_bytes(path, Others::NoAccess, most)? else { return Ok(None) };
    String::from_utf8(bytes).map(Some).map_err(|_| format!("{}: not UTF-8", path.display()))
}

/// The files of the nets in `dir`. The part of a write that a stop cut is
/// removed; a file of another name is not read.
fn scan(dir: &Path) -> Result<Files, String> {
    let failed = |e: io::Error| format!("{}: {}", dir.display(), pod_core::text::io_words(&e));
    let mut found = Files::default();
    for entry in std::fs::read_dir(dir).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else { continue };
        if name.starts_with('.') && name.ends_with(".tmp") {
            std::fs::remove_file(&path).map_err(failed)?;
            continue;
        }
        let shown = path.display().to_string();
        if let Some(owner) = name.strip_suffix(PAIRS_END).and_then(OwnerId::parse) {
            if let Some(text) = text(&path, NET_FILE_MOST)? {
                found.pairs.push((owner.0, shown, text));
            }
        } else if let Some(owner) = name.strip_suffix(RECORD_END).and_then(OwnerId::parse) {
            let Some(bytes) = files::read_own_bytes(&path, Others::NoAccess, RECORD_MOST)? else { continue };
            let (named, record) = Record::from_file(&bytes).map_err(|why| format!("{shown}: {why}"))?;
            if named != owner {
                return Err(format!("{shown}: the record of another owner"));
            }
            found.records.push((owner, record));
        }
    }
    Ok(found)
}
