//! The classical `ring` provider with one fixed group order. The feature
//! `ring` makes it public as `crypto::ring_classical`; the unit tests use it
//! under each feature set, because the dev-dependency `rustls` has `ring`.

use rustls::NamedGroup;
use rustls::crypto::CryptoProvider;

/// The order of the classical groups: the order of rustls up to 0.23.47. A
/// group that is not in this list goes last.
pub(crate) const ORDER: [NamedGroup; 3] = [NamedGroup::X25519, NamedGroup::secp256r1, NamedGroup::secp384r1];

/// The `ring` provider of rustls with classical groups only, in the order of
/// [`ORDER`]. rustls 0.23.48 puts P-384 first; this order keeps the second
/// share of a hybrid hello and the group of a classical peer at X25519.
pub(crate) fn ring_classical() -> CryptoProvider {
    // rustls 0.23.48 deprecates this call because ring has no post-quantum
    // group. This is the one call in PodUtils, so no consumer needs the allow.
    #[allow(deprecated)]
    let mut provider = rustls::crypto::ring::default_provider();
    provider.kx_groups.sort_by_key(|g| ORDER.iter().position(|&n| n == g.name()).unwrap_or(ORDER.len()));
    provider
}
