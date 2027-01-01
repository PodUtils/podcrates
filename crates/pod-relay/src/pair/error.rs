//! Why a pairing call failed, and the words of each refusal.

use std::path::{Path, PathBuf};

use pod_ws::ConnectError;

use crate::relay::check_named;

/// The most characters of a refusal's body in a detail: the relay's words
/// on one line, never a whole page.
const DETAIL_MAX: usize = 200;

/// Why a pairing call failed. No variant holds a token, and none quotes the
/// body of a 2xx answer, which holds them. Each `detail` is empty, or `: `
/// and the relay's own words on one line.
#[derive(Debug)]
pub enum PairError {
    Connect(ConnectError),
    /// `429`: the brake that pairs share with mints, or a key past its share
    /// of podssh's relay role (podssh T-630), with what it said.
    RateLimited {
        retry_after: Option<String>,
        detail: String,
    },
    /// `503`: the relay makes no pairs, with what it said (an answer that is
    /// not a 2xx holds no token). Seen once, and gone at the
    /// next request.
    NotIssued {
        detail: String,
    },
    /// `403` for a pair's token, with what the relay said: a wrong token, an
    /// expired pair, a stopped one and a spent token of one upgrade look the
    /// same. `once`: the token is the connect token of a pair of one upgrade
    /// (`once::create_with`), so a spent token is named too.
    Forbidden {
        detail: String,
        once: bool,
    },
    /// `403` from `/v1/pair`, with what the relay said: the relay made no
    /// pair, so none is stopped or expired. A relay that makes pairs for the
    /// keys of a list alone refuses each other key.
    NotMade {
        detail: String,
    },
    /// `403` for the token of an owner of labelled pairs, with what the relay
    /// said: it is wrong, its time passed, or its owner ended it.
    OwnerRefused {
        detail: String,
    },
    /// The relay has no labels, or no end that a maker asks for.
    NoLabels,
    /// `503` for a stop or a revoke: each pair ended, and the relay did not
    /// write it, so its restart can bring them back. Ask again.
    NotKept {
        detail: String,
    },
    /// The pair has less than 10 minutes left.
    ShortLived {
        left_ms: i64,
    },
    /// A 2xx answer that is not a usable pair, with what is wrong with it.
    BadAnswer(&'static str),
    /// A label that cannot be a file name, no pair under a label, or a
    /// name or a token of [`super::Pair::for_node`] that does not have its shape.
    BadLabel(String),
    /// The pair could not be kept or read in a private file.
    Store(String),
    /// A file that the caller named ([`super::read_file`],
    /// [`super::read_operator_file`]) cannot be used: its path, and why in
    /// words that do not name it, so that a caller names the file once.
    File {
        path: PathBuf,
        why: String,
    },
    Failed {
        status: u16,
        detail: String,
    },
}

impl std::fmt::Display for PairError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PairError::Connect(e) => write!(f, "{e}"),
            PairError::RateLimited { retry_after: Some(s), detail } => {
                write!(f, "the relay is limiting new pairs; try again in {s} s{detail}")
            }
            PairError::RateLimited { retry_after: None, detail } => {
                write!(f, "the relay is limiting new pairs; try again later{detail}")
            }
            PairError::NotIssued { detail } => write!(f, "the relay makes no pairs (503){detail}"),
            PairError::Forbidden { detail, once: false } => {
                write!(f, "the relay refused the token (403{detail}): the pair is stopped or has expired")
            }
            PairError::Forbidden { detail, once: true } => write!(
                f,
                "the relay refused the token (403{detail}): the pair's connect token is for one upgrade, and that \
                 upgrade is used; or the pair is stopped or has expired"
            ),
            PairError::NotMade { detail } => write!(
                f,
                "the relay refused to make a pair (403{detail}): a relay that makes pairs for the keys of a list \
                 alone refuses each other key"
            ),
            PairError::OwnerRefused { detail } => {
                write!(f, "the relay refused the owner's token (403{detail})")
            }
            PairError::NotKept { detail } => write!(f, "the relay did not write the end to its file (503{detail})"),
            PairError::NoLabels => f.write_str(
                "the relay serves no labelled pairs and no end that is asked for: it needs podrelay with labels",
            ),
            PairError::ShortLived { left_ms } => {
                write!(f, "the pair has {} min left, under the 10 min that a node needs", left_ms / 60_000)
            }
            PairError::BadAnswer(what) => write!(f, "the relay's answer is not a usable pair: {what}"),
            PairError::BadLabel(why) | PairError::Store(why) => write!(f, "{why}"),
            PairError::File { path, why } => write!(f, "{}: {why}", path.display()),
            PairError::Failed { status, detail } => write!(f, "the relay answered {status}{detail}"),
        }
    }
}

