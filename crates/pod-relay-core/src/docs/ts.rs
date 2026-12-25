//! The documents of the Tailscale DERP relay.

use std::fmt::Write as _;

use super::text::{self, row};
use super::{Kind, Live, Site};
use crate::contract::ts::{CLOSES, DERP_PORT, REGION_ID, SUBPROTOCOL, VERSION, WORKER_CLOSES, admit, limits, path};
use crate::middleware::Relay;

/// The URL of DERP over WebSocket on a host.
fn derp(host: &str) -> String {
    format!("wss://{host}{}", path::DERP)
}

/// `/llms.txt`.
pub(super) fn index(site: &Site<'_>, live: &Live<'_>) -> String {
    let h = site.host.as_str();
    let mut out = String::with_capacity(3072);
    let _ = writeln!(out, "# {h} documentation index\n");
    let _ = writeln!(
        out,
        "> The Tailscale DERP relay, contract version {VERSION}. This file is made from the configuration of\n\
         > this host and the `Host` of the request. Open only the pages that your task needs.\n"
    );
    let _ = writeln!(
        out,
        "- [Full document](https://{h}{}): the usage and the protocol, as plain-text Markdown.\n\
         - [Hosts in order](https://{h}{}): the middlewares and the Worker, each with its `wss://HOST{}` URL.\n\
         - [Health](https://{h}{}): the version, the admission limits and the state of each middleware.",
        path::LLMS_FULL,
        path::RELAYS,
        path::DERP,
        path::HEALTH
    );
    if site.kind == Kind::Worker {
        let _ = writeln!(
            out,
            "- [DERP map for stock clients](https://{h}{}): region {REGION_ID} with the middlewares only.\n\
             - [Admit a node key](https://{h}{}): `POST nodekey:<64 hex>` admits a key for {} at most.",
            path::DERP_MAP,
            path::ADMIT,
            text::hours(admit::TTL_MAX_S * 1000)
        );
    }
    out.push_str("\n## Entry points\n\n");
    let _ = writeln!(
        out,
        "- WebSocket DERP clients: `{}` with the WebSocket subprotocol `{SUBPROTOCOL}`. Try the `hosts` of\n  \
         `https://{h}{}` in order.",
        derp(h),
        path::RELAYS
    );
    match site.kind {
        Kind::Middleware => {
            let _ =
                writeln!(out, "- Stock Tailscale clients: `Upgrade: DERP` over TLS on `https://{h}{}`.", path::DERP);
            if let Some(port) = live.stun_port {
                let _ = writeln!(out, "- STUN: UDP `{}:{port}`.", site.name());
            }
        }
        Kind::Worker => {
            let _ = writeln!(
                out,
                "- Stock Tailscale clients: the middlewares only, through the `derpMap` of the tailnet policy\n  \
                 (region {REGION_ID}, `https://{h}{}`). The Cloudflare edge refuses `Upgrade: DERP`.",
                path::DERP_MAP
            );
        }
    }
    let _ = writeln!(
        out,
        "- Admission: admit the key of each node before it connects, for {} at most, renewable:\n  \
         `curl -sS -X POST https://{}{} --data \"$(tailscale status --json | jq -r .Self.PublicKey)\"`.\n",
        text::hours(admit::TTL_MAX_S * 1000),
        site.deployment.origin,
        path::ADMIT
    );
    text::this_host(&mut out, site, live);
    out.push_str("\n## Middlewares (the default route)\n\n");
    text::middlewares(&mut out, site, live, str::to_string);
    out
}

