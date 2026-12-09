//! The hook of access by the proven key of an endpoint (podssh's `Door` of
//! `serve/meet_iroh.rs`): the caller's rule says whom the relay admits, as a
//! relay that mints for keys admits the keys of its list and the members of
//! its net (an endpoint's key is a key of `pod-identity`). The hook runs
//! after the handshake, so the key is proven; a refused key gets iroh's
//! denial `not authorized`, as iroh's relays deny a key.

use std::sync::Arc;

use iroh_relay::server::{Access, AccessControl, ClientRequest};
use pod_identity::PublicKey;

/// iroh's own word for a denied key.
pub const DENIED: &str = "not authorized";

/// The caller's rule: `Ok` admits the key, `Err` says why not.
pub type Rule = Arc<dyn Fn(&PublicKey) -> Result<(), String> + Send + Sync>;

/// iroh-relay's hook of access with the caller's [`Rule`]. Give it to
/// [`super::Relay::with`].
#[derive(Clone)]
pub struct Door {
    rule: Rule,
}

impl Door {
    /// A door that admits what `rule` admits.
    pub fn new(rule: impl Fn(&PublicKey) -> Result<(), String> + Send + Sync + 'static) -> Door {
        Door { rule: Arc::new(rule) }
    }

    /// Whether the door admits `key`.
    pub fn admits(&self, key: &PublicKey) -> Result<(), String> {
        (self.rule)(key)
    }
}

impl std::fmt::Debug for Door {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Door")
    }
}

impl AccessControl for Door {
    async fn on_connect(&self, asked: &ClientRequest) -> Access {
        match self.admits(&crate::keys::identity_key(&asked.endpoint_id())) {
            Ok(()) => Access::Allow,
            Err(_) => Access::Deny { reason: Some(DENIED.into()) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_door_asks_the_caller_s_rule() {
        let listed = PublicKey([1; 32]);
        let door = Door::new(move |key| if *key == listed { Ok(()) } else { Err("off the list".into()) });
        assert_eq!(door.admits(&listed), Ok(()));
        assert_eq!(door.admits(&PublicKey([2; 32])), Err("off the list".into()));
        assert_eq!(format!("{door:?}"), "Door");
    }
}
