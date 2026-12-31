//! The documents of the ssh relay: the WebSocket to TCP relay.

use std::fmt::Write as _;

use super::text::{self, row};
use super::{Kind, Live, Site};
use crate::contract::Close;
use crate::contract::ssh::SESSION_HEADER;
use crate::contract::ssh::{FORWARD_CLOSES, NO_BYTE_CAP, PROTOCOL, REVERSE_BYTES, REVERSE_CLOSES, REVERSE_QUEUE};
use crate::contract::ssh::{TOKEN, TOKEN_HEADER, UNPUBLISHED_SESSION_BYTES, VERSION, flow, options, path, reverse};
use crate::ssh::asked;

/// The URL of the forward road of a host.
fn connect(host: &str) -> String {
    format!("wss://{host}/connect/{{host}}/{{port}}")
}

fn renewal(out: &mut String) {
    let _ = writeln!(
        out,
        "\nSet RELAY to the relay URL, NAME to the pair name and TOKEN to the node or stop token. Send the token in the {TOKEN_HEADER} header or in ?token=.\n\n```sh\ncurl -X POST -H \"{TOKEN_HEADER}: $TOKEN\" \"$RELAY/v1/renew/$NAME\"\n```"
    );
}

/// `/llms.txt`.
pub(super) fn index(site: &Site<'_>, live: &Live<'_>) -> String {
    let h = site.host.as_str();
    let mut out = String::with_capacity(4096);
    let _ = writeln!(out, "# {h} documentation index\n");
    let _ = writeln!(
        out,
        "> The ssh relay: a WebSocket to TCP relay, contract version {VERSION}. This file is made from the\n\
         > configuration of this host and the `Host` of the request. Open only the pages that your task needs.\n"
    );
    let _ = writeln!(
        out,
        "- [Full document](https://{h}{}): the roads, the token, the close codes and the limits, as plain-text Markdown.\n\
         - [Hosts in order](https://{h}{}): the pool, the middlewares and the limits, as JSON.\n\
         - [Health](https://{h}{}): the version, the roads and the state of each middleware.\n\
         - [Diagnostics](https://{h}{}): the edge and the relay.\n",
        path::LLMS_FULL,
        path::RELAYS,
        path::HEALTH,
        path::TRACE
    );
    out.push_str("## Entry points\n\n");
    let _ = writeln!(
        out,
        "- Forward: `{}`: raw TCP bytes in binary WebSocket frames, with a token of the scope `{}`.",
        connect(h),
        TOKEN.scope.name()
    );
    if live.reverse {
        let _ = writeln!(
            out,
            "- Reverse node: `wss://{h}/v1/node/{{name}}`.\n\
             - Reverse operator: `wss://{h}/v1/connect/{{name}}`.\n\
             - Reverse status: `https://{h}/v1/status/{{name}}`.\n\
             - A pair made by an agent: `POST https://{h}{}` answers `{{name, node_token, connect_token, stop_token, expires}}`.",
            path::PAIR
        );
        renewal(&mut out);
    } else {
        let _ =
            writeln!(out, "- The reverse road is not on this host. Use the Worker host `{}`.", site.deployment.origin);
    }
    out.push('\n');
    text::this_host(&mut out, site, live);
    out.push_str("\n## Middlewares (the default route)\n\n");
    text::middlewares(&mut out, site, live, connect);
    out.push_str("## Token\n\n");
    text::token(&mut out, site, live, &TOKEN);
    out
}

