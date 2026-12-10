//! The placeholder credentials of a policy (T-100). The job holds a
//! placeholder; the broker swaps it for the real value of a secret on the
//! way to the hosts of the credential, inside its TLS end, and puts the
//! placeholder back in each answer. The policy names the secret; the host
//! gives its value at the load ([`Secrets`]), so that a policy, an offer
//! and an audit line hold no secret value.
//!
//! ```json
//! { "placeholder": "PODCRED_GITHUB_TOKEN_0001", "secret": "github",
//!   "hosts": ["api.github.com", "*.githubusercontent.com"], "in": ["header", "basic"],
//!   "ports": [443], "paths": ["/repos/owner"], "headers": ["authorization"] }
//! ```
//!
//! A swap holds to the host, the port, the path prefix and, in a header,
//! the exact name of the header (C1641). Each other request gets the
//! placeholder as it is.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};
use zeroize::Zeroizing;

use crate::policy::{HostRule, path_holds, path_prefix};
use crate::target::Authority;

/// The shortest placeholder: a word of the job's text must not take it by
/// chance.
pub const MIN_PLACEHOLDER: usize = 16;

/// The shortest secret value: a short value would scrub common text.
pub const MIN_SECRET: usize = 8;

/// The longest secret value.
pub const MAX_SECRET: usize = 4096;

/// Where the broker swaps a placeholder in a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// The value of each header: `Authorization: Bearer PLACEHOLDER`.
    Header,
    /// The user or the password of `Authorization: Basic`.
    Basic,
    /// The query of the request-target, percent-encoded.
    Query,
    /// The body of the request, within the bounds of the TLS end.
    Body,
}

impl Place {
    pub fn word(self) -> &'static str {
        match self {
            Place::Header => "header",
            Place::Basic => "basic",
            Place::Query => "query",
            Place::Body => "body",
        }
    }
}

/// The places with no `in`: a query and a body can publish a value (a
/// search, a comment), so they need a choice.
pub const DEFAULT_PLACES: [Place; 2] = [Place::Header, Place::Basic];

/// One placeholder credential of a policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Credential {
    /// The text that the job holds: 16 to 256 of `A-Z a-z 0-9 _ . -`.
    #[cfg_attr(any(test, feature = "schema"), schemars(regex(pattern = r"^[A-Za-z0-9_.-]{16,256}$")))]
    pub placeholder: String,
    /// The name of the secret whose value the host gives at the load: 1 to
    /// 128 of `A-Z a-z 0-9 . _ : -`.
    #[cfg_attr(any(test, feature = "schema"), schemars(regex(pattern = r"^[A-Za-z0-9._:-]{1,128}$")))]
    pub secret: String,
    /// The hosts that get the real value: a name, `*.NAME` or an address,
    /// as the host of an allow rule. Each other host gets the placeholder.
    #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1), inner(length(min = 1, max = 255))))]
    pub hosts: Vec<String>,
    /// Where the swap happens; none: `header` and `basic`.
    #[serde(default, rename = "in", skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<Place>,
    /// The ports of the hosts that get the real value; none: each port.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "schema"), schemars(inner(range(min = 1))))]
    pub ports: Vec<u16>,
    /// The path prefixes that get the real value, on whole segments, as the
    /// path of an allow rule; none: each path.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "schema"), schemars(inner(regex(pattern = r"^/[^?#\\]*$"))))]
    pub paths: Vec<String>,
    /// The exact names of the headers that take the swap of the place
    /// `header`, in any case; none: each header that the broker passes. The
    /// place `basic` is `authorization` always.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "schema"), schemars(inner(regex(pattern = r"^[A-Za-z0-9!#$%&'*+.^_`|~-]{1,64}$"))))]
    pub headers: Vec<String>,
}

/// The headers that no credential takes: the broker checks, drops or
/// writes each of them itself.
pub const NOT_SWAPPED: &[&str] = &[
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "expect",
    "trailer",
    "te",
    "upgrade",
    "proxy-authorization",
    "proxy-connection",
];

