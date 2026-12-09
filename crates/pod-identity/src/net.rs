//! The net's document (podssh T-429; feature `net`), as an end reads it:
//! its name, a serial, when it was signed and when it ends, its owner's
//! key, and its members, each with a name, a key, its roles, its tickets,
//! an exit's routes, a relay role's host, the names of a node's shares and
//! the name of a node's tunnel; one JSON object, whose bytes the owner's key
//! signs ([`sign`]). The owner writes it with podssh (`podssh net`); this
//! module reads and checks it, and writes nothing.
//!
//! A document whose `requires` names a part that this reader does not read
//! is refused: a rule that an end cannot read must not be skipped, as a
//! policy skipped lets in each member. The policy ([`policy`]) is such a
//! part. A field that this reader does not know is kept as it is.

pub mod policy;
pub mod sign;

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::{KeyName, PublicKey};
use policy::Policy;

/// The form of the document, its field `podssh-net`.
pub const VERSION: u64 = 1;
/// The roles that a member may have: what it offers the net.
pub const ROLES: &[&str] = &["node", "exit", "relay", "share"];
/// The parts that a document's `requires` may name and that this reader
/// reads: the policy.
const KNOWN_PARTS: &[&str] = &[policy::PART];
/// The most bytes of a document: with its signature, it fits a file of the
/// cache and one message of the end-to-end channel.
pub const MAX_DOC: usize = 60 * 1024;
/// The most members of one net.
pub const MAX_MEMBERS: usize = 1000;
/// The longest name of a net, a member, a tag or a role.
pub const NAME_MOST: usize = 63;

/// A member of the net.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// Its name in the net: `node://NAME`.
    pub name: String,
    /// Its Ed25519 key, or the key's fingerprint, as an allowlist names one.
    pub key: KeyName,
    pub roles: Vec<String>,
    /// Its tickets by kind (`iroh`, `derp`), as the owner gave them.
    pub tickets: BTreeMap<String, String>,
    /// The private ranges that an exit routes for the net, as written.
    pub routes: Vec<String>,
    /// Where a relay role serves its signed list, as written.
    pub relay: Option<String>,
    /// The names of a node's shares, as written.
    pub shares: Vec<String>,
    /// The name of a node's own tunnel of Cloudflare's, as written.
    pub tunnel: Option<String>,
}

impl Member {
    pub fn has_role(&self, role: &str) -> bool {
        self.roles.iter().any(|r| r == role)
    }
}

/// A document, read and checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    pub name: String,
    pub serial: u64,
    /// When the owner signed it, in seconds since 1970.
    pub issued: i64,
    /// When it ends, in seconds since 1970: no end takes it after.
    pub expires: i64,
    /// The owner's public key, as an OpenSSH line: `TYPE BASE64`.
    pub owner: String,
    pub members: Vec<Member>,
    /// Who may reach what; none: each member reaches each.
    pub policy: Option<Policy>,
    /// The whole object, with each field that this reader does not know.
    whole: Map<String, Value>,
}

/// Whether `name` can name a net, a tag or a role, or a member in a
/// document read: letters, digits, `-` and `_`, 63 at most, not first `-`;
/// never a dot, so that no DNS name is one. The refusal says its cause.
pub fn check_name(name: &str) -> Result<(), String> {
    let cause = if name.is_empty() {
        "it is empty".to_string()
    } else if name.len() > NAME_MOST && name.is_ascii() {
        // A longer name beyond ASCII is said by its first such character.
        format!("it has {} characters, {NAME_MOST} at most", name.len())
    } else if name.starts_with('-') {
        "it begins with '-'".to_string()
    } else if let Some(bad) = name.chars().find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))) {
        format!("{bad:?} is not allowed: letters, digits, '-' and '_' alone, and no dot")
    } else {
        return Ok(());
    };
    Err(format!("{} is not a name: {cause}", shown(name)))
}

/// A name as a refusal shows it: quoted, cut after 32 characters when it is
/// longer than a name can be.
fn shown(name: &str) -> String {
    match name.len() > NAME_MOST {
        true => format!("{:?}...", name.chars().take(32).collect::<String>()),
        false => format!("{name:?}"),
    }
}

impl Doc {
    /// The document of `bytes`, checked: its form, its fields and its
    /// members. Its signature is checked apart ([`sign`]).
    pub fn parse(bytes: &[u8]) -> Result<Doc, String> {
        if bytes.len() > MAX_DOC {
            return Err(format!("the document has {} bytes, more than {MAX_DOC}", bytes.len()));
        }
        let value: Value = serde_json::from_slice(bytes).map_err(|e| format!("the document is not JSON: {e}"))?;
        Doc::from_value(value)
    }

