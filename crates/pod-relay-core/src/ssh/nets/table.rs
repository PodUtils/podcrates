//! The records of a relay, and the limits that keep a flood of new owners
//! from the owners that are there (section 6 of `docs/relay-nets.md`): a full
//! table refuses a new owner, and never drops, shortens or delays what it
//! holds. Each owner whose list it knows has a place, also for a time after
//! the list went.
//!
//! The time drops a list and forgets a floor, so a wrong clock could bring
//! back an old list: nothing goes by the time until the process ran a day
//! with its two clocks in agreement ([`STEADY_MS`]). The hourly work keeps
//! how long that was, so that a relay that starts each day gets there too.
//!
//! A put is on disk before it is in the table: the caller's [`Keep`] writes
//! the whole record in one step. Puts run one after the other; a read waits
//! for none of them.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::brake::{Brake, Braked, Clock, Who};
use super::super::pairs;
use super::record::{Checked, Decided, Due, Put, Record, decide};
use super::{
    AHEAD_S, Code, ENDED_S, Key, LATE_MS, LIFE_S, LIST_MOST, MEMBERS_MOST, NEXT_MS, OwnerId, REQUEST_MOST, Refusal,
    STEADY_MS, UNUSED_MS, VERSION, not_listed,
};

/// Write the record of an owner whole and durably, or remove it (`None`); or
/// say why it could not.
pub type Keep = Arc<dyn Fn(&OwnerId, Option<&[u8]>) -> Result<(), String> + Send + Sync>;
/// Whether the operator of the relay lets in the owner of a key; or why the
/// names cannot be read now, which drops no list and takes no new one.
pub type Admits = Arc<dyn Fn(&Key) -> Result<bool, String> + Send + Sync>;

/// Write the time that the two clocks agree, or say why it could not.
pub type KeepClock = Arc<dyn Fn(&[u8]) -> Result<(), String> + Send + Sync>;

const MINUTE_MS: u64 = 60_000;
const HOUR_MS: u64 = 3_600_000;
const DAY_MS: u64 = 86_400_000;

/// The limits of a relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The places of the lists: one for each list held, and for each that went
    /// in the last [`UNUSED_MS`].
    pub lists: usize,
    /// The records, the floors with them: at least `new_in_all` times the
    /// 400 days of a floor.
    pub records: usize,
    /// The changes of one owner in an hour.
    pub changes: usize,
    /// The new owners of one address, and of all, in a day.
    pub new_by_address: usize,
    pub new_in_all: usize,
    /// The requests of one address in a minute.
    pub requests: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { lists: 256, records: 65_536, changes: 120, new_by_address: 8, new_in_all: 160, requests: 600 }
    }
}

/// A record in the table, with its last use, which a read moves.
struct Entry {
    record: Record,
    used: AtomicU64,
}

impl Entry {
    fn new(record: Record) -> Arc<Entry> {
        Arc::new(Entry { used: AtomicU64::new(record.used_ms), record })
    }

    fn touch(&self, now_ms: u64) {
        self.used.fetch_max(now_ms, Ordering::Relaxed);
    }
}

/// What a put did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Took {
    pub serial: u64,
    pub taken_ms: u64,
    pub changed: bool,
}

/// What [`Nets::tidy`] did.
#[derive(Debug, Default)]
pub struct Tidied {
    /// The owners whose lists went: the caller ends their pairs.
    pub dropped: Vec<OwnerId>,
    /// Why a file was not written, or the names of the owners not read; the
    /// next call tries again.
    pub failed: Vec<String>,
}

/// The nets of a relay.
pub struct Nets {
    entries: Mutex<BTreeMap<OwnerId, Arc<Entry>>>,
    /// One put at a time.
    writing: Mutex<()>,
    keep: Keep,
    admits: Option<Admits>,
    limits: Limits,
    /// The clock that never goes back.
    clock: Clock,
    agree: Mutex<Agree>,
    keep_clock: Option<KeepClock>,
    changes: Brake,
    new_by_address: Brake,
    new_in_all: Brake,
    requests: Brake,
}

/// Since when the wall clock and the clock that never goes back agree.
#[derive(Debug, Clone, Copy)]
struct Agree {
    clock: u64,
    wall: u64,
    /// How long they agreed in the runs before this one.
    before: u64,
}

