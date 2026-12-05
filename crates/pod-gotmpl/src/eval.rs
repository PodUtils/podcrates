//! The evaluator of a parsed template against the fields of one row or one
//! document.
//!
//! Bounded: the output, each value, the text that the functions make and
//! the count of steps have a limit, so a `range` in a `range` over a large
//! list, or a pipeline of `json` that doubles a text at each step, ends
//! with a true line and never fills the memory.
//!
//! A value borrows from the data, from the template or from the dot: a
//! field, an element of `range`, the dot of `with` and a step of `index`
//! copy nothing. Only a function makes a value of its own. So the time of
//! a read does not grow with the size of the value.

use std::borrow::Cow;

use crate::parse::{Arg, Block, Cmd, Func, Kind, Node, Pipe};
use crate::{Bad, Data, go_text, printf};
use serde_json::Value;

/// The largest output of one template, and the largest text that one
/// function gives, in bytes.
pub const MAX_OUTPUT: usize = 16 << 20;
/// The most steps (an action or a pass of `range`) of one template.
pub const MAX_STEPS: usize = 1_000_000;
/// The most bytes of text that the functions of one render make together:
/// `json`, `upper` or `join` of a large field at each step is work of the
/// size of the field.
pub const MAX_MADE: usize = 16 * MAX_OUTPUT;

/// A value: its JSON, borrowed where it can be, and the text of `{{.X}}`
/// where that is not the Go text of the JSON.
#[derive(Clone, Debug)]
pub struct Val<'v> {
    pub json: Cow<'v, Value>,
    pub plain: Option<&'v str>,
}

impl<'v> Val<'v> {
    fn of(json: Value) -> Val<'v> {
        Val { json: Cow::Owned(json), plain: None }
    }
    fn text(s: String) -> Val<'v> {
        Val::of(Value::String(s))
    }
    /// A value that borrows `json`.
    pub fn at(json: &'v Value) -> Val<'v> {
        Val { json: Cow::Borrowed(json), plain: None }
    }
    /// The same value, borrowed from this one.
    fn by_ref(&self) -> Val<'_> {
        Val { json: Cow::Borrowed(&*self.json), plain: self.plain }
    }
    /// The text that `{{.}}` prints; a text is not copied.
    pub fn shown(&self) -> Cow<'_, str> {
        match (self.plain, &*self.json) {
            (Some(t), _) => Cow::Borrowed(t),
            (None, Value::String(s)) => Cow::Borrowed(s),
            (None, v) => Cow::Owned(go_text(v)),
        }
    }
}

/// The dot: the root of the data, or a value that `range` or `with` gave,
/// with its words for a message.
enum Dot<'v> {
    Root,
    At(Val<'v>, &'static str),
}

/// The column name of a field at the root, for the header of `table`.
pub type HeaderFn<'a> = &'a dyn Fn(&[String]) -> String;

/// One evaluation.
pub struct Run<'a> {
    data: &'a Data,
    /// The header of a `table`: a field at the root gives its column name.
    header: Option<HeaderFn<'a>>,
    steps: usize,
    /// The bytes of text that the functions made ([`MAX_MADE`]).
    made: usize,
    pub out: String,
}

