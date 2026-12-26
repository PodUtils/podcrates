//! Where a relay keeps a pair (`docs/relay-nets.md`, T-4561). The maker of a
//! pair can wish for a part of the world with a placement hint of Cloudflare
//! ([`LocationHint`]). The relay takes a name that it knows and ignores each
//! other one. Its answer gives the hint that it applied and the edge that
//! answered ([`Placement`]). Nobody can read the real place, and a pair keeps
//! it for its life: a renewal does not move it.
//!
//! The hint is a checked text and no closed list, so that a tenth name of
//! Cloudflare needs no new release. The check keeps out what no name can be.

use std::fmt;
use std::str::FromStr;

use serde::Deserialize;
use serde_json::{Value, json};

use super::Pair;

/// The nine placement hints of Cloudflare, for a help text and a warning.
/// The relay, not this list, decides which ones it applies.
pub const KNOWN: [&str; 9] = ["wnam", "enam", "sam", "weur", "eeur", "apac", "oc", "afr", "me"];

/// The most bytes of a hint and of an edge: each known one has 2 to 4.
const MOST: usize = 16;

/// A wish for the place of a pair: a short word, such as `weur`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocationHint(String);

impl LocationHint {
    /// `text` as a hint: 1 to 16 letters `a` to `z`.
    pub fn parse(text: &str) -> Result<LocationHint, String> {
        if (1..=MOST).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_lowercase()) {
            return Ok(LocationHint(text.to_string()));
        }
        Err(format!("a location hint is a short word of the letters a to z: {}", KNOWN.join(", ")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether it is one of [`KNOWN`]: a caller can warn about another one,
    /// which this version sends all the same.
    pub fn is_known(&self) -> bool {
        KNOWN.contains(&self.as_str())
    }
}

impl FromStr for LocationHint {
    type Err = String;

    fn from_str(text: &str) -> Result<LocationHint, String> {
        LocationHint::parse(text)
    }
}

impl fmt::Display for LocationHint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a relay said of the place of a pair. Both parts are absent at a relay
/// that says neither, such as `podrelay`, which is one place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Placement {
    /// The hint that the relay applied: the maker's, or for a pair of a net
    /// the one of the region from which its node asked.
    pub location_hint: Option<LocationHint>,
    /// The edge of the relay that answered, such as `LAX`.
    pub edge_colo: Option<String>,
}

/// The two fields of an answer or of a file, whatever their types: a strange
/// one is no reason to lose the pair beside it.
#[derive(Deserialize)]
struct Said {
    #[serde(default)]
    location_hint: Value,
    #[serde(default)]
    edge_colo: Value,
}

impl Placement {
    /// The place in the JSON object of a relay's answer or of a pair's file.
    /// A value that is no hint or no edge counts as absent.
    pub(super) fn read(json: &[u8]) -> Placement {
        let Ok(Said { location_hint, edge_colo }) = serde_json::from_slice(json) else { return Placement::default() };
        let edge = |text: &&str| (1..=MOST).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric());
        Placement {
            location_hint: location_hint.as_str().and_then(|text| LocationHint::parse(text).ok()),
            edge_colo: edge_colo.as_str().filter(edge).map(str::to_string),
        }
    }
}

/// The fields of a request for a pair: none when there is no wish.
pub(super) fn asked(near: Option<&LocationHint>) -> Value {
    near.map_or_else(|| json!({}), |hint| json!({ "location_hint": hint.as_str() }))
}

impl Pair {
    /// The placement hint that the relay applied, when it said one.
    pub fn location_hint(&self) -> Option<&LocationHint> {
        self.placement.location_hint.as_ref()
    }

    /// The edge of the relay that made the pair, when it said it.
    pub fn edge_colo(&self) -> Option<&str> {
        self.placement.edge_colo.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hint_is_a_short_word_and_a_tenth_name_needs_no_release() {
        for name in KNOWN {
            let hint: LocationHint = name.parse().unwrap();
            assert!(hint.is_known() && hint.to_string() == name, "{name}");
        }
        assert!(LocationHint::parse("antarctica").is_ok_and(|hint| !hint.is_known()));
        for bad in ["", "WEUR", "we ur", " weur", "weur\n", "we\"ur", "7", "wéur", &"a".repeat(17)] {
            let why = LocationHint::parse(bad).unwrap_err();
            assert!(why.ends_with("wnam, enam, sam, weur, eeur, apac, oc, afr, me"), "{bad:?}: {why}");
        }
    }

    #[test]
    fn a_strange_value_of_a_relay_counts_as_absent() {
        let read = |json: &str| Placement::read(json.as_bytes());
        let said = read(r#"{"name":"p-a","location_hint":"weur","edge_colo":"LAX"}"#);
        assert_eq!((said.location_hint.unwrap().as_str(), said.edge_colo.as_deref()), ("weur", Some("LAX")));
        for json in [
            "{}",
            "[]",
            "no JSON",
            r#"{"location_hint":7,"edge_colo":["LAX"]}"#,
            r#"{"location_hint":null,"edge_colo":null}"#,
            r#"{"location_hint":"a\u001b[31m","edge_colo":"L\nX"}"#,
        ] {
            assert_eq!(read(json), Placement::default(), "{json}");
        }
    }

    #[test]
    fn no_wish_sends_no_field() {
        assert_eq!(asked(None).to_string(), "{}");
        assert_eq!(asked(Some(&"oc".parse().unwrap())).to_string(), r#"{"location_hint":"oc"}"#);
    }
}