/// The time in agreement, as its file has it: how long, at the wall clock's
/// time of the last hourly work.
#[derive(Serialize, Deserialize)]
struct Ran {
    ran: u64,
    wall: u64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn slow_down(what: &str, braked: Braked) -> Refusal {
    Refusal::new(Code::SlowDown, format!("{what}; ask again in {} s", braked.wait_s)).wait(braked.wait_s)
}

impl Nets {
    /// The nets of `records`, the files of before; each change goes to
    /// `keep`. `admits` names the owners that the operator lets in; none:
    /// anyone. `clock` never goes back; `now_ms` is the wall clock's time.
    pub fn open(
        records: Vec<(OwnerId, Record)>,
        keep: Keep,
        admits: Option<Admits>,
        limits: Limits,
        clock: Clock,
        now_ms: u64,
    ) -> Nets {
        let entries = records.into_iter().map(|(owner, record)| (owner, Entry::new(record))).collect();
        let brake = |limit, window, places| Brake::new(limit, window, places, clock.clone());
        Nets {
            entries: Mutex::new(entries),
            writing: Mutex::default(),
            keep,
            admits,
            limits,
            changes: brake(limits.changes, HOUR_MS, limits.lists.saturating_add(limits.new_in_all)),
            new_by_address: brake(limits.new_by_address, DAY_MS, super::super::brake::ADDRESSES),
            new_in_all: brake(limits.new_in_all, DAY_MS, 1),
            requests: brake(limits.requests, MINUTE_MS, super::super::brake::ADDRESSES),
            agree: Mutex::new(Agree { clock: clock(), wall: now_ms, before: 0 }),
            keep_clock: None,
            clock,
        }
    }

    /// The same nets, whose time in agreement goes on from `kept`, the file of
    /// the run before, and is written by `keep` at each [`Nets::tidy`]. It goes
    /// on when this start is not before that file's time and [`LATE_MS`] past
    /// it at most: else the clock is wrong, or the relay was off, and the time
    /// begins again.
    pub fn with_clock(mut self, kept: Option<&str>, keep: KeepClock) -> Nets {
        self.keep_clock = Some(keep);
        let agree = self.agree.get_mut().unwrap_or_else(|e| e.into_inner());
        if let Some(kept) = kept.and_then(|kept| serde_json::from_str::<Ran>(kept).ok())
            && agree.wall >= kept.wall
            && agree.wall - kept.wall <= LATE_MS
        {
            agree.before = kept.ran.min(STEADY_MS);
        }
        self
    }

    fn entry(&self, owner: &OwnerId) -> Option<Arc<Entry>> {
        lock(&self.entries).get(owner).cloned()
    }

    /// Count a request of `who`.
    pub fn count(&self, who: Who) -> Result<(), Refusal> {
        let most = self.limits.requests;
        self.requests.take(who).map_err(|braked| slow_down(&format!("{most} requests of this address in 60 s"), braked))
    }

    /// Take `put` for `owner`, from `who`, at `now_ms`. The caller then ends
    /// what the keys that left opened, before it answers.
    pub fn put(&self, owner: &OwnerId, put: Put, who: Who, now_ms: u64) -> Result<Took, Refusal> {
        let checked = Checked::of(put, owner)?;
        match self.admits.as_ref().map(|admits| admits(&checked.index().owner)) {
            None | Some(Ok(true)) => {}
            Some(Ok(false)) => {
                let words = "this relay keeps the lists of the owners that it names alone";
                return Err(Refusal::new(Code::OwnerRefused, words));
            }
            Some(Err(_)) => {
                return Err(Refusal::new(Code::Store, "the relay cannot read the names of its owners").wait(60));
            }
        }
        let _writing = lock(&self.writing);
        let held = self.entry(owner);
        let mut record = match decide(held.as_ref().map(|entry| &entry.record), checked, now_ms)? {
            Decided::Taken(record) => *record,
            Decided::Same => {
                let entry = held.ok_or_else(not_listed)?;
                entry.touch(now_ms);
                let Record { serial, taken_ms, .. } = entry.record;
                return Ok(Took { serial, taken_ms, changed: false });
            }
        };
        match &held {
            // A deletion holds no list. It keeps the place that the owner has,
            // and gives none, so that no list comes back by it.
            Some(entry) if record.list.is_none() => {
                if !self.has_place(entry, now_ms) {
                    record.used_ms = entry.record.used_ms;
                }
            }
            held => self.room(held.as_deref(), who, now_ms)?,
        }
        self.changes
            .take(Who::Key(owner.0))
            .map_err(|braked| slow_down(&format!("{} changes of this owner in 1 h", self.limits.changes), braked))?;
        (self.keep)(owner, Some(&record.to_file(owner)))
            .map_err(|_| Refusal::new(Code::Store, "the relay could not write the list; nothing changed").wait(30))?;
        if held.is_none() {
            self.new_by_address.strike(who);
            self.new_in_all.strike(Who::Unknown);
        }
        let took = Took { serial: record.serial, taken_ms: record.taken_ms, changed: true };
        lock(&self.entries).insert(*owner, Entry::new(record));
        Ok(took)
    }