/// A credential of a checked policy: no secret value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub placeholder: String,
    pub secret: String,
    pub(crate) hosts: Vec<HostRule>,
    pub places: Vec<Place>,
    /// Empty: each port.
    pub ports: Vec<u16>,
    /// In their normal form; empty: each path.
    pub paths: Vec<String>,
    /// In lower case; empty: each header but [`NOT_SWAPPED`].
    pub headers: Vec<String>,
}

impl Checked {
    /// Whether the target `authority` gets the real value on a path.
    pub fn holds(&self, authority: &Authority) -> bool {
        (self.ports.is_empty() || self.ports.contains(&authority.port))
            && self.hosts.iter().any(|rule| rule.holds(&authority.host))
    }

    /// Whether the request to `authority` with the normal path `path` gets
    /// the real value.
    pub fn takes(&self, authority: &Authority, path: &str) -> bool {
        self.holds(authority) && (self.paths.is_empty() || self.paths.iter().any(|p| path_holds(p, path)))
    }

    /// Whether the header `name` (in lower case) takes the swap of the
    /// place `header`.
    pub fn takes_header(&self, name: &str) -> bool {
        if self.headers.is_empty() {
            return !NOT_SWAPPED.contains(&name);
        }
        self.headers.iter().any(|n| n == name)
    }
}

/// The header names of `names` in lower case, or why one is not usable.
fn header_names(names: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        let lower = name.to_ascii_lowercase();
        if !(1..=64).contains(&name.len()) || !name.bytes().all(pod_core::http1::is_tchar) {
            return Err(format!("{name:?} is not the name of a header"));
        }
        if NOT_SWAPPED.contains(&lower.as_str()) {
            return Err(format!("the header {lower} takes no swap: the broker checks or writes it"));
        }
        out.push(lower);
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

/// The checked form of `credentials`, or why it is not usable.
pub(crate) fn compile(credentials: &[Credential]) -> Result<Vec<Checked>, String> {
    let mut checked: Vec<Checked> = Vec::with_capacity(credentials.len());
    for (n, c) in credentials.iter().enumerate() {
        let fault = |why: String| format!("credential {n}: {why}");
        let fine = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-');
        if !(MIN_PLACEHOLDER..=256).contains(&c.placeholder.len()) || !c.placeholder.bytes().all(fine) {
            return Err(fault(format!("a placeholder has {MIN_PLACEHOLDER} to 256 of A-Z a-z 0-9 _ . -")));
        }
        crate::jobs::check_job_id(&c.secret)
            .map_err(|_| fault("a secret name has 1 to 128 of A-Z a-z 0-9 . _ : -".into()))?;
        if c.hosts.is_empty() {
            return Err(fault("a credential names one host or more".into()));
        }
        let hosts = c.hosts.iter().map(|h| HostRule::parse(h)).collect::<Result<Vec<_>, _>>().map_err(fault)?;
        if let Some(other) =
            checked.iter().find(|o| o.placeholder.contains(&c.placeholder) || c.placeholder.contains(&o.placeholder))
        {
            return Err(fault(format!("its placeholder and the one of the secret {} hold each other", other.secret)));
        }
        let mut places = if c.places.is_empty() { DEFAULT_PLACES.to_vec() } else { c.places.clone() };
        places.sort_unstable();
        places.dedup();
        if c.ports.contains(&0) {
            return Err(fault("port 0 is not a port".into()));
        }
        let ports = c.ports.clone();
        let paths = c.paths.iter().map(|p| path_prefix(p)).collect::<Result<Vec<_>, _>>().map_err(fault)?;
        let headers = header_names(&c.headers).map_err(fault)?;
        let (placeholder, secret) = (c.placeholder.clone(), c.secret.clone());
        checked.push(Checked { placeholder, secret, hosts, places, ports, paths, headers });
    }
    Ok(checked)
}

/// The values of the secrets of a job, by name, which the host gives at the
/// load. Each value is wiped when it is dropped, and no format shows one.
#[derive(Clone, Default)]
pub struct Secrets(BTreeMap<String, Zeroizing<String>>);

impl Secrets {
    pub fn new() -> Secrets {
        Secrets::default()
    }

    /// The secret `name` with `value`, in place of one of the same name.
    pub fn with(mut self, name: impl Into<String>, value: impl Into<String>) -> Secrets {
        self.0.insert(name.into(), Zeroizing::new(value.into()));
        self
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(|v| v.as_str())
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// The secrets of `names` alone; a name that is not here stays out.
    #[cfg(unix)]
    pub(crate) fn only(&self, names: &[&str]) -> Secrets {
        Secrets(
            self.0.iter().filter(|(k, _)| names.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect(),
        )
    }

    /// Each file of `dir` as a secret: its name is the file name, its value
    /// the text of the file without one line end at its end. Give the
    /// directory of the credentials of systemd (`$CREDENTIALS_DIRECTORY` of
    /// `LoadCredential=`). Each file must be private to this user
    /// (`pod_core::files::read_secret`). An error names the file, never a
    /// byte of its value.
    pub fn read_dir(dir: &std::path::Path) -> Result<Secrets, String> {
        let shown = dir.display();
        let mut secrets = Secrets::new();
        for entry in std::fs::read_dir(dir).map_err(|e| format!("{shown}: {e}"))? {
            let entry = entry.map_err(|e| format!("{shown}: {e}"))?;
            let Ok(name) = entry.file_name().into_string() else {
                return Err(format!("{shown}: a file name is not UTF-8"));
            };
            let path = entry.path();
            let bytes = Zeroizing::new(pod_core::files::read_secret(&path, MAX_SECRET as u64 + 2)?);
            let Ok(text) = std::str::from_utf8(&bytes) else {
                return Err(format!("{}: the secret is not UTF-8", path.display()));
            };
            let text = text.strip_suffix('\n').map_or(text, |t| t.strip_suffix('\r').unwrap_or(t));
            secrets.0.insert(name, Zeroizing::new(text.to_string()));
        }
        Ok(secrets)
    }
}

impl fmt::Debug for Secrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.0.keys()).finish()
    }
}

