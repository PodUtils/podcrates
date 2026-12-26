//! One `DATA` record whose payload stays where it is: the caller puts the head
//! into the room in front of it.

use super::{HEAD, Link, LinkError};
use crate::record::{MAX_DATA, kind};

impl Link {
    /// The head of the `DATA` record that carries `bytes`, [`MAX_DATA`] of them
    /// at most, which are kept for a resume as [`Link::send`] keeps them.
    pub fn head_for(&mut self, bytes: &[u8]) -> Result<[u8; HEAD], LinkError> {
        debug_assert!(bytes.len() <= MAX_DATA, "one record");
        if let Some(failed) = &self.failed {
            return Err(failed.clone());
        }
        if let Some(replay) = &mut self.replay {
            replay.keep(bytes).map_err(LinkError::Full)?;
        }
        let offset = self.outbound.take(bytes.len())?;
        if self.replay.is_some() {
            self.flight.sent(offset + bytes.len() as u64);
        }
        let mut head = [0; HEAD];
        head[0] = kind::DATA;
        head[1..5].copy_from_slice(&((8 + bytes.len()) as u32).to_be_bytes());
        head[5..].copy_from_slice(&offset.to_be_bytes());
        Ok(head)
    }

    /// Nothing moves: the memory of an empty replay buffer goes.
    pub(crate) fn rest(&mut self) {
        if let Some(replay) = &mut self.replay {
            replay.rest();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The record is the one of [`Link::send`], and so is the state after it.
    #[test]
    fn a_record_with_its_head_in_the_room_is_the_one_that_send_writes() {
        let link = || Link::new(0, 1000).with_replay(1 << 20);
        let (mut one, mut two, mut sent) = (link(), link(), Vec::new());
        for payload in [&b"first"[..], &[7; MAX_DATA], b"x"] {
            sent.clear();
            one.send(payload, &mut sent).unwrap();
            let head = two.head_for(payload).unwrap();
            assert!(sent == [&head[..], payload].concat(), "{} bytes", payload.len());
            assert_eq!((one.sent(), one.kept(), one.in_flight()), (two.sent(), two.kept(), two.in_flight()));
        }
        let mut small = Link::new(0, 0).with_replay(3);
        assert!(matches!(small.head_for(b"four"), Err(LinkError::Full(_))));
        assert_eq!((small.sent(), small.kept()), (0, 0), "nothing of it is kept");
    }
}
