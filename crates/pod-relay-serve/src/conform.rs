//! The conformance harness of the three relays (`podrelay conform`): one
//! run against the hosts that the caller names, each host of one relay (the
//! ssh relay, the Tailscale DERP relay or the iroh relay), a Worker or a
//! middleware. Each case is a named row with a verdict: it passed, it
//! failed with the words of why, or it was not seen with the reason. The
//! run is good only when no row failed and each required row passed.
//!
//! The cases (`web`, `roads`):
//!
//! * each host: the shape of `/health` (the health judgement of the
//!   Workers), `/llms.txt`, `/llms-full.txt` with its contract version, each
//!   close code of its relay, in a table or a list (`doc`), and each route
//!   that the clients use, `/relays.json` with its fields and its limits
//!   (`parts`). A newer contract is no fault: the parts say what holds;
//! * each host of the ssh and iroh relays: its mint, a token that has a
//!   wrong MAC refused, a token of the other scope refused;
//! * each ordered pair of hosts of one relay, a host with itself too: the
//!   token that host A minted opens a session on host B (the first job of
//!   GitHub #312, a Worker and a middleware both ways);
//! * each host of the ssh relay that offers the Split-HTTP transport: the
//!   refusal of a malformed id, and a session of some bytes (`split`);
//! * each host of the ssh relay with a reverse road: a pair that its node
//!   token renews and its connect token does not (`renewal`); a relay with
//!   no renewal is not seen;
//! * each such host: the limits that it says in the `hello` to a node and in the
//!   `ready` to an operator, beside those of `/relays.json` (`said`); a relay that
//!   says none is not seen;
//! * the ts relay: a DERP exchange between two keys, which the run admits
//!   at the origin of the deployment first (`derp`);
//! * the iroh relay: an exchange of datagrams between two endpoints;
//! * a middleware: STUN and QUIC address discovery on its UDP ports.
//!
//! The run connects to the hosts given alone, directly: no proxy, as the
//! UDP of STUN and QUIC address discovery cannot take one.

mod derp;
mod doc;
mod parts;
mod renewal;
mod roads;
mod said;
mod split;
mod web;

use std::sync::Arc;
use std::time::Duration;

use pod_core::Resolve;
use pod_relay_core::contract::facts;
use pod_relay_core::docs::{self, Kind};
use pod_relay_core::middleware::Relay;
use pod_relay_core::token::Scope;
use pod_tls::Trust;
use serde_json::{Value, json};

/// The time limit of each case.
pub const LIMIT: Duration = Duration::from_secs(15);

/// One host of the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    pub relay: Relay,
    /// A host of a deployment of the facts is a Worker or a middleware;
    /// another host is a middleware.
    pub kind: Kind,
    /// The DNS name, as TLS and `Host` give it.
    pub name: String,
    pub port: u16,
}

impl Host {
    /// `NAME` or `NAME:PORT`, as a line and `Host` give it.
    pub fn authority(&self) -> String {
        if self.port == 443 { self.name.clone() } else { format!("{}:{}", self.name, self.port) }
    }

    /// The scope of the token of the relay, if it takes one.
    pub fn scope(&self) -> Option<Scope> {
        match self.relay {
            Relay::Ssh => Some(Scope::Forward),
            Relay::Iroh => Some(Scope::Iroh),
            Relay::Ts => None,
        }
    }
}

/// A host of the command line: `[RELAY=][https://]NAME[:PORT][/]`. With
/// no `RELAY`, the relay is that of the deployment of the facts that has the
/// name, else that of a label of the name (`mw-1.ts.example`).
pub fn host(text: &str) -> Result<Host, String> {
    let (relay, rest) = match text.split_once('=') {
        Some((relay, rest)) => (Some(relay_named(relay)?), rest),
        None => (None, text),
    };
    let bare = rest.strip_prefix("https://").unwrap_or(rest);
    let bare = bare.strip_suffix('/').unwrap_or(bare);
    if bare.is_empty() || bare.contains(['/', '?', '#', '@']) || bare.contains("://") {
        return Err(format!("{text:?} is not a host: give NAME, NAME:PORT or https://NAME[:PORT]"));
    }
    let (name, port) = match bare.rsplit_once(':') {
        Some((name, port)) if !name.contains(':') => {
            (name, port.parse::<u16>().map_err(|_| format!("{text:?}: the port {port:?} is not a number"))?)
        }
        _ => (bare, 443),
    };
    pod_core::names::check_host(name).map_err(|why| format!("{text:?}: {why}"))?;
    let name = name.to_ascii_lowercase();
    let deployments = facts::own();
    let site = docs::site(&deployments, Some(&name));
    let kind = site.as_ref().map_or(Kind::Middleware, |s| s.kind);
    let labelled = || Relay::ALL.into_iter().find(|r| name.split('.').any(|label| label == facts::name(*r)));
    let relay = relay
        .or(site.map(|s| s.relay))
        .or_else(labelled)
        .ok_or_else(|| format!("{text:?}: no relay has this name; give it as ssh=NAME, ts=NAME or iroh=NAME"))?;
    Ok(Host { relay, kind, name, port })
}

