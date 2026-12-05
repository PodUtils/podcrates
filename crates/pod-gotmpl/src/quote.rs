//! Go's quotes of `strconv.Quote` and `strconv.QuoteRune`, for the verb
//! `%q` of `printf`.

use std::fmt::Write;

use crate::isprint::is_print;

/// A string in double quotes, with Go's escapes. `ascii` escapes each
/// character that is not ASCII (`%+q`).
pub fn string(s: &str, ascii: bool) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        escaped(&mut out, c, '"', ascii);
    }
    out.push('"');
    out
}

/// A character in single quotes, with Go's escapes. A number that is not a
/// code point is U+FFFD, as in Go.
pub fn rune(code: u64, ascii: bool) -> String {
    let c = u32::try_from(code).ok().and_then(char::from_u32).unwrap_or(char::REPLACEMENT_CHARACTER);
    let mut out = String::with_capacity(12);
    out.push('\'');
    escaped(&mut out, c, '\'', ascii);
    out.push('\'');
    out
}

fn escaped(out: &mut String, c: char, quote: char, ascii: bool) {
    if c == quote || c == '\\' {
        out.push('\\');
        out.push(c);
        return;
    }
    if is_print(c) && (!ascii || c.is_ascii()) {
        out.push(c);
        return;
    }
    let short = match c {
        '\x07' => "\\a",
        '\x08' => "\\b",
        '\x0c' => "\\f",
        '\n' => "\\n",
        '\r' => "\\r",
        '\t' => "\\t",
        '\x0b' => "\\v",
        _ => "",
    };
    if !short.is_empty() {
        out.push_str(short);
        return;
    }
    let code = c as u32;
    // A write to a String cannot fail.
    let _ = if code < 0x20 || code == 0x7f {
        write!(out, "\\x{code:02x}")
    } else if code < 0x10000 {
        write!(out, "\\u{code:04x}")
    } else {
        write!(out, "\\U{code:08x}")
    };
}
