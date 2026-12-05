//! The function `printf` of Go's `text/template`, which is `fmt.Sprintf`.
//!
//! The verbs `%s`, `%d`, `%v` and `%q`, the flags `-`, `+`, `0` and space,
//! a width and a precision (also `*`, from an argument), and `%%`. Each
//! error text of Go stays: a verb that does not fit its argument gives
//! `%!d(string=x)`, a missing argument `%!d(MISSING)`, an extra one
//! `%!(EXTRA string=x)`, a format with no verb at its end `%!(NOVERB)`. A
//! verb outside the set, the flag `#` and an argument index (`%[1]d`) are
//! refused: they would give a different text than Go's.
//!
//! The values print as `go_text` prints them: a list `[a b]`, a map
//! `map[k:v]` in the order of its keys, a null `-`. As in Go, a verb goes
//! into each element of a list and each key and value of a map.

use serde_json::Value;

use crate::eval::MAX_OUTPUT;
use crate::quote;

/// One argument: its JSON value, and the text of `{{.X}}` where the field
/// has its own.
pub type Arg<'a> = (&'a Value, Option<&'a str>);

/// Why `printf` gives no text.
#[derive(Debug)]
pub enum Fail {
    /// A part of the format that this crate does not read, and why.
    Refuse(String),
    /// The text is larger than [`MAX_OUTPUT`].
    TooLarge,
}

/// Go's limit of a width and of a precision.
const MAX_NUM: i64 = 1_000_000;

/// A width or a precision as the format gives it.
#[derive(Clone, Copy, Debug)]
enum Num {
    None,
    Lit(usize),
    Star,
}

/// One part of a format.
#[derive(Debug)]
enum Piece<'f> {
    Text(&'f str),
    /// A directive; no verb at the end of the format is `%!(NOVERB)`.
    Verb {
        flags: Flags,
        wid: Num,
        prec: Num,
        verb: Option<char>,
    },
}

#[derive(Clone, Copy, Debug, Default)]
struct Flags {
    minus: bool,
    plus: bool,
    space: bool,
    zero: bool,
    wid: Option<usize>,
    prec: Option<usize>,
}

/// Check the verbs of a format: the refusal, or nothing.
pub fn check(format: &str) -> Result<(), String> {
    parse(format).map(|_| ())
}

fn refuse(format: &str, at: usize, end: usize) -> String {
    format!(
        "printf reads the verbs %s, %d, %v and %q with the flags -, +, 0 and space, a width and a \
         precision, and %%; the format has `{}`",
        &format[at..end]
    )
}

/// The end of the directive that starts at `at`, for a refusal: the next
/// letter or `%`.
fn directive_end(format: &str, at: usize) -> usize {
    format[at + 1..]
        .char_indices()
        .find(|(_, c)| c.is_ascii_alphabetic() || *c == '%')
        .map_or(format.len(), |(i, c)| at + 1 + i + c.len_utf8())
}

/// Go's `parsenum`: digits from `i`; on a number past the limit, the end of
/// the format (Go then writes `%!(NOVERB)`).
fn number(b: &[u8], mut i: usize) -> (Option<usize>, usize) {
    let mut n: i64 = 0;
    let mut any = false;
    while i < b.len() && b[i].is_ascii_digit() {
        if n > MAX_NUM {
            return (None, b.len());
        }
        n = n * 10 + i64::from(b[i] - b'0');
        any = true;
        i += 1;
    }
    (any.then_some(n as usize), i)
}

fn parse(format: &str) -> Result<Vec<Piece<'_>>, String> {
    let b = format.as_bytes();
    let end = b.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i < end {
        let last = i;
        while i < end && b[i] != b'%' {
            i += 1;
        }
        if i > last {
            out.push(Piece::Text(&format[last..i]));
        }
        if i >= end {
            break;
        }
        let at = i;
        i += 1;
        let mut flags = Flags::default();
        while i < end {
            match b[i] {
                b'0' => flags.zero = true,
                b'+' => flags.plus = true,
                b'-' => flags.minus = true,
                b' ' => flags.space = true,
                b'#' => return Err(refuse(format, at, directive_end(format, at))),
                _ => break,
            }
            i += 1;
        }
        let index = |i: usize| i < end && b[i] == b'[';
        if index(i) {
            return Err(refuse(format, at, directive_end(format, at)));
        }
        let wid = if i < end && b[i] == b'*' {
            i += 1;
            Num::Star
        } else {
            let (n, next) = number(b, i);
            i = next;
            n.map_or(Num::None, Num::Lit)
        };
        let mut prec = Num::None;
        if i + 1 < end && b[i] == b'.' {
            i += 1;
            if index(i) {
                return Err(refuse(format, at, directive_end(format, at)));
            }
            prec = if b[i] == b'*' {
                i += 1;
                Num::Star
            } else {
                let (n, next) = number(b, i);
                i = next;
                Num::Lit(n.unwrap_or(0))
            };
        }
        if index(i) {
            return Err(refuse(format, at, directive_end(format, at)));
        }
        if i >= end {
            out.push(Piece::Verb { flags, wid, prec, verb: None });
            break;
        }
        let verb = format[i..].chars().next().unwrap_or('%');
        i += verb.len_utf8();
        if !matches!(verb, 's' | 'd' | 'v' | 'q' | '%') {
            return Err(refuse(format, at, i));
        }
        out.push(Piece::Verb { flags, wid, prec, verb: Some(verb) });
    }
    Ok(out)
}