fn relay_named(name: &str) -> Result<Relay, String> {
    Relay::ALL
        .into_iter()
        .find(|r| facts::name(*r) == name)
        .ok_or_else(|| format!("{name:?} is not a relay: give ssh, ts or iroh"))
}

/// What a run needs from its caller.
#[derive(Clone)]
pub struct Options {
    /// The addresses of each name: the system resolver with the pins of
    /// the caller.
    pub resolve: Arc<dyn Resolve>,
    pub trust: Trust,
    pub provider: Arc<rustls::crypto::CryptoProvider>,
    /// `HOST:PORT` of a target that sends a line first (an sshd): with it,
    /// a token opens a whole session of the ssh relay; with none, the relay
    /// says that it takes the token, and dials nothing.
    pub target: Option<String>,
    /// The UDP port of STUN, in place of the port of the contract.
    pub stun_port: Option<u16>,
    /// The UDP port of QUIC address discovery, in place of the port of the
    /// contract.
    pub qad_port: Option<u16>,
    /// The time limit of each case.
    pub limit: Duration,
}

/// The verdict of one row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    /// It passed, with a remark.
    Noted(String),
    /// The words of why.
    Fail(String),
    /// The reason that the case did not run.
    NotSeen(String),
}

impl Verdict {
    pub fn word(&self) -> &'static str {
        match self {
            Verdict::Pass | Verdict::Noted(_) => "pass",
            Verdict::Fail(_) => "fail",
            Verdict::NotSeen(_) => "not seen",
        }
    }

    fn words(&self) -> &str {
        match self {
            Verdict::Pass => "",
            Verdict::Fail(why) | Verdict::NotSeen(why) | Verdict::Noted(why) => why,
        }
    }
}

/// One named case of one host, or of a pair of hosts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The authority of the host, or `A -> B` for a pair.
    pub host: String,
    pub relay: Relay,
    pub case: &'static str,
    /// A required row must pass; another row must not fail.
    pub required: bool,
    pub verdict: Verdict,
}

impl Row {
    /// The row is good for the exit code.
    pub fn good(&self) -> bool {
        match self.verdict {
            Verdict::Pass | Verdict::Noted(_) => true,
            Verdict::Fail(_) => false,
            Verdict::NotSeen(_) => !self.required,
        }
    }
}

/// The rows of a run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub rows: Vec<Row>,
}

impl Report {
    /// No row failed and each required row passed.
    pub fn good(&self) -> bool {
        self.rows.iter().all(Row::good)
    }

    /// One line for each row: the verdict, the relay, the host, the case
    /// and the words; then the sum.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for row in &self.rows {
            let need = if row.required { "" } else { " (optional)" };
            let words = row.verdict.words();
            let words = if words.is_empty() { String::new() } else { format!(": {words}") };
            let relay = facts::name(row.relay);
            out.push_str(&format!("{:<8} {relay:<4} {} {}{need}{words}\n", row.verdict.word(), row.host, row.case));
        }
        let count = |word: &str| self.rows.iter().filter(|r| r.verdict.word() == word).count();
        let end = if self.good() { "conform" } else { "do not conform" };
        out.push_str(&format!(
            "{} pass, {} fail, {} not seen: the hosts {end}\n",
            count("pass"),
            count("fail"),
            count("not seen")
        ));
        out
    }

    /// `{"ok", "rows": [{"host", "relay", "case", "required", "verdict",
    /// "words"}]}`.
    pub fn json(&self) -> Value {
        let rows: Vec<Value> = self
            .rows
            .iter()
            .map(|r| {
                json!({
                    "host": r.host,
                    "relay": facts::name(r.relay),
                    "case": r.case,
                    "required": r.required,
                    "verdict": r.verdict.word(),
                    "words": r.verdict.words(),
                })
            })
            .collect();
        json!({ "ok": self.good(), "rows": rows })
    }
}

