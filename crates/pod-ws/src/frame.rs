//! RFC 6455 framing, byte-exact.
//!
//! **Client→server frames MUST be masked** (RFC 6455 §5.3): "The masking key
//! is a 32-bit value chosen at random by the client. When preparing a masked
//! frame, the client MUST pick a fresh masking key from the set of allowed
//! 32-bit values. The masking key needs to be unpredictable; thus, the masking
//! key MUST be derived from a strong source of entropy, and the masking key
//! for a given frame MUST NOT make it simple for a server/proxy to predict the
//! masking key for a subsequent frame."
//!
//! **The mask is `transformed[i] = original[i] XOR key[i % 4]`, in that
//! order**, and getting the order wrong produces frames a server decodes
//! without error and a proxy decodes into something else — the failure mode
//! the byte-exact framing tests of `tests/rfc6455.rs` exist to catch.

use crate::error::WsError;

pub const OPCODE_CONTINUATION: u8 = 0x0;
pub const OPCODE_TEXT: u8 = 0x1;
pub const OPCODE_BINARY: u8 = 0x2;
pub const OPCODE_CLOSE: u8 = 0x8;
pub const OPCODE_PING: u8 = 0x9;
pub const OPCODE_PONG: u8 = 0xa;

/// The relay's own caps, as its `/relays.json` gives them. **They are not
/// the same number**: the forward
/// path caps a frame at 262144 bytes and a reverse node frame is 65568 on the
/// wire. Conflating them is the single easiest way to build the wrong client,
/// so both are named here rather than one `MAX_FRAME` constant.
pub const FORWARD_MAX_FRAME: usize = 262_144;
pub const NODE_MAX_FRAME: usize = 65_568;

/// The most that a received frame may carry, whatever the relay's
/// `/relays.json` says: a whole message, [`crate::session::MAX_MESSAGE`].
pub const MAX_RECEIVE_CAP: usize = 16 * 1024 * 1024;

/// The cap on a received frame for a relay whose `/relays.json` gives
/// `max_frame_bytes`: never under [`FORWARD_MAX_FRAME`], so a cached
/// value can only widen what the client takes in, and never over
/// [`MAX_RECEIVE_CAP`].
pub fn receive_cap(max_frame_bytes: Option<u64>) -> usize {
    let Some(given) = max_frame_bytes else { return FORWARD_MAX_FRAME };
    usize::try_from(given).unwrap_or(usize::MAX).clamp(FORWARD_MAX_FRAME, MAX_RECEIVE_CAP)
}

/// The largest payload that a client sends in one forward frame, far under the
/// relay's cap. The relay writes what it takes to a socket of a Worker's
/// `connect()`, and workerd issue 7074 reports that one write of more than
/// 65,536 bytes there resolves and the socket then fails ("Network
/// connection lost"); 32 KiB, the issue's workaround, leaves half of that.
/// Each sender of the forward road takes this one size.
pub const FORWARD_SEND_PAYLOAD: usize = 32 * 1024;

/// RFC 6455 §5.5: *"All control frames MUST have a payload length of 125
/// bytes or less."* It is the cap the reader checks before it answers a
/// Ping: a larger Ping is already the peer's violation, and echoing it would
/// make this side the one that sent an illegal control frame.
pub const MAX_CONTROL_PAYLOAD: usize = 125;

/// RFC 6455 §5.2: the length field is 7 bits, 7+16, or 7+64. 126 and 127
/// are the two values that mean "the real length is in the following 2 or 8
/// bytes", and treating either as a length is how a decoder reads a 65535-byte
/// frame as a 4 GiB one.
pub const LENGTH_16_MARKER: u8 = 126;
pub const LENGTH_64_MARKER: u8 = 127;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub fin: bool,
    pub opcode: u8,
    pub payload: Vec<u8>,
}

/// **Which side is writing.** RFC 6455 §5.1: a client-to-server frame MUST
/// be masked and a server-to-client frame MUST NOT be. The direction is a
/// parameter rather than an assumption, because a decoder that assumes it can
/// accept an unmasked client frame — the exact thing §5.3 forbids — and a
/// relay that copies bytes in both directions has to know which is which.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Client,
    Server,
}

impl Role {
    /// The other side: the role of the frames that this side reads.
    pub fn peer(self) -> Role {
        match self {
            Role::Client => Role::Server,
            Role::Server => Role::Client,
        }
    }
}

