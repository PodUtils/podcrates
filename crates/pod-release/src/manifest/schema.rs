//! The JSON Schema of the manifest of podos (feature `schema`), generated
//! from the types of [`super`]: `schemas/podos-artifact.v1.schema.json` of
//! the repository is this schema, and a test holds the file to the types.
//! The schema has the fields of each kind (kernel, build, image, set); the
//! rules of a kind are the rules of [`super::Manifest::check`].

use super::{Manifest, SCHEMA};

/// The `$id` of the schema: the file of version 1 in the directory
/// `schemas` of the repository.
pub const SCHEMA_ID: &str = "https://github.com/PodUtils/podcrates/blob/main/schemas/podos-artifact.v1.schema.json";

/// The JSON Schema (2020-12) of a manifest of podos. A caller validates a
/// manifest against it with no copy of the file.
pub fn schema() -> serde_json::Value {
    let mut s = schemars::schema_for!(Manifest);
    s.insert("$id".into(), SCHEMA_ID.into());
    s.insert("title".into(), format!("The manifest {SCHEMA} of a target of podos").into());
    let mut v = s.to_value();
    // podos owns the format and names its version in `schema`; the schema
    // holds that word as a constant, as each schema of `schemas/` does.
    v["properties"]["schema"]["const"] = SCHEMA.into();
    v
}
