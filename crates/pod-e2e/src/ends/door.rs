//! The door of a node while its sessions are open. The admission
//! ([`super::Node::admit`]) answers as a session opens; its answer can change
//! later, as when the owner removes a member of the net. The caller then says
//! so ([`Door::changed`]), and each open session asks again ([`Stay`]): one
//! that the admission let in asks the admission, and one of a credential asks
//! [`super::Node::vouched`]. A no ends the session.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use pod_core::Event;
use pod_identity::PublicKey;
pub use pod_session::Door;
use pod_session::door::Changes;

use super::{Admit, Node, Vouch, Vouched, ended};
use crate::hold::Stay;

/// The place of an open session at its node's door.
pub(crate) struct Seat {
    admit: Arc<Admit>,
    vouched: Option<Arc<Vouched>>,
    /// The node's own key.
    own: PublicKey,
    changes: Changes,
    peer: PublicKey,
    pub(crate) stay: Stay,
}

impl Seat {
    /// The seat of `peer` at `node`, which stays by `stay`. Take it before
    /// the first question: the changes count from here, so that one that
    /// comes after the answer is not lost.
    pub(crate) fn new(node: &Node, peer: PublicKey, stay: Stay) -> Seat {
        let (admit, vouched, own) = (node.admit.clone(), node.vouched.clone(), node.identity.public());
        Seat { admit, vouched, own, changes: node.door.changes(), peer, stay }
    }

    /// The node's answer now to whether the session stays. A panic of the
    /// caller's function is a no, so that the session ends with its event.
    pub(crate) fn ask(&self) -> Result<(), String> {
        catch_unwind(AssertUnwindSafe(|| self.answer())).unwrap_or_else(|_| Err("the node's check panicked".into()))
    }

    fn answer(&self) -> Result<(), String> {
        match (&self.stay, &self.vouched) {
            (Stay::Admitted { ask }, _) => (self.admit)(&self.peer, ask),
            (Stay::Credential { issuer, serial, ask }, Some(vouched)) => {
                vouched(&Vouch { issuer: *issuer, serial: *serial, holder: self.peer, ask: ask.clone() })
            }
            // A credential reaches no further than its issuer, so it goes
            // with the issuer; the node's own key always stays.
            (Stay::Credential { issuer, ask, .. }, None) if *issuer != self.own => (self.admit)(issuer, ask),
            (Stay::Credential { .. } | Stay::UntilChange, _) => Ok(()),
        }
    }

    /// The node's no, `why`, in the words of its event.
    pub(crate) fn words(&self, why: &str) -> String {
        match &self.stay {
            Stay::Credential { issuer, serial: Some(serial), .. } => {
                format!("the node takes its credential of the issuer {issuer} (serial {serial}) no more: {why}")
            }
            Stay::Credential { issuer, serial: None, .. } => {
                format!("the node takes its credential of the issuer {issuer} no more: {why}")
            }
            _ => format!("the door lets its key in no more: {why}"),
        }
    }

    /// Why the session ends, in the words of the node's event, once a change
    /// of the door ends it. A change that came before the call counts too.
    pub(crate) async fn lost(&mut self) -> String {
        loop {
            self.changes.next().await;
            if self.stay == Stay::UntilChange {
                return "the door changed, and the binary before this one did not say what let the session in".into();
            }
            if let Err(why) = self.ask() {
                return self.words(&why);
            }
        }
    }
}

/// The event of an open session of `peer` that the door ended.
pub(crate) fn shut(peer: PublicKey, why: &str) -> Event {
    ended(format!("the session of {peer} ended: {why}"))
}