/// `/llms-full.txt`.
pub(super) fn full(site: &Site<'_>, live: &Live<'_>) -> String {
    let h = site.host.as_str();
    let mut out = String::with_capacity(16 * 1024);
    let _ = writeln!(out, "# {h}: WebSocket to TCP relay\n");
    out.push_str("A WebSocket to TCP relay: binary WebSocket frames carry the raw TCP stream in each direction.\n");
    let _ = writeln!(out, "The contract has the version **{VERSION}** and the protocol `{PROTOCOL}`.");
    text::this_host(&mut out, site, live);
    out.push('\n');
    addresses(&mut out, site, live);
    forward(&mut out, h, site.kind);
    out.push_str("## Getting a token\n\n");
    text::token(&mut out, site, live, &TOKEN);
    out.push_str(
        "- The relay checks the token at each WebSocket upgrade, not at each frame.\n\
         - A `403` that names the target is the policy of the relay: a new token does not change it.\n\n",
    );
    if live.reverse {
        reverse_road(&mut out, h);
        renewal(&mut out);
        out.push('\n');
    }
    out.push_str("## Hosts in order (`/relays.json`)\n\n");
    let entries = text::order(site, live);
    text::order_table(&mut out, &entries, |host| format!("wss://{host}/connect/..."));
    out.push_str(
        "A client tries the hosts in this order. It goes to the next host when one refuses the upgrade,\n\
         does not answer in time, or closes `1011` before its first byte.\n\n",
    );
    out.push_str("## Middlewares (the default route)\n\n");
    out.push_str(
        "A middleware is a VPS that serves the forward road of this relay (`/connect/...`, `/v1/mint`,\n\
         `/health`, with the same limits and close codes) on its own DNS-only name, with its own TLS.\n\
         The middlewares are the default route; the Cloudflare deployment is the fallback.\n\n",
    );
    text::middlewares(&mut out, site, live, connect);
    text::probe_rule(&mut out, crate::middleware::Relay::Ssh);
    let planned_stop = site.kind == Kind::Middleware;
    closes(&mut out, "Forward close codes", FORWARD_CLOSES, false, planned_stop);
    out.push_str(
        "Before `101`, a refusal is plain HTTP: `400` bad target, `403` token or policy, `426` no upgrade,\n\
         `429` brake, `502` target not reachable, `503` paused or not configured.\n\n",
    );
    flow_part(&mut out, site.kind);
    if live.reverse {
        closes(&mut out, "Reverse close codes", REVERSE_CLOSES, true, planned_stop);
        let _ = writeln!(
            out,
            "A node `close` arrives as `1000` and a node `reject` as `1011`, each with the reason of the node,\n\
             cut to {} characters and {} UTF-8 bytes.\n",
            reverse::CLOSE_REASON_MAX_CHARS,
            reverse::CLOSE_REASON_MAX_BYTES
        );
    }
    protocol(&mut out, live);
    limits(&mut out, live);
    out
}

fn addresses(out: &mut String, site: &Site<'_>, live: &Live<'_>) {
    let h = site.host.as_str();
    out.push_str("## Exact addresses\n\n| What | Address |\n| --- | --- |\n");
    row(out, "Agent documentation index", &format!("https://{h}{}", path::LLMS));
    row(out, "This document", &format!("https://{h}{}", path::LLMS_FULL));
    row(out, "Hosts in order, middlewares and limits", &format!("https://{h}{}", path::RELAYS));
    row(out, "Health and roads", &format!("https://{h}{}", path::HEALTH));
    row(out, "Diagnostics", &format!("https://{h}{}", path::TRACE));
    if live.mint {
        row(out, "Mint a token", &format!("`POST https://{h}{}`", path::MINT));
    }
    row(out, "Any target (WebSocket)", &format!("wss://{h}/connect/<host>/<port>"));
    row(out, "Any target, token in the path", &format!("wss://{h}/t/<token>/connect/<host>/<port>"));
    if live.reverse {
        row(out, "Reverse node (WebSocket)", &format!("wss://{h}/v1/node/<name>"));
        row(out, "Reverse operator (WebSocket)", &format!("wss://{h}/v1/connect/<name>"));
        row(out, "Reverse status", &format!("https://{h}/v1/status/<name>"));
        row(out, "Stop a node", &format!("`POST https://{h}/v1/stop/<name>`"));
        row(out, "Renew a pair", &format!("`POST https://{h}/v1/renew/<name>`"));
        row(out, "Make a pair", &format!("`POST https://{h}{}`", path::PAIR));
    }
    out.push('\n');
}