/// `fmt.Sprintf(format, args...)`.
pub fn sprintf(format: &str, args: &[Arg<'_>]) -> Result<String, Fail> {
    let pieces = parse(format).map_err(Fail::Refuse)?;
    let mut p = Printer { out: String::new(), fail: None };
    let mut n = 0;
    for piece in pieces {
        match piece {
            Piece::Text(t) => p.put(t),
            Piece::Verb { mut flags, wid, prec, verb } => {
                match wid {
                    Num::Lit(w) => flags.wid = Some(w),
                    Num::Star => match int_arg(args, &mut n) {
                        Some(w) if w < 0 => {
                            flags.wid = Some(w.unsigned_abs() as usize);
                            flags.minus = true;
                            flags.zero = false;
                        }
                        Some(w) => flags.wid = Some(w as usize),
                        None => p.put("%!(BADWIDTH)"),
                    },
                    Num::None => {}
                }
                match prec {
                    Num::Lit(w) => flags.prec = Some(w),
                    Num::Star => match int_arg(args, &mut n) {
                        Some(w) if w >= 0 => flags.prec = Some(w as usize),
                        _ => p.put("%!(BADPREC)"),
                    },
                    Num::None => {}
                }
                // A `*` takes its argument also before no verb, as in Go.
                let Some(verb) = verb else {
                    p.put("%!(NOVERB)");
                    break;
                };
                if verb == '%' {
                    p.put("%");
                } else if n >= args.len() {
                    p.put(&format!("%!{verb}(MISSING)"));
                } else {
                    if verb == 'v' {
                        flags.plus = false;
                    }
                    p.arg(args[n], verb, flags);
                    n += 1;
                }
            }
        }
        if p.fail.is_some() {
            break;
        }
    }
    if n < args.len() && p.fail.is_none() {
        p.put("%!(EXTRA ");
        for (i, a) in args[n..].iter().enumerate() {
            if i > 0 {
                p.put(", ");
            }
            if a.0.is_null() {
                p.put("<nil>");
            } else {
                p.put(type_name(a.0));
                p.put("=");
                p.arg(*a, 'v', Flags::default());
            }
        }
        p.put(")");
    }
    match p.fail {
        Some(f) => Err(f),
        None => Ok(p.out),
    }
}

/// Go's `intFromArg`: an integer argument for `*`, within the limit. Each
/// argument is consumed, also one that is not an integer.
fn int_arg(args: &[Arg<'_>], n: &mut usize) -> Option<i64> {
    let a = args.get(*n)?;
    *n += 1;
    a.0.as_i64().filter(|w| (-MAX_NUM..=MAX_NUM).contains(w))
}

/// The name of the Go type of a JSON value, for `%!d(string=x)`.
fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "<nil>",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_i64() => "int",
        Value::Number(n) if n.is_u64() => "uint64",
        Value::Number(_) => "float64",
        Value::String(_) => "string",
        Value::Array(_) => "[]interface {}",
        Value::Object(_) => "map[string]interface {}",
    }
}

/// The text so far, bounded by [`MAX_OUTPUT`].
struct Printer {
    out: String,
    fail: Option<Fail>,
}

impl Printer {
    fn room(&mut self, n: usize) -> bool {
        if self.fail.is_some() {
            return false;
        }
        if self.out.len().saturating_add(n) > MAX_OUTPUT {
            self.fail = Some(Fail::TooLarge);
            return false;
        }
        true
    }

    fn put(&mut self, s: &str) {
        if self.room(s.len()) {
            self.out.push_str(s);
        }
    }

    fn padding(&mut self, n: usize, zero: bool) {
        if self.room(n) {
            let c = if zero { '0' } else { ' ' };
            self.out.extend(std::iter::repeat_n(c, n));
        }
    }

    /// Go's `pad`: the width in characters; zeros on the left with `0`.
    fn pad(&mut self, s: &str, f: Flags) {
        let n = f.wid.unwrap_or(0).saturating_sub(s.chars().count());
        if f.minus {
            self.put(s);
            self.padding(n, false);
        } else {
            self.padding(n, f.zero);
            self.put(s);
        }
    }

    /// One argument at the top: the text of a field for `%v`, `%s` and
    /// `%q` (Go calls the `String` method for these verbs only).
    fn arg(&mut self, a: Arg<'_>, verb: char, f: Flags) {
        match a {
            (_, Some(text)) if verb != 'd' => self.string(text, verb, f),
            (Value::Null, _) if verb == 'v' => self.pad("-", f),
            (Value::Null, _) => self.put(&format!("%!{verb}(<nil>)")),
            (v, _) => self.value(v, verb, f),
        }
    }

