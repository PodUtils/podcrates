//! The JSON Schema of the ladder (feature `schema`), generated from the
//! wire types of [`super`]: `schemas/hostprobe-ladder.v1.schema.json` of
//! the repository is this schema, and a test holds the file to the types.
//! A rung and a grade are an `enum` of the words of the crate.
//!
//! After a change of a wire type, write the file again:
//! `POD_HOSTPROBE_WRITE_SCHEMAS=1 cargo test -p pod-hostprobe --all-features schema`.

use schemars::{Schema, SchemaGenerator, json_schema};

use super::{Document, SCHEMA};
use crate::ladder::{Grade, Rung};

/// The `$id` of the schema: the file of version [`SCHEMA`] in the
/// directory `schemas` of the repository.
pub const SCHEMA_ID: &str = "https://github.com/PodUtils/podcrates/blob/main/schemas/hostprobe-ladder.v1.schema.json";

/// The JSON Schema (2020-12) of the object of [`super::write`].
pub fn schema() -> serde_json::Value {
    let mut s = schemars::schema_for!(Document);
    s.insert("$id".into(), SCHEMA_ID.into());
    s.insert("title".into(), "The rungs of a box, by pod-hostprobe".into());
    s.to_value()
}

pub(super) fn version(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "integer", "const": SCHEMA })
}

fn rungs() -> Vec<&'static str> {
    Rung::ALL.iter().map(|r| r.word()).collect()
}

fn grades() -> Vec<&'static str> {
    Grade::ALL.iter().map(|g| g.word()).collect()
}

/// A rung: a word of [`Rung::word`].
pub(super) fn rung(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "string", "enum": rungs() })
}

/// A rung, or `null`: no rung is selected.
pub(super) fn rung_or_null(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "anyOf": [{ "type": "string", "enum": rungs() }, { "type": "null" }] })
}

/// A grade: a word of [`Grade::word`].
pub(super) fn grade(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "string", "enum": grades() })
}

/// A grade, or `null`: the request has no minimum.
pub(super) fn grade_or_null(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "anyOf": [{ "type": "string", "enum": grades() }, { "type": "null" }] })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::{Value, json};

    use super::*;
    use crate::ladder::tests::fixture_ladder;
    use crate::ladder::wire::{ReadError, read, write};

    #[test]
    fn the_ladder_schema_file_is_generated_from_the_types() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/hostprobe-ladder.v1.schema.json");
        pod_testkit::schema::holds(&file, &schema(), "POD_HOSTPROBE_WRITE_SCHEMAS");
        assert!(SCHEMA_ID.ends_with(&format!("/hostprobe-ladder.v{SCHEMA}.schema.json")), "{SCHEMA_ID}");
    }

    /// A written ladder validates, reads back to the same ladder, and each
    /// broken form fails both the schema and `read`.
    #[test]
    fn the_ladder_report_validates_and_reads_back() {
        let (schemas, at) = pod_testkit::schema::compiled(SCHEMA_ID, schema());
        let ladder = fixture_ladder();
        let text = write(&ladder);
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(schemas.validate(&value, at).map_err(|e| format!("{e:#}")), Ok(()));
        assert_eq!(read(&text).as_ref(), Ok(&ladder));
        type Break = (&'static str, Box<dyn Fn(&mut Value)>, &'static str);
        let breaks: [Break; 5] = [
            ("version", Box::new(|v| v["schema"] = json!(2)), "schema 2"),
            ("rung word", Box::new(|v| v["rungs"][0]["rung"] = json!("kvm")), "rung \"kvm\""),
            ("grade word", Box::new(|v| v["minimum"] = json!("vm")), "isolation_grade \"vm\""),
            ("extra field", Box::new(|v| v["extra"] = json!(1)), "unknown field"),
            ("missing field", Box::new(|v| v["rungs"][0].as_object_mut().unwrap().clear()), "missing field"),
        ];
        for (what, change, reason) in breaks {
            let mut broken = value.clone();
            change(&mut broken);
            assert!(schemas.validate(&broken, at).is_err(), "{what}: the schema takes it");
            let why = read(&broken.to_string()).expect_err(what).to_string();
            assert!(why.contains(reason), "{what}: {why}");
        }
        // A refused rung with no reason passes `read` and fails the schema.
        let mut no_reason = value.clone();
        let at_refused = ladder.rungs.iter().position(|a| !a.available).expect("a refused rung");
        no_reason["rungs"][at_refused]["reason"] = Value::Null;
        assert!(schemas.validate(&no_reason, at).is_err(), "a refused rung needs a reason");
        no_reason["rungs"][at_refused].as_object_mut().unwrap().remove("reason");
        assert!(schemas.validate(&no_reason, at).is_err(), "a refused rung needs a reason");
        // A rung two times is a rule of `read` only.
        let mut twice = value.clone();
        let first = twice["rungs"][0].clone();
        twice["rungs"].as_array_mut().unwrap().push(first);
        assert!(matches!(read(&twice.to_string()), Err(ReadError::DuplicateRung(_))));
    }
}