impl std::error::Error for PairError {}

impl PairError {
    /// Whether the relay said that the owner of the pair stopped it: it says so
    /// to the right node token alone.
    pub fn is_stopped(&self) -> bool {
        let PairError::Forbidden { detail, .. } = self else { return false };
        detail.strip_prefix(": ").is_some_and(crate::reverse::stopped::is_stopped)
    }

    /// This error, with a `403` named as one for the connect token of a pair
    /// of one upgrade when `once` is set.
    pub(crate) fn for_once(self, once: bool) -> PairError {
        match self {
            PairError::Forbidden { detail, .. } => PairError::Forbidden { detail, once },
            other => other,
        }
    }
}

/// The error of the file at `path` from `line`, a refusal of
/// `pod_core::files` that names the path first: the path goes apart, and
/// "PATH is ..." becomes "it is ...".
pub(crate) fn file(path: &Path, line: String) -> PairError {
    let shown = path.display().to_string();
    let why = match line.strip_prefix(shown.as_str()) {
        Some(rest) => rest.strip_prefix(": ").map_or_else(|| format!("it{rest}"), str::to_string),
        None => line,
    };
    PairError::File { path: path.to_path_buf(), why }
}

/// An answer that is not a 2xx, for a pair's token. Its body is quoted (it
/// holds no token), safe to print, on one line and short.
pub(crate) fn refused(status: u16, response: &pod_proxy::http::Response) -> PairError {
    let body = response.body_text(DETAIL_MAX);
    let detail = if body.is_empty() { String::new() } else { format!(": {body}") };
    match status {
        403 => PairError::Forbidden { detail, once: false },
        // The brake's words, or a key's share of podssh's relay role (podssh T-630).
        429 => PairError::RateLimited { retry_after: response.header_text("retry-after", 64), detail },
        503 => PairError::NotIssued { detail },
        _ => PairError::Failed { status, detail },
    }
}

/// [`refused`] for a stop and a revoke.
pub(crate) fn not_ended(e: PairError) -> PairError {
    match e {
        PairError::NotIssued { detail } => PairError::NotKept { detail },
        other => other,
    }
}

/// An answer of `/v1/pair` that is not a 2xx: a `403` there names no pair.
pub(crate) fn not_made(status: u16, response: &pod_proxy::http::Response) -> PairError {
    match refused(status, response) {
        PairError::Forbidden { detail, .. } => PairError::NotMade { detail },
        other => other,
    }
}

/// A label that the store takes: a name that podssh T-076 accepts, so it
/// cannot leave the cache directory. The refusal says "label" once, and the
/// cause of the name.
pub(crate) fn check_label(label: &str) -> Result<(), PairError> {
    check_named(label, "a label").map_err(PairError::BadLabel)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A label that is no name is said with "the label" once (PodUtils/podssh#362).
    #[test]
    fn a_bad_label_is_said_once() {
        let long = "a".repeat(129);
        for (label, said) in [
            ("", "\"\" is not a label: it is empty"),
            (
                long.as_str(),
                "\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"... is not a label: it has 129 characters, 128 at most",
            ),
            ("-x", "\"-x\" is not a label: it begins with '-': a name begins with a lower-case letter, a digit or '_'"),
            (
                "a/b",
                "\"a/b\" is not a label: '/' is not allowed: a name takes lower-case letters, digits, '.', '-' and '_' alone",
            ),
        ] {
            assert_eq!(check_label(label).unwrap_err().to_string(), said, "{label:?}");
        }
        assert!(check_label("lab").is_ok());
    }
}
