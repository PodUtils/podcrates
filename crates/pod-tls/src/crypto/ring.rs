//! The `ring` provider of rustls (feature `ring`), for a binary that keeps
//! the suites of ring. Use [`ring_hybrid`] for a real connection: it puts
//! the hybrid group X25519MLKEM768 first. Use [`ring_classical`] only where
//! a classical provider is necessary (a test, a probe of a classical peer).

use rustls::NamedGroup;
use rustls::crypto::CryptoProvider;

/// The order of the classical groups of [`ring_classical`]: the order of
/// rustls up to 0.23.47. A group that is not in this list goes last.
const ORDER: [NamedGroup; 3] = [NamedGroup::X25519, NamedGroup::secp256r1, NamedGroup::secp384r1];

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
    // rustls 0.23.48 deprecates this call because ring has no post-quantum
    // group. This is the one call in PodUtils, so no consumer needs the allow.
    #[allow(deprecated)]
    let mut provider = rustls::crypto::ring::default_provider();
    provider.kx_groups.sort_by_key(|g| ORDER.iter().position(|&n| n == g.name()).unwrap_or(ORDER.len()));
    provider
}

#[cfg(test)]
mod tests {
    use super::*;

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
