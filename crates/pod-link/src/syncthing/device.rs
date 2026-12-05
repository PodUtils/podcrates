//! The device ID of Syncthing: the SHA-256 of the DER of the certificate of
//! a device. Its text is the base32 of the 32 bytes (52 characters), in 4
//! groups of 13 characters, each with one check character, in 8 groups of 7
//! characters with a `-` between two groups.
//!
//! The check character is the one of the Syncthing project, which is not
//! the Luhn mod N algorithm: the factor starts at 1, not at 2, for the
//! first character of a group.

use std::fmt;
use std::str::FromStr;

use sha2::{Digest, Sha256};

/// The upper-case alphabet of base32 (RFC 4648, section 6).
const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// The device ID of a certificate.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceId(pub [u8; 32]);

/// Why a text is not a device ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceIdError(String);

impl fmt::Display for DeviceIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a Syncthing device ID: {}", self.0)
    }
}

impl std::error::Error for DeviceIdError {}

/// The check character of one group of 13 characters of the alphabet.
fn check(group: &[u8]) -> Option<u8> {
    let (mut sum, mut factor) = (0usize, 1usize);
    for &c in group {
        let value = ALPHABET.iter().position(|a| *a == c)?;
        let addend = factor * value;
        factor = if factor == 2 { 1 } else { 2 };
        sum += addend / 32 + addend % 32;
    }
    Some(ALPHABET[(32 - sum % 32) % 32])
}

impl DeviceId {
    /// The device ID of the DER of a certificate.
    pub fn of_certificate(der: &[u8]) -> DeviceId {
        DeviceId(Sha256::digest(der).into())
    }

    /// The 32 bytes, as a `ConnectRequest` carries them.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The device ID of 32 bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<DeviceId, DeviceIdError> {
        let bytes: [u8; 32] = bytes.try_into().map_err(|_| DeviceIdError(format!("{} bytes, not 32", bytes.len())))?;
        Ok(DeviceId(bytes))
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = crate::base32::encode(&self.0).to_ascii_uppercase();
        let mut checked = Vec::with_capacity(56);
        for group in text.as_bytes().chunks(13) {
            checked.extend_from_slice(group);
            checked.push(check(group).unwrap_or(b'A'));
        }
        for (i, group) in checked.chunks(7).enumerate() {
            if i > 0 {
                f.write_str("-")?;
            }
            f.write_str(std::str::from_utf8(group).unwrap_or_default())?;
        }
        Ok(())
    }
}

impl fmt::Debug for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DeviceId({self})")
    }
}

impl FromStr for DeviceId {
    type Err = DeviceIdError;

    /// The text with its check characters, in upper or lower case, with or
    /// without the `-` between the groups.
    fn from_str(text: &str) -> Result<DeviceId, DeviceIdError> {
        let bare: Vec<u8> = text.bytes().filter(|b| *b != b'-').map(|b| b.to_ascii_uppercase()).collect();
        if bare.len() != 56 {
            return Err(DeviceIdError(format!("{} characters with no -, not 56", bare.len())));
        }
        let mut plain = Vec::with_capacity(52);
        for (i, group) in bare.chunks(14).enumerate() {
            let (body, sum) = group.split_at(13);
            match check(body) {
                Some(c) if c == sum[0] => plain.extend_from_slice(body),
                Some(_) => return Err(DeviceIdError(format!("the check character of group {} is wrong", i + 1))),
                None => return Err(DeviceIdError("a character that is not of base32".into())),
            }
        }
        let text = std::str::from_utf8(&plain).map_err(|_| DeviceIdError("not ASCII".into()))?;
        let bytes = crate::base32::decode(text).map_err(DeviceIdError)?;
        DeviceId::from_bytes(&bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Device IDs of public relays (the service `syncthing-relay` of
    /// pod-services): each check character is right.
    const RELAYS: [&str; 2] = [
        "24UXJ6O-TXBJG7C-7G6B5BN-COL2KDQ-PTXGXSH-V56W7DH-BSGAA6U-KLCZPQZ",
        "2FTWR4T-SNDRZSR-OTDRRI2-XGB7QDQ-H42HNRE-AIXNRJU-KTIQ6UK-4ZGLAAM",
    ];

    #[test]
    fn a_device_id_of_a_relay_round_trips() {
        for text in RELAYS {
            let id: DeviceId = text.parse().unwrap();
            assert_eq!(id.to_string(), text);
            assert_eq!(text.to_lowercase().replace('-', "").parse::<DeviceId>().unwrap(), id);
        }
    }

    #[test]
    fn a_wrong_check_character_or_length_is_refused() {
        let mut wrong = RELAYS[0].to_string();
        // The 14th character is the check of the first group.
        wrong.replace_range(14..15, if &wrong[14..15] == "A" { "B" } else { "A" });
        assert!(wrong.parse::<DeviceId>().unwrap_err().to_string().contains("group 1"), "{wrong}");
        assert!(RELAYS[0][..62].parse::<DeviceId>().is_err());
        assert!(RELAYS[0].replace('2', "1").parse::<DeviceId>().is_err(), "1 is not of base32");
        assert!(DeviceId::from_bytes(&[0; 31]).is_err());
    }

    #[test]
    fn the_device_id_of_a_certificate_is_its_sha_256() {
        let id = DeviceId::of_certificate(b"");
        let hex: String = id.as_bytes().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(id.to_string().parse::<DeviceId>().unwrap(), id);
    }
}