impl<'a> Run<'a> {
    pub fn new(data: &'a Data, header: Option<HeaderFn<'a>>) -> Run<'a> {
        Run { data, header, steps: 0, made: 0, out: String::new() }
    }

    pub fn nodes(&mut self, nodes: &'a [Node]) -> Result<(), Bad> {
        self.walk(nodes, &Dot::Root)
    }

    fn step(&mut self) -> Result<(), Bad> {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            return Err(Bad::TooLarge(format!("the template took more than {MAX_STEPS} steps")));
        }
        if self.out.len() > MAX_OUTPUT {
            return Err(too_large());
        }
        Ok(())
    }

    fn walk(&mut self, nodes: &'a [Node], dot: &Dot<'_>) -> Result<(), Bad> {
        for n in nodes {
            self.step()?;
            match n {
                Node::Text(t) => self.out.push_str(t),
                Node::Action(p) => {
                    let v = self.pipe(p, dot)?;
                    self.out.push_str(&v.shown());
                }
                Node::Block(b) if b.kind != Kind::Range => {
                    let v = self.pipe(&b.pipe, dot)?;
                    match (truth(&v.json), b.kind) {
                        (true, Kind::With) => self.walk(&b.body, &Dot::At(v, "the value of with"))?,
                        (true, _) => self.walk(&b.body, dot)?,
                        (false, _) => self.walk(&b.other, dot)?,
                    }
                }
                Node::Block(b) => {
                    let Block { pipe: p, body, other, .. } = &**b;
                    let v = self.pipe(p, dot)?;
                    match &*v.json {
                        Value::Array(a) => self.range(a.iter(), body, other, dot)?,
                        // Go walks a map in the order of its keys.
                        Value::Object(o) => {
                            let mut keys: Vec<&String> = o.keys().collect();
                            keys.sort();
                            self.range(keys.into_iter().map(|k| &o[k]), body, other, dot)?;
                        }
                        // A list that is not known is empty: Go's nil.
                        Value::Null => self.walk(other, dot)?,
                        other => {
                            return Err(exec_bad(
                                p,
                                &format!("range takes a list or a map, and this is {}", kind(other)),
                            ));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// The body for each item, or the `else` part where there is none.
    fn range<'v>(
        &mut self,
        items: impl Iterator<Item = &'v Value>,
        body: &'a [Node],
        other: &'a [Node],
        dot: &Dot<'_>,
    ) -> Result<(), Bad> {
        let mut any = false;
        for item in items {
            any = true;
            self.step()?;
            self.walk(body, &Dot::At(Val::at(item), "the element of range"))?;
        }
        if !any {
            self.walk(other, dot)?;
        }
        Ok(())
    }

    fn pipe<'d>(&mut self, p: &'a Pipe, dot: &'d Dot<'_>) -> Result<Val<'d>, Bad>
    where
        'a: 'd,
    {
        let mut last: Option<Val<'d>> = None;
        for c in &p.cmds {
            self.step()?;
            let v = match c {
                Cmd::Operand(a) => {
                    if last.is_some() {
                        return Err(exec_bad(p, "a `|` gives its value to a function, not to a field"));
                    }
                    self.arg(a, dot, p)?
                }
                Cmd::Call(f, args) => {
                    let mut vals = Vec::with_capacity(args.len() + 1);
                    for a in args {
                        vals.push(self.arg(a, dot, p)?);
                    }
                    if let Some(l) = last.take() {
                        vals.push(l);
                    }
                    let v = call(*f, vals, p)?;
                    if let Cow::Owned(Value::String(t)) = &v.json {
                        if t.len() > MAX_OUTPUT {
                            return Err(too_large());
                        }
                        self.made += t.len();
                        if self.made > MAX_MADE {
                            return Err(Bad::TooLarge(format!(
                                "the functions of the template made more than {MAX_MADE} bytes of text"
                            )));
                        }
                    }
                    v
                }
            };
            last = Some(v);
        }
        last.ok_or_else(|| exec_bad(p, "the action is empty"))
    }

    fn arg<'d>(&mut self, a: &'a Arg, dot: &'d Dot<'_>, p: &'a Pipe) -> Result<Val<'d>, Bad>
    where
        'a: 'd,
    {
        Ok(match a {
            Arg::Str(s) => Val::at(s),
            Arg::Int(n) => Val::of(Value::from(*n)),
            Arg::Bool(b) => Val::of(Value::Bool(*b)),
            Arg::Sub(inner) => self.pipe(inner, dot)?,
            Arg::Field(chain) => match dot {
                Dot::Root => match self.header {
                    Some(h) if !chain.is_empty() => Val::text(h(chain)),
                    _ => self.data.resolve(chain).map_err(|e| match e {
                        Bad::Exec { why, .. } => exec_bad(p, &why),
                        other => other,
                    })?,
                },
                Dot::At(v, _) if chain.is_empty() => v.by_ref(),
                Dot::At(v, from) => navigate(&v.json, chain, from).map_err(|why| exec_bad(p, &why))?,
            },
        })
    }
}

/// Go's truth of a value: `false`, a zero, an empty text, list or map and
/// a null are empty.
pub fn truth(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn too_large() -> Bad {
    Bad::TooLarge(format!("the output of the template is larger than {MAX_OUTPUT} bytes"))
}

fn exec_bad(p: &Pipe, why: &str) -> Bad {
    Bad::Exec { action: p.src.clone(), why: why.to_string() }
}

/// The word of a JSON kind, for a message.
pub fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "a null (the value is not known)",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "a list",
        Value::Object(_) => "a map",
    }
}

/// The value at `chain` under `v`, or why there is none. `from` names `v`.
pub fn navigate<'v>(v: &'v Value, chain: &[String], from: &str) -> Result<Val<'v>, String> {
    let mut at = v;
    let mut path = if from.is_empty() { ".".to_string() } else { from.to_string() };
    for key in chain {
        match at {
            Value::Object(o) => match o.get(key) {
                Some(next) => at = next,
                None => {
                    let mut keys: Vec<&String> = o.keys().collect();
                    keys.sort();
                    let keys: Vec<&str> = keys.iter().map(|k| k.as_str()).collect();
                    return Err(format!(
                        "{path} has no key {key:?}; it has: {}",
                        if keys.is_empty() { "nothing".to_string() } else { keys.join(", ") }
                    ));
                }
            },
            other => return Err(format!("{path} is {}, so it has no field {key:?}", kind(other))),
        }
        // One push for each key: a chain can hold thousands of parts.
        if !(path.starts_with('.') && path != ".") {
            path.clear();
        }
        path.push('.');
        path.push_str(key);
    }
    Ok(Val::at(at))
}

