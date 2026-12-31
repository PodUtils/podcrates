//! The window of a link that follows its path ([`crate::pace`]), between the
//! pump's parts: the reader of the application says what it sends, the reader
//! of the link says what was acknowledged, and the questions go through the
//! outbox, before the next `DATA`.

use std::sync::Mutex;
use std::time::Duration;

use tokio::time::Instant;

use super::outbox::Outbox;
use super::{End, Watch, lock};
use crate::link::Link;
use crate::pace::Pace;

/// The pace of one link, and the value of its last `PING`.
#[derive(Debug)]
pub(super) struct Paced {
    pace: Pace,
    asked: u64,
}

/// The pace that a link leaves for the next one over the same relay.
#[derive(Debug)]
pub(super) struct Left {
    road: u64,
    pace: Pace,
}

/// A link that a newer one stopped was alive when it said something in this
/// time: a move stopped it, and not a spare link beside a silent one, which
/// opens after 1 s at least (`crate::beside::SPARE_SOONEST`).
const ALIVE: Duration = crate::beside::SPARE_SOONEST;

impl Watch {
    /// The pace that a link which ended as `end` leaves: only a move leaves
    /// one, as the path of a lost link can be the cause of the loss. `retired`:
    /// this side moved the session. The far end of a move hears `RETIRE`, or
    /// its new link stops the old one first, whose last bytes came at `heard`.
    pub(super) fn leaves(&self, end: &End, retired: bool, heard: Instant) -> Option<Left> {
        let stopped = self.ends_links && matches!(end, End::Stopped) && heard.elapsed() < ALIVE;
        let paced = self.pace.as_ref().filter(|_| retired || stopped || matches!(end, End::Retired))?;
        let most = self.window?;
        let pace = std::mem::replace(&mut lock(paced).pace, Pace::new(most));
        Some(Left { road: self.road, pace })
    }

    /// Go on with the pace that the link before this one `left`, where both go
    /// over the same relay; else this link measures from the start.
    pub(super) fn goes_on(&self, left: Option<Left>) {
        let (Some(left), Some(paced), Some(most)) = (left, &self.pace, self.window) else { return };
        if self.road != 0 && left.road == self.road {
            lock(paced).pace = left.pace.moved(most);
        }
    }

    /// This watch, for a link whose bytes in flight follow its path under the
    /// window of [`Watch::within`] when `paced`; with no window, nothing
    /// follows.
    pub fn paced(mut self, paced: bool) -> Watch {
        let most = self.window.filter(|_| paced);
        self.pace = most.map(|most| Mutex::new(Paced { pace: Pace::new(most), asked: 0 }));
        self
    }

    /// The most bytes in flight now: the window of the road, or less where the
    /// path takes less.
    pub fn window_now(&self) -> Option<usize> {
        match &self.pace {
            Some(paced) => Some(lock(paced).pace.window()),
            None => self.window,
        }
    }

    /// The bytes from `before` to `end` of the session go to the writer;
    /// `full`: they are a whole chunk. A question goes before them. A far end
    /// that acknowledges nothing is asked nothing.
    pub(super) fn sending(&self, state: &Mutex<Link>, outbox: &Outbox, (before, end): (u64, u64), full: bool) {
        let Some(paced) = &self.pace else { return };
        let (acked, flight) = {
            let link = lock(state);
            if !link.acknowledges() {
                return;
            }
            (link.acknowledged(), link.flight_through(end))
        };
        let mut paced = lock(paced);
        if paced.pace.sending_with_flight(Instant::now(), (before, end), acked, full, flight) {
            paced.asked = outbox.ask();
        }
    }

    /// The far end acknowledged bytes, in the `PONG` of the value `pong` or in
    /// an `ACK`. A later `PING` than the question answers it too, as it went
    /// after it.
    pub(super) fn acknowledged(&self, state: &Mutex<Link>, outbox: &Outbox, pong: Option<u64>) {
        let Some(paced) = &self.pace else { return };
        let link = lock(state);
        let acked = link.acknowledged();
        let mut paced = lock(paced);
        let answered = pong.is_some_and(|value| value >= paced.asked);
        if paced.pace.acknowledged_with(Instant::now(), acked, answered, |sent| link.flight_through(sent)) {
            paced.asked = outbox.ask();
        }
    }

