//! The documents of the iroh relay.

use std::fmt::Write as _;

use super::text::{self, row};
use super::{Kind, Live, Site};
use crate::contract::iroh::{
    CHALLENGE_BYTES, FRAME_MAX_BYTES, NO_SUBPROTOCOL_STATUS, NO_TOKEN_STATUS, QAD_PORT, SUBPROTOCOLS, TOKEN, VERSION,
    path,
};
use crate::middleware::Relay;

/// The relay URL of a host, as an iroh endpoint takes it.
fn relay_url(host: &str) -> String {
    format!("https://{host}")
}

/// `/llms.txt`.
pub(super) fn index(site: &Site<'_>, live: &Live<'_>) -> String {
    let h = site.host.as_str();
    let mut out = String::with_capacity(2048);
    let _ = writeln!(out, "# {h} documentation index\n");
    let _ = writeln!(
        out,
        "> The iroh relay (relay protocol {}), contract version {VERSION}. This file is made from the\n\
         > configuration of this host and the `Host` of the request. Open only the pages that your task needs.\n",
        SUBPROTOCOLS.join(", ")
    );
    let _ = writeln!(
        out,
        "- [Full document](https://{h}{}): the usage and the protocol, as plain-text Markdown.\n\
         - [Relays in order](https://{h}{}): the middlewares and the Worker, each with its relay URL.\n\
         - [Health](https://{h}{}): the version, the roads and the state of each middleware.\n",
        path::LLMS_FULL,
        path::RELAYS,
        path::HEALTH
    );
    out.push_str("## Entry points\n\n");
    let order: Vec<String> = text::order(site, live).iter().map(|e| format!("`{}`", relay_url(e.host))).collect();
    let _ = writeln!(out, "- Relay URLs to give an iroh endpoint, in order: {}.", order.join(", then "));
    let _ = writeln!(
        out,
        "- `{}` answers {NO_TOKEN_STATUS} with no live token of the scope `{}`.",
        path::RELAY,
        TOKEN.scope.name()
    );
    let _ = writeln!(
        out,
        "- Probes: `https://{h}{}` (latency), `https://{h}{}` (captive portal).",
        path::PING,
        path::GENERATE_204
    );
    if let Some(port) = live.qad_port {
        let _ = writeln!(out, "- QUIC address discovery: UDP `{}:{port}`.", site.name());
    }
    out.push('\n');
    text::this_host(&mut out, site, live);
    out.push_str("\n## Token\n\n");
    text::token(&mut out, site, live, &TOKEN);
    out.push_str("\n## Middlewares (the default route)\n\n");
    text::middlewares(&mut out, site, live, relay_url);
    out
}

/// `/llms-full.txt`.
pub(super) fn full(site: &Site<'_>, live: &Live<'_>) -> String {
    let h = site.host.as_str();
    let mut out = String::with_capacity(6 * 1024);
    let _ = writeln!(out, "# {h}: iroh relay\n");
    out.push_str("A public relay for iroh endpoints, in two parts:\n\n");
    let _ = writeln!(
        out,
        "- **Middlewares** (the default route): VPS hosts on their own DNS-only names. Each one serves\n  \
         `{}`, `{}`, `{}`, and QUIC address discovery on UDP {QAD_PORT}.\n\
         - **The Cloudflare Worker** (the fallback): the same relay protocol over WebSocket at `{}`. It has\n  \
         no UDP, so it has no QUIC address discovery.\n",
        path::RELAY,
        path::PING,
        path::GENERATE_204,
        path::RELAY
    );
    let _ = writeln!(out, "The contract has the version **{VERSION}**.");
    text::this_host(&mut out, site, live);
    out.push_str("\n## Exact addresses\n\n| What | Address |\n| --- | --- |\n");
    row(&mut out, "Agent documentation index", &format!("https://{h}{}", path::LLMS));
    row(&mut out, "This document", &format!("https://{h}{}", path::LLMS_FULL));
    row(&mut out, "Relays in order", &format!("https://{h}{}", path::RELAYS));
    row(&mut out, "Health, version, roads, middleware state", &format!("https://{h}{}", path::HEALTH));
    if live.mint {
        row(&mut out, "Mint a token", &format!("`POST https://{h}{}`", path::MINT));
    }
    let subprotocols = SUBPROTOCOLS.map(|s| format!("`{s}`")).join(", ");
    row(&mut out, "Relay (WebSocket)", &format!("wss://{h}{} (subprotocols {subprotocols})", path::RELAY));
    row(&mut out, "Latency probe", &format!("https://{h}{}", path::PING));
    row(&mut out, "Captive-portal check", &format!("https://{h}{} (204)", path::GENERATE_204));
    if let Some(port) = live.qad_port {
        row(&mut out, "QUIC address discovery (UDP)", &format!("{}:{port}", site.name()));
    }
    out.push_str("\n## Use it from iroh\n\nGive the endpoint the relay URLs in this order:\n\n");
    let entries = text::order(site, live);
    for e in &entries {
        let _ = writeln!(out, "1. `{}` ({})", relay_url(e.host), e.kind);
    }
    out.push_str("\nEach relay URL needs a token of the scope `iroh`:\n\n");
    text::token(&mut out, site, live, &TOKEN);
    let _ = writeln!(
        out,
        "- With no live token, a token of another scope, or an expired token, `{}` answers **{NO_TOKEN_STATUS}**\n  \
         before the upgrade. Mint a new token before `expires`.\n",
        path::RELAY
    );
    out.push_str("## Middlewares (the default route)\n\n");
    text::middlewares(&mut out, site, live, relay_url);
    text::probe_rule(&mut out, Relay::Iroh.road());
    out.push_str("## Relays in order (`/relays.json`)\n\n");
    text::order_table(&mut out, &entries, relay_url);
    protocol(&mut out, site);
    out
}

fn protocol(out: &mut String, site: &Site<'_>) {
    out.push_str("## Protocol\n\n");
    let _ = writeln!(
        out,
        "- `GET {}` with `Upgrade: websocket`. The client offers {} in `Sec-WebSocket-Protocol`, and\n  \
         the relay takes the newest. With none of them, the answer is **{NO_SUBPROTOCOL_STATUS}**.\n\
         - Handshake: the relay sends a challenge of {CHALLENGE_BYTES} bytes; the client signs a key that it\n  \
         derives from it with its endpoint key; the relay verifies the signature.\n\
         - A frame has at most {FRAME_MAX_BYTES} bytes. A larger frame, or a frame that a client must not\n  \
         send, closes the connection of that client.\n\
         - The relay does not decrypt the datagrams. It sends the bytes to the endpoint that they name.\n",
        path::RELAY,
        SUBPROTOCOLS.map(|s| format!("`{s}`")).join(", "),
    );
    out.push_str("## Limits\n\n");
    match site.kind {
        Kind::Worker => {
            out.push_str("- This host has no QUIC address discovery. A middleware serves it.\n");
        }
        Kind::Middleware => {
            let _ = writeln!(out, "- The middlewares serve QUIC address discovery on UDP {QAD_PORT}.");
            let _ = writeln!(out, "- {}", text::planned_stop().replace('\n', "\n  "));
        }
    }
    let _ = writeln!(
        out,
        "- A token has the scope `{}` and lives {} at most.",
        TOKEN.scope.name(),
        text::hours(crate::token::LIFE_MAX_MS)
    );
}
