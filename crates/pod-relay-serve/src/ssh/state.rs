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
//! * `clock.json`: how long the relay ran with its clocks in agreement, and
//!   when that was last seen.
//! * `nets/OWNER.json`: the record of one net: its list, or the floor of its
//!   serial (`pod_relay_core::ssh::nets::record`).
//! * `nets/OWNER.pairs.json`: the pairs of that net.
//!
//! A file of one net that was read and is no record, or that is too large, is
//! set aside, `FILE.bad`, with a warning, and each other net goes on. A file
//! that the host does not let the daemon read (its mode, its user, the disk)
//! stops the start: its content is good, and the operator repairs it. The nodes of that net pair again. A
//! net whose record is set aside has the floor [`Record::unknown`]: the relay
//! takes no index of it that was issued before the file was written. The file
//! that is set aside keeps that floor across a restart, until the record is
//! written again. No error names an owner to a client.

use std::collections::BTreeMap;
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
/// The end of the name of a file that is set aside.
const BAD_END: &str = ".bad";

/// A directory of the state, held by this process.
pub struct State {
    dir: PathBuf,
    events: Arc<dyn Events>,
    _lock: FileLock,
}

/// What the files of the nets hold.
#[derive(Default)]
struct Files {
    records: BTreeMap<OwnerId, Record>,
    /// The owner, and the text of the file.
    pairs: Vec<([u8; 32], String)>,
    /// When each record that is set aside was written, in ms.
    aside: BTreeMap<OwnerId, u64>,
}