/// **Encode a frame for the given direction.** `masking_key` is ignored for
/// [`Role::Server`], because a masked server frame is a protocol violation and
/// producing one is worse than ignoring a key a caller happened to pass.
pub fn encode(frame: &Frame, role: Role, masking_key: [u8; 4]) -> Vec<u8> {
    encode_slice(frame.fin, frame.opcode, &frame.payload, role, masking_key)
}

/// [`encode`] directly from a borrowed payload slice (avoids copying the
/// payload into a temporary [`Frame`]).
pub fn encode_slice(fin: bool, opcode: u8, payload: &[u8], role: Role, masking_key: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    push_head(&mut out, fin, opcode, payload.len(), role);
    match role {
        Role::Server => {
            out.extend_from_slice(payload);
        }
        Role::Client => {
            out.extend_from_slice(&masking_key);
            let start = out.len();
            out.extend_from_slice(payload);
            // **`i % 4`, and the key is applied to the payload only.**
            // Applying it to the header is the other common mistake, and
            // the server tolerates that while every proxy does not.
            apply_mask(&mut out[start..], masking_key);
        }
    }
    out
}

/// The first bytes of a frame, up to its length: the masking key of a client
/// and the payload come after them.
pub(crate) fn push_head(out: &mut Vec<u8>, fin: bool, opcode: u8, len: usize, role: Role) {
    out.extend_from_slice(&HeadBytes::of(fin, opcode, len, role, None));
}

/// The bytes of a frame before its payload.
pub(crate) struct HeadBytes {
    bytes: [u8; 14],
    len: usize,
}

impl HeadBytes {
    /// The first bytes of a frame of `len` bytes, and the masking `key` of a
    /// client's where one is given.
    pub(crate) fn of(fin: bool, opcode: u8, len: usize, role: Role, key: Option<[u8; 4]>) -> HeadBytes {
        let mask_bit = match role {
            // The mask bit is set unconditionally on the client path. RFC 6455
            // §5.3 requires it and a server tolerates its absence while every
            // proxy in between does not.
            Role::Client => 0x80u8,
            Role::Server => 0x00,
        };
        let mut head = HeadBytes { bytes: [0; 14], len: 0 };
        head.push(&[(if fin { 0x80 } else { 0x00 }) | (opcode & 0x0f)]);
        if len < 126 {
            head.push(&[mask_bit | len as u8]);
        } else if len <= u16::MAX as usize {
            head.push(&[mask_bit | LENGTH_16_MARKER]);
            head.push(&(len as u16).to_be_bytes());
        } else {
            head.push(&[mask_bit | LENGTH_64_MARKER]);
            head.push(&(len as u64).to_be_bytes());
        }
        if let Some(key) = key {
            head.push(&key);
        }
        head
    }

    fn push(&mut self, part: &[u8]) {
        self.bytes[self.len..self.len + part.len()].copy_from_slice(part);
        self.len += part.len();
    }
}

impl std::ops::Deref for HeadBytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

/// **Decode one frame from `input`, returning it and the bytes consumed.**
///
/// A short input is `Ok(None)`, not an error: a stream arrives in pieces and a
/// decoder that errored on a partial frame would break every read. A frame
/// that is *malformed* is `Err`, and that is the distinction the third plant
/// of `tests/rfc6455.rs` turns on.
pub fn decode(input: &[u8], role: Role) -> Result<Option<(Frame, usize)>, WsError> {
    decode_capped(input, role, FORWARD_MAX_FRAME)
}

/// [`decode`], with `cap` in the place of the forward cap.
pub fn decode_capped(input: &[u8], role: Role, cap: usize) -> Result<Option<(Frame, usize)>, WsError> {
    let Some(head) = decode_head(input, role, cap)? else { return Ok(None) };
    let mut payload = vec![0; head.len];
    head.payload(input, &mut payload);
    Ok(Some((Frame { fin: head.fin, opcode: head.opcode, payload }, head.end())))
}

/// What a whole frame at the front of some bytes says before its payload.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Head {
    pub(crate) fin: bool,
    pub(crate) opcode: u8,
    /// The bytes of the payload, which starts at `at`.
    pub(crate) len: usize,
    at: usize,
    key: Option<[u8; 4]>,
}

impl Head {
    /// The bytes of the whole frame.
    pub(crate) fn end(&self) -> usize {
        self.at + self.len
    }