/// The road, with the options that a host of `kind` offers
/// (`contract::ssh::options`).
fn forward(out: &mut String, h: &str, kind: Kind) {
    let offers = |option: options::Offer| match kind {
        Kind::Worker => option.worker,
        Kind::Middleware => option.middleware,
    };
    out.push_str("## Forward transport (generic TCP)\n\n");
    let _ = writeln!(
        out,
        "Open a WebSocket to `wss://{h}/connect/<public-host>/<port>` with the forward token in\n\
         `{TOKEN_HEADER}`. A web page cannot set a header: it sends the token as `?token=`. Each origin\n\
         can use the road, as the token is the credential. The relay writes the binary frames to the TCP socket of the target in order; the\n\
         bytes of the target come back as binary frames. A target can use any TCP protocol. The relay\n\
         answers `400` with `port {} is blocked` on each road before it resolves the name.\n",
        flow::DENIED_PORT
    );
    if offers(options::END) {
        let _ = writeln!(
            out,
            "The end of one side: after the Close of a client the bytes of the target still come. A web page\n\
             can read nothing after its own Close, so it asks for `?end=frame`. This host then sends the text\n\
             frame `{}` first. The text frame `{}` of the client\n\
             ends its side: the target reads the end of the stream after the bytes before it, and its answer\n\
             still comes, until the target closes (`1000 target closed`). Bytes after it close `1003 {}`.\n\
             `/relays.json` of a host with this option has `forward.end` with the value `frame`. A host\n\
             without it ignores the query and sends no such frame: do not send the end frame then.\n",
            asked::end_frame::HELLO,
            asked::end_frame::END,
            asked::end_frame::AFTER_END,
        );
    } else {
        out.push_str(
            "The end of one side: after the Close of a client the bytes of the target still come. This host does\n\
             not offer `?end=frame`: `/relays.json` has no `forward.end`. A close of its write side to the target\n\
             closes the read side too. A web page that needs the answer after its end uses a middleware.\n\n",
        );
    }
    if offers(options::TAKEN) {
        let hello = asked::asked("/connect/h/22?taken=frame").and_then(|a| a.hello(asked::taken::WINDOW));
        let _ = writeln!(
            out,
            "The window of an upload: a WebSocket cannot tell a client to wait. A client that asks for\n\
             `?taken=frame` gets the window N in bytes in the header `{}` of the `101`, and in one hello for\n\
             all options, such as\n\
             `{}`. The text frame `{}` counts all\n\
             payload bytes from the start that the connection of this host to the target took. It says nothing\n\
             of the program of the target. Keep the bytes sent and not counted at N or less, and read the\n\
             socket while you wait. Less than {} bytes can stay uncounted. `/relays.json` of a host with this option has\n\
             `forward.taken` with the value `frame`. A host without it ignores the query and sends no such frame.\n",
            asked::taken::HEADER,
            hello.unwrap_or_default(),
            asked::taken::text(98_304),
            asked::taken::LEAST,
        );
    }
}

