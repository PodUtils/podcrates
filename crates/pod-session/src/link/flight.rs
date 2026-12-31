//! The records in flight of a link, sent and not acknowledged, and the
//! window that counts their heads (T-1450). Each `DATA` record adds a head
//! of [`HEAD`] bytes to its payload: a window that counted the payload
//! alone let a far end that writes one byte at a time send 14 bytes for
//! each byte of its window, past what a relay holds for a slow receiver
//! and past the cap of a leg.

use std::collections::VecDeque;

use super::Link;
use crate::record::{HEADER, MAX_DATA};

/// The bytes of a `DATA` record besides its payload: the head and the
/// offset.
pub const HEAD: usize = HEADER + 8;

/// The most runs that a link keeps. Past it, the last run takes each new
/// record: its records count until the last of them is acknowledged, so the
/// count stays at or above the true one, and the memory stays bounded: 128
/// KiB. The largest window of the pair's road then holds records of 768 bytes
/// with a true count.
const MOST_RUNS: usize = 8192;

/// The ends of the records in flight, in runs of records: each run is the
/// end offset of its last record and the count of its records.
#[derive(Debug, Default, Clone)]
pub(crate) struct Flight {
    runs: VecDeque<(u64, u32)>,
    records: u64,
}

impl Flight {
    /// A record that ends at `end` went out.
    pub(crate) fn sent(&mut self, end: u64) {
        self.records += 1;
        if self.runs.len() >= MOST_RUNS
            && let Some(last) = self.runs.back_mut()
        {
            *last = (end, last.1.saturating_add(1));
            return;
        }
        self.runs.push_back((end, 1));
    }

    /// The peer has each byte below `offset`: the runs that end at or below
    /// it are no longer in flight.
    pub(crate) fn acknowledged(&mut self, offset: u64) {
        while let Some(&(end, count)) = self.runs.front() {
            if end > offset {
                return;
            }
            self.records -= u64::from(count);
            self.runs.pop_front();
        }
    }

    /// The count of records in flight.
    pub(crate) fn records(&self) -> u64 {
        self.records
    }

    /// The count of records in flight that end at or below `offset`.
    fn before(&self, offset: u64) -> u64 {
        self.runs.iter().take_while(|(end, _)| *end <= offset).map(|&(_, count)| u64::from(count)).sum()
    }

    /// The records of the bytes from `start` to `end`, cut at [`MAX_DATA`]
    /// as a resume cuts them, in place of each record before.
    pub(crate) fn again(&mut self, start: u64, end: u64) {
        self.runs.clear();
        self.records = 0;
        let mut at = start;
        while at < end {
            at = end.min(at + MAX_DATA as u64);
            self.sent(at);
        }
    }
}

impl Link {
    /// [`Link::room`] on a link whose records in flight, those sent and not
    /// acknowledged, stay within `window` bytes: their payload, a head of
    /// [`HEAD`] bytes for each, and the head of the next record. With no
    /// replay buffer no byte is acknowledged, and the window holds nothing
    /// back. With nothing in flight, a byte may always go, so that a link
    /// always moves.
    pub fn room_within(&self, window: Option<usize>) -> usize {
        let Some(window) = window else { return self.room() };
        if self.replay.is_none() {
            return self.room().min(window.max(1));
        }
        let heads = usize::try_from(self.flight.records() + 1).unwrap_or(usize::MAX).saturating_mul(HEAD);
        let within = window.saturating_sub(self.kept().saturating_add(heads));
        let within = if self.kept() == 0 { within.max(1) } else { within };
        self.room().min(within)
    }

    /// The bytes of the records in flight: their payload and their heads.
    pub fn in_flight(&self) -> u64 {
        self.kept() as u64 + self.flight.records() * HEAD as u64
    }

    /// The wire bytes up to this send. A resume can still have later records in the buffer.
    pub(crate) fn flight_through(&self, end: u64) -> u64 {
        if end == self.sent() {
            return self.in_flight();
        }
        end.saturating_sub(self.acknowledged()) + self.flight.before(end) * HEAD as u64
    }

    /// Whether the encoded record `record`, which a resume sends again, keeps
    /// the records in flight within `window` once sent, their heads counted:
    /// a buffer filled on another road can hold more than this link may
    /// carry at once. A `DATA` with nothing in flight before it fits, so a
    /// link always moves, and another record carries no bytes of the
    /// session.
    pub fn again_fits(&self, record: &[u8], window: Option<usize>) -> bool {
        let (Some(window), Some((start, end))) = (window, data_span(record)) else { return true };
        let acknowledged = self.acknowledged();
        if start <= acknowledged {
            return true;
        }
        let heads = (self.flight.before(start) + 1).saturating_mul(HEAD as u64);
        end.saturating_sub(acknowledged).saturating_add(heads) <= window as u64
    }
}

/// The offsets of the session's bytes that an encoded `DATA` record carries,
/// from its first byte to the one after its last; `None` for another record.
fn data_span(record: &[u8]) -> Option<(u64, u64)> {
    if record.first() != Some(&crate::record::kind::DATA) {
        return None;
    }
    let offset: [u8; 8] = record.get(5..13)?.try_into().ok()?;
    let start = u64::from_be_bytes(offset);
    Some((start, start + (record.len() - HEAD) as u64))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs past the most merge into the last one, which counts until its
    /// last record is acknowledged: never fewer records than are in flight.
    #[test]
    fn the_runs_stay_bounded_and_never_count_too_few() {
        let mut flight = Flight::default();
        for end in 1..=(MOST_RUNS as u64 + 100) {
            flight.sent(end);
        }
        assert_eq!(flight.runs.len(), MOST_RUNS);
        assert_eq!(flight.records(), MOST_RUNS as u64 + 100);
        flight.acknowledged(MOST_RUNS as u64 - 1);
        assert_eq!(flight.records(), 101, "the last run holds its 101 records");
        flight.acknowledged(MOST_RUNS as u64 + 50);
        assert_eq!(flight.records(), 101, "a run counts until its last record");
        flight.acknowledged(MOST_RUNS as u64 + 100);
        assert_eq!(flight.records(), 0);
        flight.again(10, 10 + 2 * MAX_DATA as u64 + 1);
        assert_eq!((flight.records(), flight.before(10 + MAX_DATA as u64)), (3, 1));
    }
}
