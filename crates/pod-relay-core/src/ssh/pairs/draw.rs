//! What a pair draws, and how its tokens are compared: the names and tokens
//! of the role's pairs from the caller's randomness ([`Random`]), and each
//! token kept and compared by its SHA-256, in constant time.

use std::sync::Arc;

use sha2::{Digest, Sha256};

/// The caller's randomness: it fills the buffer, or says why it could not.
/// A Worker gives `crypto.getRandomValues`, the daemon the system's.
pub type Random = Arc<dyn Fn(&mut [u8]) -> Result<(), String> + Send + Sync>;

pub fn digest(token: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    out.copy_from_slice(&Sha256::digest(token.as_bytes()));
    out
}

/// Equal in constant time: a digest's first bytes are not given away.
pub fn same(a: &[u8; 32], b: &[u8; 32]) -> bool {
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 64 hex digits, of either case, as a digest; `None` for anything else.
pub fn parse_digest(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// `n` bytes of `random`.
pub fn random(random: &Random, n: usize) -> Result<Vec<u8>, String> {
    let mut out = vec![0u8; n];
    random(&mut out).map_err(|e| format!("no randomness for a pair: {e}"))?;
    Ok(out)
}

/// `n` characters of `[0-9a-z]`, the shape of the default relay's tokens; a
/// byte of 252 or more is drawn again, so that each character is as likely.
pub fn base36(from: &Random, n: usize) -> Result<String, String> {
    const ALPHABET: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = String::with_capacity(n);
    while out.len() < n {
        for byte in random(from, n)? {
            if byte < 252 && out.len() < n {
                out.push(char::from(ALPHABET[usize::from(byte % 36)]));
            }
        }
    }
    Ok(out)
}

/// Randomness of a test: a count that never comes twice.
#[cfg(test)]
pub(super) fn counted() -> Random {
    use std::sync::atomic::{AtomicU64, Ordering};
    static DRAWN: AtomicU64 = AtomicU64::new(0);
    Arc::new(|out: &mut [u8]| {
        for chunk in out.chunks_mut(32) {
            let drawn = digest(&format!("drawn {}", DRAWN.fetch_add(1, Ordering::SeqCst)));
            chunk.copy_from_slice(&drawn[..chunk.len()]);
        }
        Ok(())
    })
}
