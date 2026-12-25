//! The parts that the documents of the three relays share: the line of the
//! host, the order of the hosts, the list of the middlewares, the rule of
//! the probe and the part of the token.

use std::fmt::Write as _;

use super::{Kind, Live, Site};
use crate::contract::TokenUse;
use crate::middleware::{Middleware, Probed, Relay, Settings};
use crate::token;

/// One host in the order of a relay.
pub(super) struct Entry<'a> {
    pub host: &'a str,
    /// The middleware of the list, if the host is one.
    pub of: Option<&'a Middleware>,
    /// `middleware` or `cloudflare`.
    pub kind: &'static str,
    /// The state of a middleware in the plan; `fallback` for a host of the
    /// Worker; `None` with no plan.
    pub state: Option<&'static str>,
    pub probe_ms: Option<u64>,
}

/// The hosts of the relay in order. With a plan: the `preferred`
/// middlewares, the hosts of the deployment, the `slow` middlewares; at
/// the DERP relay its own hosts last (the order of `/relays.json`). With no plan: a middleware that is not in the
/// list (this host) first, then each middleware that serves the road, in
/// the order of the list, then the hosts of the deployment.
pub(super) fn order<'a>(site: &'a Site<'_>, live: &'a Live<'_>) -> Vec<Entry<'a>> {
    let d = site.deployment;
    let own = std::iter::once(d.origin.as_str()).chain(d.hosts.iter().map(String::as_str)).map(|host| Entry {
        host,
        of: None,
        kind: "cloudflare",
        state: live.plan.map(|_| "fallback"),
        probe_ms: None,
    });
    let probed = |p: &Probed<'a>| Entry {
        host: &p.middleware.host,
        of: Some(p.middleware),
        kind: "middleware",
        state: Some(p.state.as_str()),
        probe_ms: p.probe_ms,
    };
    match live.plan {
        Some(plan) => crate::middleware::in_order(plan, own, probed),
        None => {
            // A middleware that the list does not name still serves its
            // own road: a client that asked it tries it first.
            let unlisted = site.kind == Kind::Middleware && !d.middlewares.iter().any(|m| m.host == site.name());
            let me =
                unlisted.then(|| Entry { host: &site.host, of: None, kind: "middleware", state: None, probe_ms: None });
            let listed = d.middlewares.iter().filter(|m| m.serves(site.relay));
            let listed =
                listed.map(|m| Entry { host: &m.host, of: Some(m), kind: "middleware", state: None, probe_ms: None });
            me.into_iter().chain(listed).chain(own).collect()
        }
    }
}

