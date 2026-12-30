//! The datagrams of a dialer that wait for a query.
//!
//! A dialer starts a few queries a second, and each answer can hold several
//! datagrams, each of which the ARQ acknowledges at once. In one line, the
//! acknowledgements wait for seconds: the listener reads an old state, sends
//! again what came long ago, and the copies make more acknowledgements. The
//! last bytes and the end then wait behind them, and a process that ends does
//! not send them (podssh's `carrier_dns`). An `ACK` gives the whole state of
//! the receiver, so only the newest one waits, beside the line of the others.

use std::collections::VecDeque;
use std::pin::pin;
use std::sync::{Mutex, MutexGuard, PoisonError};

use tokio::sync::Notify;

use crate::arq::wire::{ACK_LEN, kind};

/// The other datagrams that go between two acknowledgements while both wait:
/// an upload keeps three of four queries, and the peer hears of its frames
/// each four queries.
const BETWEEN: u8 = 3;

/// Whether `datagram` is an `ACK` of the ARQ: a newer one takes its place.
pub(super) fn is_ack(datagram: &[u8]) -> bool {
    datagram.len() == ACK_LEN && datagram[0] == kind::ACK
}

/// The datagrams up that wait for a query.
pub(super) struct Waiting {
    line: Mutex<Line>,
    came: Notify,
    /// The datagrams in the line before more are lost.
    depth: usize,
}

struct Line {
    others: VecDeque<Vec<u8>>,
    ack: Option<Vec<u8>>,
    /// The other datagrams that went since the last acknowledgement.
    went: u8,
    closed: bool,
}

impl Waiting {
    pub(super) fn new(depth: usize) -> Waiting {
        let line = Line { others: VecDeque::new(), ack: None, went: BETWEEN, closed: false };
        Waiting { line: Mutex::new(line), came: Notify::new(), depth }
    }

    fn line(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Add `datagram`. A full line loses it, as a lossy carrier does.
    pub(super) fn push(&self, datagram: &[u8]) {
        let mut line = self.line();
        if is_ack(datagram) {
            line.ack = Some(datagram.to_vec());
        } else if line.others.len() < self.depth {
            line.others.push_back(datagram.to_vec());
        }
        drop(line);
        self.came.notify_one();
    }

    /// No datagram comes after those that wait.
    pub(super) fn close(&self) {
        self.line().closed = true;
        self.came.notify_one();
    }

    /// The next datagram up; `None` once the line is closed and empty. One
    /// task takes. A drop of the future loses no datagram.
    pub(super) async fn next(&self) -> Option<Vec<u8>> {
        loop {
            let mut came = pin!(self.came.notified());
            came.as_mut().enable();
            {
                let mut line = self.line();
                if let Some(datagram) = line.take() {
                    return Some(datagram);
                }
                if line.closed {
                    return None;
                }
            }
            came.await;
        }
    }
}

impl Line {
    fn take(&mut self) -> Option<Vec<u8>> {
        if (self.went >= BETWEEN || self.others.is_empty())
            && let Some(ack) = self.ack.take()
        {
            self.went = 0;
            return Some(ack);
        }
        let other = self.others.pop_front()?;
        self.went = self.went.saturating_add(1);
        Some(other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arq::wire::{Bitmap, Datagram};

    fn ack(next: u32) -> Vec<u8> {
        Datagram::Ack { next, window: 9, bitmap: Bitmap::default() }.to_vec()
    }

    fn data(seq: u32) -> Vec<u8> {
        Datagram::Data { seq, index: 0, count: 1, payload: vec![3; 30] }.to_vec()
    }

    #[tokio::test]
    async fn only_the_newest_acknowledgement_waits_and_it_goes_between_the_others() {
        let waiting = Waiting::new(64);
        for i in 0..8 {
            waiting.push(&data(i));
            waiting.push(&ack(100 + i));
        }
        waiting.push(&Datagram::Fin { seq: 8 }.to_vec());
        assert_eq!(waiting.next().await, Some(ack(107)), "the first at once");
        for i in 0..2 {
            assert_eq!(waiting.next().await, Some(data(i)));
        }
        waiting.push(&ack(108));
        waiting.push(&ack(109));
        assert_eq!(waiting.next().await, Some(data(2)));
        assert_eq!(waiting.next().await, Some(ack(109)), "after three others");
        for i in 3..8 {
            assert_eq!(waiting.next().await, Some(data(i)));
        }
        waiting.close();
        assert_eq!(waiting.next().await, Some(Datagram::Fin { seq: 8 }.to_vec()), "what waits goes before the end");
        assert_eq!(waiting.next().await, None);
    }

    #[tokio::test]
    async fn a_full_line_loses_the_newest_but_no_acknowledgement() {
        let waiting = Waiting::new(1);
        waiting.push(&data(0));
        waiting.push(&data(1));
        waiting.push(&ack(5));
        waiting.close();
        assert_eq!(waiting.next().await, Some(ack(5)));
        assert_eq!(waiting.next().await, Some(data(0)));
        assert_eq!(waiting.next().await, None);
    }

    #[test]
    fn data_of_the_length_of_an_acknowledgement_is_none() {
        assert!(is_ack(&ack(1)));
        assert_eq!(data(1).len(), ACK_LEN);
        assert!(!is_ack(&data(1)) && !is_ack(&[]) && !is_ack(&[kind::ACK]));
    }
}
