//! The fields of one row or one document, and the object of `.`.

use std::borrow::Cow;

use crate::Bad;
use crate::eval::{self, Val};
use serde_json::Value;

/// A field with its JSON type, and the text for `{{.X}}` where it is not the
/// Go text of the value (`{{.State}}` is the word, and `{{json .State}}` is
/// docker's object).
#[derive(Clone, Debug)]
pub struct Typed {
    pub json: Value,
    pub plain: Option<String>,
}

/// The fields of one row or one document. A registered name can hold dots
/// (`Exec.Shares`); `.` is the whole object.
#[derive(Clone, Debug)]
pub struct Data {
    fields: Vec<(String, Typed)>,
    root: Value,
}

impl Data {
    pub(crate) fn new(fields: Vec<(String, Typed)>) -> Data {
        let root = nest(&fields);
        Data { fields, root }
    }

    /// Fields that are text.
    pub fn text(fields: &[(&str, String)]) -> Data {
        Data::documents(fields, &[])
    }

    /// Fields that are text, and the names of those whose text is a JSON
    /// document (`{{json .Parity}}` prints it as one).
    pub fn documents(fields: &[(&str, String)], documents: &[&str]) -> Data {
        Data::new(
            fields
                .iter()
                .map(|(k, v)| {
                    let t = if documents.contains(k) {
                        Typed {
                            json: serde_json::from_str(v).unwrap_or_else(|_| v.clone().into()),
                            plain: Some(v.clone()),
                        }
                    } else {
                        Typed { json: v.clone().into(), plain: None }
                    };
                    (k.to_string(), t)
                })
                .collect(),
        )
    }

    /// Fields with JSON types; `plain` names the text of a field for
    /// `{{.X}}` where it is not [`go_text`](crate::go_text) of its value.
    pub fn typed(fields: &[(&str, Value)], plain: &[(&str, String)]) -> Data {
        Data::new(
            fields
                .iter()
                .map(|(k, v)| {
                    let plain = plain.iter().find(|(p, _)| p == k).map(|(_, t)| t.clone());
                    (k.to_string(), Typed { json: v.clone(), plain })
                })
                .collect(),
        )
    }

    /// The object of `.`: the verb's own document (`inspect` prints it),
    /// where the verb has one.
    pub fn with_root(mut self, root: Value) -> Data {
        self.root = root;
        self
    }

    fn known(&self) -> Vec<&str> {
        self.fields.iter().map(|(k, _)| k.as_str()).collect()
    }

    /// The value of `.A.B` at the root: a registered name first (the longest
    /// that starts the chain), then a key of the object of `.`.
    pub(crate) fn resolve(&self, chain: &[String]) -> Result<Val<'_>, Bad> {
        let shown = format!(".{}", chain.join("."));
        if chain.is_empty() {
            return Ok(Val::at(&self.root));
        }
        // The longest registered name that starts the chain. Each prefix is
        // built once: a chain can hold thousands of parts.
        let mut name = String::with_capacity(shown.len());
        let mut found = None;
        for (k, part) in chain.iter().enumerate() {
            name.push('.');
            name.push_str(part);
            if let Some((_, t)) = self.fields.iter().find(|(n, _)| **n == name[1..]) {
                found = Some((k + 1, t, name.len()));
            }
        }
        if let Some((k, t, len)) = found {
            if k == chain.len() {
                return Ok(Val { json: Cow::Borrowed(&t.json), plain: t.plain.as_deref() });
            }
            return eval::navigate(&t.json, &chain[k..], &name[..len]).map_err(|why| exec(&shown, why));
        }
        if self.root.get(&chain[0]).is_some() {
            return eval::navigate(&self.root, chain, "").map_err(|why| exec(&shown, why));
        }
        Err(unknown(&shown, &self.known()))
    }
}

fn exec(action: &str, why: String) -> Bad {
    Bad::Exec { action: action.to_string(), why }
}

pub(crate) fn unknown(got: &str, known: &[&str]) -> Bad {
    Bad::UnknownField { got: got.to_string(), known: known.iter().map(|k| format!(".{k}")).collect() }
}

/// The object of `.` from the fields: `A.B` is the key `B` of the object
/// `A`. A name under a field that is not an object stays out of it.
fn nest(fields: &[(String, Typed)]) -> Value {
    let mut sorted: Vec<&(String, Typed)> = fields.iter().collect();
    sorted.sort_by_key(|(k, _)| k.matches('.').count());
    let mut root = serde_json::Map::new();
    'each: for (k, t) in sorted {
        let parts: Vec<&str> = k.split('.').collect();
        let mut at = &mut root;
        for p in &parts[..parts.len() - 1] {
            let next = at.entry(p.to_string()).or_insert_with(|| Value::Object(serde_json::Map::new()));
            match next {
                Value::Object(o) => at = o,
                _ => continue 'each,
            }
        }
        at.insert(parts[parts.len() - 1].to_string(), t.json.clone());
    }
    Value::Object(root)
}
