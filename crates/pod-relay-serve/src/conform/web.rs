//! The cases of HTTPS of each host: `/health`, the documents, `/relays.json`
//! and the mint, with the HTTPS client of `pod-proxy`.

use std::sync::Arc;

use pod_proxy::client::Request;
use pod_proxy::http::Response;
use pod_proxy::{ProxyChoice, Settings};
use pod_relay_core::contract::{iroh, ssh, ts};
use pod_relay_core::middleware::{Relay, fresh, judge};
use pod_relay_core::token::{self, Scope};
use serde_json::Value;

use super::doc::{closes, closes_of, index, version, version_of};
use super::{Host, Options, Row, Verdict, row};

/// The largest body that a case reads.
const BODY_MAX: usize = 256 * 1024;

/// The clients of a run: HTTPS, and TLS for the WebSocket roads.
pub struct Web {
    pub client: pod_proxy::Client,
    pub way: pod_ws::Way,
    pub options: Options,
}

impl Web {
    /// The clients of `options`: direct, with its resolver and its trust.
    pub fn new(options: &Options) -> Web {
        let words = pod_tls::Words::new("podrelay");
        let context = Arc::new(pod_tls::Context::new(options.provider.clone(), pod_tls::Settings::new(words)));
        let settings = Settings::new("podrelay", ProxyChoice::Direct);
        let dial = Arc::new(pod_proxy::Dialer::new(settings, options.resolve.clone()));
        let client = pod_proxy::Client::new(context.clone(), dial.clone()).with_user_agent(crate::SERVER);
        let way = pod_ws::Way::new(context, dial, crate::SERVER);
        Web { client, way, options: options.clone() }
    }

    /// `method path` of `host` with `headers`, and the answer or the words
    /// of the failure. A `POST` sends the JSON `{}`.
    pub async fn ask(
        &self,
        host: &Host,
        method: &'static str,
        path: &str,
        headers: &[(&str, &str)],
    ) -> Result<Response, String> {
        let body = (method == "POST").then(|| ("application/json", b"{}".to_vec()));
        self.send(host, method, path, headers, body).await
    }

    /// `POST path` of `host` with the plain text `text`.
    pub async fn post_text(&self, host: &Host, path: &str, text: String) -> Result<Response, String> {
        self.send(host, "POST", path, &[], Some(("text/plain", text.into_bytes()))).await
    }

    async fn send(
        &self,
        host: &Host,
        method: &'static str,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<(&str, Vec<u8>)>,
    ) -> Result<Response, String> {
        let url = format!("https://{}{path}", host.authority());
        let mut request =
            Request::new(method, url).trust(self.options.trust.clone()).timeout(self.options.limit).max_body(BODY_MAX);
        for (name, value) in headers {
            request = request.header(name, *value);
        }
        if let Some((kind, bytes)) = body {
            request = request.header("content-type", kind).body(bytes);
        }
        self.client.send(request).await.map_err(|e| e.chain())
    }

    /// `GET path`: the body of a `200`, or the words of why not.
    async fn body(&self, host: &Host, path: &str) -> Result<Response, String> {
        let answer = self.ask(host, "GET", path, &[]).await?;
        match answer.status {
            200 => Ok(answer),
            _ => Err(answered("GET", path, &answer)),
        }
    }

    /// The rows of the documents and the health of `host`.
    pub async fn documents(&self, host: &Host) -> Vec<Row> {
        let mut rows = Vec::new();
        let health = match self.ask(host, "GET", "/health", &[]).await {
            Ok(answer) => {
                match judge(answer.status, &answer.body, host.relay).and_then(|()| fresh(&answer.body, host.relay)) {
                    Ok(()) => Verdict::Pass,
                    Err(reason) => Verdict::Fail(format!("the health judgement says {reason}")),
                }
            }
            Err(why) => Verdict::Fail(why),
        };
        rows.push(row(host, "health", true, health));
        let index = self.body(host, "/llms.txt").await.and_then(|a| index(&a.text()));
        rows.push(row(host, "llms.txt", true, verdict(index)));
        match self.body(host, "/llms-full.txt").await {
            Ok(answer) => {
                let text = answer.text();
                rows.push(row(host, "contract version", true, verdict(version(host.relay, &text))));
                if let Some(list) = closes_of(host.relay) {
                    rows.push(row(host, "close codes", true, verdict(closes(list, &text))));
                }
            }
            Err(why) => {
                rows.push(row(host, "contract version", true, Verdict::Fail(why.clone())));
                if closes_of(host.relay).is_some() {
                    rows.push(row(host, "close codes", true, Verdict::Fail(why)));
                }
            }
        }
        let relays = self.body(host, "/relays.json").await.and_then(|a| relays(host.relay, &a.body));
        rows.push(row(host, "relays.json", true, verdict(relays)));
        rows
    }

