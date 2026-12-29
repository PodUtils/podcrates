//! The schema file of `schemas/` is the schema of the types; each manifest
//! of the fixtures (kernel, build, image and set) is valid for it, and a
//! field that it does not know is not.
//!
//! After a change of a type, write the schema file again:
//! `POD_RELEASE_WRITE_SCHEMAS=1 cargo test -p pod-release --all-features manifest`.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::super::schema::{SCHEMA_ID, schema};

fn file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/podos-artifact.v1.schema.json")
}

#[test]
fn the_schema_file_is_generated_from_the_types() {
    pod_testkit::schema::holds(&file(), &schema(), "POD_RELEASE_WRITE_SCHEMAS");
}

#[test]
fn each_manifest_of_the_fixtures_is_valid_and_an_unknown_field_is_not() {
    let (schemas, at) = pod_testkit::schema::compiled(SCHEMA_ID, schema());
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut seen = 0;
    for release in std::fs::read_dir(&fixtures).unwrap() {
        let Ok(files) = std::fs::read_dir(release.unwrap().path()) else { continue };
        for entry in files {
            let path = entry.unwrap().path();
            if !path.to_string_lossy().ends_with("-artifact.json") {
                continue;
            }
            let mut doc: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            if doc["schema"] == super::super::SCHEMA_V2 {
                assert!(schemas.validate(&doc, at).is_err());
                continue;
            }
            assert!(schemas.validate(&doc, at).is_ok(), "the schema refuses {}", path.display());
            doc["unknown"] = 1.into();
            assert!(schemas.validate(&doc, at).is_err(), "{}: the schema takes an unknown field", path.display());
            seen += 1;
        }
    }
    assert!(seen > 9 + 12, "{seen}");
}
