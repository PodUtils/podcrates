//! The `ephm1` token as bytes and text in, `Option` out: the four functions
//! of the operator's Worker (GitHub #312), over the typed core of
//! [`super`], so that a Worker ports its code line by line.
//!
//! Each function gives `None` where the typed core gives an error or a
//! refusal: a secret of fewer than [`SECRET_MIN`] bytes, a scope out of the
//! set, a life of 0, an expiry after [`EXPIRY_MAX`], or a token that
//! [`super::verify`] refuses. Use the typed core for the kind of a refusal,
//! a typed secret that is wiped on drop, and a list of secrets in a
//! rotation.
//!
//! [`SECRET_MIN`]: super::SECRET_MIN
//! [`EXPIRY_MAX`]: super::EXPIRY_MAX

use super::{LIFE_MAX_MS, Scope, Secret};

/// The lowercase hex MAC of a token of `scope` that ends at `exp_ms`, or
/// `None` for a short secret or a scope out of the set.
pub fn mac_hex(secret: &[u8], exp_ms: u64, scope: &str) -> Option<String> {
    Some(super::mac(&Secret::new(secret).ok()?, exp_ms, Scope::parse(scope)?))
}

/// A token of `scope` that lives `ttl_ms` from `now_ms`, and its expiry.
/// A `ttl_ms` of more than 72 hours is cut to 72 hours ([`LIFE_MAX_MS`]),
/// as the minter of a Worker does; [`super::mint`] refuses it instead.
/// `None` for a short secret, a scope out of the set, a `ttl_ms` of 0, or
/// an expiry after 2^53 - 1.
pub fn issue(secret: &[u8], scope: &str, now_ms: u64, ttl_ms: u64) -> Option<(String, u64)> {
    let life = ttl_ms.min(LIFE_MAX_MS);
    let token = super::mint(&Secret::new(secret).ok()?, Scope::parse(scope)?, now_ms, life).ok()?;
    Some((token, now_ms + life))
}

/// The expiry of `token` when a relay of `scope` that holds `secret` takes
/// it at `now_ms`: `now < EXPIRY <= now + 72 h + 5 min` and a right MAC.
/// `None` for each refusal of [`super::verify`], a short secret and a scope
/// out of the set. One secret: in a rotation, call it with each secret, or
/// use [`super::verify`] with the list.
pub fn verify(secret: &[u8], token: &str, scope: &str, now_ms: u64) -> Option<u64> {
    let secrets = [Secret::new(secret).ok()?];
    super::verify(&secrets, Scope::parse(scope)?, token, now_ms).ok().map(|taken| taken.exp_ms)
}

/// The token of a request: the value of `Authorization: Bearer TOKEN` (the
/// scheme in each case of ASCII), else the query parameter `token`, which
/// the caller decodes. Each value is trimmed of spaces and tabs. An empty
/// value, or a header of another scheme with no query token, gives `None`.
pub fn from_request<'a>(authorization: Option<&'a str>, query_token: Option<&'a str>) -> Option<&'a str> {
    let filled = |text: &'a str| Some(text.trim_matches(OWS)).filter(|t| !t.is_empty());
    let bearer = authorization.and_then(|header| {
        let (scheme, value) = header.trim_matches(OWS).split_once(OWS)?;
        scheme.eq_ignore_ascii_case("bearer").then_some(value).and_then(filled)
    });
    bearer.or_else(|| query_token.and_then(filled))
}

/// The white space of a value of an HTTP header (RFC 9110, section 5.6.3).
const OWS: [char; 2] = [' ', '\t'];