/// The table of the hosts in order: rank, URL, kind, state, probe time.
pub(super) fn order_table(out: &mut String, entries: &[Entry<'_>], url: impl Fn(&str) -> String) {
    out.push_str("| rank | URL | kind | state | probe ms |\n| --- | --- | --- | --- | --- |\n");
    for (rank, e) in entries.iter().enumerate() {
        let probe = e.probe_ms.map_or_else(|| "-".to_string(), |ms| ms.to_string());
        let _ = writeln!(out, "| {rank} | `{}` | {} | {} | {probe} |", url(e.host), e.kind, e.state.unwrap_or("-"));
    }
    out.push('\n');
}

/// The sentence that says which host this is.
pub(super) fn this_host(out: &mut String, site: &Site<'_>, live: &Live<'_>) {
    match site.kind {
        Kind::Worker => out.push_str("This host: the Cloudflare deployment of the relay, the fallback route.\n"),
        Kind::Middleware => {
            let me = site.deployment.middlewares.iter().find(|m| m.host == site.name());
            match me {
                Some(m) => {
                    let _ = writeln!(out, "This host: the middleware `{}`{}, the default route.", m.name, place(m));
                }
                None => out.push_str("This host: a middleware of the relay, the default route.\n"),
            }
        }
    }
    if let Some(server) = live.server {
        let _ = writeln!(out, "The program `{server}` serves this host.");
    }
}

/// ` (region, colo)` of a middleware, or nothing.
fn place(m: &Middleware) -> String {
    let parts: Vec<&str> = [m.region.as_deref(), m.colo.as_deref()].into_iter().flatten().collect();
    if parts.is_empty() { String::new() } else { format!(" ({})", parts.join(", ")) }
}

/// The list of the middlewares of the relay: with a plan, each one with
/// its state as this host sees it; else each one with its place.
pub(super) fn middlewares(out: &mut String, site: &Site<'_>, live: &Live<'_>, url: impl Fn(&str) -> String) {
    let start = out.len();
    match live.plan {
        Some(plan) => {
            out.push_str("The state of each middleware, as the colo of this answer sees it:\n\n");
            for p in &plan.all {
                let m = p.middleware;
                let _ = writeln!(out, "- `{}`: `{}`{}: {}", url(&m.host), m.name, place(m), state(p));
            }
        }
        None => {
            for m in site.deployment.middlewares.iter().filter(|m| m.serves(site.relay)) {
                let me = if m.host == site.name() { " (this host)" } else { "" };
                let _ = writeln!(out, "- `{}`: `{}`{}{me}", url(&m.host), m.name, place(m));
            }
        }
    }
    if out.len() == start || out[start..].ends_with(":\n\n") {
        out.push_str("- None: this relay has no middleware now.\n");
    }
    out.push('\n');
}

/// The state of one middleware in words.
fn state(p: &Probed<'_>) -> String {
    let word = p.state.as_str();
    match (p.reason, p.probe_ms) {
        (Some(reason), _) => format!("**{word}** ({reason})"),
        (None, Some(ms)) => {
            let median = p.probe_median_ms.unwrap_or(ms);
            let probes = if p.samples == 1 { "probe" } else { "probes" };
            format!("**{word}**, {ms} ms (median {median} ms, {} {probes})", p.samples)
        }
        (None, None) => format!("**{word}** (no probe from this colo yet)"),
    }
}

/// The rule of the probe and of the order, from [`Settings::default`]. The
/// Worker of the iroh relay sends one GET for a probe, and the others two.
pub(super) fn probe_rule(out: &mut String, relay: Relay) {
    let (s, road) = (Settings::default(), relay.road());
    let probe = match relay {
        Relay::Iroh => "one time from the colo that\nanswers, with",
        Relay::Ssh | Relay::Ts => "two times, back to back, from the colo that\nanswers, each with",
    };
    let sample = match relay {
        Relay::Iroh => "Its time is the sample, and a failure\nis a failed probe.",
        Relay::Ssh | Relay::Ts => "The faster time is the sample, and a failure of either GET\nis a failed probe.",
    };
    let order = match relay.own_last() {
        true => "then the slow middlewares, then the hosts of the deployment.",
        false => "then the hosts of the deployment, then the slow middlewares.",
    };
    let _ = write!(
        out,
        "A Worker gets `https://HOST/health` of each middleware {probe} a timeout of {} ms. {sample} The\n\
         Worker probes the middleware again after {} s. A healthy middleware gives\n\
         a 200 JSON object, `ok` is not false, `paused` is not true, and the road `{road}` is not false.\n\
         The state follows the minimum of the last {} healthy probe times in {} min. A middleware becomes\n\
         **preferred** under {} ms, and becomes **slow** again only over {} ms. A failed probe makes it\n\
         **down** at once and clears its samples. The order: the preferred middlewares (fastest first),\n\
         {order} A down middleware, and one with no\n\
         probe from this colo yet, is not in the order.\n\n",
        s.timeout_ms,
        s.retry_ms / 1000,
        s.samples,
        s.window_ms / 60_000,
        s.slow_ms,
        s.leave_slow_ms,
    );
}

/// A time of milliseconds as hours and minutes, for example `72 h 5 min`.
pub(super) fn hours(ms: u64) -> String {
    let (h, min) = (ms / 3_600_000, ms / 60_000 % 60);
    if min == 0 { format!("{h} h") } else { format!("{h} h {min} min") }
}

/// The sentence of the close of a planned stop of a middleware
/// (`crate::stop`).
pub(super) fn planned_stop() -> String {
    format!(
        "A middleware closes each session with `{} {}` at a planned stop.\nConnect again once it is back.",
        crate::stop::CODE,
        crate::stop::REASON
    )
}

/// The exact command that mints a token on `host`.
pub(super) fn mint_command(host: &str, mint: &str) -> String {
    format!("curl -sS -X POST \"https://{host}{mint}\" -H \"content-type: application/json\" -d '{{}}'")
}

/// The part of the token of a relay.
pub(super) fn token(out: &mut String, site: &Site<'_>, live: &Live<'_>, use_: &TokenUse) {
    let scope = use_.scope.name();
    let host = if live.mint { site.host.as_str() } else { site.deployment.origin.as_str() };
    if !live.mint {
        let _ = writeln!(out, "- This host mints no token. Mint one at the Worker host `{host}`.");
    }
    let _ = writeln!(
        out,
        "- `POST https://{host}{}` with an empty body (or `{{}}`) answers `{{token, expires, scope}}`.\n  \
         `expires` is the end of the token in milliseconds since the epoch. The scope is `{scope}`.\n\
         - The exact command: `{}`",
        use_.mint,
        mint_command(host, use_.mint)
    );
    let _ = writeln!(
        out,
        "- The token has the form `{}.<expMs>.{scope}.<mac>`. It lives {} at most.\n\
         - A host takes a token until its expiry, and an expiry at most {} ahead of the clock of the host.\n\
         - The Worker and each middleware of this relay hold the same secret of the scope: a token from one\n  \
         host works on each other host of the relay.\n\
         - Send the token as: {}.",
        token::PREFIX,
        hours(token::LIFE_MAX_MS),
        hours(token::AHEAD_MAX_MS),
        use_.forms.iter().map(|f| format!("`{f}`")).collect::<Vec<_>>().join(", "),
    );
}

/// One row of a Markdown table of two cells.
pub(super) fn row(out: &mut String, what: &str, at: &str) {
    let _ = writeln!(out, "| {what} | {at} |");
}
