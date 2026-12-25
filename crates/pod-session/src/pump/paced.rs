//! The window of a link that follows its path ([`crate::pace`]), between the
//! pump's parts: the reader of the application says what it sends, the reader
//! of the link says what was acknowledged, and the questions go through the
//! outbox, before the next `DATA`.

use std::sync::Mutex;

use tokio::time::Instant;

use super::outbox::Outbox;
use super::{Watch, lock};
use crate::link::Link;
use crate::pace::Pace;

/// The pace of one link, and the value of its last `PING`.
#[derive(Debug)]
pub(super) struct Paced {
    pace: Pace,
    asked: u64,
}

impl Watch {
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
        let (acknowledges, acked) = {
            let link = lock(state);
            (link.acknowledges(), link.acknowledged())
        };
        let mut paced = lock(paced);
        if acknowledges && paced.pace.sending(Instant::now(), (before, end), acked, full) {
            paced.asked = outbox.ask();
        }
    }

    /// The far end acknowledged bytes, in the `PONG` of the value `pong` or in
    /// an `ACK`. A later `PING` than the question answers it too, as it went
    /// after it.
    pub(super) fn acknowledged(&self, state: &Mutex<Link>, outbox: &Outbox, pong: Option<u64>) {
        let Some(paced) = &self.pace else { return };
        let acked = lock(state).acknowledged();
        let mut paced = lock(paced);
        let answered = pong.is_some_and(|value| value >= paced.asked);
        if paced.pace.acknowledged(Instant::now(), acked, answered) {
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