/// One value of [`Secrets`], wiped from its read: a map that fails to read
/// after its first values drops them.
struct SecretValue(Zeroizing<String>);

impl<'de> Deserialize<'de> for SecretValue {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<SecretValue, D::Error> {
        String::deserialize(d).map(|v| SecretValue(Zeroizing::new(v)))
    }
}

impl<'de> Deserialize<'de> for Secrets {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Secrets, D::Error> {
        let map = BTreeMap::<String, SecretValue>::deserialize(d)?;
        Ok(Secrets(map.into_iter().map(|(k, SecretValue(v))| (k, v)).collect()))
    }
}

/// Why the value of a secret is not usable: 8 to 4096 printable ASCII
/// characters with no space, and no placeholder inside it or around it.
pub(crate) fn check_value(value: &str, placeholders: &[&str]) -> Result<(), String> {
    if !(MIN_SECRET..=MAX_SECRET).contains(&value.len()) || !value.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(format!(
            "a secret value has {MIN_SECRET} to {MAX_SECRET} printable ASCII characters with no space"
        ));
    }
    if placeholders.iter().any(|p| p.contains(value) || value.contains(p)) {
        return Err("a secret value and a placeholder hold each other".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_credential_with_no_headers_takes_each_header_but_the_ones_of_the_broker() {
        let json = r#"{"placeholder":"PODCRED_PLACEHOLDER_01","secret":"s","hosts":["a.example"]}"#;
        let mut c: Credential = serde_json::from_str(json).unwrap();
        let checked = compile(std::slice::from_ref(&c)).unwrap().remove(0);
        assert!(checked.takes_header("x-api-key") && checked.takes_header("authorization"));
        assert!(!checked.takes_header("host") && !checked.takes_header("proxy-authorization"));
        c.headers = vec!["X-Api-Key".into()];
        let checked = compile(&[c]).unwrap().remove(0);
        assert!(checked.takes_header("x-api-key") && !checked.takes_header("authorization"));
    }
}