fn want(p: &Pipe, f: &str, args: &[Val<'_>], n: std::ops::RangeInclusive<usize>) -> Result<(), Bad> {
    if n.contains(&args.len()) {
        return Ok(());
    }
    Err(exec_bad(
        p,
        &format!(
            "{f} takes {} argument(s), and it has {}",
            if n.start() == n.end() { n.start().to_string() } else { format!("{} or more", n.start()) },
            args.len()
        ),
    ))
}

fn call<'d>(f: Func, mut a: Vec<Val<'d>>, p: &Pipe) -> Result<Val<'d>, Bad> {
    match f {
        Func::Json => {
            want(p, "json", &a, 1..=1)?;
            Ok(Val::text(a[0].json.to_string()))
        }
        Func::Upper | Func::Lower => {
            want(p, "upper and lower", &a, 1..=1)?;
            let s = a[0].shown();
            Ok(Val::text(if f == Func::Upper { s.to_uppercase() } else { s.to_lowercase() }))
        }
        Func::Len => {
            want(p, "len", &a, 1..=1)?;
            let n = match &*a[0].json {
                Value::Array(x) => x.len(),
                Value::Object(x) => x.len(),
                Value::String(x) => x.len(),
                other => return Err(exec_bad(p, &format!("len of {}", kind(other)))),
            };
            Ok(Val::of(Value::from(n)))
        }
        Func::Println => {
            // Many arguments of one large field: the bound before the join.
            let mut line = String::new();
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    line.push(' ');
                }
                line.push_str(&v.shown());
                if line.len() > MAX_OUTPUT {
                    return Err(too_large());
                }
            }
            line.push('\n');
            Ok(Val::text(line))
        }
        Func::Printf => {
            want(p, "printf", &a, 1..=usize::MAX)?;
            let Value::String(format) = &*a[0].json else {
                return Err(exec_bad(p, "the first argument of printf is the format, a string"));
            };
            let args: Vec<printf::Arg<'_>> = a[1..].iter().map(|v| (&*v.json, v.plain)).collect();
            match printf::sprintf(format, &args) {
                Ok(t) => Ok(Val::text(t)),
                Err(printf::Fail::Refuse(why)) => Err(exec_bad(p, &why)),
                Err(printf::Fail::TooLarge) => Err(too_large()),
            }
        }
        Func::Join => {
            want(p, "join", &a, 2..=2)?;
            let Value::String(sep) = &*a[1].json else {
                return Err(exec_bad(p, "the second argument of join is the separator, a string"));
            };
            match &*a[0].json {
                Value::Array(items) => Ok(Val::text(items.iter().map(go_text).collect::<Vec<_>>().join(sep))),
                other => Err(exec_bad(p, &format!("join takes a list, and this is {}", kind(other)))),
            }
        }
        Func::Index => {
            want(p, "index", &a, 2..=usize::MAX)?;
            let mut at = a.remove(0).json;
            for k in &a {
                // A borrowed value gives a borrowed part; an owned one (the
                // value of a function, never a list or a map) a copy.
                at = match at {
                    Cow::Borrowed(v) => index_one(v, &k.json, p)?,
                    Cow::Owned(v) => Cow::Owned(index_one(&v, &k.json, p)?.into_owned()),
                };
            }
            Ok(Val { json: at, plain: None })
        }
    }
}

/// One step of `index`: the element of a list by a number, the value of a
/// map by a key.
fn index_one<'v>(at: &'v Value, key: &Value, p: &Pipe) -> Result<Cow<'v, Value>, Bad> {
    match (at, key) {
        (Value::Array(items), Value::Number(n)) => match n.as_u64().and_then(|i| items.get(i as usize)) {
            Some(v) => Ok(Cow::Borrowed(v)),
            None => Err(exec_bad(p, &format!("the index {n} is out of range: the list has {}", items.len()))),
        },
        // Go gives the zero value for a key that a map has not: docker's
        // labels are a map of strings, so an empty string.
        (Value::Object(o), Value::String(key)) => {
            Ok(o.get(key).map_or_else(|| Cow::Owned(Value::String(String::new())), Cow::Borrowed))
        }
        (other, key) => Err(exec_bad(p, &format!("index of {} with {} as the key", kind(other), kind(key)))),
    }
}
