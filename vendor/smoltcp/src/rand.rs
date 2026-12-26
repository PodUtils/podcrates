#![allow(unsafe_code)]
#![allow(unused)]

use siphasher::sip::SipHasher24;

/// The first sequence numbers of the connections (RFC 6528): a clock, plus a keyed hash of the
/// two ends. The numbers of one connection tell nothing of those of another without the key.
#[derive(Debug)]
pub(crate) struct SequenceNumbers {
    key: [u64; 2],
    /// The last value of the clock that a connection took.
    last: u64,
}

impl SequenceNumbers {
    pub(crate) const fn new(key: [u64; 2]) -> Self {
        Self { key, last: 0 }
    }

    /// The first number of a connection between `ends` (the two addresses, as IPv6 ones, and the
    /// two ports) at `micros` of a clock that does not go back.
    pub(crate) fn first(&mut self, ends: &[u8; 36], micros: u64) -> u32 {
        // A tick each 4 us. Two connections never share one, so the numbers of the same two ends
        // rise also when the clock stands still between them.
        let tick = (micros / 4).max(self.last.wrapping_add(1));
        self.last = tick;
        let hash = SipHasher24::new_with_keys(self.key[0], self.key[1]).hash(ends);
        (hash as u32).wrapping_add(tick as u32)
    }
}

#[derive(Debug)]
pub(crate) struct Rand {
    state: u64,
}

impl Rand {
    pub(crate) const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub(crate) fn rand_u32(&mut self) -> u32 {
        // sPCG32 from https://www.pcg-random.org/paper.html
        // see also https://nullprogram.com/blog/2017/09/21/
        const M: u64 = 0xbb2efcec3c39611d;
        const A: u64 = 0x7590ef39;

        let s = self.state.wrapping_mul(M).wrapping_add(A);
        self.state = s;

        let shift = 29 - (s >> 61);
        (s >> shift) as u32
    }

    pub(crate) fn rand_u16(&mut self) -> u16 {
        let n = self.rand_u32();
        (n ^ (n >> 16)) as u16
    }

    pub(crate) fn rand_source_port(&mut self) -> u16 {
        loop {
            let res = self.rand_u16();
            if res > 1024 {
                return res;
            }
        }
    }
}