fn reverse_road(out: &mut String, h: &str) {
    out.push_str("## Reverse transport (outbound-only nodes)\n\n");
    let _ = writeln!(
        out,
        "`/v1/node/<name>` takes the persistent outbound WebSocket of a node. `/v1/connect/<name>` takes\n\
         the raw-byte session of an operator. `GET /v1/status/<name>` gives the presence, and\n\
         `POST /v1/stop/<name>` stops a node and its sessions. Send a token of the reverse road as\n\
         `{TOKEN_HEADER}` or `?token=`.\n\n\
         An agent makes a pair with `POST https://{h}{}` and an empty body. The answer is\n\
         `{{name, node_token, connect_token, stop_token, expires}}`; a pair lives {} at most. The agent\n\
         keeps `node_token` and gives `connect_token` to its operator on a channel that it trusts.\n\n\
         The body can also be a JSON object with `location_hint`, a wish for the place of the pair: `wnam`,\n\
         `enam`, `sam`, `weur`, `eeur`, `apac`, `oc`, `afr` or `me`. A relay ignores a value that it does not\n\
         know, and a relay of one place ignores each one. The answer can have `location_hint`, the hint that\n\
         the relay applied, and `edge_colo`, the edge that answered. A pair keeps its place for its life.\n",
        path::PAIR,
        text::hours(reverse::PAIR_LIFE_MS)
    );
    let _ = writeln!(
        out,
        "`POST /v1/renew/<name>` with the node token or the stop token renews a pair. The answer is\n\
         `{{name, expires}}`: the pair ends {} from then, never earlier than before, and keeps its three\n\
         tokens. The connect token gets `403`. A pair that ended gets `403` too: make a new one.\n\n\
         One node socket holds a name. A second one gets `409`, with the age of the first one in seconds\n\
         in `{}`. With `/v1/node/<name>?{}`, the relay closes the older socket\n\
         `{} {}` and takes the new one at once; the operators of the older node get `1011 node\n\
         disconnected`. A second replacement of a name in {} s gets `429` with `Retry-After`. A node asks\n\
         for a replacement only when the older socket was its own.\n",
        text::hours(reverse::PAIR_LIFE_MS),
        reverse::NODE_AGE_HEADER,
        reverse::REPLACE,
        reverse::REPLACED.code,
        reverse::REPLACED.reason,
        reverse::REPLACE_EVERY_MS / 1000,
    );
    let _ = writeln!(
        out,
        "The node gets the JSON control messages `hello`, `open {{id}}` and `close {{id}}`. It answers\n\
         `ready {{id}}` or `reject {{id,reason}}` in {} s. Each binary frame of a node starts with the {}\n\
         lowercase hex characters of the session id, then at most {} bytes of payload ({} bytes in all).\n\
         A control frame of a node has at most {} bytes. The operator leg has no framing: it gets text\n\
         control frames and sends binary frames of at most {} bytes. `limits.{REVERSE_BYTES}`\n\
         of `/relays.json` is the cap of a session, in the two directions together. Where a relay does not\n\
         give it, a session can end at {} MiB (`1009 session byte cap`). `limits.{REVERSE_QUEUE}` is the\n\
         bytes that can wait for one slow receiver, {} MiB where a relay does not give it. Over it, the\n\
         relay closes the slow operator `1011 relay backpressure`, and not the node. The node is one\n\
         receiver: its sessions share its queue.\n\n\
         The `hello` to a node and the `ready` to an operator can have the same two limits as `{}` and\n\
         `{}`, and the `101` of `/connect/` can have the cap of its session in `{SESSION_HEADER}`. A client\n\
         takes them before `/relays.json`, and reads a value that is no whole number over 0 as none. A relay\n\
         that does not give them serves each client as before.\n",
        reverse::OPEN_TIMEOUT_S,
        reverse::SESSION_ID_LEN,
        reverse::NODE_PAYLOAD_MAX,
        reverse::NODE_FRAME_MAX,
        reverse::CONTROL_FRAME_MAX,
        reverse::OPERATOR_PAYLOAD_MAX,
        UNPUBLISHED_SESSION_BYTES >> 20,
        reverse::BACKPRESSURE_BYTES >> 20,
        reverse::QUEUE_MEMBER,
        reverse::SESSION_MEMBER,
    );
}

/// A table of closes; `side` adds the column of the leg that gets it, and
/// `planned_stop` the close of a planned stop of a middleware
/// (`crate::stop`), which the Worker does not have.
fn closes(out: &mut String, title: &str, list: &[Close], side: bool, planned_stop: bool) {
    let _ = writeln!(out, "## {title} (version {VERSION})\n");
    if !side {
        out.push_str("A reason in angle brackets holds the text of the runtime or of the target.\n\n");
    }
    if side {
        out.push_str("| Code | Reason | Observed by |\n| --- | --- | --- |\n");
    } else {
        out.push_str("| Code | Reason |\n| --- | --- |\n");
    }
    let stop = Close { code: crate::stop::CODE, reason: crate::stop::REASON, side: "either" };
    for c in list.iter().chain(planned_stop.then_some(&stop)) {
        match side {
            true => _ = writeln!(out, "| {} | {} | {} |", c.code, c.reason, c.side),
            false => _ = writeln!(out, "| {} | {} |", c.code, c.reason),
        }
    }
    if planned_stop && side {
        let _ = writeln!(out, "| 1011 | {} | operator |", reverse::NODE_SESSION_CAP);
    }
    out.push('\n');
    if planned_stop {
        let _ = writeln!(out, "{}\n", text::planned_stop());
    }
}