/// `/llms-full.txt`.
pub(super) fn full(site: &Site<'_>, live: &Live<'_>) -> String {
    let h = site.host.as_str();
    let origin = site.deployment.origin.as_str();
    let mut out = String::with_capacity(10 * 1024);
    let _ = writeln!(out, "# {h}: Tailscale DERP relay\n");
    out.push_str("A public DERP relay for each tailnet, in two parts:\n\n");
    let _ = writeln!(
        out,
        "- **Middlewares** (the default route): VPS hosts on their own DNS-only names. Each one serves\n  \
         `Upgrade: DERP` and DERP over WebSocket on {DERP_PORT}, STUN on UDP {}, and `{}` on port 80.\n  \
         Stock Tailscale clients can use them.\n\
         - **The Cloudflare Worker** (the fallback): DERP over WebSocket only. Only a DERP client with\n  \
         WebSocket can use it.\n",
        crate::contract::ts::STUN_PORT,
        path::GENERATE_204
    );
    let _ = writeln!(out, "The contract has the version **{VERSION}**.");
    text::this_host(&mut out, site, live);
    out.push_str("\n## Exact addresses\n\n| What | Address |\n| --- | --- |\n");
    row(&mut out, "Agent documentation index", &format!("https://{h}{}", path::LLMS));
    row(&mut out, "This document", &format!("https://{h}{}", path::LLMS_FULL));
    row(&mut out, "Hosts in order, for WebSocket clients", &format!("https://{h}{}", path::RELAYS));
    row(&mut out, "Health, version, middleware state", &format!("https://{h}{}", path::HEALTH));
    row(&mut out, "DERP over WebSocket", &format!("{} (subprotocol `{SUBPROTOCOL}`)", derp(h)));
    if site.kind == Kind::Middleware {
        row(&mut out, "DERP (stock clients)", &format!("https://{h}{} (`Upgrade: DERP`)", path::DERP));
        if let Some(port) = live.stun_port {
            row(&mut out, "STUN (UDP)", &format!("{}:{port}", site.name()));
        }
    }
    row(&mut out, "Netcheck probes", &format!("https://{h}{}, https://{h}{}", path::PROBE, path::LATENCY_CHECK));
    row(&mut out, "Captive-portal check", &format!("https://{h}{}", path::GENERATE_204));
    row(&mut out, "Tailscale derpMap for stock clients", &format!("https://{origin}{}", path::DERP_MAP));
    row(&mut out, "Admit a node key", &format!("`POST https://{origin}{}`", path::ADMIT));
    row(&mut out, "Look up an admission", &format!("https://{origin}{}?nodekey=nodekey:<64 hex>", path::ADMIT));
    row(&mut out, "Live keys (the middlewares only; bearer)", &format!("https://{origin}{}", path::MIDDLEWARE_KEYS));
    out.push_str("\n## Middlewares (the default route)\n\n");
    text::middlewares(&mut out, site, live, str::to_string);
    text::probe_rule(&mut out, Relay::Ts);
    out.push_str("## Hosts in order (`/relays.json`)\n\n");
    text::order_table(&mut out, &text::order(site, live), derp);
    out.push_str(
        "A WebSocket DERP client tries these hosts in order, and goes to the next host when one fails.\n\
         Each middleware has its own DERP server key. The client learns it in the handshake\n\
         (`FrameServerKey`).\n\n",
    );
    derp_map(&mut out, origin);
    admission(&mut out, origin);
    protocol(&mut out, site.kind == Kind::Middleware);
    out
}

fn derp_map(out: &mut String, origin: &str) {
    out.push_str("## Stock Tailscale clients: the derpMap\n\n");
    let _ = writeln!(
        out,
        "A stock client reaches the middlewares through the `derpMap` of the tailnet policy file.\n\
         `https://{origin}{}` is that map. Its rules:\n\n\
         - One region, `RegionID` {REGION_ID} (900 to 999 are for custom regions), with the middlewares only.\n  \
         The Worker is never a node of the map.\n\
         - Each node repeats `RegionID`. `HostName` is the TLS name. `STUNPort` is {}, `DERPPort` is\n  \
         {DERP_PORT}, `CanPort80` is true.\n\
         - Put it in the policy as `\"derpMap\": <the map>` without `OmitDefaultRegions`, so that the\n  \
         regions of Tailscale stay as the fallback.\n\
         - Admit each node of the tailnet before the policy has the region: a stock client does not leave\n  \
         a home region that refuses its login.\n",
        path::DERP_MAP,
        crate::contract::ts::STUN_PORT
    );
}

