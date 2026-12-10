//! TLS for the crates of podcrates and their binaries: where the trust
//! anchors come from ([`Trust`] for each connection, or the [`roots`] of a
//! context in podnet's order), the rustls configuration of a client over
//! them, with the provider that the caller gives ([`Context`]), the words
//! of a failed handshake ([`Words`]), a TLS server with a P-256 key
//! ([`server`]), TLS between peers that pin each other's Ed25519 key of
//! `pod-identity` ([`peer`]), the split of a ClientHello into records ([`fragment`]),
//! and, behind features, the pure-Rust crypto provider
//! ([`crypto`], feature `pure`) with the hybrid group X25519MLKEM768 first
//! (`crypto::hybrid`, also alone with feature `hybrid`) and Encrypted Client
//! Hello ([`ech`], feature `ech`).
//!
//! **The provider is the caller's.** Each function that makes a client or
//! a server configuration takes an `Arc<rustls::crypto::CryptoProvider>`,
//! and the crate installs no process default: `install_default` is global
//! and succeeds once in a process, so a library that called it would take
//! the choice from the binary that embeds it.
//!
//! **There is no `--insecure`, and there is no parameter that would become
//! one.** The verifier of a name that the crate builds is rustls's
//! `WebPkiServerVerifier`, whose `verify_server_cert` calls
//! `verify_server_name` each time. The other verifiers of the crate take
//! only the keys that their caller pins ([`mutual`], [`peer`]). A caller
//! that wants another verifier brings its whole configuration
//! ([`Trust::caller`]), and it is used as it is.
//!
//! **No process state.** The configurations kept for each trust, the roots
//! of the context, the groups that servers took and the state of ECH are
//! fields of a [`Context`], which the binary makes once and shares. A split
//! of the ClientHello is a value that the caller gives to
//! [`fragment::wrap`].

#[cfg(feature = "hybrid")]
pub mod crypto;
#[cfg(feature = "ech")]
pub mod ech;

pub mod bundle;
mod cert_words;
#[cfg(any(feature = "ring", test))]
mod classical;
mod context;
mod env_bundle;
mod error;
pub mod fragment;
pub mod groups;
mod hint;
mod kept;
pub mod mutual;
pub mod peer;
mod quic_hello;
pub mod roots;
pub mod server;
mod store;
pub mod stores;
mod strict;
mod trust;
mod validity;
mod wrap;

pub use cert_words::{CERTIFICATE_WORDS, certificate_name_words, certificate_words, plain_certificate};
pub use context::{Context, Settings, client_config};
pub use env_bundle::{BUNDLE_VARS, EnvBundle, Passed, env_bundle};
pub use error::Error;
pub use hint::{
    Words, cause as handshake_cause, clock_hint, clock_refused, handshake_error, handshake_failure, handshake_hint,
    plain_cert_names,
};
pub use quic_hello::QuicHello;
pub use roots::{CaFile, Roots};
pub use strict::StrictRefused;
pub use trust::{
    CallerConfig, ROOTS_PUBLISHED, ROOTS_VERSION, SYSTEM_BUNDLES, TlsRoots, Trust, roots_from_bundle,
    roots_from_compiled_set,
};
pub use validity::not_after_dates;
#[cfg(feature = "async")]
pub use wrap::tls_over;
pub use wrap::tls_over_blocking;
