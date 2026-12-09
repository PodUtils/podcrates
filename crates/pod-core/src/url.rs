//! The URL that a guest prints for its own loopback, put onto the URL that a
//! user reaches from outside.
//!
//! A tool in a guest (a notebook server, a dev server) prints
//! `http://127.0.0.1:8888/lab?token=T`. That address is no use outside the
//! guest. [`rewrite_loopback`] keeps the path, the query and the fragment of
//! the found URL and takes the scheme, the host and the port of an external
//! base URL. A URL that is not loopback comes back as it is.
//!
//! The query of a URL can hold a credential (`?token=`). No error value and
//! no `Display` here holds the text of a URL.

use std::borrow::Cow;
use std::fmt;

use crate::deny::{Host, parse_host};

/// The base URL is not usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseError {
    /// The base does not start with `http://` or `https://`.
    Scheme,
    /// The base has no host, or has a space or a control character.
    Authority,
}

impl fmt::Display for BaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            BaseError::Scheme => "the base URL does not start with http:// or https://",
            BaseError::Authority => "the base URL has no host, or has a space or a control character",
        })
    }
}

impl std::error::Error for BaseError {}

/// The first `http://` or `https://` URL in `text`, up to its end by RFC 3986:
/// the end is a space, a control character, a character that a URL cannot
/// hold (`"`, `<`, `>`, `\`, `^`, `` ` ``, `{`, `|`, `}`, a byte beyond
/// ASCII) or a punctuation mark that closes a sentence (`.,;:!?'`, and a `)`
/// that no `(` of the URL opens). The scheme is read in any case, and a word
/// before it (`xhttp://`) does not start a URL.
pub fn first_url(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let rest = &text[at..];
        let scheme = [("http://", 7), ("https://", 8)].iter().find_map(|(s, n)| {
            let head = rest.as_bytes().get(..*n)?;
            head.eq_ignore_ascii_case(s.as_bytes()).then_some(*n)
        });
        let word_before = at > 0 && matches!(bytes[at - 1], b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'+' | b'-' | b'.');
        if let Some(n) = scheme.filter(|_| !word_before) {
            let end = at + n + rest[n..].bytes().take_while(|b| url_byte(*b)).count();
            let url = trim_end(&text[at..end]);
            if url.len() > n {
                return Some(url);
            }
        }
        at += 1;
    }
    None
}

fn url_byte(b: u8) -> bool {
    b.is_ascii_graphic() && !matches!(b, b'"' | b'<' | b'>' | b'\\' | b'^' | b'`' | b'{' | b'|' | b'}')
}

fn trim_end(url: &str) -> &str {
    let mut url = url;
    loop {
        let Some(last) = url.chars().next_back() else { return url };
        let drop = match last {
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' => true,
            ')' => url.matches(')').count() > url.matches('(').count(),
            _ => false,
        };
        if !drop {
            return url;
        }
        url = &url[..url.len() - 1];
    }
}

/// The parts of a URL: the scheme with `://`, the authority, the path (empty
/// or starting with `/`), the query (with no `?`) and the fragment (with no
/// `#`).
struct Parts<'a> {
    scheme: &'a str,
    authority: &'a str,
    path: &'a str,
    query: Option<&'a str>,
    fragment: Option<&'a str>,
}

fn split(url: &str) -> Option<Parts<'_>> {
    let scheme_len = if url.get(..7)?.eq_ignore_ascii_case("http://") {
        7
    } else if url.get(..8)?.eq_ignore_ascii_case("https://") {
        8
    } else {
        return None;
    };
    let (scheme, rest) = url.split_at(scheme_len);
    let (rest, fragment) = match rest.split_once('#') {
        Some((r, f)) => (r, Some(f)),
        None => (rest, None),
    };
    let (rest, query) = match rest.split_once('?') {
        Some((r, q)) => (r, Some(q)),
        None => (rest, None),
    };
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    Some(Parts { scheme, authority, path, query, fragment })
}

/// True when the host of the URL is `localhost`, an address of `127.0.0.0/8`
/// or `::1`. A host that the strict read of [`parse_host`] refuses (a number
/// such as `127.1`, a name with `%`) is not loopback here. A URL with user
/// information (`user@host`) is not loopback, so that `http://localhost@x/`
/// is not mistaken for the loopback.
pub fn is_loopback_url(url: &str) -> bool {
    let Some(parts) = split(url) else { return false };
    let authority = parts.authority;
    if authority.contains('@') {
        return false;
    }
    let (host, port) = if authority.starts_with('[') {
        match authority.find(']') {
            Some(end) => (&authority[..=end], &authority[end + 1..]),
            None => return false,
        }
    } else {
        match authority.rfind(':') {
            Some(colon) => (&authority[..colon], &authority[colon..]),
            None => (authority, ""),
        }
    };
    let port_ok = match port.strip_prefix(':') {
        None => port.is_empty(),
        Some(digits) => digits.is_empty() || (digits.len() <= 5 && digits.bytes().all(|b| b.is_ascii_digit())),
    };
    port_ok
        && match parse_host(host) {
            Ok(Host::Name(name)) => name == "localhost",
            Ok(Host::Ip(ip)) => ip.is_loopback(),
            Err(_) => false,
        }
}

/// Put the URL `found` onto `base` when `found` is loopback; else give
/// `found` as it is.
///
/// The result has the scheme, the host and the port of `base`. The path of
/// `base` stays as a prefix (its trailing slashes are dropped), then comes the
/// path of `found`. The queries of `base` and of `found` are joined with `&`,
/// the one of `base` first. The fragment of `found` stays, and the fragment of
/// `base` is dropped. The port and the scheme of `found` are not used.
///
/// `base` must be checked even when `found` is not loopback, so that a wrong
/// base is a fault at once and not at the first loopback URL.
pub fn rewrite_loopback<'a>(found: &'a str, base: &str) -> Result<Cow<'a, str>, BaseError> {
    let base = split(base).ok_or(BaseError::Scheme)?;
    let bad = |s: &str| s.bytes().any(|b| !b.is_ascii_graphic());
    if base.authority.is_empty()
        || base.authority.contains('@') && base.authority.starts_with('@')
        || bad(base.authority)
        || bad(base.path)
        || base.query.is_some_and(bad)
    {
        return Err(BaseError::Authority);
    }
    if !is_loopback_url(found) {
        return Ok(Cow::Borrowed(found));
    }
    let Some(from) = split(found) else { return Ok(Cow::Borrowed(found)) };
    let mut out = String::with_capacity(found.len() + base.authority.len() + base.path.len() + 16);
    out.push_str(&base.scheme.to_ascii_lowercase());
    out.push_str(base.authority);
    out.push_str(base.path.trim_end_matches('/'));
    out.push_str(from.path);
    let mut sep = '?';
    for q in [base.query, from.query].into_iter().flatten().filter(|q| !q.is_empty()) {
        out.push(sep);
        out.push_str(q);
        sep = '&';
    }
    if let Some(fragment) = from.fragment {
        out.push('#');
        out.push_str(fragment);
    }
    Ok(Cow::Owned(out))
}

/// The URL for a user from the output of a guest's command (a `url_command`):
/// the first URL of `text`, put onto `base` when it is loopback. `None` when
/// the text has no URL.
pub fn from_output(text: &str, base: &str) -> Result<Option<String>, BaseError> {
    match first_url(text) {
        Some(found) => rewrite_loopback(found, base).map(|u| Some(u.into_owned())),
        None => split(base).map(|_| None).ok_or(BaseError::Scheme),
    }
}

#[cfg(test)]
#[path = "url_tests.rs"]
mod tests;