    /// Whether the owner of `entry` has a place among the lists. The owners
    /// that the operator names make no flood: the lists that are held count,
    /// so that the floors of a flood before take no place.
    fn has_place(&self, entry: &Entry, now_ms: u64) -> bool {
        match self.admits {
            None => entry.record.has_place(now_ms),
            Some(_) => entry.record.list.is_some(),
        }
    }

    /// Whether there is room for one more record of the owner whose record is
    /// `held`: an owner that has a place needs none.
    fn room(&self, held: Option<&Entry>, who: Who, now_ms: u64) -> Result<(), Refusal> {
        let full = |what: &str| Refusal::new(Code::Full, format!("this relay has no room for {what}; use another one"));
        if held.is_none() {
            if lock(&self.entries).len() >= self.limits.records {
                return Err(full("a new owner"));
            }
            let new = |braked| slow_down("too many new owners in 24 h", braked);
            self.new_by_address.held(who).map_err(new)?;
            self.new_in_all.held(Who::Unknown).map_err(new)?;
        }
        let taken = || lock(&self.entries).values().filter(|entry| self.has_place(entry, now_ms)).count();
        if !held.is_some_and(|entry| self.has_place(entry, now_ms)) && taken() >= self.limits.lists {
            return Err(full("one more list"));
        }
        Ok(())
    }

    /// The answer of a read by `key`, which holds the serial `have`: a key of
    /// the newest list, or the owner's.
    pub fn read(&self, owner: &OwnerId, key: &Key, have: u64, now_ms: u64) -> Result<Value, Refusal> {
        let entry = self.entry(owner).ok_or_else(not_listed)?;
        let record = &entry.record;
        if !record.names(key) && OwnerId::of(key) != *owner {
            return Err(not_listed());
        }
        entry.touch(now_ms);
        if record.is_unknown() {
            // No number: the owner would sign the next one, and its members,
            // which hold a higher one, would not take it.
            return Ok(json!({ "unknown": true, "now": now_ms, "changed": false, "held": false }));
        }
        let mut out = json!({ "serial": record.serial, "taken": record.taken_ms, "now": now_ms, "changed": false });
        match &record.list {
            None => {
                out["held"] = json!(false);
                out["deleted"] = json!(record.deleted);
            }
            Some(list) if have != record.serial => {
                out["changed"] = json!(true);
                if let (Some(out), Value::Object(fields)) = (out.as_object_mut(), list.put.json()) {
                    out.extend(fields);
                }
            }
            Some(_) => {}
        }
        Ok(out)
    }

    /// Whether `key` may make a pair and draw a leg in the net of `owner`
    /// now.
    pub fn member(&self, owner: &OwnerId, key: &Key, now_ms: u64) -> Result<(), Refusal> {
        self.member_beside(owner, key, None, now_ms)
    }

    /// Whether `key` may draw a leg to the node of `node`.
    pub fn leg(&self, owner: &OwnerId, key: &Key, node: &Key, now_ms: u64) -> Result<(), Refusal> {
        self.member_beside(owner, key, Some(node), now_ms)
    }

    fn member_beside(&self, owner: &OwnerId, key: &Key, node: Option<&Key>, now_ms: u64) -> Result<(), Refusal> {
        let entry = self.entry(owner).filter(|entry| entry.record.names(key)).ok_or_else(not_listed)?;
        entry.touch(now_ms);
        if entry.record.ended(now_ms) {
            let words = "the list ended by the clock of the relay; its owner signs a new one";
            return Err(Refusal { now_ms: Some(now_ms), ..Refusal::new(Code::Ended, words) });
        }
        if node.is_some_and(|node| !entry.record.names(node)) {
            return Err(Refusal::new(Code::NotInNet, "the key of the node is not in the list"));
        }
        Ok(())
    }

    /// Whether the newest list of `owner` names `key`, also one that ended:
    /// what the key opened stays.
    pub fn names(&self, owner: &OwnerId, key: &Key) -> bool {
        self.entry(owner).is_some_and(|entry| entry.record.names(key))
    }

