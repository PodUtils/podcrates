//! The store of sessions of the crate's own TLS configurations: the
//! tickets in rustls's own cache in memory, one for each configuration, so
//! that TLS resumes within a process under the trust that verified it
//! alone; and the group that each server took, from the [`Kept`] of the
//! [`crate::Context`], so that a later run offers it at once. A hint of the
//! classical part of a first hybrid group is not given (`crate::groups`).

use std::sync::Arc;

use rustls::NamedGroup;
use rustls::client::{ClientSessionMemoryCache, ClientSessionStore, Tls12ClientSessionValue, Tls13ClientSessionValue};
use rustls_pki_types::ServerName;

use crate::groups::{Kept, classical_part};

/// The sessions kept in memory, as rustls's default store keeps them.
const SESSIONS: usize = 256;

/// rustls's cache in memory, with the groups kept across runs.
#[derive(Debug)]
pub(crate) struct Store {
    memory: ClientSessionMemoryCache,
    kept: Arc<Kept>,
    /// The classical part of the first group of the provider, when that
    /// group is hybrid: the first hello holds its share anyway.
    no_hint: Option<NamedGroup>,
}

impl Store {
    /// The store of a configuration whose provider has `first` as its
    /// first group.
    pub(crate) fn new(kept: Arc<Kept>, first: Option<NamedGroup>) -> Store {
        Store { memory: ClientSessionMemoryCache::new(SESSIONS), kept, no_hint: first.and_then(classical_part) }
    }
}

impl ClientSessionStore for Store {
    fn set_kx_hint(&self, server_name: ServerName<'static>, group: NamedGroup) {
        self.kept.took(&server_name.to_str(), u16::from(group));
        self.memory.set_kx_hint(server_name, group);
    }

    /// This process's hint first, then a run's before; rustls offers a group
    /// that it does not have as if there were no hint. A hint of the
    /// classical part of the first hybrid group is no hint: rustls would
    /// offer that share alone, and the server could take it.
    fn kx_hint(&self, server_name: &ServerName<'_>) -> Option<NamedGroup> {
        self.memory
            .kx_hint(server_name)
            .or_else(|| self.kept.group(&server_name.to_str()).map(NamedGroup::from))
            .filter(|hint| Some(*hint) != self.no_hint)
    }

    fn set_tls12_session(&self, server_name: ServerName<'static>, value: Tls12ClientSessionValue) {
        self.memory.set_tls12_session(server_name, value);
    }

    fn tls12_session(&self, server_name: &ServerName<'_>) -> Option<Tls12ClientSessionValue> {
        self.memory.tls12_session(server_name)
    }

    fn remove_tls12_session(&self, server_name: &ServerName<'static>) {
        self.memory.remove_tls12_session(server_name);
    }

    fn insert_tls13_ticket(&self, server_name: ServerName<'static>, value: Tls13ClientSessionValue) {
        self.memory.insert_tls13_ticket(server_name, value);
    }

    fn take_tls13_ticket(&self, server_name: &ServerName<'static>) -> Option<Tls13ClientSessionValue> {
        self.memory.take_tls13_ticket(server_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name() -> ServerName<'static> {
        ServerName::try_from("relay.example").expect("a name")
    }

    /// With the hybrid group first, a kept X25519 hint, of this run or of
    /// the file, is not given; a kept P-256 hint is. With X25519 first (ring
    /// alone), the X25519 hint is given.
    #[test]
    fn the_kept_groups_give_no_x25519_hint_before_the_hybrid_group() {
        let kept = Arc::new(Kept::new());
        kept.took("relay.example", u16::from(NamedGroup::X25519));
        let hybrid = Store::new(kept.clone(), Some(NamedGroup::X25519MLKEM768));
        assert_eq!(hybrid.kx_hint(&name()), None, "the kept hint");
        hybrid.set_kx_hint(name(), NamedGroup::X25519);
        assert_eq!(hybrid.kx_hint(&name()), None, "the hint of this process");
        let classical = Store::new(kept.clone(), Some(NamedGroup::X25519));
        assert_eq!(classical.kx_hint(&name()), Some(NamedGroup::X25519));
        hybrid.set_kx_hint(name(), NamedGroup::secp256r1);
        assert_eq!(hybrid.kx_hint(&name()), Some(NamedGroup::secp256r1));
        assert_eq!(Store::new(kept, Some(NamedGroup::X25519MLKEM768)).kx_hint(&name()), Some(NamedGroup::secp256r1));
    }
}
