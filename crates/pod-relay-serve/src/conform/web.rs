//! The cases of HTTPS of each host: `/health`, the documents, `/relays.json`
//! and the mint, with the HTTPS client of `pod-proxy`.

use std::sync::Arc;

use pod_proxy::client::Request;
use pod_proxy::http::Response;
use pod_proxy::{ProxyChoice, Settings};
use pod_relay_core::contract::{Close, iroh, ssh, ts};
use pod_relay_core::middleware::{Relay, judge};
use pod_relay_core::token::{self, Scope};
use serde_json::Value;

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
    /// of the failure.
    pub async fn ask(
        &self,
        host: &Host,
        method: &'static str,
        path: &str,
        headers: &[(&str, &str)],
    ) -> Result<Response, String> {
        let url = format!("https://{}{path}", host.authority());
        let mut request =
            Request::new(method, url).trust(self.options.trust.clone()).timeout(self.options.limit).max_body(BODY_MAX);
        for (name, value) in headers {
            request = request.header(name, *value);
        }
        if method == "POST" {
            request = request.json("{}");
        }
        self.client.send(request).await.map_err(|e| e.chain())
    }

    /// `GET path`: the body of a `200`, or the words of why not.
    async fn body(&self, host: &Host, path: &str) -> Result<Response, String> {
        let answer = self.ask(host, "GET", path, &[]).await?;
        match answer.status {
            200 => Ok(answer),
            status => Err(format!("GET {path} answered {status}")),
        }
    }

    /// The rows of the documents and the health of `host`.
    pub async fn documents(&self, host: &Host) -> Vec<Row> {
        let mut rows = Vec::new();
        let health = match self.ask(host, "GET", "/health", &[]).await {
            Ok(answer) => match judge(answer.status, &answer.body, host.relay) {
                Ok(()) => Verdict::Pass,
                Err(reason) => Verdict::Fail(format!("the health judgement says {reason}")),
            },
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
            status => (Verdict::Fail(format!("POST {} answered {status}", ssh::path::MINT)), None),
        };
        (row(host, "mint", false, verdict), token)
    }
}

fn verdict(result: Result<(), String>) -> Verdict {
    match result {
        Ok(()) => Verdict::Pass,
        Err(why) => Verdict::Fail(why),
    }
}

/// An index of Markdown: its first line is a title.
fn index(text: &str) -> Result<(), String> {
    match text.lines().next() {
        Some(line) if line.starts_with("# ") => Ok(()),
        _ => Err("/llms.txt does not start with a title line".into()),
    }
}

/// The contract version of `relay` in this build.
pub fn version_of(relay: Relay) -> &'static str {
    match relay {
        Relay::Ssh => ssh::VERSION,
        Relay::Ts => ts::VERSION,
        Relay::Iroh => iroh::VERSION,
    }
}

/// The document names the contract version of this build.
fn version(relay: Relay, text: &str) -> Result<(), String> {
    let want = version_of(relay);
    if text.contains(&format!("**{want}**")) {
        return Ok(());
    }
    Err(format!("/llms-full.txt does not name the contract version {want} of this build"))
}

/// The closes of the contract of `relay`, where it has a table.
fn closes_of(relay: Relay) -> Option<&'static [Close]> {
    match relay {
        Relay::Ssh => Some(ssh::FORWARD_CLOSES),
        Relay::Ts => Some(ts::CLOSES),
        Relay::Iroh => None,
    }
}

/// Each close of `list` is a row of a table of the document.
fn closes(list: &[Close], text: &str) -> Result<(), String> {
    let missing: Vec<String> = list
        .iter()
        .filter(|c| !text.contains(&format!("| {} | {} |", c.code, c.reason)))
        .map(|c| format!("{} {}", c.code, c.reason))
        .collect();
    match missing.first() {
        None => Ok(()),
        Some(first) => {
            Err(format!("{} close code(s) of the contract are not in the document, the first: {first}", missing.len()))
        }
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
    fn the_document_of_the_model_has_the_version_and_each_close() {
        let all = pod_relay_core::contract::facts::own();
        for relay in Relay::ALL {
            let site = pod_relay_core::docs::site_on(&all, Some("a.test"), &[relay]).unwrap();
            let live = pod_relay_core::docs::Live::default();
            let full = pod_relay_core::docs::files(&site, &live).full;
            assert_eq!(version(relay, &full), Ok(()), "{relay:?}");
            if let Some(list) = closes_of(relay) {
                assert_eq!(closes(list, &full), Ok(()), "{relay:?}");
                let cut = full.replace("| 1003 |", "| 1002 |");
                assert!(closes(list, &cut).is_err(), "{relay:?}");
            }
            assert!(version(relay, &full.replace(version_of(relay), "0")).is_err());
        }
    }

    #[test]
    fn a_mint_gives_a_token_of_its_scope_alone() {
        let good = br#"{"token":"ephm1.1.forward.00","scope":"forward"}"#;
        assert_eq!(minted(good, Scope::Forward).as_deref(), Ok("ephm1.1.forward.00"));
        assert!(minted(good, Scope::Iroh).is_err());
        assert!(minted(b"{}", Scope::Forward).is_err());
        assert!(wrong_mac(Scope::Iroh).starts_with("ephm1.") && wrong_mac(Scope::Iroh).contains(".iroh."));
    }
}
