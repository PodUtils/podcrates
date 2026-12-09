//! What a request of DERP's asks for, and each answer before the frames,
//! sans-IO: derper's probes, the two forms of its 101, and the refusals
//! (tailscale/tailscale:derp/derpserver and cmd/derper at v1.104.4).

use pod_core::http1::{Request, refusal};

use super::path;
use crate::key::Key;
use pod_relay_core::contract::ts::SUBPROTOCOL;

/// The header of the challenge of `/generate_204`, and of its answer.
pub const CHALLENGE: &str = "X-Tailscale-Challenge";
pub const RESPONSE: &str = "X-Tailscale-Response";
/// iroh's challenge of the same probe, and its answer (iroh-relay's
/// `serve_no_content_handler`).
pub const IROH_CHALLENGE: &str = "X-Iroh-Challenge";
pub const IROH_RESPONSE: &str = "X-Iroh-Response";

/// What a request asks of the server road.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// An answer, after which the connection closes: a probe or a refusal.
    Answer(Vec<u8>),
    /// derper's own upgrade: raw frames after the 101. A client of "fast
    /// start" reads no 101.
    Raw { fast: bool },
    /// A WebSocket of the subprotocol `derp`, with the client's key.
    Ws { key: String },
}

/// What `head` asks.
pub fn asked(head: &Request) -> Asked {
    let path = head.target.split('?').next().unwrap_or_default();
    match path {
        path::PROBE | path::LATENCY_CHECK => Asked::Answer(probe(&head.method)),
        path::GENERATE_204 => Asked::Answer(no_content(head)),
        path::DERP => connection(head),
        _ => Asked::Answer(refusal(404, "not a path of DERP", &[])),
    }
}

/// derper's probe of latency: an empty 200 to a GET or a HEAD, which a
/// page may read too.
pub fn probe(method: &str) -> Vec<u8> {
    match method {
        "GET" | "HEAD" => b"HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\n\
                           Connection: close\r\n\r\n"
            .to_vec(),
        _ => refusal(405, "bogus probe method", &[("Allow", "GET, HEAD")]),
    }
}

/// derper's `/generate_204` (`CanPort80`, the check of a captive portal),
/// which iroh's clients ask too: a 204, which answers Tailscale's challenge
/// of 64 bytes at most of its own characters, and iroh's of 63 at most with
/// no `:`. A client checks the answer, so that a captive portal that answers
/// 204 to each URL is told apart.
pub fn no_content(head: &Request) -> Vec<u8> {
    let mut out = String::from("HTTP/1.1 204 No Content\r\n");
    if let Some(challenge) = head.header(CHALLENGE).filter(|c| is_challenge(c)) {
        out.push_str(&format!("{RESPONSE}: response {challenge}\r\n"));
    }
    if let Some(challenge) = head.header(IROH_CHALLENGE).filter(|c| c.len() < 64 && !c.contains(':') && is_challenge(c))
    {
        out.push_str(&format!("{IROH_RESPONSE}: response {challenge}\r\n"));
    }
    out.push_str("Cache-Control: no-cache, no-store, must-revalidate, no-transform, max-age=0\r\n");
    out.push_str("Connection: close\r\n\r\n");
    out.into_bytes()
}

/// A challenge that derper answers: 1 to 64 letters, digits, `.`, `-`,
/// `_` and `:`.
fn is_challenge(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':'))
}

/// The connection at `/derp`, in either form.
fn connection(head: &Request) -> Asked {
    if head.method == "GET" && head.has_token("upgrade", "derp") {
        return Asked::Raw { fast: head.header("derp-fast-start") == Some("1") };
    }
    if !pod_ws::server::offers(head, SUBPROTOCOL) {
        let why = "/derp: a WebSocket of the subprotocol derp, or Upgrade: DERP";
        return Asked::Answer(refusal(426, why, &[("Sec-WebSocket-Protocol", SUBPROTOCOL)]));
    }
    // A browser's WebSocket carries an Origin; the node key admits it, as
    // derper admits it, so the check of the upgrade does not see it.
    let mut checked = head.clone();
    checked.headers.retain(|(name, _)| name != "origin");
    match pod_ws::server::check_upgrade(&checked) {
        Ok(key) => Asked::Ws { key },
        Err(refused) => Asked::Answer(refused.answer()),
    }
}

/// The 101 of RFC 6455, with the subprotocol `derp`.
pub fn switching(key: &str) -> Vec<u8> {
    pod_ws::server::switching_to(key, Some(SUBPROTOCOL))
}

