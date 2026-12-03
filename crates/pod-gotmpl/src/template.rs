//! A parsed template: docker's reading of `--format` (`json` alone, the
//! `table` prefix, `\t` and `\n`), the check of its fields with no record,
//! and the render of one document or of the rows of a list.

use crate::data::{Data, unknown};
use crate::eval::{self, Run};
use crate::parse::{self, Arg, Cmd, Kind, Node, Pipe};
use crate::{Bad, table};

/// A parsed template.
#[derive(Clone, Debug)]
pub struct Template {
    nodes: Vec<Node>,
    table: bool,
    /// `table` alone: the verb's own table.
    default_table: bool,
}

impl Template {
    /// Read `text` as docker's CLI reads it: `json` alone is `{{json .}}`,
    /// a `table` prefix lays out the rows, and `\t` and `\n` are a tab and a
    /// new line.
    pub fn parse(text: &str) -> Result<Template, Bad> {
        let trimmed = text.trim_matches(' ');
        if trimmed == "json" {
            return Ok(Template { nodes: parse::parse("{{json .}}")?, table: false, default_table: false });
        }
        let rest = trimmed.strip_prefix("table");
        let table = rest.is_some_and(|r| r.is_empty() || r.starts_with(char::is_whitespace));
        let body = if table { rest.unwrap_or_default().trim_matches(' ') } else { text };
        let body = body.replace("\\t", "\t").replace("\\n", "\n");
        Ok(Template { nodes: parse::parse(&body)?, table, default_table: table && body.trim().is_empty() })
    }

    /// `table` alone: the caller prints its own table.
    pub fn is_default_table(&self) -> bool {
        self.default_table
    }

    /// The template has the `table` prefix.
    pub fn is_table(&self) -> bool {
        self.table
    }

    /// Check each field at the root against the verb's names, with no
    /// record in hand. A field in the body of `range` or `with` reads
    /// another dot and is checked when it runs.
    ///
    /// Call it before the loop over the records: with no record (an empty
    /// list), the render reads no field, and a wrong field gives no line.
    pub fn check(&self, known: &[&str]) -> Result<(), Bad> {
        check_nodes(&self.nodes, known)
    }

    /// One document. `table` is refused here ([`Bad::Table`]).
    pub fn render(&self, data: &Data) -> Result<String, Bad> {
        if self.table {
            return Err(Bad::Table);
        }
        let mut run = Run::new(data, None);
        run.nodes(&self.nodes)?;
        Ok(run.out)
    }

    /// Each row on its own line; with `table`, a header first and the
    /// columns aligned. `headers` gives the column name of a field where it
    /// is not the words of its name (`ID` of `ps` is `CONTAINER ID`).
    pub fn render_list(&self, rows: &[Data], headers: &[(&str, &str)]) -> Result<String, Bad> {
        let mut text = String::new();
        if self.table {
            let empty = Data::new(Vec::new());
            let name = |chain: &[String]| table::header(chain, headers);
            let mut run = Run::new(&empty, Some(&name));
            run.nodes(&self.nodes)?;
            text.push_str(&run.out);
            text.push('\n');
        }
        for d in rows {
            let mut run = Run::new(d, None);
            run.nodes(&self.nodes)?;
            text.push_str(&run.out);
            text.push('\n');
            if text.len() > eval::MAX_OUTPUT {
                return Err(Bad::TooLarge(format!(
                    "the output of the template is larger than {} bytes",
                    eval::MAX_OUTPUT
                )));
            }
        }
        if self.table {
            return table::align(&text);
        }
        Ok(text)
    }
}

fn check_nodes(nodes: &[Node], known: &[&str]) -> Result<(), Bad> {
    for n in nodes {
        match n {
            Node::Text(_) => {}
            Node::Action(p) => check_pipe(p, known)?,
            // The body of `range` and `with` reads another dot: only the
            // pipeline and the `else` part are at the root.
            Node::Block(b) => {
                check_pipe(&b.pipe, known)?;
                if b.kind == Kind::If {
                    check_nodes(&b.body, known)?;
                }
                check_nodes(&b.other, known)?;
            }
        }
    }
    Ok(())
}

fn check_pipe(p: &Pipe, known: &[&str]) -> Result<(), Bad> {
    for c in &p.cmds {
        let args: &[Arg] = match c {
            Cmd::Call(_, a) => a,
            Cmd::Operand(a) => std::slice::from_ref(a),
        };
        for a in args {
            match a {
                Arg::Field(chain) if !chain.is_empty() => {
                    let full = chain.join(".");
                    // Each prefix of the chain, built once: a chain can hold
                    // thousands of parts.
                    let mut name = String::with_capacity(full.len());
                    let under = chain.iter().any(|part| {
                        if !name.is_empty() {
                            name.push('.');
                        }
                        name.push_str(part);
                        known.contains(&name.as_str())
                    });
                    let above = known.iter().any(|k| k.starts_with(&format!("{full}.")));
                    if !under && !above {
                        return Err(unknown(&format!(".{full}"), known));
                    }
                }
                Arg::Sub(inner) => check_pipe(inner, known)?,
                _ => {}
            }
        }
    }
    Ok(())
}
