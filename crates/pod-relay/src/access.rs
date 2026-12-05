//! The service token of Cloudflare Access from files, on each WebSocket road
//! (cfb's ask A-C-04, PodUtils/podssh@T-718): a relay, a pair's road or a forwarder
//! behind Access gets the two headers of the token, and a host that the user
//! did not name gets none.
//!
//! The crate reads no variable: the consumer gives the value of each part or
//! the path of its file, and the names of its variables ([`Names`]), which
//! the words cite. A file is read as a key is read
//! (`pod_core::files::read_secret`), and its value stays in memory that is
//! wiped. A value is never shown.
//!
//! **Two exit classes.** A part that is missing, or a file that cannot be
//! read, is a setting: [`AccessError`] is `Config`, with the name of the
//! variable. A refusal by the gate of Access (401 or 403) on a road is
//! `Refused` ([`refusal`]), with the names of the variables that are missing
//! or wrong.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use pod_core::{Class, Failure, Stage};
use pod_ws::ConnectError;
use pod_ws::headers::{Header, Headers, Zeroizing};

/// The headers of a service token, as Cloudflare documents them.
pub const CLIENT_ID: &str = "CF-Access-Client-Id";
pub const CLIENT_SECRET: &str = "CF-Access-Client-Secret";
/// The largest file of a part that is read.
pub const MAX_FILE: u64 = 8 * 1024;
/// The words of an answer of the gate of Access, in lowercase: its login path
/// and its domain.
const GATE_WORDS: &[&str] = &["/cdn-cgi/access", "cloudflareaccess.com"];

/// The names of the consumer's variables and flag, which the words cite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    pub id: String,
    pub id_file: String,
    pub secret: String,
    pub secret_file: String,
    /// Where the user names a host that gets the headers.
    pub hosts: String,
}

impl Names {
    /// podssh's names.
    pub fn podssh() -> Names {
        Names {
            id: "PODSSH_CF_ACCESS_CLIENT_ID".into(),
            id_file: "PODSSH_CF_ACCESS_CLIENT_ID_FILE".into(),
            secret: "PODSSH_CF_ACCESS_CLIENT_SECRET".into(),
            secret_file: "PODSSH_CF_ACCESS_CLIENT_SECRET_FILE".into(),
            hosts: "--access-host".into(),
        }
    }

    /// The words that tell where each part is given.
    fn both(&self) -> String {
        format!("{} (or {}) and {} (or {})", self.id, self.id_file, self.secret, self.secret_file)
    }
}

/// One part of the token as the consumer read it: the value of its variable,
/// else the path of its file. The value beats the file.
#[derive(Default, Clone)]
pub struct Given {
    pub value: Option<Zeroizing<String>>,
    pub file: Option<PathBuf>,
}

impl fmt::Debug for Given {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Given").field("value", &self.value.is_some()).field("file", &self.file).finish()
    }
}

impl Given {
    fn is_none(&self) -> bool {
        self.value.as_deref().is_none_or(|v| v.trim().is_empty()) && self.file.is_none()
    }
}

/// Why the token could not be had: a setting, never a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessError {
    /// One part was given and the other not: the variable that is missing
    /// and the variable of its file.
    Missing { name: String, file_name: String },
    /// The file of a part could not be read, or holds no value: the
    /// variable of the file, and why.
    File { file_name: String, why: String },
}

impl fmt::Display for AccessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AccessError::Missing { name, file_name } => {
                write!(f, "the service token of Cloudflare Access needs both parts: set {name} or {file_name}")
            }
            AccessError::File { file_name, why } => write!(f, "{file_name}: {why}"),
        }
    }
}

impl std::error::Error for AccessError {}

impl From<&AccessError> for Failure {
    fn from(e: &AccessError) -> Failure {
        Failure::new(Stage::Host, Class::Config, e.to_string())
    }
}

/// The service token, for the hosts that the user named.
#[derive(Clone)]
pub struct ServiceToken {
    id: Zeroizing<String>,
    secret: Zeroizing<String>,
    hosts: Arc<Vec<String>>,
}