/// derper's 101 of the HTTP upgrade: its version and its key, which a
/// client may check against the key of the first frame.
pub fn switching_raw(public: &Key) -> Vec<u8> {
    format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: DERP\r\nConnection: Upgrade\r\nDerp-Version: 2\r\n\
         Derp-Public-Key: {}\r\n\r\n",
        public.hex()
    )
    .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pod_core::http1::parse_request;

    fn head(text: &str) -> Request {
        parse_request(format!("{text}\r\n").as_bytes()).unwrap()
    }

    fn ws(extra: &str) -> Request {
        head(&format!(
            "GET /derp HTTP/1.1\r\nHost: mw.example\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n{extra}"
        ))
    }

    fn text(asked: Asked) -> String {
        let Asked::Answer(bytes) = asked else { panic!("an answer: {asked:?}") };
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn the_two_probes_are_an_empty_200_to_get_and_head_alone() {
        for path in ["/derp/probe", "/derp/latency-check", "/derp/probe?x=1"] {
            for method in ["GET", "HEAD"] {
                let answer = text(asked(&head(&format!("{method} {path} HTTP/1.1\r\nHost: h\r\n"))));
                assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
                assert!(answer.contains("\r\nAccess-Control-Allow-Origin: *\r\n"), "{answer}");
                assert!(answer.ends_with("Content-Length: 0\r\nConnection: close\r\n\r\n"), "{answer}");
            }
        }
        assert!(text(asked(&head("POST /derp/probe HTTP/1.1\r\nHost: h\r\n"))).starts_with("HTTP/1.1 405 "));
    }

    #[test]
    fn generate_204_answers_a_challenge_of_its_characters_alone() {
        let plain = text(asked(&head("GET /generate_204 HTTP/1.1\r\nHost: h\r\n")));
        assert!(plain.starts_with("HTTP/1.1 204 No Content\r\n") && !plain.contains(RESPONSE), "{plain}");
        let asked_for =
            text(asked(&head("GET /generate_204 HTTP/1.1\r\nHost: h\r\nX-Tailscale-Challenge: ab.C-1_:z\r\n")));
        assert!(asked_for.contains("\r\nX-Tailscale-Response: response ab.C-1_:z\r\n"), "{asked_for}");
        for bad in ["a b", "a/b", &"x".repeat(65)] {
            let asked = head(&format!("GET /generate_204 HTTP/1.1\r\nHost: h\r\nX-Tailscale-Challenge: {bad}\r\n"));
            assert!(!String::from_utf8(no_content(&asked)).unwrap().contains(RESPONSE), "{bad}");
        }
    }

    #[test]
    fn generate_204_answers_iroh_s_challenge_of_63_characters_with_no_colon() {
        let asked = |challenge: &str| {
            let text = format!("GET /generate_204 HTTP/1.1\r\nHost: h\r\nX-Iroh-Challenge: {challenge}\r\n");
            String::from_utf8(no_content(&head(&text))).unwrap()
        };
        let good = "a".repeat(63);
        assert!(asked(&good).contains(&format!("\r\nX-Iroh-Response: response {good}\r\n")));
        for bad in ["a:b", "a b", &"a".repeat(64)] {
            assert!(!asked(bad).contains(IROH_RESPONSE), "{bad}");
        }
        let both = head("GET /generate_204 HTTP/1.1\r\nHost: h\r\nX-Tailscale-Challenge: t\r\nX-Iroh-Challenge: i\r\n");
        let both = String::from_utf8(no_content(&both)).unwrap();
        assert!(
            both.contains("X-Tailscale-Response: response t\r\n") && both.contains("X-Iroh-Response: response i\r\n")
        );
    }

    #[test]
    fn upgrade_derp_is_the_raw_form_and_fast_start_skips_the_101() {
        let raw = head("GET /derp HTTP/1.1\r\nHost: h\r\nUpgrade: DERP\r\nConnection: Upgrade\r\n");
        assert_eq!(asked(&raw), Asked::Raw { fast: false });
        let fast =
            head("GET /derp HTTP/1.1\r\nHost: h\r\nUpgrade: derp\r\nConnection: Upgrade\r\nDerp-Fast-Start: 1\r\n");
        assert_eq!(asked(&fast), Asked::Raw { fast: true });
    }

    #[test]
    fn a_websocket_needs_the_subprotocol_derp_and_takes_a_browser_s_origin() {
        let key = "dGhlIHNhbXBsZSBub25jZQ==".to_string();
        assert_eq!(asked(&ws("Sec-WebSocket-Protocol: derp\r\n")), Asked::Ws { key: key.clone() });
        let browser = ws("Sec-WebSocket-Protocol: derp\r\nOrigin: https://login.tailscale.com\r\n");
        assert_eq!(asked(&browser), Asked::Ws { key });
        let none = text(asked(&ws("")));
        assert!(none.starts_with("HTTP/1.1 426 ") && none.contains("Sec-WebSocket-Protocol: derp\r\n"), "{none}");
        assert!(text(asked(&head("GET /other HTTP/1.1\r\nHost: h\r\n"))).starts_with("HTTP/1.1 404 "));
    }

    #[test]
    fn the_101s_name_derp_its_version_and_the_key() {
        let raw = String::from_utf8(switching_raw(&Key([0xab; 32]))).unwrap();
        assert!(raw.starts_with("HTTP/1.1 101 Switching Protocols\r\nUpgrade: DERP\r\n"), "{raw}");
        assert!(raw.contains("\r\nDerp-Version: 2\r\n"), "{raw}");
        assert!(raw.ends_with(&format!("\r\nDerp-Public-Key: {}\r\n\r\n", "ab".repeat(32))), "{raw}");
        let ws = String::from_utf8(switching("dGhlIHNhbXBsZSBub25jZQ==")).unwrap();
        // RFC 6455's own example of a key and its accept.
        assert!(ws.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n"), "{ws}");
        assert!(ws.contains("\r\nSec-WebSocket-Protocol: derp\r\n"), "{ws}");
    }
}