    fn from_value(value: Value) -> Result<Doc, String> {
        let Value::Object(whole) = value else { return Err("the document is not a JSON object".into()) };
        let number = |field: &str| whole.get(field).and_then(Value::as_u64).ok_or(format!("no number {field:?}"));
        let text = |field: &str| whole.get(field).and_then(Value::as_str).ok_or(format!("no text {field:?}"));
        let version = number("podssh-net")?;
        if version != VERSION {
            return Err(format!("a document of the form {version}, which this program does not read; update it"));
        }
        if let Some(requires) = whole.get("requires") {
            let parts = requires.as_array().ok_or("\"requires\" is not a list")?;
            for part in parts {
                let part = part.as_str().ok_or("\"requires\" holds a part that is not text")?;
                if !KNOWN_PARTS.contains(&part) {
                    return Err(format!(
                        "the document requires {part:?}, which this program does not read; update it, then take \
                         the document again"
                    ));
                }
            }
        }
        let name = text("name")?.to_string();
        check_name(&name).map_err(|why| format!("the net's name {why}"))?;
        let serial = number("serial")?;
        if serial == 0 {
            return Err("the serial is 0; the first is 1".into());
        }
        let (issued, expires) = (number("issued")? as i64, number("expires")? as i64);
        if expires <= issued {
            return Err("the document ends before it was signed".into());
        }
        let owner = text("owner")?.to_string();
        ssh_key::PublicKey::from_openssh(&owner).map_err(|e| format!("the owner's key: {e}"))?;
        let list = whole.get("members").and_then(Value::as_array).ok_or("no list \"members\"")?;
        if list.len() > MAX_MEMBERS {
            return Err(format!("{} members, more than {MAX_MEMBERS}", list.len()));
        }
        let mut members: Vec<Member> = Vec::new();
        for item in list {
            let member = member_of(item)?;
            if members.iter().any(|m| m.name == member.name) {
                return Err(format!("two members are named {}", member.name));
            }
            if members.iter().any(|m| m.key.fingerprint() == member.key.fingerprint()) {
                return Err(format!("{} has the key of another member", member.name));
            }
            members.push(member);
        }
        let policy = whole.get(policy::FIELD).map(Policy::read).transpose()?;
        Ok(Doc { name, serial, issued, expires, owner, members, policy, whole })
    }

    /// The member of this name.
    pub fn member(&self, name: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.name == name)
    }

    /// The member of this key.
    pub fn member_of_key(&self, key: &PublicKey) -> Option<&Member> {
        self.members.iter().find(|m| m.key.matches(key))
    }

    /// A field of the document as it is, with what this reader does not
    /// read.
    pub fn field(&self, name: &str) -> Option<&Value> {
        self.whole.get(name)
    }
}

/// One member, checked. A role or a kind of ticket that this reader does
/// not know is kept and not used, as a later podssh may add one.
fn member_of(item: &Value) -> Result<Member, String> {
    let object = item.as_object().ok_or("a member that is not an object")?;
    let name = object.get("name").and_then(Value::as_str).ok_or("a member with no name")?;
    check_name(name).map_err(|why| format!("a member's name {why}"))?;
    let key = object.get("key").and_then(Value::as_str).ok_or(format!("{name} has no key"))?;
    let key = KeyName::parse(key).ok_or(format!("{name}: {key:?} is not a key nor a fingerprint"))?;
    let roles = texts(object, name, "roles", "a role")?;
    let mut tickets = BTreeMap::new();
    if let Some(found) = object.get("tickets") {
        let found = found.as_object().ok_or(format!("{name}: \"tickets\" is not an object"))?;
        for (kind, ticket) in found {
            let ticket = ticket.as_str().ok_or(format!("{name}: the ticket {kind} is not text"))?;
            tickets.insert(kind.clone(), ticket.to_string());
        }
    }
    let one = |field: &str| {
        object
            .get(field)
            .map(|host| host.as_str().map(str::to_string).ok_or(format!("{name}: \"{field}\" is not text")))
            .transpose()
    };
    let (routes, shares) = (texts(object, name, "routes", "a route")?, texts(object, name, "shares", "a share")?);
    let (relay, tunnel) = (one("relay")?, one("tunnel")?);
    Ok(Member { name: name.to_string(), key, roles, tickets, routes, relay, shares, tunnel })
}

/// The list of text `field` of the member `name`, each as it was written;
/// none when it is not there.
fn texts(object: &Map<String, Value>, name: &str, field: &str, one: &str) -> Result<Vec<String>, String> {
    let Some(list) = object.get(field) else { return Ok(Vec::new()) };
    let list = list.as_array().ok_or(format!("{name}: \"{field}\" is not a list"))?;
    list.iter().map(|r| r.as_str().map(str::to_string).ok_or(format!("{name}: {one} that is not text"))).collect()
}

#[cfg(test)]
mod tests;