/// A row of `host`.
fn row(host: &Host, case: &'static str, required: bool, verdict: Verdict) -> Row {
    Row { host: host.authority(), relay: host.relay, case, required, verdict }
}

/// Run each case against `hosts`, in order: the admission of the keys of
/// DERP, the documents and the health of each host, its mint and its
/// refusals, each pair of hosts of one relay, the Split-HTTP transport and the
/// renewal of a pair of the reverse road, then the exchanges and the UDP of
/// each host.
pub async fn run(hosts: &[Host], options: &Options) -> Report {
    let web = web::Web::new(options);
    let admitted = derp::admit_all(&web, hosts).await;
    let mut report = Report::default();
    let mut minted: Vec<(usize, String)> = Vec::new();
    for (n, host) in hosts.iter().enumerate() {
        report.rows.extend(web.documents(host).await);
        let (mint, token) = web.mint(host).await;
        report.rows.push(mint);
        if let Some(token) = token {
            minted.push((n, token));
        }
    }
    for host in hosts {
        let Some(scope) = host.scope() else { continue };
        report.rows.push(roads::refuses(&web, host, &web::wrong_mac(scope), "wrong token refused").await);
        let other = minted.iter().find(|(n, _)| hosts[*n].scope().is_some_and(|s| s != scope));
        report.rows.push(match other {
            Some((_, token)) => roads::refuses(&web, host, token, "wrong scope refused").await,
            None => {
                let why = "no host of the other relay gave a token";
                row(host, "wrong scope refused", false, Verdict::NotSeen(why.into()))
            }
        });
    }
    for (a, token) in &minted {
        for b in hosts.iter().filter(|b| b.relay == hosts[*a].relay) {
            report.rows.push(roads::opens(&web, &hosts[*a], b, token).await);
        }
    }
    let token_of = |host: &Host| {
        let of_its_relay = minted.iter().find(|(n, _)| hosts[*n].relay == host.relay);
        of_its_relay.map(|(_, token)| token.as_str())
    };
    for host in hosts.iter().filter(|h| h.relay == Relay::Ssh) {
        report.rows.push(split::carries(&web, host, token_of(host)).await);
        report.rows.push(renewal::renews(&web, host).await);
        report.rows.push(said::says(&web, host).await);
    }
    for host in hosts {
        let token = token_of(host);
        report.rows.extend(roads::exchange(&web, host, token, &admitted).await);
        report.rows.extend(roads::udp(&web, host).await);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_takes_its_relay_from_the_facts_a_label_or_its_prefix() {
        let worker = host("https://tcp.ssh.relay.ajam.dev/").unwrap();
        assert_eq!((worker.relay, worker.kind, worker.port), (Relay::Ssh, Kind::Worker, 443));
        let labelled = host("mw-1.ts.example:8443").unwrap();
        assert_eq!(
            (labelled.relay, labelled.kind, labelled.authority().as_str()),
            (Relay::Ts, Kind::Middleware, "mw-1.ts.example:8443")
        );
        assert_eq!(host("iroh=Relay.Example").unwrap().relay, Relay::Iroh);
        for bad in ["relay.example", "x=relay.example", "https://a.ts.example/path", "a.ts.example:port", ""] {
            assert!(host(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_required_row_must_pass_and_no_row_may_fail() {
        let at = host("a.ts.example").unwrap();
        let pass = row(&at, "health", true, Verdict::Pass);
        let unseen = |required| row(&at, "STUN", required, Verdict::NotSeen("a Worker has no UDP".into()));
        let failed = row(&at, "mint", false, Verdict::Fail("no".into()));
        assert!(Report { rows: vec![pass.clone(), unseen(false)] }.good());
        assert!(!Report { rows: vec![pass.clone(), unseen(true)] }.good());
        assert!(!Report { rows: vec![pass.clone(), failed] }.good());
        let report = Report { rows: vec![pass, unseen(false)] };
        let text = report.text();
        assert!(text.starts_with("pass     ts   a.ts.example health\n"), "{text}");
        assert!(text.contains("not seen ts   a.ts.example STUN (optional): a Worker has no UDP\n"), "{text}");
        assert!(text.ends_with("1 pass, 0 fail, 1 not seen: the hosts conform\n"), "{text}");
        let doc = report.json();
        assert_eq!((doc["ok"].as_bool(), doc["rows"][1]["verdict"].as_str()), (Some(true), Some("not seen")));
    }
}
