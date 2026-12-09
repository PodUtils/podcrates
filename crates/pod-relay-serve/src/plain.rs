//! The plain listener of port 80: DERP's `/generate_204` (`CanPort80`, the
//! check of a captive portal, which must not go through TLS), and a
//! permanent redirect to HTTPS for each other request. The probe keeps its
//! connection for the next request, as derper's port 80 does; each other
//! answer ends it.

use pod_core::http1::{Request, refusal};
use pod_derp::server::http::no_content;
use pod_proxy::http::request::read_request;
use pod_relay_core::contract::ts::path::GENERATE_204;
use pod_relay_core::ssh::routes::kept_answer;
use tokio::net::TcpStream;

use crate::HEAD;
use crate::budget::{Held, Ticket};
use crate::conn::{answer as send, keep, kept};

pub(crate) async fn serve(tcp: TcpStream, ticket: Ticket) {
    let mut stream = Held::new(tcp, ticket);
    let Ok(Ok((mut head, mut pending))) = tokio::time::timeout(HEAD, read_request(&mut stream, Vec::new())).await
    else {
        return;
    };
    loop {
        // `GET http://host/generate_204`, as hyper's client sends it.
        crate::ssh::request::origin_form(&mut head);
        let path = head.target.split('?').next().unwrap_or_default();
        if path != GENERATE_204 || !kept(&head) {
            return send(stream, &answer(&head)).await;
        }
        let Some((_, next, after)) = keep(&mut stream, &kept_answer(&answer(&head)), pending).await else { return };
        (head, pending) = (next, after);
    }
}

/// The answer of `head` on port 80.
pub fn answer(head: &Request) -> Vec<u8> {
    let path = head.target.split('?').next().unwrap_or_default();
    if path == GENERATE_204 {
        return no_content(head);
    }
    match redirect(head) {
        Some(location) => format!(
            "HTTP/1.1 308 Permanent Redirect\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .into_bytes(),
        None => refusal(400, "a request on port 80 needs a Host of a DNS name", &[]),
    }
}

/// `https://HOST/TARGET` of `head`: the port of its Host cut off. `None`
/// for a Host that is not a DNS name or an address, or a target that is
/// not a path, which a Location must not echo.
fn redirect(head: &Request) -> Option<String> {
    let host = head.header("host")?;
    let name = match host.rsplit_once(':') {
        Some((name, port)) if !name.contains(':') && port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    let fine = |b: u8| b.is_ascii_alphanumeric() || b"-.".contains(&b);
    if name.is_empty() || name.len() > 253 || !name.bytes().all(fine) {
        return None;
    }
    let target = &head.target;
    let path_ok = target.starts_with('/') && !target.starts_with("//") && target.bytes().all(|b| b.is_ascii_graphic());
    path_ok.then(|| format!("https://{}{target}", name.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(text: &str) -> Request {
        pod_core::http1::parse_request(text.as_bytes()).unwrap()
    }

    fn answer_of(text: &str) -> String {
        String::from_utf8(answer(&head(text))).unwrap()
    }

    #[test]
    fn generate_204_answers_its_challenge_on_port_80() {
        let text = answer_of("GET /generate_204 HTTP/1.1\r\nHost: a.test\r\nX-Tailscale-Challenge: abc\r\n\r\n");
        assert!(text.starts_with("HTTP/1.1 204 No Content\r\n"), "{text}");
        assert!(text.contains("X-Tailscale-Response: response abc\r\n"), "{text}");
    }

    #[test]
    fn each_other_path_goes_to_https_on_the_same_name() {
        let text = answer_of("GET /health?x=1 HTTP/1.1\r\nHost: MW-1.ts.example:80\r\n\r\n");
        assert!(text.starts_with("HTTP/1.1 308 Permanent Redirect\r\n"), "{text}");
        assert!(text.contains("\r\nLocation: https://mw-1.ts.example/health?x=1\r\n"), "{text}");
    }

    #[test]
    fn a_host_or_a_target_that_a_location_cannot_hold_is_refused() {
        for text in [
            "GET / HTTP/1.1\r\n\r\n",
            "GET / HTTP/1.1\r\nHost: a.test/evil\r\n\r\n",
            "GET //evil.test/ HTTP/1.1\r\nHost: a.test\r\n\r\n",
            "GET http://a.test/ HTTP/1.1\r\nHost: a.test\r\n\r\n",
        ] {
            assert!(answer_of(text).starts_with("HTTP/1.1 400 "), "{text:?}");
        }
    }
}
