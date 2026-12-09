//! The net's policy (podssh T-430): who may reach what, as the owner signs it
//! in the net's document. The model is Tailscale's ACLs: rules, each from
//! members or tags to what they may reach, and nothing else once a policy
//! is there; with no policy at all, each member reaches each other.
//!
//! A rule only allows, so a word or a field of a rule that this reader does
//! not read allows nothing here: an end never lets in more than the owner
//! wrote. This reader decides one want, a relay's mint ([`Want::Relay`],
//! podssh T-455); the wants of a node (a route, an exit, a range) stay
//! podssh's, and here a rule's word for them reaches nothing that is asked.

use std::collections::BTreeMap;
use std::fmt;

use serde_json::Value;

use super::{Doc, Member, check_name};

/// The document's field, and the part of `requires` that names it.
pub const FIELD: &str = "policy";
pub const PART: &str = "policy";
/// The fields of a rule that this reader reads.
const RULE_FIELDS: &[&str] = &["from", "to", "note"];

/// One rule: from these members or tags, to these nodes, routes, exits,
/// relays or ranges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub from: Vec<String>,
    pub to: Vec<String>,
    /// The owner's words for the rule, which a check shows.
    pub note: Option<String>,
    /// The fields that this reader does not read: a rule with one allows
    /// nothing here, as the field may narrow it.
    pub unread: Vec<String>,
}

/// The policy of a document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Policy {
    pub rules: Vec<Rule>,
    /// Each tag, and the names of its members.
    pub tags: BTreeMap<String, Vec<String>>,
}

/// What a member asks to reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want<'a> {
    /// A token or a pair of the relay role of this member; none for a role
    /// that is no member, which only `relay:*` names.
    Relay(Option<&'a str>),
}

impl fmt::Display for Want<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Want::Relay(Some(node)) => write!(f, "relay:{node}"),
            Want::Relay(None) => f.write_str("relay:*"),
        }
    }
}

impl Policy {
    /// The policy of the document's field, checked for its form only: a
    /// rule's words and its other fields are read when it is used, so that
    /// a later podssh's word allows nothing here and refuses nothing.
    pub fn read(value: &Value) -> Result<Policy, String> {
        let object = value.as_object().ok_or("the policy is not a JSON object")?;
        let rules: Vec<Rule> = match object.get("rules") {
            None => Vec::new(),
            Some(list) => {
                let list = list.as_array().ok_or("the policy's \"rules\" is not a list")?;
                list.iter().enumerate().map(|(i, rule)| rule_of(i + 1, rule)).collect::<Result<_, String>>()?
            }
        };
        let mut tags = BTreeMap::new();
        if let Some(found) = object.get("tags") {
            let found = found.as_object().ok_or("the policy's \"tags\" is not an object")?;
            for (tag, names) in found {
                tags.insert(tag.clone(), texts(names, &format!("the policy's tag {tag}"))?);
            }
        }
        Ok(Policy { rules, tags })
    }

    /// Whether the tag holds the member of this name.
    pub fn tagged(&self, tag: &str, name: &str) -> bool {
        self.tags.get(tag).is_some_and(|names| names.iter().any(|n| n == name))
    }
}

/// A list of words, each text.
fn texts(value: &Value, what: &str) -> Result<Vec<String>, String> {
    let list = value.as_array().ok_or(format!("{what} is not a list"))?;
    let word = |w: &Value| w.as_str().map(str::to_string).ok_or(format!("{what} holds a word that is not text"));
    list.iter().map(word).collect()
}

/// The rule of number `n`, checked for its form.
fn rule_of(n: usize, value: &Value) -> Result<Rule, String> {
    let object = value.as_object().ok_or(format!("the policy's rule {n} is not an object"))?;
    let words = |field: &str| match object.get(field) {
        None => Ok(Vec::new()),
        Some(list) => texts(list, &format!("the {field:?} of rule {n}")),
    };
    let note = match object.get("note") {
        None => None,
        Some(text) => Some(text.as_str().ok_or(format!("the \"note\" of rule {n} is not text"))?.to_string()),
    };
    let unread = object.keys().filter(|k| !RULE_FIELDS.contains(&k.as_str())).cloned().collect();
    Ok(Rule { from: words("from")?, to: words("to")?, note, unread })
}

/// Who a rule is from: `*`, a member's name, or `tag:TAG`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Src<'a> {
    All,
    Member(&'a str),
    Tag(&'a str),
    Unknown,
}

impl<'a> Src<'a> {
    pub fn parse(word: &'a str) -> Src<'a> {
        if word == "*" {
            return Src::All;
        }
        match word.strip_prefix("tag:") {
            Some(tag) if check_name(tag).is_ok() => Src::Tag(tag),
            None if check_name(word).is_ok() => Src::Member(word),
            _ => Src::Unknown,
        }
    }

    /// Whether the member of this name is one that the word names.
    pub fn holds(&self, policy: &Policy, name: &str) -> bool {
        match *self {
            Src::All => true,
            Src::Member(member) => member == name,
            Src::Tag(tag) => policy.tagged(tag, name),
            Src::Unknown => false,
        }
    }
}

/// What a rule reaches, of the words that decide a relay's mint: `*`, and
/// `relay:NODE` or `relay:*`. Each other word (a node, a route, a tag, an
/// exit, a range) reaches no relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dest<'a> {
    All,
    /// `relay:NODE`, the relay role of that node, or `relay:*`, each relay
    /// of the net, a role that is no member too.
    Relay(Option<&'a str>),
    Other,
}

impl<'a> Dest<'a> {
    pub fn parse(word: &'a str) -> Dest<'a> {
        if word == "*" {
            return Dest::All;
        }
        match word.strip_prefix("relay:") {
            Some("*") => Dest::Relay(None),
            Some(node) if check_name(node).is_ok() => Dest::Relay(Some(node)),
            _ => Dest::Other,
        }
    }

    /// Whether the word reaches `want`. A relay's mint is no door of the
    /// node: `relay:NODE` lets a member mint there, and reach nothing of the
    /// node by it.
    pub fn reaches(&self, want: Want<'_>) -> bool {
        match (*self, want) {
            (Dest::All, _) | (Dest::Relay(None), Want::Relay(_)) => true,
            (Dest::Relay(Some(named)), Want::Relay(Some(node))) => named == node,
            _ => false,
        }
    }
}

impl Rule {
    /// Whether this rule lets the member `from` reach `want`.
    fn lets(&self, policy: &Policy, from: &str, want: Want<'_>) -> bool {
        self.unread.is_empty()
            && self.from.iter().any(|w| Src::parse(w).holds(policy, from))
            && self.to.iter().any(|w| Dest::parse(w).reaches(want))
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "from {} to {}", self.from.join(", "), self.to.join(", "))?;
        match &self.note {
            Some(note) => write!(f, " ({note})"),
            None => Ok(()),
        }
    }
}

/// Whether `doc` lets its member `from` reach `want`: `Ok` names the rule
/// that lets it, `Err` says why not, in the policy's words.
pub fn check(doc: &Doc, from: &Member, want: Want<'_>) -> Result<String, String> {
    let Some(policy) = &doc.policy else {
        return Ok(format!("the net {} has no policy, so each member reaches each", doc.name));
    };
    let (net, serial, name) = (&doc.name, doc.serial, &from.name);
    match policy.rules.iter().position(|rule| rule.lets(policy, name, want)) {
        Some(at) => Ok(format!("rule {} of the net {net}'s policy (serial {serial}): {}", at + 1, policy.rules[at])),
        None => Err(format!("no rule of the net {net}'s policy (serial {serial}) lets {name} reach {want}")),
    }
}
