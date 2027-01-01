//! A node's pair from the parts that its user gives: the relay, the name and
//! the node token, as podvm's `node --relay --name --node-token` takes them
//! (call C130). The user got the pair elsewhere, so the other two tokens and
//! the expiry are not known here.

use std::path::Path;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::{Pair, PairError, error};
use crate::cache::{self, valid_token};
use crate::relay::{Relay, check_named, parse_relay};
use crate::token::relay_name;

/// The expiry of a pair whose expiry the node does not know: never. A `403`
/// is then a refused token, not an expiry, and the relay's Close
/// `1001 pair expired` ends the node.
pub const UNKNOWN_EXPIRY: i64 = i64::MAX;

impl Pair {
    /// The node's part of a pair: `name` on `relay`, with `node_token`. The
    /// name and the token must have the shape that the relay gives; the
    /// error names the part and never shows the token. The connect token and
    /// the stop token are empty: such a pair runs a node, and nothing else.
    pub fn for_node(relay: Relay, name: &str, node_token: &str) -> Result<Pair, PairError> {
        check_named(name, "a pair name").map_err(PairError::BadLabel)?;
        if !valid_token(node_token) {
            return Err(PairError::BadLabel(
                "the node token does not have the shape of a token (8 to 4096 visible ASCII characters)".into(),
            ));
        }
        Ok(Pair {
            relay,
            name: name.to_string(),
            node_token: Zeroizing::new(node_token.to_string()),
            connect_token: Zeroizing::new(String::new()),
            stop_token: Zeroizing::new(String::new()),
            expires_ms: UNKNOWN_EXPIRY,
            once: false,
            layered: None,
            placement: super::Placement::default(),
        })
    }
}

/// The node's part of a pair in a file: no token of the operator's or of the
/// stop.
#[derive(Serialize)]
struct NodePartRef<'a> {
    relay: String,
    name: &'a str,
    node_token: &'a str,
    expires: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    layered: Option<bool>,
}

#[derive(Deserialize)]
struct NodePart {
    relay: String,
    name: String,
    node_token: String,
    #[serde(default)]
    expires: Option<i64>,
    #[serde(default)]
    layered: Option<bool>,
}

/// Write the node's part of `pair` to `path`, a new file of mode 0600, for the
/// host of the node: it can run the node and renew the pair, and it cannot
/// stop another part of it. An existing file is never replaced.
pub fn write_node_file(path: &Path, pair: &Pair) -> std::io::Result<()> {
    let part = NodePartRef {
        relay: relay_name(&pair.relay),
        name: &pair.name,
        node_token: pair.node_token(),
        expires: pair.expires_ms,
        layered: pair.layered,
    };
    let body = Zeroizing::new(serde_json::to_vec_pretty(&part).map_err(std::io::Error::other)?);
    let mut file = cache::create_new_private(path)?;
    std::io::Write::write_all(&mut file, &body)?;
    file.sync_all()
}

/// The node's part in the private file `path`: one that [`write_node_file`]
/// wrote, or a whole pair, whose other tokens are left out.
pub fn read_node_file(path: &Path) -> Result<Pair, PairError> {
    let text = Zeroizing::new(cache::read_private(path).map_err(|line| error::file(path, line))?);
    let refused = |why: String| PairError::File { path: path.to_path_buf(), why };
    parse_node_part(&text).map_err(refused)
}

/// The node's part from its text, as a host gets it on a pipe; `Err` says what
/// is wrong with it, and no token.
pub fn parse_node_part(text: &str) -> Result<Pair, String> {
    let part: NodePart = serde_json::from_str(text).map_err(|_| "it holds no node's part of a pair")?;
    let token = Zeroizing::new(part.node_token);
    let relay = parse_relay(&part.relay).map_err(|_| "it names no relay")?;
    let mut pair = Pair::for_node(relay, &part.name, &token).map_err(|e| e.to_string())?;
    (pair.expires_ms, pair.layered) = (part.expires.unwrap_or(UNKNOWN_EXPIRY), part.layered);
    Ok(pair)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relay() -> Relay {
        Relay { host: "relay.example".into(), port: 443 }
    }

    #[test]
    fn a_node_part_keeps_its_name_and_token_and_has_no_other_token() {
        let pair = Pair::for_node(relay(), "podvm-node_1.a", "testonlynodetoken").expect("a node part");
        assert_eq!((pair.name.as_str(), pair.node_token()), ("podvm-node_1.a", "testonlynodetoken"));
        assert_eq!((pair.connect_token(), pair.stop_token()), ("", ""));
        assert_eq!(pair.expires_ms, UNKNOWN_EXPIRY);
        assert!(!format!("{pair:?}").contains("testonlynodetoken"), "Debug shows no token");
    }

    #[test]
    fn a_name_that_changes_the_path_and_a_token_of_another_shape_are_refused() {
        for name in ["", "a/b", "has space", "-lead", &"n".repeat(129)] {
            let e = Pair::for_node(relay(), name, "testonlynodetoken").expect_err(name);
            assert!(matches!(e, PairError::BadLabel(_)), "{name:?}: {e:?}");
        }
        for token in ["short", "has a blank", "tab\there12", "ünïcödé-token"] {
            let e = Pair::for_node(relay(), "n1", token).expect_err(token);
            assert!(matches!(&e, PairError::BadLabel(why) if !why.contains(token)), "{e:?}");
        }
    }
}
