//! The bounded delay of the writer ([`crate::Settings::linger`]): the
//! `DATA` frames that wait go to the carrier together, at most `linger`
//! after the first of them, so that small writes share one write of the
//! carrier (PodUtils/podnet#827). With a linger of 0 nothing waits, and no
//! clock is read.

use std::time::Duration;

use tokio::time::Instant;

/// When the frames that wait in the queue of the link go to the carrier.
#[derive(Debug, Default)]
pub(crate) struct Linger {
    /// The time when the first `DATA` frame that waits went into the queue.
    since: Option<Instant>,
    /// Nothing more joins the batch: a frame other than `DATA` waits, or a
    /// writer waits for credit or room. The batch goes at once.
    now: bool,
}

impl Linger {
    /// A frame went into the queue: a `DATA` frame starts the delay, each
    /// other frame ends it.
    pub fn push(&mut self, data: bool, linger: Duration) {
        if !data {
            self.now = true;
        } else if !linger.is_zero() {
            self.since.get_or_insert_with(Instant::now);
        }
    }

    /// A writer waits for credit or room, with `queued` bytes of `DATA` in
    /// the queue: the batch goes now. True when the writer must wake.
    pub fn stalled(&mut self, linger: Duration, queued: usize) -> bool {
        let wake = !linger.is_zero() && queued > 0 && !self.now;
        self.now |= wake;
        wake
    }

    /// The time until which the writer holds the queue, or `None` when the
    /// queue goes now. `full`: the `DATA` that waits fills a batch.
    pub fn hold(&self, linger: Duration, empty: bool, full: bool) -> Option<Instant> {
        if linger.is_zero() || empty || self.now || full {
            return None;
        }
        let until = self.since? + linger;
        (Instant::now() < until).then_some(until)
    }

    /// The queue went to the carrier. `left`: frames stay in the queue
    /// (a full batch), and they go at the next write.
    pub fn sent(&mut self, left: bool) {
        *self = Linger { since: None, now: left };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn the_queue_waits_for_data_alone_inside_the_linger() {
        let ms = Duration::from_millis;
        let t = Instant::now();
        let mut l = Linger::default();
        assert_eq!(l.hold(ms(20), true, false), None, "nothing waits");
        l.push(true, Duration::ZERO);
        assert_eq!(l.since, None, "off: no clock");
        l.push(true, ms(20));
        tokio::time::advance(ms(5)).await;
        l.push(true, ms(20));
        assert_eq!(l.hold(ms(20), false, false), Some(t + ms(20)), "the first frame sets the bound");
        assert_eq!(l.hold(Duration::ZERO, false, false), None, "off");
        assert_eq!(l.hold(ms(20), false, true), None, "a full batch");
        tokio::time::advance(ms(15)).await;
        assert_eq!(l.hold(ms(20), false, false), None, "the bound");
        l.sent(false);
        assert_eq!((l.since, l.now), (None, false));
        l.push(true, ms(20));
        assert!(!l.stalled(ms(20), 0), "no DATA waits");
        assert!(l.stalled(ms(20), 16), "a writer waits");
        assert!(!l.stalled(ms(20), 16), "the writer is awake");
        assert_eq!(l.hold(ms(20), false, false), None);
        l.sent(true);
        assert_eq!(l.hold(ms(20), false, false), None, "the rest of a full batch");
        l.sent(false);
        l.push(false, ms(20));
        assert_eq!(l.hold(ms(20), false, false), None, "a frame other than DATA");
    }
}