    /// The payload of the frame at the front of `input`, unmasked, into `out`
    /// of [`Head::len`] bytes.
    pub(crate) fn payload(&self, input: &[u8], out: &mut [u8]) {
        out.copy_from_slice(&input[self.at..self.end()]);
        if let Some(key) = self.key {
            apply_mask(out, key);
        }
    }
}

/// The head of the frame at the front of `input`, once the whole frame is there.
pub(crate) fn decode_head(input: &[u8], role: Role, cap: usize) -> Result<Option<Head>, WsError> {
    if input.len() < 2 {
        return Ok(None);
    }
    let first = input[0];
    let second = input[1];
    let fin = first & 0x80 != 0;
    // RSV1-3 must be zero unless an extension negotiated them. This crate
    // negotiates no extension, so a set RSV bit is a protocol violation and is
    // refused rather than ignored — ignoring it is how a compressed frame is
    // read as raw bytes.
    if first & 0x70 != 0 {
        return Err(WsError::Frame(format!("reserved bits set (0x{first:02x}) with no extension negotiated")));
    }
    let opcode = first & 0x0f;
    if !matches!(opcode, OPCODE_CONTINUATION | OPCODE_TEXT | OPCODE_BINARY | OPCODE_CLOSE | OPCODE_PING | OPCODE_PONG) {
        return Err(WsError::Frame(format!("opcode 0x{opcode:x} is not defined")));
    }
    let masked = second & 0x80 != 0;
    // **Direction is enforced, not assumed.** A server-to-client frame must
    // NOT be masked and a client-to-server frame MUST be, and this is the
    // check that makes "every client frame is masked" a property of the wire
    // rather than a claim about the encoder.
    if role == Role::Client && !masked {
        return Err(WsError::Frame("client-to-server frame is not masked (RFC 6455 5.3)".into()));
    }
    if role == Role::Server && masked {
        return Err(WsError::Frame("server-to-client frame is masked (RFC 6455 5.1)".into()));
    }

    let mut cursor = 2usize;
    let len7 = (second & 0x7f) as usize;
    let payload_len = match len7 {
        // The markers are compared as `usize` because `len7` is, and a
        // `u8` marker in a `usize` match arm does not compile — which is the
        // type system refusing to let the 7-bit field be read as a length.
        n if n == LENGTH_16_MARKER as usize => {
            if input.len() < cursor + 2 {
                return Ok(None);
            }
            let v = u16::from_be_bytes([input[cursor], input[cursor + 1]]) as usize;
            cursor += 2;
            // RFC 6455 section 5.2: a length is written in the fewest bytes,
            // so this form holds 126 and more. A peer that writes a shorter
            // length here breaks the protocol, and its frame is refused.
            if v < LENGTH_16_MARKER as usize {
                return Err(WsError::Frame(format!(
                    "frame length {v} in the 16-bit form; RFC 6455 5.2 requires the minimal form"
                )));
            }
            v
        }
        n if n == LENGTH_64_MARKER as usize => {
            if input.len() < cursor + 8 {
                return Ok(None);
            }
            let mut buf = [0u8; 8];
            buf.copy_from_slice(&input[cursor..cursor + 8]);
            let v = u64::from_be_bytes(buf);
            cursor += 8;
            // The fewest bytes again: the 64-bit form holds 65536 and more.
            if v <= u16::MAX as u64 {
                return Err(WsError::Frame(format!(
                    "frame length {v} in the 64-bit form; RFC 6455 5.2 requires the minimal form"
                )));
            }
            // A 64-bit length is checked before it is cast. Truncating it to
            // a `usize` and then allocating is how a peer turns four bytes of
            // its own output into an allocation of gigabytes.
            if v > usize::MAX as u64 {
                return Err(WsError::Frame(format!("frame length {v} exceeds this platform")));
            }
            if v > cap as u64 {
                return Err(WsError::FrameTooLarge { len: v, cap });
            }
            v as usize
        }
        other => other,
    };

    if payload_len > cap {
        return Err(WsError::FrameTooLarge { len: payload_len as u64, cap });
    }

    // Checked as soon as the length is known, before the payload arrives.
    // RFC 6455 section 5.5: a control frame (Close, Ping, Pong) is never
    // fragmented and carries 125 bytes or less. Section 5.5.1: a Close carries
    // nothing, or a 2-byte code and a reason; 1 byte is half a code.
    if opcode >= OPCODE_CLOSE {
        if !fin {
            return Err(WsError::Frame(format!("control frame 0x{opcode:x} is fragmented; RFC 6455 5.5 forbids it")));
        }
        if payload_len > MAX_CONTROL_PAYLOAD {
            return Err(WsError::Frame(format!(
                "control frame 0x{opcode:x} carries {payload_len} bytes; RFC 6455 5.5 allows {MAX_CONTROL_PAYLOAD}"
            )));
        }
        if opcode == OPCODE_CLOSE && payload_len == 1 {
            return Err(WsError::Frame(
                "a Close frame of 1 byte holds half a status code; RFC 6455 5.5.1 forbids it".into(),
            ));
        }
    }

    let masking_key = if masked {
        if input.len() < cursor + 4 {
            return Ok(None);
        }
        let mut key = [0u8; 4];
        key.copy_from_slice(&input[cursor..cursor + 4]);
        cursor += 4;
        Some(key)
    } else {
        None
    };

    if input.len() < cursor + payload_len {
        return Ok(None);
    }
    Ok(Some(Head { fin, opcode, len: payload_len, at: cursor, key: masking_key }))
}