    /// Whether the relay ran [`STEADY_MS`] with its wall clock in agreement
    /// with the clock that never goes back, [`AHEAD_S`] at most apart. A
    /// disagreement, as a clock that was set, begins the time again. The time
    /// is kept for the next start.
    fn steady(&self, now_ms: u64) -> Result<bool, String> {
        let clock = (self.clock)();
        let ran = {
            let mut agree = lock(&self.agree);
            let (ran, wall) = (clock.saturating_sub(agree.clock), now_ms.abs_diff(agree.wall));
            if now_ms < agree.wall || ran.abs_diff(wall) > AHEAD_S * 1000 {
                *agree = Agree { clock, wall: now_ms, before: 0 };
            }
            agree.before.saturating_add(clock.saturating_sub(agree.clock))
        };
        if let Some(keep) = &self.keep_clock {
            keep(&serde_json::to_vec(&Ran { ran, wall: now_ms }).map_err(|e| e.to_string())?)?;
        }
        Ok(ran >= STEADY_MS)
    }

    /// Drop each list that is not used, that ended, or whose owner the
    /// operator lets in no more; forget each floor that protects nothing
    /// more; and write the last use of the others once a day. The time does
    /// nothing before [`STEADY_MS`].
    pub fn tidy(&self, now_ms: u64) -> Tidied {
        let _writing = lock(&self.writing);
        let entries: Vec<_> = lock(&self.entries).iter().map(|(owner, entry)| (*owner, entry.clone())).collect();
        let mut done = Tidied::default();
        // A time that cannot be kept drops nothing by the time.
        let steady = self.steady(now_ms).unwrap_or_else(|why| {
            done.failed.push(why);
            false
        });
        for (owner, entry) in entries {
            let used = entry.used.load(Ordering::Relaxed);
            let admitted = match (&self.admits, &entry.record.list) {
                (Some(admits), Some(list)) => admits(&list.owner).unwrap_or_else(|why| {
                    done.failed.push(why);
                    true
                }),
                _ => true,
            };
            let due = match entry.record.due(used, now_ms) {
                _ if !admitted => Due::Drop,
                due if steady => due,
                _ => Due::Nothing,
            };
            let next = match due {
                Due::Forget => None,
                Due::Drop => Some(entry.record.floor(now_ms)),
                Due::Nothing if entry.record.list.is_some() && used >= entry.record.used_ms.saturating_add(DAY_MS) => {
                    Some(Record { used_ms: used, ..entry.record.clone() })
                }
                Due::Nothing => continue,
            };
            let file = next.as_ref().map(|record| record.to_file(&owner));
            if let Err(why) = (self.keep)(&owner, file.as_deref()) {
                done.failed.push(why);
                continue;
            }
            if entry.record.list.is_some() && next.as_ref().is_none_or(|record| record.list.is_none()) {
                done.dropped.push(owner);
            }
            let mut entries = lock(&self.entries);
            match next {
                Some(record) => entries.insert(owner, Entry::new(record)),
                None => entries.remove(&owner),
            };
        }
        done
    }

    /// The lists, and the floors with no list.
    pub fn counts(&self) -> (usize, usize) {
        let entries = lock(&self.entries);
        let lists = entries.values().filter(|entry| entry.record.list.is_some()).count();
        (lists, entries.len() - lists)
    }

    /// `nets` of `/relays.json`.
    pub fn offer(&self) -> Value {
        let l = &self.limits;
        json!({
            "version": VERSION,
            "owners": if self.admits.is_some() { "listed" } else { "anyone" },
            "owner_keys": [super::super::proof::ED25519],
            "limits": {
                "list_bytes": LIST_MOST,
                "request_bytes": REQUEST_MOST,
                "members": MEMBERS_MOST,
                "life_s": LIFE_S,
                "ahead_s": AHEAD_S,
                "lists": l.lists,
                "unused_s": UNUSED_MS / 1000,
                "ended_s": ENDED_S,
                "changes_per_hour": l.changes,
                "new_owners_per_address_day": l.new_by_address,
                "new_owners_per_day": l.new_in_all,
                "requests_per_minute": l.requests,
                "pairs_per_key": pairs::PER_KEY,
                "pairs_per_net": pairs::PER_NET,
                "leg_token_s": pairs::DRAWN_MS / 1000,
                "challenge_s": NEXT_MS / 1000,
            },
        })
    }
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
