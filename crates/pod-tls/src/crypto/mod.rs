//! A `rustls::crypto::CryptoProvider` in pure Rust (feature `pure`), which
//! a binary gives to the configurations of this crate when it must build
//! with no C compiler.
//!
//! **The reason this module exists at all.** `ring` and `aws-lc-sys` both
//! need `cc`, and both fail under `CC=/nonexistent` (measured, each in
//! isolation). `rustls-rustcrypto` does not resolve at any version, so there
//! is **no** built-in pure-Rust provider to name.
//!
//! **A provider is not a capability until it has exchanged a certificate
//! with a real peer.** `tests/live_handshake.rs` completes a handshake with a
//! live relay, with a verified chain and hostname; `tests/tls12.rs` with
//! OpenSSL's `s_server` for each TLS 1.2 suite. Each part is checked against
//! published vectors (`tests/crypto_vectors.rs`, `tests/quic_keys.rs`,
//! `hpke_tests.rs`).
//!
//! RSA (feature `rsa`) verifies only, with public keys: RUSTSEC-2023-0071
//! concerns the operations of `rsa` 0.9 with a private key.
//!
//! The hybrid group X25519MLKEM768 ([`hybrid`]) also builds alone (feature
//! `hybrid`), for a binary that keeps the suites of its own provider.
//! With the feature `ring`, `ring_hybrid` gives the `ring` provider with
//! that group first, and `ring_classical` gives it with the classical groups
//! alone, in one fixed order.

#[cfg(feature = "pure")]
pub mod aead;
#[cfg(feature = "pure")]
pub mod hash;
#[cfg(feature = "pure")]
pub mod hkdf;
#[cfg(feature = "pure")]
pub mod hmac;
// HPKE for Encrypted Client Hello, which rustls offers only from aws-lc.
#[cfg(feature = "pure")]
pub mod hpke;
pub mod hybrid;
#[cfg(feature = "pure")]
pub mod kx;
#[cfg(feature = "pure")]
pub mod quic;
pub mod random;
#[cfg(feature = "ring")]
mod ring;
#[cfg(feature = "rsa")]
pub mod rsa_sig;
#[cfg(feature = "pure")]
pub mod sign;
#[cfg(feature = "pure")]
pub mod suites;
#[cfg(feature = "pure")]
pub mod tls12;
mod x25519;

pub use hybrid::hybrid_first;
#[cfg(feature = "ring")]
pub use ring::{ring_classical, ring_hybrid};
#[cfg(feature = "pure")]
pub use suites::provider;

#[cfg(all(test, feature = "pure"))]
mod tests {
    use zeroize::ZeroizeOnDrop;

    fn wipes_its_key_when_dropped<T: ZeroizeOnDrop>() {}

    /// Each cipher that this provider builds from a session's key wipes the key,
    /// or its schedule, when it is dropped. RustCrypto's crates do so only with
    /// their `zeroize` feature (chacha20poly1305 since 0.11), so a lost feature
    /// is a build error here, not a key left in freed memory.
    #[test]
    fn each_cipher_wipes_its_key_when_dropped() {
        wipes_its_key_when_dropped::<chacha20poly1305::ChaCha20Poly1305>();
        wipes_its_key_when_dropped::<aes_gcm::Aes128Gcm>();
        wipes_its_key_when_dropped::<aes_gcm::Aes256Gcm>();
        wipes_its_key_when_dropped::<aes::Aes128>();
        wipes_its_key_when_dropped::<aes::Aes256>();
    }
}
