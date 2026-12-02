//! The argv and the environment of a record as bytes.
//!
//! `execve` takes bytes, and a word need not be UTF-8. A word that is
//! UTF-8 is a JSON string, as in a record of an earlier version. Each
//! other word is an array of its bytes, so the record gives back the same
//! bytes, and a reader of the file still sees the text of each word that
//! has one.

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// One word in the record: text, or the bytes of a word that is not UTF-8.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Word<'a> {
    Text(std::borrow::Cow<'a, str>),
    Bytes(std::borrow::Cow<'a, [u8]>),
}

impl<'a> Word<'a> {
    fn of(w: &'a OsString) -> Word<'a> {
        match w.to_str() {
            Some(t) => Word::Text(t.into()),
            None => Word::Bytes(w.as_bytes().into()),
        }
    }

    fn word(self) -> OsString {
        match self {
            Word::Text(t) => t.into_owned().into(),
            Word::Bytes(b) => OsString::from_vec(b.into_owned()),
        }
    }
}

pub(crate) fn serialize<S: Serializer>(words: &[OsString], s: S) -> Result<S::Ok, S::Error> {
    let mut seq = s.serialize_seq(Some(words.len()))?;
    for w in words {
        seq.serialize_element(&Word::of(w))?;
    }
    seq.end()
}

pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<OsString>, D::Error> {
    let words: Vec<Word<'static>> = Vec::deserialize(d)?;
    Ok(words.into_iter().map(Word::word).collect())
}