/// **The mask is a bijection, so encode-then-decode is the identity.** This
/// is what makes masking testable without a peer: if `apply_mask` were not its
/// own inverse the relay would receive different bytes than the client sent, and
/// nothing in a unit test would notice.
pub fn apply_mask(data: &mut [u8], key: [u8; 4]) {
    // Four bytes at a time: the compiler makes it a vector loop.
    let (words, rest) = data.as_chunks_mut::<4>();
    for word in words {
        for (byte, key) in word.iter_mut().zip(key) {
            *byte ^= key;
        }
    }
    for (byte, key) in rest.iter_mut().zip(key) {
        *byte ^= key;
    }
}

#[cfg(test)]
mod cap_tests {
    use super::*;

    /// The mask of four bytes at a time is the mask of RFC 6455, section
    /// 5.3, for each length of the tail; a client frame decodes to its
    /// payload.
    #[test]
    fn the_mask_is_the_byte_mask_of_the_rfc() {
        let key = [0x37, 0xfa, 0x21, 0x3d];
        for len in 0..12 {
            let payload: Vec<u8> = (0..len as u8).map(|i| i.wrapping_mul(97)).collect();
            let mut masked = payload.clone();
            apply_mask(&mut masked, key);
            let byte_mask: Vec<u8> = payload.iter().enumerate().map(|(i, b)| b ^ key[i % 4]).collect();
            assert_eq!(masked, byte_mask, "length {len}");
            let frame = encode_slice(true, OPCODE_BINARY, &payload, Role::Client, key);
            let (decoded, used) = decode_capped(&frame, Role::Client, 1 << 20).unwrap().unwrap();
            assert_eq!((decoded.payload, used), (payload, frame.len()), "length {len}");
        }
    }

    /// A server's frame header, unmasked, for a binary payload of `len`
    /// bytes in the 64-bit form.
    fn header(len: u64) -> Vec<u8> {
        let mut out = vec![0x80 | OPCODE_BINARY, LENGTH_64_MARKER];
        out.extend_from_slice(&len.to_be_bytes());
        out
    }

    /// A relay's wider `max_frame_bytes` lets its frames in, a
    /// smaller one narrows nothing, and no value takes in more than a
    /// message.
    #[test]
    fn a_relays_wider_frame_cap_lets_its_frames_in_and_never_more_than_a_message() {
        assert_eq!(receive_cap(None), FORWARD_MAX_FRAME);
        assert_eq!(receive_cap(Some(1024)), FORWARD_MAX_FRAME, "a smaller value never narrows");
        assert_eq!(receive_cap(Some(524_288)), 524_288);
        assert_eq!(receive_cap(Some(32 << 20)), MAX_RECEIVE_CAP);
        let mut frame = header(524_288);
        frame.extend(vec![0x5a; 524_288]);
        assert!(decode(&frame, Role::Server).is_err(), "the forward cap refuses it");
        let (got, used) = decode_capped(&frame, Role::Server, receive_cap(Some(524_288))).unwrap().unwrap();
        assert_eq!((got.payload.len(), used), (524_288, frame.len()));
        // One byte over a message is refused from its header alone.
        let over = header(MAX_RECEIVE_CAP as u64 + 1);
        assert!(decode_capped(&over, Role::Server, receive_cap(Some(32 << 20))).is_err());
    }
}