/// Remove the parts of the writes of `dir` that a stop cut: under the lock no
/// other process writes one.
fn drop_parts(dir: &Path) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        if (name.starts_with(".pairs.json-") || name.starts_with(".clock.json-")) && name.ends_with(".tmp") {
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

impl State {
    /// The directory `dir`, made when it is missing, closed to others, and
    /// locked.
    pub fn open(dir: &Path, events: Arc<dyn Events>) -> Result<Arc<State>, String> {
        let shown = dir.display();
        files::private_dir(dir).map_err(|e| format!("{shown}: {}", pod_core::text::io_words(&e)))?;
        let lock = FileLock::try_lock(&dir.join("lock"), Mode::Exclusive).map_err(|e| e.chain())?;
        let lock = lock.ok_or_else(|| format!("{shown}: another podrelay uses this directory"))?;
        drop_parts(dir).map_err(|e| format!("{shown}: {}", pod_core::text::io_words(&e)))?;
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
        let kept = text(&path, PAIRS_MOST).map_err(Fault::words)?;
        let (state, random) = (self.clone(), system());
        let keep: Keep = Arc::new(move |body: &[u8]| state.write(&state.dir.join("pairs.json"), Some(body)));
        let table = pairs::Pairs::open(random.clone(), kept.as_deref(), keep, &path.display().to_string(), now_ms)?;
        let Some((limits, admits)) = served else {
            return Ok((Pairs::of(table, random).with_session_bytes(session_bytes), None));
        };
        let dir = self.dir.join(NETS);
        files::private_dir(&dir).map_err(|e| format!("{}: {}", dir.display(), pod_core::text::io_words(&e)))?;
        let mut found = self.scan(&dir)?;
        // The floor of a record that is set aside, where no newer one is.
        for (owner, written_ms) in found.aside {
            found.records.entry(owner).or_insert_with(|| Record::unknown(written_ms));
        }
        let state = self.clone();
        let keep: KeepNet = Arc::new(move |owner: &[u8; 32], body: Option<&[u8]>| {
            state.write(&state.net(&OwnerId(*owner), PAIRS_END), body)
        });
        let (table, bad) = table.with_nets(keep, &found.pairs, now_ms);
        for (owner, why) in &bad {
            self.set_aside(&self.net(&OwnerId(*owner), PAIRS_END), why);
        }
        let live = table.owners();
        for (owner, _) in found.pairs.iter().filter(|(owner, _)| !live.contains(owner)) {
            // Each of its pairs expired, or the file is set aside.
            let _ = self.write(&self.net(&OwnerId(*owner), PAIRS_END), None);
        }
        let state = self.clone();
        let keep: nets::Keep = Arc::new(move |owner: &OwnerId, body: Option<&[u8]>| {
            let path = state.net(owner, RECORD_END);
            state.write(&path, body)?;
            // The record is known again, or nothing is left to protect: one
            // that is set aside and stays does no harm beside a newer record.
            let _ = state.write(&bad_of(&path), None);
            Ok(())
        });
        let started = Instant::now();
        let clock = Arc::new(move || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX));
        // A file of the clock that is damaged is none: the time begins again.
        let path = self.dir.join("clock.json");
        let kept = match text(&path, 1024) {
            Ok(kept) => kept,
            Err(fault) => fault.bad().map(|_| None)?,
        };
        let state = self.clone();
        let keep_clock = Arc::new(move |body: &[u8]| state.write(&path, Some(body)));
        let held = Nets::open(found.records.into_iter().collect(), keep, admits, limits, clock, now_ms);
        let held = Arc::new(held.with_clock(kept.as_deref(), keep_clock));
        let pairs = Pairs::of(table, random).with_session_bytes(session_bytes);
        // The owners that the operator lets in no more, before the first
        // request; the time drops nothing here.
        let done = held.tidy(now_ms);
        if let Some(why) = done.failed.first() {
            self.events.event(Event::warn(EVENT, format!("net: the lists stay as they are: {why}")));
        }
        for owner in live {
            nets::part(&held, &pairs, &OwnerId(owner));
        }
        Ok((pairs, Some(held)))
    }

    fn net(&self, owner: &OwnerId, end: &str) -> PathBuf {
        self.dir.join(NETS).join(format!("{}{end}", owner.hex()))
    }

    /// Set the file at `path` aside, for the operator to look at: one net's
    /// fault stops no other net.
    fn set_aside(&self, path: &Path, why: &str) {
        let shown = path.display();
        let kept = match std::fs::rename(path, bad_of(path)) {
            Ok(()) => format!("it is {shown}{BAD_END} now"),
            Err(e) => format!("it stays: {}", pod_core::text::io_words(&e)),
        };
        self.events.event(Event::warn(EVENT, format!("{shown}: not used: {why}; {kept}")));
    }

    /// The files of the nets in `dir`. The part of a write that a stop cut is
    /// removed; a file of another name is not read; a file that cannot be
    /// used is set aside.
    fn scan(&self, dir: &Path) -> Result<Files, String> {
        let failed = |e: io::Error| format!("{}: {}", dir.display(), pod_core::text::io_words(&e));
        let mut found = Files::default();
        for entry in std::fs::read_dir(dir).map_err(failed)? {
            let path = entry.map_err(failed)?.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else { continue };
            let owner_of = |end: &str| name.strip_suffix(end).and_then(OwnerId::parse);
            if name.starts_with('.') && name.ends_with(".tmp") {
                std::fs::remove_file(&path).map_err(failed)?;
            } else if let Some(owner) = owner_of(PAIRS_END) {
                match text(&path, NET_FILE_MOST) {
                    Ok(text) => found.pairs.extend(text.map(|text| (owner.0, text))),
                    Err(fault) => self.set_aside(&path, &fault.bad()?),
                }
            } else if let Some(owner) = owner_of(RECORD_END) {
                match record(&path, &owner) {
                    Ok(record) => found.records.extend(record.map(|record| (owner, record))),
                    Err(fault) => {
                        let why = fault.bad()?;
                        found.aside.insert(owner, written_ms(&path));
                        self.set_aside(&path, &why);
                    }
                }
            } else if let Some(owner) =
                name.strip_suffix(BAD_END).and_then(|name| name.strip_suffix(RECORD_END).and_then(OwnerId::parse))
            {
                found.aside.insert(owner, written_ms(&path));
            }
        }
        Ok(found)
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

/// Why a file of the state gave nothing.
enum Fault {
    /// It was read, and is not what it must be, or is too large to be it.
    Bad(String),
    /// The host did not let it be read.
    Unread(String),
}

impl Fault {
    /// Why the file is bad; `Err` stops the start, with the file and the
    /// repair.
    fn bad(self) -> Result<String, String> {
        match self {
            Fault::Bad(why) => Ok(why),
            unread => Err(unread.words()),
        }
    }

    fn words(self) -> String {
        match self {
            Fault::Bad(why) => why,
            Fault::Unread(why) => format!(
                "{why}; give each file of the state to the user of podrelay alone (chown, chmod 600) and start \
                 again; do not remove a file, as it holds the serial of a net"
            ),
        }
    }
}

/// The bytes of the private file at `path`; none where there is no file.
fn bytes(path: &Path, most: u64) -> Result<Option<Vec<u8>>, Fault> {
    let large = std::fs::symlink_metadata(path).is_ok_and(|file| file.is_file() && file.len() > most);
    if large {
        return Err(Fault::Bad(format!("{}: more than {most} bytes", path.display())));
    }
    files::read_own_bytes(path, Others::NoAccess, most).map_err(Fault::Unread)
}

/// The text of the private file at `path`, `most` bytes at most.
fn text(path: &Path, most: u64) -> Result<Option<String>, Fault> {
    let Some(bytes) = bytes(path, most)? else { return Ok(None) };
    String::from_utf8(bytes).map(Some).map_err(|_| Fault::Bad(format!("{}: not UTF-8", path.display())))
}

/// The record of `owner` at `path`.
fn record(path: &Path, owner: &OwnerId) -> Result<Option<Record>, Fault> {
    let Some(bytes) = bytes(path, RECORD_MOST)? else { return Ok(None) };
    let (named, record) = Record::from_file(&bytes).map_err(Fault::Bad)?;
    if named != *owner {
        return Err(Fault::Bad("the record of another owner".into()));
    }
    Ok(Some(record))
}

/// The name of the file at `path` once it is set aside.
fn bad_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(BAD_END);
    PathBuf::from(name)
}

/// When the file at `path` was written, in ms since the epoch; now, where the
/// host does not say it.
fn written_ms(path: &Path) -> u64 {
    let since = |at: std::time::SystemTime| at.duration_since(std::time::UNIX_EPOCH).ok();
    let written = std::fs::metadata(path).and_then(|file| file.modified()).ok().and_then(since);
    written.and_then(|at| u64::try_from(at.as_millis()).ok()).unwrap_or_else(super::now_ms)
}
