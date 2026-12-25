//! One line of the log as a value: its level, its dotted name, its fields
//! and, for a failure, its stage and its class. The library writes nothing:
//! the caller gives a sink. No field holds a token, a header or the text of
//! a request.

use std::fmt;
use std::sync::Arc;

use pod_core::{Class, Failure, Stage};
use serde_json::{Map, Value};

/// One line of the log, in the parts of `schemas/log.v1.schema.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// One of `pod_core::LOG_LEVELS`.
    pub level: &'static str,
    /// A dotted name, as `portal.open`.
    pub event: &'static str,
    pub fields: Map<String, Value>,
    pub failure: Option<(Stage, Class)>,
}

/// The sink of the lines.
pub type Notes = Arc<dyn Fn(&Note) + Send + Sync>;

impl Note {
    pub fn info(event: &'static str) -> Note {
        Note { level: "info", event, fields: Map::new(), failure: None }
    }

    pub fn warn(event: &'static str) -> Note {
        Note { level: "warn", ..Note::info(event) }
    }

    /// A failure that ends the program, with its text.
    pub fn error(event: &'static str, failure: &Failure) -> Note {
        Note { level: "error", ..Note::info(event) }.failed(failure)
    }

    /// This line with one more field.
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Note {
        self.fields.insert(key.to_string(), value.into());
        self
    }

    /// This line with the stage, the class and the text of `failure`.
    pub fn failed(mut self, failure: &Failure) -> Note {
        self.failure = Some((failure.stage, failure.class));
        self.with("text", pod_core::text::one_line(&failure.chain()))
    }
}

impl fmt::Display for Note {
    /// The line for a person: `portal.open id=1 target=vm`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.event)?;
        for (key, value) in &self.fields {
            write!(f, " {key}={value}")?;
        }
        Ok(())
    }
}
