//! The effective set of services as JSON (feature `json`): the services
//! that a consumer uses, each with its party and its endpoints. A consumer
//! puts the object in its own status output. The schema is
//! `schemas/services-set.v1.schema.json` of the repository (feature
//! `schema`). The object has no fact and no source: a status names where
//! the consumer connects and who runs it, not the data of each file.

use serde::Serialize;

use crate::service::{Endpoint, Party, Service};

/// The version of the object, in its field `version`.
pub const VERSION: u32 = 1;

#[derive(Serialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[cfg_attr(any(test, feature = "schema"), schemars(deny_unknown_fields))]
pub(crate) struct Document<'a> {
    /// The version of the object: 1.
    #[cfg_attr(any(test, feature = "schema"), schemars(schema_with = "schema::version"))]
    version: u32,
    /// The services of the set, in the order that the consumer gave.
    services: Vec<Entry<'a>>,
}

#[derive(Serialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[cfg_attr(any(test, feature = "schema"), schemars(deny_unknown_fields))]
struct Entry<'a> {
    /// The id of the service.
    id: &'a str,
    /// The kind of the service: a word, as `relay`, `doh`, `stun`.
    kind: &'a str,
    /// Who runs the service, in one line.
    party: &'a str,
    /// `own`: PodUtils, its owner or the consumer runs the service;
    /// `third`: a third party runs it.
    #[cfg_attr(any(test, feature = "schema"), schemars(schema_with = "schema::side"))]
    side: &'static str,
    /// What the service is, in one line.
    about: &'a str,
    /// The place in the lists of its kind; none after each ranked service.
    #[serde(skip_serializing_if = "Option::is_none")]
    rank: Option<u32>,
    /// Where the consumer connects.
    endpoints: Vec<Place<'a>>,
}

#[derive(Serialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[cfg_attr(any(test, feature = "schema"), schemars(deny_unknown_fields))]
struct Place<'a> {
    /// The name of the endpoint in its service.
    name: &'a str,
    /// The group of the endpoint (`v4`, `v6`, `seed`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<&'a str>,
    /// The URL of the endpoint: scheme, host, port and path.
    url: String,
}

/// The word of `party` in the field `side`.
pub fn side(party: Party) -> &'static str {
    match party {
        Party::Own => "own",
        Party::Third => "third",
    }
}

/// The object of the set `services`, in the order of the iterator.
pub fn document<'a>(services: impl IntoIterator<Item = &'a Service>) -> serde_json::Value {
    let doc = Document { version: VERSION, services: services.into_iter().map(entry).collect() };
    serde_json::to_value(doc).expect("the set is JSON")
}

fn entry(s: &Service) -> Entry<'_> {
    Entry {
        id: s.id(),
        kind: s.kind(),
        party: s.party(),
        side: side(s.of_party()),
        about: s.about(),
        rank: s.rank().map(|r| r.value()),
        endpoints: s.endpoints().iter().map(place).collect(),
    }
}

fn place(e: &Endpoint) -> Place<'_> {
    Place { name: e.name(), role: e.role(), url: e.url() }
}

#[cfg(any(test, feature = "schema"))]
pub mod schema;
