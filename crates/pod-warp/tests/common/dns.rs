//! The DNS answers of the stand-in edge: [`edge::NAME_IP`](super::edge::NAME_IP)
//! for an A question; for another question no address, with the SOA record of
//! the root in the authority section (as Cloudflare's resolver gives it), so
//! that a cache can keep the answer for its negative TTL.

use super::edge::NAME_IP;

/// The TTL of the A answer and the negative TTL of the other answers.
pub const ANSWER_TTL: u32 = 60;

/// The answer to a DNS question. A datagram that holds no question gets an
/// empty answer, so that the far end does not stop.
pub fn dns_answer(query: &[u8]) -> Vec<u8> {
    question_answer(query).unwrap_or_default()
}

fn question_answer(query: &[u8]) -> Option<Vec<u8>> {
    // The question ends after the name (labels to a zero byte) and the type
    // and the class.
    let mut end = 12;
    while *query.get(end)? != 0 {
        end += 1 + usize::from(query[end]);
    }
    let qtype = u16::from_be_bytes([*query.get(end + 1)?, *query.get(end + 2)?]);
    let end = end + 5;
    let a = qtype == 1;
    let mut out = query[..2].to_vec();
    out.extend_from_slice(&[0x81, 0x80, 0, 1, 0, u8::from(a), 0, u8::from(!a), 0, 0]);
    out.extend_from_slice(query.get(12..end)?);
    let ttl = ANSWER_TTL.to_be_bytes();
    if a {
        out.extend_from_slice(&[0xc0, 0x0c, 0, 1, 0, 1]);
        out.extend_from_slice(&ttl);
        out.extend_from_slice(&[0, 4]);
        out.extend_from_slice(&NAME_IP.octets());
    } else {
        // The root, SOA, IN, TTL; the data: two root names and five numbers.
        out.extend_from_slice(&[0, 0, 6, 0, 1]);
        out.extend_from_slice(&ttl);
        out.extend_from_slice(&[0, 22, 0, 0]);
        for field in [1u32, 7200, 900, 86400, ANSWER_TTL] {
            out.extend_from_slice(&field.to_be_bytes());
        }
    }
    Some(out)
}
