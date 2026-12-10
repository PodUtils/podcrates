//! Whether the WebSocket upgrade to the relay is refused on the way, not by
//! the relay: the cue to carry a session or a link of the layer on the HTTP
//! road (PodUtils/podssh#287), or a node on the carrier (`pod-piping`). The
//! relay's own refusals are plain text that starts with the word of their
//! path, or the path (`reverse: forbidden`, `/x: not found`), or name a
//! token; a proxy's are its own page, with a status of a refusal, or a
//! `426` of a relay that got the request with its `Upgrade` taken off on
//! the way. A connection that ends with no answer, or a gateway's `5xx`, is
//! no cue: a relay that went away looks the same.

use pod_ws::ConnectError;
use pod_ws::client::relay_words;

/// Whether `e`, the end of a WebSocket upgrade to the relay, is a refusal on
/// the way rather than the relay's own. An answer with the relay role's mark
/// (`pod_ws::client::ANSWER_HEADER`) is the relay's, whatever its words.
pub fn upgrade_refused(e: &ConnectError) -> bool {
    match e {
        ConnectError::Refused { relay: true, .. } => false,
        ConnectError::Refused { status: 426, .. } => true,
        ConnectError::Refused { status: 400 | 403 | 405 | 501, body, .. } => !relay_words(body),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests of the words are in `pod-piping`'s probe, which takes
    /// this function; here, the two kinds once.
    #[test]
    fn a_proxy_s_page_is_the_way_s_and_the_relay_s_word_is_not() {
        let refused = |status, body: &str| ConnectError::Refused { status, body: body.into(), relay: false };
        assert!(upgrade_refused(&refused(403, "Forbidden: WebSocket upgrades are not allowed by policy")));
        assert!(!upgrade_refused(&refused(403, "layer: missing or wrong token")));
        // A page that holds the relay's words is still a page.
        assert!(upgrade_refused(&refused(403, "<html><title>Blocked</title>not in the allow list</html>")));
        let marked = ConnectError::Refused { status: 403, body: "Forbidden".into(), relay: true };
        assert!(!upgrade_refused(&marked), "the relay's mark");
    }
}