fn flow_part(out: &mut String, kind: Kind) {
    if kind == Kind::Middleware {
        let _ = writeln!(
            out,
            "Flow control: this host holds no queue for a session. A slow client stops the read of the target,\n\
             and a slow target stops the read of the client. After the Close of a client, the relay reads the\n\
             target until it is silent for {} s.\n",
            flow::HALF_CLOSE_IDLE_MS / 1000,
        );
        return;
    }
    let _ = writeln!(
        out,
        "Flow control: over {} MiB in the queue to the client, the relay stops the read of the target, and\n\
         reads it again under {} MiB. A write to the target has at most {} KiB. Over {} MiB in the queue to\n\
         the client, or {} MiB in the queue to the target, the relay closes `1013`. A client that reads nothing for {} s over the pause closes `1013 client\n\
         receive stalled`. After the Close of a client, the relay reads the target until it is silent for\n\
         {} s.\n",
        flow::PAUSE_BYTES >> 20,
        flow::RESUME_BYTES >> 20,
        flow::TARGET_WRITE_MAX >> 10,
        flow::BACKLOG_MAX_BYTES >> 20,
        flow::TARGET_BACKLOG_MAX_BYTES >> 20,
        flow::STALL_MS / 1000,
        flow::HALF_CLOSE_IDLE_MS / 1000,
    );
}

fn protocol(out: &mut String, live: &Live<'_>) {
    out.push_str("## Protocol (for other clients)\n\n");
    let _ = writeln!(
        out,
        "1. `GET <address>` with `Upgrade: websocket`; no subprotocol.\n\
         2. After `101`, **binary** frames carry the raw TCP bytes in each direction.\n\
         3. The relay dials the target before the upgrade (timeout {} ms), so a dead target gives a plain\n   \
         HTTP `502`.\n\
         4. `?precheck=<ms>` waits for the first bytes of the target before the upgrade, at most {} ms.\n\
         5. Send a zero-length frame each {} s to keep a quiet session. A client ignores an empty frame.\n\
         6. After `101`, a failure closes the WebSocket with a reason (the tables above).\n",
        live.limits.connect_timeout_ms,
        flow::PRECHECK_MAX_MS,
        flow::KEEPALIVE_MS / 1000,
    );
}

/// The end of a session by its age, and by its bytes where `cap` is one.
fn ends(minutes: u64, cap: u64) -> String {
    if cap >= NO_BYTE_CAP {
        return format!("- A session ends after {minutes} min (`1001 session time cap`). It has no cap of bytes.");
    }
    format!(
        "- A session ends after {minutes} min (`1001 session time cap`) or {} MiB in the two directions together\n  \
         (`1009 session byte cap`).",
        cap >> 20
    )
}

/// The limits in force, as each host publishes them.
fn limits(out: &mut String, live: &Live<'_>) {
    let l = live.limits.published();
    let named: Vec<String> = l.named().into_iter().chain(l.reverse()).map(|(k, v)| format!("`{k}` {v}")).collect();
    out.push_str("## Limits\n\n");
    let _ = writeln!(
        out,
        "- TCP only; no UDP on the forward road.\n\
         - No payload in either direction for {} ms closes `1001 idle timeout`. A keepalive frame does not\n  \
         count as payload.\n\
         {}\n\
         - A frame of a client has at most {} bytes.\n\
         - `/relays.json` gives the limits as `limits`: {}.\n\
         - A limit of bytes of {NO_BYTE_CAP} or more is no cap.",
        l.idle_timeout_ms,
        ends(l.max_session_ms / 60_000, l.max_session_bytes),
        l.max_frame_bytes,
        named.join(", "),
    );
}
