//! The wire of the DNS simplex carrier: the frames up in the labels of a
//! query name, the frames down in the bytes of TXT records. One datagram of
//! the ARQ goes up as `session(4) || counter(4) || payload`, base32 of RFC
//! 4648 (lower case, no padding) in labels of at most 63 characters under
//! the zone; the counter makes each name unique, so a resolver on the path
//! caches no answer (call C274). The payload is the ARQ datagram, or no byte
//! for a poll. The bytes down ride in TXT records, one datagram for each
//! record, with no base32 (call C275).

use crate::base32::{decode as base32_decode, encode as base32_encode};

/// The longest label (RFC 1035, section 3.1).
const LABEL: usize = 63;

/// The longest name in its wire form, its length octets and the root
/// included.
const MAX_NAME: usize = 255;

/// The bytes of the header of each query: the session and the counter.
pub(crate) const HEADER: usize = 8;

/// The wire length of `zone` as a name (its labels, their length octets and
/// the root). A zone with an empty or long label, or with a byte outside
/// ASCII letters, digits, `-` and `_`, is an error.
fn zone_wire(zone: &str) -> Result<usize, String> {
    let zone = zone.strip_suffix('.').unwrap_or(zone);
    if zone.is_empty() {
        return Err("the zone is empty".into());
    }
    let mut wire = 1;
    for label in zone.split('.') {
        if label.is_empty() || label.len() > LABEL {
            return Err(format!("the zone has the label {label:?}: give 1 to {LABEL} bytes"));
        }
        if let Some(byte) = label.bytes().find(|b| !(b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')) {
            return Err(format!(
                "the zone has the byte 0x{byte:02x} in the label {label:?}: give letters, digits, - and _"
            ));
        }
        wire += 1 + label.len();
    }
    Ok(wire)
}

/// Refuse a zone that [`payload_mtu`] refuses, for the check of a setting.
pub(crate) fn check_zone(zone: &str) -> Result<(), String> {
    payload_mtu(zone).map(|_| ())
}

/// The most base32 characters that fit under a zone of `zone_wire` bytes,
/// with their length octets, in a name of [`MAX_NAME`] bytes.
fn max_chars(zone_wire: usize) -> usize {
    let avail = MAX_NAME.saturating_sub(zone_wire);
    let mut best = 0;
    let mut labels = 1;
    while labels < avail {
        best = best.max((LABEL * labels).min(avail - labels));
        labels += 1;
    }
    best
}

/// The largest payload of one datagram up under `zone`: the base32 budget
/// of the name less the header. A zone that leaves no room is an error.
pub(crate) fn payload_mtu(zone: &str) -> Result<usize, String> {
    let chars = max_chars(zone_wire(zone)?);
    let blob = chars * 5 / 8;
    blob.checked_sub(HEADER)
        .filter(|m| *m > 0)
        .ok_or_else(|| format!("the zone {zone:?} is too long for a DNS carrier"))
}

/// The query name for one datagram up: `session || counter || payload` as
/// base32 labels under `zone`. A payload over [`payload_mtu`] is an error.
pub(crate) fn encode_query(zone: &str, session: u32, counter: u32, payload: &[u8]) -> Result<String, String> {
    if payload.len() > payload_mtu(zone)? {
        return Err(format!("a datagram of {} bytes, over the carrier unit", payload.len()));
    }
    let mut blob = Vec::with_capacity(HEADER + payload.len());
    blob.extend_from_slice(&session.to_be_bytes());
    blob.extend_from_slice(&counter.to_be_bytes());
    blob.extend_from_slice(payload);
    let chars = base32_encode(&blob);
    let mut name = String::new();
    for label in chars.as_bytes().chunks(LABEL) {
        if !name.is_empty() {
            name.push('.');
        }
        name.push_str(std::str::from_utf8(label).expect("base32 is ASCII"));
    }
    name.push('.');
    name.push_str(zone.trim_end_matches('.'));
    Ok(name)
}

/// The labels of `name` under `zone`, in lower case with no final dot: an
/// empty string for the zone itself, `None` for a name out of the zone.
pub(crate) fn under(zone: &str, name: &str) -> Option<String> {
    // DNS names are case insensitive, and a resolver may send mixed case.
    let zone = zone.trim_end_matches('.').to_ascii_lowercase();
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    if name == zone {
        return Some(String::new());
    }
    name.strip_suffix(zone.as_str()).and_then(|p| p.strip_suffix('.')).map(str::to_string)
}

/// The session, the counter and the payload of a query `name` under `zone`.
/// A name that is not under the zone, or whose labels are no base32 of a
/// header, is an error.
pub(crate) fn decode_query(zone: &str, name: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let labels = under(zone, name)
        .filter(|u| !u.is_empty())
        .ok_or_else(|| format!("the name {name:?} is not under the zone {zone:?}"))?;
    let chars: String = labels.split('.').collect();
    let blob = base32_decode(&chars)?;
    if blob.len() < HEADER {
        return Err(format!("a query of {} bytes, under the header of {HEADER}", blob.len()));
    }
    let session = u32::from_be_bytes(blob[0..4].try_into().expect("four bytes"));
    let counter = u32::from_be_bytes(blob[4..8].try_into().expect("four bytes"));
    Ok((session, counter, blob[HEADER..].to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_round_trips_under_its_zone() {
        let zone = "l.test";
        let mtu = payload_mtu(zone).unwrap();
        assert!(mtu >= 41, "{mtu}");
        let payload: Vec<u8> = (0..mtu as u32).map(|i| i as u8).collect();
        let name = encode_query(zone, 0x1234_5678, 42, &payload).unwrap();
        assert!(name.ends_with(".l.test") && name.len() <= 253);
        for label in name.split('.') {
            assert!(label.len() <= LABEL, "{label:?}");
        }
        assert_eq!(decode_query(zone, &name.to_uppercase()).unwrap(), (0x1234_5678, 42, payload));
        assert!(encode_query(zone, 1, 1, &vec![0u8; mtu + 1]).is_err());
        assert!(decode_query("other.test", &name).is_err());
        assert!(decode_query(zone, zone).is_err(), "the zone holds no query");
        assert_eq!(under(zone, "L.Test."), Some(String::new()));
        assert_eq!(under(zone, "a.B.l.test").as_deref(), Some("a.b"));
        assert_eq!(under(zone, "xl.test"), None, "a label that ends as the zone is out of it");
        // A poll has no payload.
        let poll = encode_query(zone, 9, 1, &[]).unwrap();
        assert_eq!(decode_query(zone, &poll).unwrap(), (9, 1, Vec::new()));
    }

    #[test]
    fn a_long_zone_leaves_no_room() {
        let zone = (0..4).map(|_| "a".repeat(60)).collect::<Vec<_>>().join(".");
        assert!(payload_mtu(&zone).is_err(), "{zone}");
    }

    #[test]
    fn a_zone_with_a_byte_outside_the_name_set_is_refused() {
        let space = payload_mtu("a b.test").unwrap_err();
        assert!(space.contains("0x20") && space.contains("a b"), "{space}");
        assert!(payload_mtu("caf\u{e9}.test").unwrap_err().contains("0xc3"));
        assert!(payload_mtu("a..b").is_err());
        assert!(payload_mtu("a.b..").is_err());
        assert!(payload_mtu("a-1_B.test.").is_ok());
    }
}
