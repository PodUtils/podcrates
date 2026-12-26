#![allow(unsafe_code)]
#![allow(unused)]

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
        (siphash(self.key, ends) as u32).wrapping_add(tick as u32)
    }
}

/// SipHash-2-4 of `data` (<https://www.aumasson.jp/siphash/siphash.pdf>).
fn siphash(key: [u64; 2], data: &[u8]) -> u64 {
    fn round(v: &mut [u64; 4]) {
        v[0] = v[0].wrapping_add(v[1]);
        v[1] = v[1].rotate_left(13) ^ v[0];
        v[0] = v[0].rotate_left(32);
        v[2] = v[2].wrapping_add(v[3]);
        v[3] = v[3].rotate_left(16) ^ v[2];
        v[0] = v[0].wrapping_add(v[3]);
        v[3] = v[3].rotate_left(21) ^ v[0];
        v[2] = v[2].wrapping_add(v[1]);
        v[1] = v[1].rotate_left(17) ^ v[2];
        v[2] = v[2].rotate_left(32);
    }
    let mut v = [
        key[0] ^ 0x736f6d6570736575,
        key[1] ^ 0x646f72616e646f6d,
        key[0] ^ 0x6c7967656e657261,
        key[1] ^ 0x7465646279746573,
    ];
    let mut take = |word: u64| {
        v[3] ^= word;
        round(&mut v);
        round(&mut v);
        v[0] ^= word;
    };
    let (words, rest) = data.as_chunks::<8>();
    for word in words {
        take(u64::from_le_bytes(*word));
    }
    let mut last = [0; 8];
    last[..rest.len()].copy_from_slice(rest);
    last[7] = data.len() as u8;
    take(u64::from_le_bytes(last));
    v[2] ^= 0xff;
    for _ in 0..4 {
        round(&mut v);
    }
    v[0] ^ v[1] ^ v[2] ^ v[3]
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
