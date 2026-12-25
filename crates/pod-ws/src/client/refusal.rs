//! The words of a refused upgrade: whose they are (the relay's own, or a
//! proxy's page on the way), and the plain words that a line may say. A
//! relay role of this workspace marks each of its refusals with
//! [`ANSWER_HEADER`]; a relay that marks none is read by its words.

use std::time::Duration;

use super::ConnectError;

/// The header that marks a refusal of the relay role itself, never a
/// proxy's or a gateway's: `pod-relay-serve` writes it on each refusal.
pub const ANSWER_HEADER: &str = "X-Relay-Answer";

/// The value of [`ANSWER_HEADER`].
pub const ANSWER: &str = "relay";

/// The words that begin the relay's refusals: the word of their path.
const RELAY_WORDS: &[&str] = &[
    "reverse:", "connect:", "forward:", "relay:", "trace:", "mint:", "pair:", "status:", "stop:", "node:", "layer:",
    "http:",
];

/// Whether `body` holds markup: a page of a proxy or a gateway, never the
/// relay's plain words.
pub fn markup(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    ["<html", "<!doctype", "<head", "<body", "<title", "<p>", "<h1", "<div", "<br"]
        .iter()
        .any(|tag| lower.contains(tag))
}

/// The relay's words: its path's word or the path first, a token, or its
/// list of the forward road's targets, in plain text. A proxy's page may
/// say "not allowed" too, so that alone is not the relay's.
pub fn relay_words(body: &str) -> bool {
    let body = body.trim_start().to_ascii_lowercase();
    !markup(&body)
        && (RELAY_WORDS.iter().any(|word| body.starts_with(word))
            || (body.starts_with('/') && body.contains(": "))
            || body.contains("token")
            || body.contains("allow list"))
}

/// Whether the body of a refused upgrade is the relay's own wording for a
/// policy refusal (spec: "not in the ALLOW list"), which a fresh token does
/// not repair: plain text, no markup, that says a rule refused, and that is
/// the relay's by [`relay_words`] or names no proxy. A proxy's page
/// ("Blocked by corporate proxy") is the way's, not the relay's policy.
/// The one definition, which the client of the relay uses.
pub fn is_policy_refusal(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    let refuses = lower.contains("allow list") || lower.contains("not allowed") || lower.contains("blocked");
    refuses && !markup(body) && (relay_words(body) || !lower.contains("proxy"))
}

/// The words of `body` that a line may say: the body as one line where it
/// is plain text; the title of a page, made plain, where it holds markup;
/// none where nothing plain is left. A line never says a page's markup.
pub fn plain_words(body: &str) -> Option<String> {
    if !markup(body) {
        let line = pod_core::text::one_line(body.trim());
        return (!line.is_empty()).then_some(line);
    }
    let lower = body.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open = start + lower[start..].find('>')? + 1;
    let end = open + lower[open..].find("</title")?;
    let title = pod_core::text::one_line(body[open..end].trim());
    let title: String = title.chars().take(TITLE_MOST).collect();
    (!title.is_empty() && !title.contains('<')).then_some(title)
}

/// What goes before the seconds of `Retry-After` at the end of the words of a
/// `429`, and after them.
const WAIT: (&str, &str) = (" (Retry-After: ", " s)");

/// The words of a `429` with the seconds of its `Retry-After`, which a line
/// says and [`ConnectError::retry_after`] reads.
pub(super) fn with_wait(body: String, seconds: u32) -> String {
    format!("{body}{}{seconds}{}", WAIT.0, WAIT.1)
}

impl ConnectError {
    /// The wait that a `429` to an upgrade asked for in `Retry-After`, in
    /// seconds; an HTTP date is not read.
    pub fn retry_after(&self) -> Option<Duration> {
        let ConnectError::Refused { status: 429, body, .. } = self else { return None };
        let (_, wait) = body.rsplit_once(WAIT.0)?;
        wait.strip_suffix(WAIT.1)?.parse().ok().map(|seconds: u32| Duration::from_secs(seconds.into()))
    }
}

/// The most characters of a page's title that a line says.
const TITLE_MOST: usize = 80;

#[cfg(test)]
mod tests {
    use super::*;

    /// A proxy's page of HTML that refuses the upgrade.
    const PROXY_PAGE: &str = "<!DOCTYPE html><html><head><title>Blocked by corporate proxy</title></head>\
                              <body><h1>Access blocked</h1><p>The site is not allowed by policy.</p></body></html>";

    /// The relay's words are its policy; a proxy's page, or plain text that
    /// names a proxy, is not (PodUtils/podssh#438, ask 2).
    #[test]
    fn only_the_relay_s_plain_words_are_its_policy() {
        assert!(is_policy_refusal("forward: github.com:25 not in the ALLOW list: port 25 is refused"));
        assert!(is_policy_refusal("not in the ALLOW list"));
        assert!(is_policy_refusal("target blocked"));
        assert!(!is_policy_refusal(PROXY_PAGE), "a proxy's page");
        assert!(!is_policy_refusal("Blocked by corporate proxy"), "plain text that names a proxy");
        assert!(!is_policy_refusal("forward: missing or wrong token"), "a token, not a rule");
        assert!(relay_words("layer: missing or wrong token") && !relay_words(PROXY_PAGE));
    }

    /// A `429` keeps the seconds of its `Retry-After` in its words; another
    /// status has none.
    #[test]
    fn a_429_says_its_wait_and_gives_it_back() {
        let refused = |status, body: String| ConnectError::Refused { status, body, relay: true };
        let braked = refused(429, with_wait("reverse: too soon".into(), 4));
        assert_eq!(braked.retry_after(), Some(Duration::from_secs(4)));
        assert!(braked.to_string().ends_with("HTTP 429: reverse: too soon (Retry-After: 4 s)"), "{braked}");
        assert_eq!(refused(429, "reverse: too soon".into()).retry_after(), None);
        assert_eq!(refused(503, with_wait("reverse: restarting".into(), 4)).retry_after(), None);
    }

    /// A line says plain words, or a page's title, never its markup.
    #[test]
    fn a_line_says_no_markup() {
        assert_eq!(plain_words(PROXY_PAGE).as_deref(), Some("Blocked by corporate proxy"));
        assert_eq!(plain_words("<html><body>no</body></html>"), None);
        assert_eq!(
            plain_words(" forward: x\nnot in the ALLOW list ").as_deref(),
            Some("forward: x not in the ALLOW list")
        );
        assert_eq!(plain_words(""), None);
    }
}
