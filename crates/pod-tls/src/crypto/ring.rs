//! The `ring` provider of rustls (feature `ring`), for a binary that keeps
//! the suites of ring. Use [`ring_hybrid`] for a real connection: it puts
//! the hybrid group X25519MLKEM768 first. Use [`ring_classical`] only where
//! a classical provider is necessary (a test, a probe of a classical peer).

use rustls::crypto::CryptoProvider;

/// The `ring` provider with X25519MLKEM768 first ([`super::hybrid_first`]).
/// Then come the groups of [`ring_classical`], in its order. The suites, the
/// signatures and the random source are the ones of ring.
pub fn ring_hybrid() -> CryptoProvider {
    super::hybrid_first(ring_classical())
}

/// The `ring` provider of rustls with classical groups only, in one fixed
/// order: X25519, P-256, P-384. rustls 0.23.48 puts P-384 first; this
/// order keeps the second share of a hybrid hello and the group of a
/// classical peer at X25519 for each version of rustls.
pub fn ring_classical() -> CryptoProvider {
    crate::classical::ring_classical()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classical::ORDER;
    use rustls::NamedGroup;

    /// `ring_hybrid` offers X25519MLKEM768 first; `ring_classical` has no
    /// hybrid group. Both keep the suites of ring.
    #[test]
    fn ring_hybrid_is_hybrid_first_and_ring_classical_has_no_hybrid_group() {
        let hybrid = ring_hybrid();
        let classical = ring_classical();
        assert_eq!(hybrid.kx_groups.first().map(|g| g.name()), Some(NamedGroup::X25519MLKEM768));
        assert_eq!(hybrid.kx_groups.iter().filter(|g| g.name() == NamedGroup::X25519MLKEM768).count(), 1);
        assert!(classical.kx_groups.iter().all(|g| g.name() != NamedGroup::X25519MLKEM768));
        assert!(!classical.kx_groups.is_empty());
        assert_eq!(hybrid.kx_groups.len(), classical.kx_groups.len() + 1);
        assert_eq!(hybrid.cipher_suites.len(), classical.cipher_suites.len());
    }

    /// The groups come in one fixed order, whatever the order of rustls.
    #[test]
    fn ring_hybrid_and_ring_classical_have_one_fixed_group_order() {
        let names = |p: &CryptoProvider| p.kx_groups.iter().map(|g| g.name()).collect::<Vec<_>>();
        assert_eq!(names(&ring_classical()), ORDER.to_vec());
        let mut hybrid = vec![NamedGroup::X25519MLKEM768];
        hybrid.extend(ORDER);
        assert_eq!(names(&ring_hybrid()), hybrid);
    }
}