impl fmt::Debug for ServiceToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServiceToken").field("hosts", &self.hosts).finish_non_exhaustive()
    }
}

/// A host as the token compares it: lowercase, with no brackets and no last
/// dot.
fn host_form(host: &str) -> String {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase()
}

/// The token of `id` and `secret` for `hosts`, with `names` in the words.
/// `None` when neither part is given, or when no host is named: then no
/// road gets a header.
pub fn service_token(
    names: &Names,
    id: &Given,
    secret: &Given,
    hosts: &[String],
) -> Result<Option<ServiceToken>, AccessError> {
    match (id.is_none(), secret.is_none()) {
        (true, true) => return Ok(None),
        (true, false) => return Err(AccessError::Missing { name: names.id.clone(), file_name: names.id_file.clone() }),
        (false, true) => {
            return Err(AccessError::Missing { name: names.secret.clone(), file_name: names.secret_file.clone() });
        }
        (false, false) => {}
    }
    let hosts: Vec<String> = hosts.iter().map(|h| host_form(h)).filter(|h| !h.is_empty()).collect();
    if hosts.is_empty() {
        return Ok(None);
    }
    let id = part(id, &names.id_file)?;
    let secret = part(secret, &names.secret_file)?;
    Ok(Some(ServiceToken { id, secret, hosts: Arc::new(hosts) }))
}

/// The value of one part: its variable's, else its file's, cut.
fn part(given: &Given, file_name: &str) -> Result<Zeroizing<String>, AccessError> {
    if let Some(value) = given.value.as_deref().map(|v| v.trim()).filter(|v| !v.is_empty()) {
        return Ok(Zeroizing::new(value.to_string()));
    }
    let path = given.file.as_deref().unwrap_or(std::path::Path::new(""));
    let failed = |why: String| AccessError::File { file_name: file_name.to_string(), why };
    let bytes = Zeroizing::new(pod_core::files::read_secret(path, MAX_FILE).map_err(failed)?);
    let text = std::str::from_utf8(&bytes).map_err(|_| failed(format!("{} holds no text", path.display())))?;
    let value = text.trim();
    if value.is_empty() {
        return Err(failed(format!("{} is empty", path.display())));
    }
    Ok(Zeroizing::new(value.to_string()))
}

impl ServiceToken {
    /// Whether `host` gets the headers: a host that the user named.
    pub fn sent_to(&self, host: &str) -> bool {
        let host = host_form(host);
        self.hosts.iter().any(|named| *named == host)
    }

    /// The headers for each road (`pod_ws::Way::with_headers`): the two
    /// headers for a named host, none for each other host, and none on a
    /// road in cleartext.
    pub fn headers(&self) -> Headers {
        let token = self.clone();
        Headers::new(move |host: &str| -> Vec<Header> {
            if !token.sent_to(host) {
                return Vec::new();
            }
            vec![(CLIENT_ID, token.id.clone()), (CLIENT_SECRET, token.secret.clone())]
        })
    }
}

/// The failure of a road to `host` that the gate of Access refused, else
/// `None`: class `Refused`, with the names of the variables that are wrong
/// where the headers went to `host`, or missing where none went and the
/// answer is the gate's own. A refusal of the relay itself stays the
/// relay's.
pub fn refusal(names: &Names, token: Option<&ServiceToken>, host: &str, error: &ConnectError) -> Option<Failure> {
    let ConnectError::Refused { status, body } = error else { return None };
    let gate = GATE_WORDS.iter().any(|w| body.to_ascii_lowercase().contains(w));
    let sent = token.is_some_and(|t| t.sent_to(host));
    let words = match (*status, sent) {
        (401 | 403, true) => format!(
            "the gate of Cloudflare Access in front of {host} refused the service token (HTTP {status}): check {}",
            names.both()
        ),
        (300..=499, false) if gate => format!(
            "the gate of Cloudflare Access in front of {host} asks for a service token (HTTP {status}): set {}, and \
             name {host} in {}",
            names.both(),
            names.hosts
        ),
        _ => return None,
    };
    Some(Failure::new(Stage::WebSocket, Class::Refused, words))
}

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
