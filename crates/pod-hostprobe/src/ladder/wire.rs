//! The JSON object of a [`Ladder`] (feature `report`), and its reader.
//!
//! `{"schema":1,"minimum":null,"selected":"tcg","rungs":[{"rung":
//! "machine/kvm","available":false,"isolation_grade":"hardware_vm",
//! "reason":"...","fix":"..."}, ...]}`. A rung that is available has no
//! reason and no fix; a rung that is not available has both. The feature
//! `schema` gives [`schema()`]: `schemas/hostprobe-ladder.v1.schema.json`
//! of the repository is that schema ([`SCHEMA_ID`]).

use serde::{Deserialize, Serialize};

use super::{Assessed, Grade, Ladder, Rung};
use crate::isolation::Isolation;

/// The version of the object: the value of its first field, `schema`.
pub const SCHEMA: u32 = 1;

/// Why [`read`] refused a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// Not a JSON object, or not the fields of its version.
    Form(String),
    /// `schema` is absent, not a number, or not [`SCHEMA`].
    Version(Option<u64>),
    /// A word that the field does not take (`rung` or `isolation_grade`).
    Word { field: &'static str, word: String },
    /// A rung that comes two times.
    DuplicateRung(String),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::Form(why) => write!(f, "the ladder has not the form of schema {SCHEMA}: {why}"),
            ReadError::Version(Some(v)) => write!(f, "the ladder has schema {v}; this crate reads schema {SCHEMA}"),
            ReadError::Version(None) => write!(f, "the ladder has no numeric schema; this crate reads schema {SCHEMA}"),
            ReadError::Word { field, word } => write!(f, "the ladder has {field} {word:?}, which is not a {field}"),
            ReadError::DuplicateRung(r) => write!(f, "the ladder has the rung {r:?} two times"),
        }
    }
}

impl std::error::Error for ReadError {}

#[derive(Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct Document {
    #[cfg_attr(any(test, feature = "schema"), schemars(schema_with = "schema::version"))]
    schema: u32,
    #[cfg_attr(any(test, feature = "schema"), schemars(schema_with = "schema::grade_or_null"))]
    minimum: Option<String>,
    #[cfg_attr(any(test, feature = "schema"), schemars(schema_with = "schema::rung_or_null"))]
    selected: Option<String>,
    rungs: Vec<WireRung>,
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[cfg_attr(
    any(test, feature = "schema"),
    schemars(extend(
        "if" = { "properties": { "available": { "const": false } } },
        "then" = {
            "required": ["reason", "fix"],
            "properties": { "reason": { "type": "string" }, "fix": { "type": "string" } }
        },
        "else" = { "properties": { "reason": { "type": "null" }, "fix": { "type": "null" } } }
    ))
)]
#[serde(deny_unknown_fields)]
struct WireRung {
    #[cfg_attr(any(test, feature = "schema"), schemars(schema_with = "schema::rung"))]
    rung: String,
    available: bool,
    #[cfg_attr(any(test, feature = "schema"), schemars(schema_with = "schema::grade"))]
    isolation_grade: String,
    reason: Option<String>,
    fix: Option<String>,
    /// Absent where the rung is not available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    isolation: Option<Isolation>,
}

/// The object of `ladder`: one line of JSON, with no newline at the end.
pub fn write(ladder: &Ladder) -> String {
    let Ladder { rungs, minimum, selected } = ladder;
    let document = Document {
        schema: SCHEMA,
        minimum: minimum.map(|g| g.word().to_string()),
        selected: selected.map(|r| r.word().to_string()),
        rungs: rungs
            .iter()
            .map(|Assessed { rung, available, isolation_grade, reason, fix, isolation }| WireRung {
                rung: rung.word().to_string(),
                available: *available,
                isolation_grade: isolation_grade.word().to_string(),
                reason: reason.clone(),
                fix: fix.clone(),
                isolation: *isolation,
            })
            .collect(),
    };
    // Strings, booleans and lists only: serde_json cannot fail on them.
    serde_json::to_string(&document).expect("the ladder serializes")
}

/// The ladder of an object of [`write()`]. The order of the keys and the
/// white space are free.
pub fn read(document: &str) -> Result<Ladder, ReadError> {
    let value: serde_json::Value = serde_json::from_str(document).map_err(|e| ReadError::Form(e.to_string()))?;
    if !value.is_object() {
        return Err(ReadError::Form("the ladder is not a JSON object".to_string()));
    }
    match value.get("schema").and_then(serde_json::Value::as_u64) {
        Some(v) if v == u64::from(SCHEMA) => {}
        other => return Err(ReadError::Version(other)),
    }
    let Document { schema: _, minimum, selected, rungs: wire } =
        serde_json::from_value(value).map_err(|e| ReadError::Form(e.to_string()))?;
    let mut rungs: Vec<Assessed> = Vec::with_capacity(wire.len());
    for WireRung { rung, available, isolation_grade, reason, fix, isolation } in wire {
        let r = rung_of(&rung)?;
        if rungs.iter().any(|a| a.rung == r) {
            return Err(ReadError::DuplicateRung(rung));
        }
        rungs.push(Assessed {
            rung: r,
            available,
            isolation_grade: grade_of(&isolation_grade)?,
            reason,
            fix,
            isolation,
        });
    }
    Ok(Ladder {
        rungs,
        minimum: minimum.as_deref().map(grade_of).transpose()?,
        selected: selected.as_deref().map(rung_of).transpose()?,
    })
}

fn rung_of(word: &str) -> Result<Rung, ReadError> {
    Rung::of_word(word).ok_or_else(|| ReadError::Word { field: "rung", word: word.to_string() })
}

fn grade_of(word: &str) -> Result<Grade, ReadError> {
    Grade::of_word(word).ok_or_else(|| ReadError::Word { field: "isolation_grade", word: word.to_string() })
}

#[cfg(any(test, feature = "schema"))]
mod schema;
#[cfg(feature = "schema")]
pub use schema::{SCHEMA_ID, schema};