fn admission(out: &mut String, origin: &str) {
    out.push_str("## Admission\n\n");
    let ttl = text::hours(admit::TTL_MAX_S * 1000);
    let _ = writeln!(
        out,
        "DERP carries no tailnet identity, only the node key of the client. Each person admits a node key\n\
         for {ttl} at most, on the Worker. The Worker and each middleware use the same list of keys.\n\n\
         ```sh\n\
         curl -sS -X POST https://{origin}{} --data \"$(tailscale status --json | jq -r .Self.PublicKey)\"\n\
         ```\n\n\
         - Request: `POST {}` with the body `nodekey:<64 hex>`, or JSON `{{\"nodeKey\": \"nodekey:<64 hex>\",\n  \
         \"ttl\": <seconds>}}`. The life is {ttl}, or a shorter `ttl` of {} s or more.\n\
         - The body has at most {} bytes. Over {} live keys, a new key gets `503`; a renewal always works.\n\
         - Renew: send the request again before the end. A new node key needs a new admission.\n\
         - Check: `GET {}?nodekey=nodekey:<64 hex>` gives `200` with `expires`, or `404`.\n\
         - The relay refuses the login of a key that is not admitted (`1008 not authorized`). It checks the\n  \
         key at login; it does not close an open connection at the end of the admission.\n\
         - The middlewares get the live keys from `https://{origin}{}` with a bearer token of the operator.\n",
        path::ADMIT,
        path::ADMIT,
        admit::TTL_MIN_S,
        admit::BODY_MAX_BYTES,
        admit::LIVE_KEYS_MAX,
        path::ADMIT,
        path::MIDDLEWARE_KEYS,
    );
}

/// The protocol; with `planned_stop`, the restart frame and the close of a
/// planned stop of a middleware (`crate::stop`), which the Worker does not
/// send.
fn protocol(out: &mut String, planned_stop: bool) {
    out.push_str("## Protocol (DERP over WebSocket)\n\n");
    let _ = writeln!(
        out,
        "1. `GET {}` with `Upgrade: websocket` and `Sec-WebSocket-Protocol: {SUBPROTOCOL}`; the `101` gives\n   \
         `{SUBPROTOCOL}`. With no subprotocol or no upgrade, the answer is `426`.\n\
         2. Each binary WebSocket message carries DERP frames: a 5-byte header (the type, then a big-endian\n   \
         32-bit length) and the body.\n\
         3. The server sends `FrameServerKey`; the client answers `FrameClientInfo`; the server answers\n   \
         `FrameServerInfo`, then sends each `SendPacket` to its key as `RecvPacket`.\n\
         4. The server sends a keepalive frame each {} s.\n",
        path::DERP,
        limits::KEEPALIVE_MS / 1000
    );
    out.push_str("| Code | Reason |\n| --- | --- |\n");
    let of_the_worker = if planned_stop { &[] } else { WORKER_CLOSES };
    for c in CLOSES.iter().chain(of_the_worker) {
        let _ = writeln!(out, "| {} | {} |", c.code, c.reason);
    }
    if planned_stop {
        use crate::stop::{CODE, REASON, derp};
        let _ = writeln!(out, "| {CODE} | {REASON} |");
        let _ = writeln!(
            out,
            "\n{}\nBefore that close, a middleware sends `FrameRestarting`: connect again after {} ms, and try\n\
             for {} ms. The raw form (`Upgrade: DERP`) ends after the frame, with no close code.",
            text::planned_stop(),
            derp::RECONNECT_MS,
            derp::TRY_MS
        );
    }
    let _ = writeln!(
        out,
        "\n## Limits\n\n\
         - A DERP frame has at most {} bytes; a packet has at most {} bytes.\n\
         - {}\n\
         - The Worker has no UDP: no STUN there. The middlewares serve STUN.",
        limits::FRAME_MAX_BYTES,
        limits::PACKET_MAX_BYTES,
        unsent(planned_stop),
    );
}

/// What a slow receiver meets at a middleware or at the Worker.
fn unsent(middleware: bool) -> String {
    if middleware {
        return "A receiver that reads too slowly loses its packets; its connection stays.".to_string();
    }
    format!(
        "A receiver with over {} MiB that it did not get loses its packets; the relay does not queue them.\n  \
         Over {} MiB for all receivers, the relay closes the slowest ones (`1011 relay backpressure`).",
        limits::UNSENT_MAX_BYTES >> 20,
        limits::UNSENT_TOTAL_MAX_BYTES >> 20
    )
}
