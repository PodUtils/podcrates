//! The request-target as the role reads it, before a route: the path form
//! of a token, the token of a request, and the absolute form. Each function
//! takes the text of the request and gives the new text; the caller changes
//! its own request.

/// The header of a token, in lower case.
pub const TOKEN_HEADER: &str = "x-relay-token";

/// The words of a `400` for a path form whose token does not read.
pub const MALFORMED: &str = "relay: malformed percent-encoding in the token path";

/// A target in the path form of a token, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathToken {
    /// The target with `/t/<token>` cut off: `/REST`, or `/` with no rest.
    pub target: String,
    /// The token with its percent-encoding read. The caller puts it in
    /// [`TOKEN_HEADER`] where the request sends none: a header wins.
    pub token: String,
}

/// The contract's path form of a token, as the default relay reads it: a
/// target `/t/<token>/REST` is `/REST` (`/` with none), with the token, its
/// percent-encoding read. `Ok(None)` for any other target. A token whose
/// encoding does not read is `Err(MALFORMED)`, a `400`. No line says the
/// target.
pub fn path_token(target: &str) -> Result<Option<PathToken>, &'static str> {
    let Some(rest) = target.strip_prefix("/t/") else { return Ok(None) };
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (encoded, tail) = rest.split_at(end);
    if encoded.is_empty() {
        return Ok(None);
    }
    let token = percent_decoded(encoded).ok_or(MALFORMED)?;
    let target = match tail.strip_prefix('?') {
        Some(query) => format!("/?{query}"),
        None if tail.is_empty() => "/".to_string(),
        None => tail.to_string(),
    };
    Ok(Some(PathToken { target, token }))
}

/// `text` with each `%XX` read; none for a `%` that two hex digits do not
/// follow, a byte that is no UTF-8, or a control byte.
fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let token = String::from_utf8(out).ok()?;
    (!token.bytes().any(|b| b < 0x20 || b == 0x7f)).then_some(token)
}

/// The token of a request: its [`TOKEN_HEADER`] (`header`), else a non-empty
/// `token=` of the query of `target`, as a browser's and Node's `WebSocket`
/// send it. The header wins where both are sent. One reader serves the
/// forward road, the resumable layer, the brake's strike, the cover's gate
/// and the usage meter. No line of the role says a request's query.
pub fn token_of(header: Option<&str>, target: &str) -> Option<String> {
    if let Some(token) = header {
        return Some(token.to_string());
    }
    let query = target.split_once('?').map(|(_, q)| q)?;
    query.split('&').find_map(|p| p.strip_prefix("token=")).filter(|t| !t.is_empty()).map(str::to_string)
}

/// A request-target in the origin form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginForm {
    /// The path and the query.
    pub target: String,
    /// The authority of the URI: the caller makes it the one `Host`.
    pub host: String,
}

/// A target in the absolute form (`http://` or `https://`, of either case),
/// which RFC 9112 (section 3.2.2) asks each server to take, in the origin
/// form: the path and the query, with the URI's authority as `Host`. `None`
/// for any other target, and for an authority that is empty or has a user:
/// such a target stays, and no route takes it.
pub fn origin_form(target: &str) -> Option<OriginForm> {
    let scheme = ["https://", "http://"]
        .into_iter()
        .find(|s| target.get(..s.len()).is_some_and(|t| t.eq_ignore_ascii_case(s)))?;
    let rest = &target[scheme.len()..];
    let cut = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(cut);
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let target = match tail.chars().next() {
        Some('/') => tail.to_string(),
        Some(_) => format!("/{tail}"),
        None => "/".to_string(),
    };
    Some(OriginForm { target, host: authority.to_string() })
}

#[cfg(test)]
#[path = "target_tests.rs"]
mod tests;
