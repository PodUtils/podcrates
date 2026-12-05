//! docker's `--format` templates: a bounded part of Go's `text/template`.
//!
//! The language: fields (`.`, `.A.B`), string and integer literals, `true`
//! and `false`, `( )`, pipelines with `|`, the blocks `range`, `if` and
//! `with` with `else` (`else if`, `else with`) and `end`, the trim markers
//! `{{-` and `-}}`, comments, and the functions `json`, `index`, `join`,
//! `upper`, `lower`, `len`, `println` and `printf` ([`FUNCS`]; `printf`
//! with the verbs `%s`, `%d`, `%v` and `%q`); the `table` prefix of
//! a list with docker's header and the alignment of docker's tabwriter;
//! `json` alone as `{{json .}}`. A value is empty where Go's is: `false`,
//! `0`, `""`, an empty list or map, and a null. Each other word of Go's
//! language (a variable, `eq`, a verb of `printf` such as `%x`) is refused
//! by name with one line:
//! a template that the crate cannot read never prints a wrong answer.
//!
//! **Selected by name, never by position.** An unknown field is refused and
//! the known ones are listed. A blank column is a wrong answer that looks
//! like a right one.
//!
//! **Bounded.** The template ([`MAX_TEMPLATE`]), its nesting
//! ([`MAX_DEPTH`]), its output and each value ([`MAX_OUTPUT`]), its
//! steps ([`MAX_STEPS`]) and the text that its functions make
//! ([`MAX_MADE`]) have limits, and each limit ends with one true line. No
//! input panics or runs with no end. A read borrows its value: the time of
//! a read does not grow with the size of the data.
//!
//! ```
//! use pod_gotmpl::{Data, Template};
//! use serde_json::json;
//!
//! let row = Data::typed(&[("Names", json!(["web", "db"])), ("ID", json!("abc"))], &[]);
//! let t = Template::parse(r#"{{.ID}} {{join .Names ","}}"#).unwrap();
//! assert_eq!(t.render(&row).unwrap(), "abc web,db");
//! let e = Template::parse("{{index .Names 9}}").unwrap().render(&row).unwrap_err();
//! assert_eq!(e.to_string(), "in {{index .Names 9}}: the index 9 is out of range: the list has 2");
//! ```

mod blocks;
mod data;
mod eval;
mod isprint;
mod parse;
mod printf;
mod quote;
mod table;
mod template;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_bounds;
#[cfg(test)]
mod tests_printf;

pub use data::{Data, Typed};
pub use eval::{MAX_MADE, MAX_OUTPUT, MAX_STEPS};
pub use parse::{FUNCS, Func, MAX_DEPTH, MAX_TEMPLATE};
pub use table::{MIN_WIDTH, PADDING, align, header};
pub use template::Template;

use serde_json::Value;

/// What went wrong with a template, for a message the caller can act on.
/// Each text is one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bad {
    /// A `{{` with no `}}`.
    Unterminated,
    /// A word of Go's language that the crate does not read.
    Unsupported(String),
    /// A field that the data does not have, and the fields it has.
    UnknownField { got: String, known: Vec<String> },
    /// The template does not parse: the action, and why.
    Parse { action: String, why: String },
    /// The template parsed and an action cannot give a value.
    Exec { action: String, why: String },
    /// A limit of the size, of the output or of the steps.
    TooLarge(String),
    /// The nesting of the blocks and `( )` is deeper than this limit.
    TooDeep(usize),
    /// `table` for a verb that prints one document for each name.
    Table,
}

impl std::fmt::Display for Bad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let line = match self {
            Bad::Unterminated => "the template has a `{{` that is never closed".to_string(),
            Bad::Unsupported(what) => format!(
                "`{what}` is not a part of Go's templates that this --format reads. It \
                 reads fields (`.`, `.A.B`), strings, integers, `true` and `false`, `( )`, `|`, \
                 `range`, `if` and `with` with `else` and `end`, and the functions json, index, \
                 join, upper, lower, len, println and printf"
            ),
            Bad::UnknownField { got, known } => {
                format!("there is no field {got:?}. This verb has: {}", known.join(", "))
            }
            Bad::Parse { action, why } | Bad::Exec { action, why } => {
                format!("in {action}: {why}")
            }
            Bad::TooLarge(why) => why.clone(),
            Bad::TooDeep(n) => {
                format!("the template nests `range`, `if`, `with` and `( )` deeper than {n} levels, the limit")
            }
            Bad::Table => "the `table` prefix lays out the rows of a list verb (`ps`, `images`); \
                           this verb prints one document for each name, so use the fields and \
                           `\\t` without it"
                .to_string(),
        };
        // An action can hold a new line or a tab, and a key of the data a
        // control character: the refusal stays one line.
        f.write_str(&pod_core::text::one_line(&line))
    }
}

impl std::error::Error for Bad {}

impl Bad {
    /// The line with no list of the known fields, for a message that names
    /// two kinds (`inspect` of an image and of a container).
    pub fn short(&self) -> String {
        match self {
            Bad::UnknownField { got, .. } => format!("there is no field {got:?}"),
            other => other.to_string(),
        }
    }
}

/// Parse and check the template of a list verb (`ps`, `images`): `None`
/// where there is none, and for `table` alone, which is the verb's own table.
pub fn list_template(template: Option<&str>, known: &[&str]) -> Result<Option<Template>, Bad> {
    let Some(text) = template else {
        return Ok(None);
    };
    let t = Template::parse(text)?;
    t.check(known)?;
    Ok((!t.is_default_table()).then_some(t))
}

/// Parse `template` and check it for a verb that prints one document.
pub fn check(template: &str, known: &[&str]) -> Result<(), Bad> {
    let t = Template::parse(template)?;
    if t.is_table() {
        return Err(Bad::Table);
    }
    t.check(known)
}

/// Render `template` against fields that are text.
pub fn render(template: &str, fields: &[(&str, String)]) -> Result<String, Bad> {
    Template::parse(template)?.render(&Data::text(fields))
}

/// The same; `documents` names the fields whose values are JSON documents.
pub fn render_with_documents(template: &str, fields: &[(&str, String)], documents: &[&str]) -> Result<String, Bad> {
    Template::parse(template)?.render(&Data::documents(fields, documents))
}

/// The same, for fields with JSON types.
pub fn render_typed(template: &str, fields: &[(&str, Value)], plain: &[(&str, String)]) -> Result<String, Bad> {
    Template::parse(template)?.render(&Data::typed(fields, plain))
}

/// The text that Go prints for a value with `{{.X}}`: `[a b]` for a list,
/// `map[k:v k2:v2]` for a map (keys in order), the number or the word as it
/// is. A null is a dash: the value is not known.
pub fn go_text(v: &Value) -> String {
    match v {
        Value::Null => "-".to_string(),
        Value::String(s) => s.clone(),
        Value::Array(a) => format!("[{}]", a.iter().map(go_text).collect::<Vec<_>>().join(" ")),
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort();
            let items: Vec<String> = keys.iter().map(|k| format!("{k}:{}", go_text(&o[*k]))).collect();
            format!("map[{}]", items.join(" "))
        }
        other => other.to_string(),
    }
}
