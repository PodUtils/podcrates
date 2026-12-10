//! The words of a rule of the net's policy, read when a rule is used.
//! `from`: `*` (each member), a member's name, or `tag:TAG`. `to`: `*` (each
//! node, route, exit, relay and range), `NODE` (its target with no route
//! and each of its routes, as Tailscale's `host:*`), `NODE/ROUTE` (one
//! route, as `node://NODE/ROUTE` reaches it), `tag:TAG` (each member of the
//! tag, as `NODE`), `exit:NODE` and `exit:*` (an egress), `relay:NODE` and
//! `relay:*` (a relay role's mint), and a range `ADDR/BITS` or one address.
//! A word of no such form reaches nothing, so that a later program's word
//! lets in nobody here.

use pod_core::deny::Net;
use pod_core::names::check_node_name;

use super::check_name;
use super::policy::{Policy, Want};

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

/// What a rule reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dest<'a> {
    All,
    Node(&'a str),
    Route(&'a str, &'a str),
    Tag(&'a str),
    /// `exit:NODE`, or `exit:*` (none named).
    Exit(Option<&'a str>),
    /// `relay:NODE`, the relay role of that node, or `relay:*`, each relay
    /// of the net, a role that is no member too.
    Relay(Option<&'a str>),
    /// A range `ADDR/BITS`, or one address: a prefix with bits set past it
    /// is the network of its first bits.
    Range(Net),
    Unknown,
}

impl<'a> Dest<'a> {
    pub fn parse(word: &'a str) -> Dest<'a> {
        if word == "*" {
            return Dest::All;
        }
        if let Some(tag) = word.strip_prefix("tag:") {
            return if check_name(tag).is_ok() { Dest::Tag(tag) } else { Dest::Unknown };
        }
        for (prefix, one) in [("exit:", Dest::Exit as fn(Option<&'a str>) -> Dest<'a>), ("relay:", Dest::Relay)] {
            if let Some(node) = word.strip_prefix(prefix) {
                return match node {
                    "*" => one(None),
                    _ if check_name(node).is_ok() => one(Some(node)),
                    _ => Dest::Unknown,
                };
            }
        }
        if let Ok(range) = Net::parse(word) {
            return Dest::Range(range);
        }
        // A member's name has no dot and no colon, so an address is never
        // read as one.
        match word.split_once('/') {
            Some((node, route)) if check_name(node).is_ok() && check_node_name(route).is_ok() => {
                Dest::Route(node, route)
            }
            None if check_name(word).is_ok() => Dest::Node(word),
            _ => Dest::Unknown,
        }
    }

    /// Whether the word reaches `want`.
    pub fn reaches(&self, policy: &Policy, want: Want<'_>) -> bool {
        match (*self, want) {
            (Dest::All, _) => true,
            (Dest::Node(named), Want::Node { node, .. } | Want::AnyOf(node)) => named == node,
            (Dest::Route(named, one), Want::Node { node, route: Some(route) }) => named == node && one == route,
            (Dest::Route(named, _), Want::AnyOf(node)) => named == node,
            (Dest::Tag(tag), Want::Node { node, .. } | Want::AnyOf(node)) => policy.tagged(tag, node),
            (Dest::Exit(None), Want::Exit(_) | Want::AnyOf(_) | Want::Egress(_)) => true,
            (Dest::Exit(Some(named)), Want::Exit(node) | Want::AnyOf(node) | Want::Egress(node)) => named == node,
            // A relay's mint is no door of the node: `relay:NODE` lets a
            // member mint there, and reach nothing of the node by it.
            (Dest::Relay(None), Want::Relay(_)) => true,
            (Dest::Relay(Some(named)), Want::Relay(Some(node))) => named == node,
            (Dest::Range(range), Want::Addr(addr)) => range.contains(addr),
            // Which node routes a range is the node's: a road's door lets the
            // member come in to ask, and the channel checks the address.
            (Dest::Range(_), Want::AnyOf(_) | Want::Egress(_)) => true,
            _ => false,
        }
    }
}
