//! The words of a failed host attempt ([`OpenError::lines`]) and of a failed
//! run ([`Failure::lines`]).

use pod_proxy::DialError;
use pod_ws::ConnectError;
use pod_ws::client::{markup, plain_words};

use super::{Failure, HOST_DEADLINE, OpenError, Road, is_policy_refusal};
use crate::relay::url_host;
use crate::token::Origin;
use crate::way_refusal::upgrade_refused;

impl Failure {
    /// The error the run is classified by: the last one, which stopped it. An
    /// attempt of the cleartext road, which is tried last, is the last one
    /// when that road ran.
    pub fn last(&self) -> &OpenError {
        &self.attempts.last().expect("a failure has at least one attempt").error
    }

    /// What to print. One host: its lines. Several: one line per host, then
    /// the last error's hints.
    pub fn lines(&self, target: &str) -> Vec<String> {
        self.said(target, true)
    }

    /// [`Failure::lines`] less the line of each attempt that a note of the
    /// run already said ([`super::Tried::noted`]), so that an embedder that
    /// showed the notes says no host twice, with no match of words. The
    /// hints of the last error stay.
    pub fn lines_unsaid(&self, target: &str) -> Vec<String> {
        self.said(target, false)
    }

    /// The lines, with the noted attempts only when `noted`.
    fn said(&self, target: &str, noted: bool) -> Vec<String> {
        let keep = |noted_one: bool| noted || !noted_one;
        if let [one] = &self.attempts[..] {
            let lines = one.error.lines(target);
            return lines.into_iter().enumerate().filter(|(i, _)| *i > 0 || keep(one.noted)).map(|(_, l)| l).collect();
        }
        let first = |e: &OpenError| e.lines(target).first().cloned().unwrap_or_default();
        let mut out: Vec<String> = self
            .attempts
            .iter()
            .filter(|t| keep(t.noted))
            .map(|t| match t.road {
                Road::Tls => format!("{}: {}", url_host(&t.host), first(&t.error)),
                Road::Cleartext => format!("{} in cleartext: {}", url_host(&t.host), first(&t.error)),
            })
            .collect();
        out.extend(self.last().lines(target).into_iter().skip(1));
        out
    }
}

/// The line of a refusal on the way to the relay, before its status.
pub const WAY_REFUSED: &str = "a proxy or a filter on the way refused the WebSocket upgrade to the relay";

impl OpenError {
    /// What to print, one message per line, with no prefix of a program.
    /// `target` is the `host:port` the session was for.
    pub fn lines(&self, target: &str) -> Vec<String> {
        match self {
            OpenError::Offline => vec!["the offline setting is on, so no connection goes anywhere".to_string()],
            OpenError::Deadline => {
                vec![format!("the relay host did not answer within {} s", HOST_DEADLINE.as_secs())]
            }
            OpenError::Held { left } => vec![format!("{}; trying the next host", crate::gate::words(*left))],
            OpenError::Token(e) => vec![e.to_string()],
            OpenError::Mint(e) => vec![e.to_string()],
            OpenError::Connect { error, origin } => {
                // A refusal that names its cause and its target is one line:
                // the relay's words and a hint that says them again are one
                // cause said twice (PodUtils/podssh#309).
                match error {
                    // A proxy's page, in the way's words: never its markup,
                    // never the relay's policy (PodUtils/podssh#438).
                    ConnectError::Refused { status, body, .. }
                        if !is_policy_refusal(body) && upgrade_refused(error) =>
                    {
                        return vec![match plain_words(body) {
                            Some(words) => format!("{WAY_REFUSED} (HTTP {status}): {words}"),
                            None => format!("{WAY_REFUSED} (HTTP {status})"),
                        }];
                    }
                    ConnectError::Refused { status: status @ (400 | 403), body, .. } if is_policy_refusal(body) => {
                        // The relay's words name the rule that refused, and
                        // so what the user can change (PodUtils/podssh#318).
                        return vec![match policy_cause(body, target) {
                            Some(cause) => {
                                format!("the relay's policy does not allow {target}: {cause} (HTTP {status})")
                            }
                            None => format!("the relay's policy does not allow {target} (HTTP {status})"),
                        }];
                    }
                    ConnectError::Refused { status: 502, body, .. } if !markup(body) => {
                        return vec![match unreachable_cause(body, target) {
                            Some(cause) => format!("the relay could not reach {target}: {cause}"),
                            None => format!("the relay could not reach {target} (HTTP 502)"),
                        }];
                    }
                    _ => {}
                }
                let mut lines = vec![error.to_string()];
                let hint = match error {
                    ConnectError::Refused { status: 403, .. } if *origin == Origin::Environment => {
                        Some("the relay token that was given was rejected".to_string())
                    }
                    ConnectError::Refused { status: 401 | 403, .. } if *origin == Origin::Lease => Some(
                        "the lease that was given was refused: a lease goes once, to one relay host, for one path \
                         and one window"
                            .to_string(),
                    ),
                    ConnectError::Dial(DialError::ProxyRefused { status, .. }) if *status >= 500 => Some(format!(
                        "the proxy could not reach the relay (it answered {status}); another relay host may work"
                    )),
                    ConnectError::Dial(DialError::ProxyRefused { .. }) => {
                        Some("the proxy does not allow connections to the relay".to_string())
                    }
                    _ => None,
                };
                lines.extend(hint);
                lines
            }
        }
    }
}

/// The cause in the words of a relay's `502` for `target`, with no part that
/// names the relay or the target again: `relay: cannot reach T: T: Connection
/// refused` gives `Connection refused`. `None` when nothing is left.
fn unreachable_cause(body: &str, target: &str) -> Option<String> {
    cause_after(body, &["relay:", "cannot reach", target, ":"])
}

/// The cause in the words of a relay's refusal of its policy for `target`,
/// with no part that names the relay, the target or the refusal again:
/// `forward: T not in the ALLOW list: port 25 is refused` gives `port 25 is
/// refused`. `None` when nothing is left.
fn policy_cause(body: &str, target: &str) -> Option<String> {
    let echoes = [
        "relay:",
        "forward:",
        target,
        "not in the ALLOW list",
        "not in the allow list",
        "is not allowed",
        "not allowed",
        "is blocked",
        "blocked",
        ":",
    ];
    cause_after(body, &echoes)
}

/// The one line of `body` after each leading part of `echoes`.
fn cause_after(body: &str, echoes: &[&str]) -> Option<String> {
    let line = pod_core::text::one_line(body);
    let mut rest = line.as_str();
    while let Some(after) = echoes.iter().filter(|p| !p.is_empty()).find_map(|p| rest.trim_start().strip_prefix(p)) {
        rest = after;
    }
    let rest = rest.trim();
    (!rest.is_empty()).then(|| rest.to_string())
}
