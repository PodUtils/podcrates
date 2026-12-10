//! The relays and the services of other parties that the PodUtils binaries
//! use: DNS over HTTPS, STUN, DERP and iroh relays, mailboxes, the edge of
//! Cloudflare's tunnels, WARP, and the rest. Each service is one data file
//! (`services/ID.toml`), and each value of a file has its source and the
//! date when it was read. `build.rs` checks each file against the schema
//! and compiles the set in: nothing is parsed at run time.
//!
//! The crate knows no provider in its code. A consumer reads a service by
//! its id ([`get`]) or the services of a kind ([`of_kind`]), and can lay
//! its own files of the same schema over the built-in set ([`Catalog`],
//! feature `overlay`). The watches that each file names run in the
//! workflows of podcrates. [`forward`] reads a service as an SSH forward
//! relay, and reads the URL of its tunnel in its banner. [`Party`] tells a
//! service of PodUtils, its owner or the consumer from a service of a
//! third party ([`of_party`], [`Catalog::of_party`]); the module `json` gives the
//! effective set as JSON (feature `json`); the module `relays` gives the
//! hosts of an own relay in the order of its Worker (feature `relays`).

mod catalog;
pub mod forward;
// The tests of the crate cover the JSON with no feature.
#[cfg(any(test, feature = "json"))]
pub mod json;
#[cfg(feature = "relays")]
pub mod relays;
mod service;

#[cfg(any(test, feature = "overlay"))]
#[allow(dead_code)]
mod schema;

pub use catalog::Catalog;
#[cfg(feature = "overlay")]
pub use catalog::OverlayError;
pub use service::{Arg, Date, Endpoint, Fact, List, Origin, Party, Rank, Service, Source, Text, Value, Watch};

use std::borrow::Cow;

mod builtin {
    use super::*;
    include!(concat!(env!("OUT_DIR"), "/services.rs"));
}

/// One handle for each built-in service: `id::ALPINE_NETBOOT` is the service
/// `alpine-netboot` (the id in upper case, `-` as `_`). A binary that names a
/// handle and calls neither [`get`], [`all`], [`of_kind`] nor [`of_party`]
/// links the data of that service alone: the linker drops the rest.
pub mod id {
    pub use super::builtin::handles::*;
}

/// Each built-in service, by rank and then by id. A call of this function
/// links each service.
pub fn all() -> &'static [&'static Service] {
    &builtin::BUILTIN
}

/// The built-in service of `id`. A call of this function links each service.
pub fn get(id: &str) -> Option<&'static Service> {
    builtin::BUILTIN.iter().copied().find(|s| s.id() == id)
}

/// The built-in services of `kind`, by rank and then by id.
pub fn of_kind(kind: &str) -> impl Iterator<Item = &'static Service> + '_ {
    builtin::BUILTIN.iter().copied().filter(move |s| s.kind() == kind)
}

/// The built-in services of `party`, by rank and then by id.
pub fn of_party(party: Party) -> impl Iterator<Item = &'static Service> {
    builtin::BUILTIN.iter().copied().filter(move |s| party.holds(s))
}

#[cfg(test)]
#[path = "schema_tests.rs"]
mod schema_tests;
