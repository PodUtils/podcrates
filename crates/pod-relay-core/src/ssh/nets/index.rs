//! The index of a net: the signed text that a relay reads (section 1 of
//! `docs/relay-nets.md`). It has one form: a text is good when the values
//! read from it write the same text again.

use std::collections::BTreeSet;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use super::super::pairs::{hex, parse_digest};
use super::super::proof::{ED25519, ssh_blob};
use super::{EXACT_MOST, Key, LIFE_S, MEMBERS_MOST, OwnerId};

/// The first word of each index, with the version of the format after it.
const WORD: &str = "podssh-net-index";

/// The values of an index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    /// The owner's Ed25519 key.
    pub owner: Key,
    pub serial: u64,
    /// When the owner signed it, in seconds since 1970.
    pub issued: u64,
    /// The list; none for a deletion.
    pub list: Option<Listed>,
}

/// The list of an index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// When it ends, in seconds since 1970.
    pub expires: u64,
    /// The SHA-256 of the body, and the count of its bytes.
    pub body: [u8; 32],
    pub size: u64,
    pub members: BTreeSet<Key>,
}

/// Why a text is no index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// It is not in the form, with what is wrong.
    Form(String),
    /// The owner's key is of this type, which the relay does not verify.
    KeyType(String),
}

fn form(what: impl Into<String>) -> Fault {
    Fault::Form(what.into())
}

impl Index {
    /// The index of `text`.
    pub fn parse(text: &str) -> Result<Index, Fault> {
        let mut lines = text.strip_suffix('\n').ok_or_else(|| form("no LF at the end"))?.split('\n');
        if take(&mut lines, WORD)? != "1" {
            return Err(form("the version of the index is not 1"));
        }
        let owner = owner_key(take(&mut lines, "owner")?)?;
        let serial = number("serial", take(&mut lines, "serial")?)?;
        let issued = number("issued", take(&mut lines, "issued")?)?;
        let rest: Vec<&str> = lines.collect();
        let list = match rest.as_slice() {
            ["deleted"] => None,
            rest => Some(listed(rest)?),
        };
        let index = Index { owner, serial, issued, list };
        index.check()?;
        // One form: an upper case digit, a leading zero, another order and a
        // key two times all end here.
        if index.to_text() != text {
            return Err(form("the text is not in the one form of its values"));
        }
        Ok(index)
    }

    /// Whether the values are in their bounds: for an owner before it signs.
    pub fn check(&self) -> Result<(), Fault> {
        if self.serial == 0 {
            return Err(form("the serial is 0; the first is 1"));
        }
        // A serial out of reach would lock the owner out: with this bound, the
        // next one is free once the clock passed it.
        if self.serial > self.issued {
            return Err(form("the serial is higher than the time of the issue in seconds"));
        }
        let mut numbers = vec![self.serial, self.issued];
        if let Some(list) = &self.list {
            numbers.extend([list.expires, list.size]);
            if list.expires <= self.issued {
                return Err(form("the index ends before it was signed"));
            }
            if list.expires - self.issued > LIFE_S {
                return Err(form(format!("the index lives more than {LIFE_S} s")));
            }
            if list.size == 0 {
                return Err(form("the body has no byte"));
            }
            if list.members.len() > MEMBERS_MOST {
                return Err(form(format!("{} members, more than {MEMBERS_MOST}", list.members.len())));
            }
        }
        if numbers.into_iter().any(|n| n > EXACT_MOST) {
            return Err(form(format!("a number past {EXACT_MOST}")));
        }
        Ok(())
    }

    /// The text, which the owner signs.
    pub fn to_text(&self) -> String {
        let owner = STANDARD.encode(ssh_blob(&self.owner));
        let mut out = format!("{WORD} 1\nowner {ED25519} {owner}\nserial {}\nissued {}\n", self.serial, self.issued);
        let Some(list) = &self.list else { return out + "deleted\n" };
        out.push_str(&format!("expires {}\nbody {} {}\n", list.expires, hex(&list.body), list.size));
        // The order of the bytes is the order of the digits.
        for member in &list.members {
            out.push_str(&format!("member {}\n", hex(member)));
        }
        out
    }

    pub fn owner_id(&self) -> OwnerId {
        OwnerId::of(&self.owner)
    }
}