    fn value(&mut self, v: &Value, verb: char, f: Flags) {
        match v {
            // A null in a list or a map: Go writes `<nil>` with no padding
            // for each verb; this crate writes the text of a null.
            Value::Null => self.put("-"),
            Value::Bool(b) if verb == 'v' => self.pad(if *b { "true" } else { "false" }, f),
            Value::Number(n) if n.is_i64() || n.is_u64() => {
                let (u, negative) = match n.as_i64() {
                    Some(i) => (i.unsigned_abs(), i < 0),
                    None => (n.as_u64().unwrap_or(0), false),
                };
                match verb {
                    'd' | 'v' => self.integer(u, negative, f),
                    // Go's rune of a negative number is not a code point.
                    'q' => self.pad(&quote::rune(if negative { u64::MAX } else { u }, f.plus), f),
                    _ => self.bad(v, verb, f),
                }
            }
            Value::Number(n) if verb == 'v' => self.float(&n.to_string(), f),
            Value::String(s) => self.string(s, verb, f),
            Value::Array(items) => {
                self.put("[");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        self.put(" ");
                    }
                    self.value(item, verb, f);
                    if self.fail.is_some() {
                        return;
                    }
                }
                self.put("]");
            }
            Value::Object(o) => {
                let mut keys: Vec<&String> = o.keys().collect();
                keys.sort();
                self.put("map[");
                for (i, k) in keys.into_iter().enumerate() {
                    if i > 0 {
                        self.put(" ");
                    }
                    self.string(k, verb, f);
                    self.put(":");
                    self.value(&o[k], verb, f);
                    if self.fail.is_some() {
                        return;
                    }
                }
                self.put("]");
            }
            _ => self.bad(v, verb, f),
        }
    }

    /// A text with `%s`, `%v` or `%q`, or Go's text of a mismatch.
    fn string(&mut self, s: &str, verb: char, f: Flags) {
        let cut = match f.prec {
            Some(p) => s.char_indices().nth(p).map_or(s, |(i, _)| &s[..i]),
            None => s,
        };
        match verb {
            's' | 'v' => self.pad(cut, f),
            'q' => self.pad(&quote::string(cut, f.plus), f),
            // Go's `badVerb`: the text with `%v` and the same flags.
            _ => {
                self.put(&format!("%!{verb}(string="));
                self.pad(cut, f);
                self.put(")");
            }
        }
    }

    /// Go's `badVerb`: `%!VERB(TYPE=VALUE)`, the value with `%v` and the
    /// same flags.
    fn bad(&mut self, v: &Value, verb: char, f: Flags) {
        self.put(&format!("%!{verb}({}=", type_name(v)));
        self.value(v, 'v', f);
        self.put(")");
    }

    /// Go's `fmtInteger` in base 10.
    fn integer(&mut self, u: u64, negative: bool, f: Flags) {
        let mut prec = 0usize;
        if let Some(p) = f.prec {
            // A precision of 0 and the value 0 print nothing but the padding.
            if p == 0 && u == 0 {
                self.padding(f.wid.unwrap_or(0), false);
                return;
            }
            prec = p;
        } else if f.zero && !f.minus && f.wid.is_some() {
            prec = f.wid.unwrap_or(0);
            if negative || f.plus || f.space {
                prec = prec.saturating_sub(1);
            }
        }
        if !self.room(prec) {
            return;
        }
        let digits = u.to_string();
        let mut num = String::with_capacity(prec.max(digits.len()) + 1);
        if negative {
            num.push('-');
        } else if f.plus {
            num.push('+');
        } else if f.space {
            num.push(' ');
        }
        num.extend(std::iter::repeat_n('0', prec.saturating_sub(digits.len())));
        num.push_str(&digits);
        self.pad(&num, Flags { zero: false, ..f })
    }

    /// A number with a fraction and `%v`: the text of `go_text`, with Go's
    /// sign and padding of `fmtFloat`.
    fn float(&mut self, text: &str, f: Flags) {
        if f.prec.is_some() {
            self.fail = Some(Fail::Refuse(
                "printf takes no precision for a number with a fraction: the digits of Go's %g are not \
                 the text of this crate"
                    .to_string(),
            ));
            return;
        }
        let (sign, digits) = match text.strip_prefix('-') {
            Some(d) => ("-", d),
            None if f.plus => ("+", text),
            None if f.space => (" ", text),
            None => ("", text),
        };
        // The zeros go after the sign.
        let len = sign.len() + digits.len();
        let wid = f.wid.unwrap_or(0);
        if f.zero && !f.minus && wid > len {
            self.put(sign);
            self.padding(wid - len, true);
            self.put(digits);
        } else {
            self.pad(&format!("{sign}{digits}"), f);
        }
    }
}
