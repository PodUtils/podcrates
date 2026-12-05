//! base32 of RFC 4648 with no padding: the labels of the dns carrier (lower
//! case) and the device IDs of the syncthing carrier (upper case).

/// The lower-case alphabet of base32 (RFC 4648, section 6).
const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// base32 of `bytes`, lower case, no padding.
pub(crate) fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(5) * 8);
    for chunk in bytes.chunks(5) {
        let mut buf = [0u8; 5];
        buf[..chunk.len()].copy_from_slice(chunk);
        let bits = u64::from_be_bytes([0, 0, 0, buf[0], buf[1], buf[2], buf[3], buf[4]]);
        let chars = (chunk.len() * 8).div_ceil(5);
        for i in 0..chars {
            let shift = 35 - 5 * i;
            out.push(ALPHABET[((bits >> shift) & 0x1f) as usize] as char);
        }
    }
    out
}

/// The bytes of a base32 string (lower or upper case, no padding). A
/// character that is not of the alphabet is an error.
pub(crate) fn decode(text: &str) -> Result<Vec<u8>, String> {
    let value = |c: u8| -> Result<u64, String> {
        match c {
            b'a'..=b'z' => Ok(u64::from(c - b'a')),
            b'A'..=b'Z' => Ok(u64::from(c - b'A')),
            b'2'..=b'7' => Ok(u64::from(c - b'2' + 26)),
            _ => Err(format!("a base32 text holds the byte 0x{c:02x}")),
        }
    };
    let mut out = Vec::with_capacity(text.len() * 5 / 8);
    for chunk in text.as_bytes().chunks(8) {
        let mut bits = 0u64;
        for &c in chunk {
            bits = (bits << 5) | value(c)?;
        }
        let have = chunk.len() * 5;
        bits <<= 40 - have;
        for i in 0..have / 8 {
            out.push((bits >> (32 - 8 * i)) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base32_round_trips_and_is_case_insensitive() {
        for n in 0..40usize {
            let bytes: Vec<u8> = (0..n).map(|i| (i as u32 * 97 + 3) as u8).collect();
            let text = encode(&bytes);
            assert!(text.bytes().all(|c| ALPHABET.contains(&c)));
            assert_eq!(decode(&text).unwrap(), bytes, "n {n}");
            assert_eq!(decode(&text.to_uppercase()).unwrap(), bytes, "upper n {n}");
        }
        assert!(decode("ab0").is_err());
    }
}