/// The words after `word` of the next line.
fn take<'a>(lines: &mut std::str::Split<'a, char>, word: &str) -> Result<&'a str, Fault> {
    let line = lines.next().unwrap_or_default();
    let rest = line.strip_prefix(word).and_then(|rest| rest.strip_prefix(' '));
    rest.ok_or_else(|| form(format!("a line does not start with {word:?} in its place")))
}

/// The lines after `issued` of an index that is no deletion.
fn listed(lines: &[&str]) -> Result<Listed, Fault> {
    let [expires, body, members @ ..] = lines else { return Err(form("no line \"expires\" and \"body\"")) };
    let expires = expires.strip_prefix("expires ").ok_or_else(|| form("no line \"expires\" in its place"))?;
    let expires = number("expires", expires)?;
    let (digest, size) = body
        .strip_prefix("body ")
        .and_then(|rest| rest.split_once(' '))
        .ok_or_else(|| form("no line \"body SHA256 BYTES\" in its place"))?;
    let body = parse_digest(digest).ok_or_else(|| form("the SHA-256 of the body is not 64 digits"))?;
    let size = number("body", size)?;
    if members.len() > MEMBERS_MOST {
        return Err(form(format!("{} lines after the body, more than {MEMBERS_MOST}", members.len())));
    }
    let members = members
        .iter()
        .map(|line| line.strip_prefix("member ").and_then(parse_digest))
        .collect::<Option<BTreeSet<Key>>>()
        .ok_or_else(|| form("a line after the body is not \"member KEY\""))?;
    Ok(Listed { expires, body, size, members })
}

fn number(what: &str, text: &str) -> Result<u64, Fault> {
    text.parse().map_err(|_| form(format!("{what} is not a number of the index")))
}

/// The Ed25519 key of `TYPE BASE64`.
fn owner_key(text: &str) -> Result<Key, Fault> {
    let (kind, key) = text.split_once(' ').ok_or_else(|| form("the owner is not TYPE BASE64"))?;
    if kind != ED25519 {
        // The type goes into an answer: a short word of its own characters.
        let plain = kind.chars().filter(|c| c.is_ascii_alphanumeric() || "-@.".contains(*c)).take(64).collect();
        return Err(Fault::KeyType(plain));
    }
    let blob = STANDARD.decode(key).map_err(|_| form("the owner's key is not base64"))?;
    let key: Option<Key> = blob.get(blob.len().saturating_sub(32)..).and_then(|key| key.try_into().ok());
    key.filter(|key| ssh_blob(key) == blob).ok_or_else(|| form("the owner's key is not an Ed25519 key"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(members: impl Iterator<Item = Key>) -> Index {
        let list = Listed { expires: 2_000, body: [9; 32], size: 5, members: members.collect() };
        Index { owner: [3; 32], serial: 1, issued: 1_000, list: Some(list) }
    }

    /// A key of its own for each `n`.
    fn key(n: usize) -> Key {
        let mut key = [0; 32];
        key[..8].copy_from_slice(&(n as u64).to_be_bytes());
        key
    }

    #[test]
    fn an_index_reads_back_from_its_text() {
        for index in [
            index([key(2), key(1)].into_iter()),
            index(std::iter::empty()),
            Index { list: None, ..index(std::iter::empty()) },
        ] {
            assert_eq!(Index::parse(&index.to_text()), Ok(index));
        }
    }

    #[test]
    fn a_serial_is_never_higher_than_its_issue() {
        let at = |serial| Index { serial, ..index(std::iter::empty()) };
        assert!(at(1_000).check().is_ok());
        assert_eq!(Index::parse(&at(1_000).to_text()), Ok(at(1_000)));
        assert!(at(1_001).check().is_err() && Index::parse(&at(1_001).to_text()).is_err());
    }

    #[test]
    fn the_members_have_a_bound() {
        let most = index((0..MEMBERS_MOST).map(key));
        assert_eq!(Index::parse(&most.to_text()), Ok(most));
        let more = index((0..=MEMBERS_MOST).map(key));
        assert!(more.check().is_err());
        assert!(matches!(Index::parse(&more.to_text()), Err(Fault::Form(why)) if why.contains("more than 512")));
    }

    #[test]
    fn the_type_of_another_key_is_named_with_no_other_character() {
        let text = index(std::iter::empty()).to_text().replace("ssh-ed25519 ", "ssh-\"rsa\u{7}\" ");
        assert_eq!(Index::parse(&text), Err(Fault::KeyType("ssh-rsa".into())));
    }
}