    /// The host slept: the path can be another one.
    pub(super) fn measure_again(&self) {
        if let Some(paced) = &self.pace {
            lock(paced).pace.restart();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: usize = 1 << 20;
    const MOST: usize = 6 * MIB;

    fn watch(road: u64) -> Watch {
        Watch::far_end().within(Some(MOST)).paced(true).over(road)
    }

    /// A link over the relay `road` whose window grew to 6 MiB.
    fn grown(road: u64) -> Watch {
        let watch = watch(road);
        let (mut now, step) = (Instant::now(), Duration::from_millis(100));
        let (mut sent, mut answered) = (0_u64, 0_u64);
        for _ in 0..40 {
            let mut paced = lock(watch.pace.as_ref().expect("a pace"));
            // The answer of a round is for what went before its last bytes.
            let end = sent.max(answered + paced.pace.window() as u64);
            paced.pace.sending(now, (sent, end), answered, true);
            now += step;
            paced.pace.acknowledged(now, sent, true);
            (sent, answered) = (end, sent);
        }
        assert_eq!(watch.window_now(), Some(MOST));
        watch
    }

    /// A move over the same relay goes on with three quarters of the window.
    /// Another relay, one that nobody named, a loss, and a link that was
    /// silent when a newer one stopped it start with 768 KiB.
    #[tokio::test(start_paused = true)]
    async fn only_a_move_over_the_same_relay_goes_on_with_the_pace() {
        let start = Some(crate::pace::START);
        let after = |from: u64, to: u64, end: End, retired: bool, heard: Instant| {
            let next = watch(to);
            next.goes_on(grown(from).leaves(&end, retired, heard));
            next.window_now()
        };
        tokio::time::sleep(Duration::from_secs(5)).await;
        let (now, long_ago) = (Instant::now(), Instant::now() - ALIVE);
        let kept = Some(MOST / 4 * 3);
        assert_eq!(after(7, 7, End::Retired, false, now), kept, "the far end of a move");
        assert_eq!(after(7, 7, End::Stopped, false, now), kept, "its new link was first");
        assert_eq!(after(7, 7, End::Stopped, true, long_ago), kept, "the client of a move");
        assert_eq!(after(7, 8, End::Retired, false, now), start, "another relay");
        assert_eq!(after(0, 0, End::Retired, false, now), start, "a relay that nobody named");
        assert_eq!(after(7, 7, End::Stopped, false, long_ago), start, "a silent link");
        assert_eq!(after(7, 7, End::Lost(None), false, now), start, "a loss");
    }

    #[tokio::test(start_paused = true)]
    async fn short_records_can_fill_the_window_with_their_heads() {
        let window = crate::pace::FLOOR;
        for (measured, wait_for_ack) in [(true, false), (true, true), (false, false)] {
            let state = Mutex::new(Link::new(0, 0).with_replay(MOST));
            let watch = Watch::far_end().within(Some(window)).paced(true);
            let outbox = Outbox::new();
            if measured {
                let chunk = super::super::CHUNK;
                lock(&state).head_for(&vec![0; chunk]).unwrap();
                watch.sending(&state, &outbox, (0, chunk as u64), true);
                tokio::time::advance(Duration::from_millis(1)).await;
                lock(&state).on_record(crate::record::Record::Pong { value: 1, offset: chunk as u64 }).unwrap();
                watch.acknowledged(&state, &outbox, Some(1));
                if !wait_for_ack {
                    tokio::time::advance(Duration::from_millis(24)).await;
                }
            }
            let asked = || lock(watch.pace.as_ref().unwrap()).asked;
            let first = asked();
            let mut records = 0;
            while lock(&state).room_within(Some(window)) > 0 {
                let mut link = lock(&state);
                let before = link.sent();
                link.head_for(b"x").unwrap();
                drop(link);
                records += 1;
                watch.sending(&state, &outbox, (before, before + 1), false);
            }
            assert_eq!((records, lock(&state).in_flight()), (4681, 65534));
            if wait_for_ack {
                assert_eq!(asked(), first);
                tokio::time::advance(Duration::from_millis(24)).await;
                let offset = lock(&state).acknowledged() + 1;
                lock(&state).on_record(crate::record::Record::Ack { offset }).unwrap();
                watch.acknowledged(&state, &outbox, None);
            }
            assert_eq!(asked(), first + 1, "measured = {measured}, wait for ack = {wait_for_ack}");
        }
    }
}
