//! The JSON Schema of the set (feature `schema`), generated from the wire
//! types of [`super`]: `schemas/services-set.v1.schema.json` of the
//! repository is this schema, and a test holds the file to the types.

use schemars::{Schema, SchemaGenerator, json_schema};

use super::{Document, VERSION};

/// The `$id` of the schema: the file of version [`VERSION`] in the
/// directory `schemas` of the repository.
pub const SCHEMA_ID: &str = "https://github.com/PodUtils/podcrates/blob/main/schemas/services-set.v1.schema.json";

/// The JSON Schema (2020-12) of the object of [`super::document`]. A
/// caller validates a set against it with no copy of the file.
pub fn schema() -> serde_json::Value {
    let mut s = schemars::schema_for!(Document<'static>);
    s.insert("$id".into(), SCHEMA_ID.into());
    s.insert("title".into(), "The effective set of services of pod-services".into());
    s.to_value()
}

/// The field `version`: the version that this crate writes.
pub(super) fn version(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "integer", "const": VERSION })
}

/// The field `side`: the two words of [`crate::Party`].
pub(super) fn side(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "string", "enum": ["own", "third"] })
}

#[cfg(test)]
mod tests;