    /// The row of the mint of `host`, and its token. A host that mints for
    /// nobody (`503`), or for keys alone (`401`), is not seen.
    pub async fn mint(&self, host: &Host) -> (Row, Option<String>) {
        let Some(scope) = host.scope() else {
            return (row(host, "mint", false, Verdict::NotSeen("the ts relay takes no token".into())), None);
        };
        let answer = match self.ask(host, "POST", ssh::path::MINT, &[]).await {
            Ok(answer) => answer,
            Err(why) => return (row(host, "mint", false, Verdict::Fail(why)), None),
        };
        let (verdict, token) = match answer.status {
            200 => match minted(&answer.body, scope) {
                Ok(token) => (Verdict::Pass, Some(token)),
                Err(why) => (Verdict::Fail(why), None),
            },
            503 => (Verdict::NotSeen("the host mints for nobody (503)".into()), None),
            401 => (Verdict::NotSeen("the host mints for a key alone (401)".into()), None),
            _ => (Verdict::Fail(answered("POST", ssh::path::MINT, &answer)), None),
        };
        (row(host, "mint", false, verdict), token)
    }
}

/// The words of an answer that a case did not want: the status, the first
/// line of the body (the value of a `token` key left out), and the `cf-ray`
/// of a Cloudflare answer, so that the operator finds the request in the
/// logs of the Worker.
pub fn answered(method: &str, path: &str, answer: &Response) -> String {
    let mut words = format!("{method} {path} answered {}", answer.status);
    let text = answer.text();
    let first = pod_core::text::body_line(text.lines().next().unwrap_or_default(), &["token"], 120);
    if !first.is_empty() {
        words.push_str(&format!(": {first}"));
    }
    if let Some(ray) = answer.header_text("cf-ray", 64) {
        words.push_str(&format!(" (cf-ray {ray})"));
    }
    words
}

fn verdict(result: Result<(), String>) -> Verdict {
    match result {
        Ok(()) => Verdict::Pass,
        Err(why) => Verdict::Fail(why),
    }
}

/// `/relays.json` is a JSON object; of the ts and iroh relays, with the
/// service and the contract version of this build.
fn relays(relay: Relay, body: &[u8]) -> Result<(), String> {
    let doc: Value = serde_json::from_slice(body).map_err(|_| "/relays.json is not JSON".to_string())?;
    if !doc.is_object() {
        return Err("/relays.json is not a JSON object".into());
    }
    let service = match relay {
        Relay::Ssh => return Ok(()),
        Relay::Ts => ts::SERVICE,
        Relay::Iroh => iroh::SERVICE,
    };
    if doc["service"] != service {
        return Err(format!("/relays.json names the service {}, not {service}", doc["service"]));
    }
    if doc["version"] != version_of(relay) {
        return Err(format!("/relays.json names the version {}, not {}", doc["version"], version_of(relay)));
    }
    Ok(())
}

/// The token of the answer of a mint, of `scope`.
fn minted(body: &[u8], scope: Scope) -> Result<String, String> {
    let doc: Value = serde_json::from_slice(body).map_err(|_| "the mint answered no JSON".to_string())?;
    let token = doc["token"].as_str().ok_or("the answer of the mint has no token")?;
    let mut parts = token.split('.');
    let (prefix, _, named) = (parts.next(), parts.next(), parts.next());
    if prefix != Some(token::PREFIX) || named != Some(scope.name()) {
        return Err(format!("the mint gave no {} token of the scope {}", token::PREFIX, scope.name()));
    }
    Ok(token.to_string())
}

/// A token of `scope` in the form of the contract, for an hour, with a MAC
/// of zeros, which no secret gives.
pub fn wrong_mac(scope: Scope) -> String {
    let exp = crate::ssh::now_ms() + 3_600_000;
    format!("{}.{exp}.{}.{}", token::PREFIX, scope.name(), "0".repeat(token::MAC_HEX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mint_gives_a_token_of_its_scope_alone() {
        let good = br#"{"token":"ephm1.1.forward.00","scope":"forward"}"#;
        assert_eq!(minted(good, Scope::Forward).as_deref(), Ok("ephm1.1.forward.00"));
        assert!(minted(good, Scope::Iroh).is_err());
        assert!(minted(b"{}", Scope::Forward).is_err());
        assert!(wrong_mac(Scope::Iroh).starts_with("ephm1.") && wrong_mac(Scope::Iroh).contains(".iroh."));
    }

    #[test]
    fn an_answer_that_a_case_did_not_want_says_its_body_and_its_ray() {
        let answer = |body: &[u8], headers: Vec<(String, String)>| Response {
            status: 500,
            reason: "Internal Server Error".into(),
            headers,
            body: body.to_vec(),
            url: String::new(),
        };
        let ray = vec![("cf-ray".to_string(), "8f00aa-IAD".to_string())];
        let words = answered("GET", "/llms.txt", &answer(b"Worker threw exception\nmore", ray));
        assert_eq!(words, "GET /llms.txt answered 500: Worker threw exception (cf-ray 8f00aa-IAD)");
        assert_eq!(answered("POST", "/v1/mint", &answer(b"", Vec::new())), "POST /v1/mint answered 500");
        let secret = answered("POST", "/v1/mint", &answer(br#"{"token":"ephm1.1.forward.ab"}"#, Vec::new()));
        assert!(!secret.contains("ephm1"), "{secret}");
    }
}
