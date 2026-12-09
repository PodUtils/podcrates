//! The schema file of `schemas/` is the schema of the types, and each set
//! that [`super::super::document`] writes passes a validator of JSON
//! Schema (boon).
//!
//! After a change of a wire type, write the file again:
//! `POD_SERVICES_WRITE_SCHEMAS=1 cargo test -p pod-services --all-features schema`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::*;
use crate::Party;
use crate::json::document;

fn file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/services-set.v1.schema.json")
}

fn valid(doc: &Value) -> bool {
    let (schemas, at) = pod_testkit::schema::compiled(SCHEMA_ID, schema());
    schemas.validate(doc, at).is_ok()
}

#[test]
fn the_schema_file_is_generated_from_the_types() {
    pod_testkit::schema::holds(&file(), &schema(), "POD_SERVICES_WRITE_SCHEMAS");
}

#[test]
fn the_id_names_the_version_of_the_set() {
    assert!(SCHEMA_ID.ends_with(&format!("/services-set.v{VERSION}.schema.json")), "{SCHEMA_ID}");
    assert_eq!(schema()["$id"], SCHEMA_ID);
    assert_eq!(schema()["properties"]["schema"]["const"], VERSION);
}

#[test]
fn each_set_of_the_built_in_services_passes_the_schema() {
    for set in [
        document(crate::all().iter().copied()),
        document(crate::of_party(Party::Own)),
        document(crate::of_party(Party::Third)),
    ] {
        assert!(valid(&set), "{set:#}");
    }
    assert!(valid(&document([])));
}

#[test]
fn the_schema_refuses_a_set_out_of_its_rules() {
    let good = json!({ "schema": 1, "services": [{ "id": "a", "kind": "relay", "party": "P", "side": "own",
        "about": "A", "endpoints": [{ "name": "e", "url": "wss://a.example" }] }] });
    assert!(valid(&good));
    let mut bad = good.clone();
    bad["schema"] = json!(2);
    assert!(!valid(&bad), "another version");
    let mut bad = good.clone();
    bad["services"][0]["side"] = json!("public");
    assert!(!valid(&bad), "a side that is not own or third");
    let mut bad = good.clone();
    bad["services"][0]["extra"] = json!(1);
    assert!(!valid(&bad), "a field that the schema does not name");
    let mut bad = good;
    bad["services"][0].as_object_mut().expect("an object").remove("party");
    assert!(!valid(&bad), "no party");
}
