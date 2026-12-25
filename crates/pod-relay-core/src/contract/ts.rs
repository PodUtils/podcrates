//! The contract of the Tailscale DERP relay: DERP over WebSocket on
//! `tcp.ts.relay.ajam.dev` and real DERP and STUN on each middleware, at the
//! version [`VERSION`] of its `llms-full.txt`.

use serde_json::{Value, json};

use super::{Close, closes_json};
use crate::middleware::shape;

/// The version of the contract that these constants give.
pub const VERSION: &str = "2026-12-25-r1";

/// The WebSocket subprotocol of DERP.
pub const SUBPROTOCOL: &str = "derp";

/// The `service` of the relay's `/relays.json`.
pub const SERVICE: &str = "tailscale-relay";
/// The `protocol` of the relay's `/relays.json`: DERP frames in binary
/// WebSocket messages.
pub const PROTOCOL: &str = "derp-over-websocket";

/// The paths of a host.
pub mod path {
    /// DERP over WebSocket.
    pub const DERP: &str = "/derp";
    /// The hosts in order, for a WebSocket client.
    pub const RELAYS: &str = "/relays.json";
    /// The DERP map of the middlewares, for a stock client.
    pub const DERP_MAP: &str = "/derpmap.json";
    pub const HEALTH: &str = "/health";
    /// `POST nodekey:<64 hex>`: admit a node key; `GET ?nodekey=`: look it up.
    pub const ADMIT: &str = "/v1/admit";
    /// The live keys, for a middleware of the operator (a bearer).
    pub const MIDDLEWARE_KEYS: &str = "/v1/middleware/derp-keys";
    pub const PROBE: &str = "/derp/probe";
    pub const LATENCY_CHECK: &str = "/derp/latency-check";
    pub const GENERATE_204: &str = "/generate_204";
    pub const BOOTSTRAP_DNS: &str = "/bootstrap-dns";
    pub const LLMS: &str = "/llms.txt";
    pub const LLMS_FULL: &str = "/llms-full.txt";
}

/// The region of the middlewares in the DERP map.
pub const REGION_ID: u16 = shape::DERP_REGION_ID;
/// The port of DERP on a middleware.
pub const DERP_PORT: u16 = shape::DERP_PORT;
/// The STUN port of a middleware.
pub const STUN_PORT: u16 = shape::STUN_PORT;

/// The admission of a node key.
pub mod admit {
    /// The longest life of an admission.
    pub const TTL_MAX_S: u64 = 259_200;
    /// The shortest `ttl` that a request can give.
    pub const TTL_MIN_S: u64 = 120;
    /// The most live keys; a new key over this gets `503`.
    pub const LIVE_KEYS_MAX: u64 = 2000;
    /// The largest body of a request.
    pub const BODY_MAX_BYTES: u64 = 1024;
}

/// The limits of DERP over WebSocket.
pub mod limits {
    /// The largest DERP frame.
    pub const FRAME_MAX_BYTES: u64 = 1024 * 1024;
    /// The largest packet.
    pub const PACKET_MAX_BYTES: u64 = 64 * 1024;
    /// At the Worker, a receiver with more unsent bytes than this gets its
    /// packets dropped.
    pub const UNSENT_MAX_BYTES: u64 = 2 * 1024 * 1024;
    /// At the Worker, the slowest receivers are closed when the unsent bytes
    /// of all of them pass this.
    pub const UNSENT_TOTAL_MAX_BYTES: u64 = 32 * 1024 * 1024;
    /// The time between two keepalive frames of the server.
    pub const KEEPALIVE_MS: u64 = 60_000;
}

/// Each Close of DERP over WebSocket.
pub const CLOSES: &[Close] = &[
    Close { code: 1008, reason: "not authorized", side: "client" },
    Close { code: 1008, reason: "bad client info", side: "client" },
    Close { code: 1008, reason: "duplicate login", side: "client" },
    Close { code: 1008, reason: "mesh not supported", side: "client" },
    Close { code: 1009, reason: "frame too large", side: "client" },
    Close { code: 1003, reason: "binary frames only", side: "client" },
];

/// Each Close that the Worker sends beside [`CLOSES`]; a middleware drops
/// packets and closes nobody for them.
pub const WORKER_CLOSES: &[Close] = &[Close { code: 1011, reason: "relay backpressure", side: "client" }];

/// The contract of the DERP relay as JSON.
pub fn json() -> Value {
    json!({
        "version": VERSION,
        "subprotocol": SUBPROTOCOL,
        "paths": {
            "derp": path::DERP,
            "relays": path::RELAYS,
            "derp_map": path::DERP_MAP,
            "health": path::HEALTH,
            "admit": path::ADMIT,
            "middleware_keys": path::MIDDLEWARE_KEYS,
            "probe": path::PROBE,
            "latency_check": path::LATENCY_CHECK,
            "generate_204": path::GENERATE_204,
            "bootstrap_dns": path::BOOTSTRAP_DNS,
            "llms": path::LLMS,
            "llms_full": path::LLMS_FULL,
        },
        "region_id": REGION_ID,
        "derp_port": DERP_PORT,
        "stun_port": STUN_PORT,
        "admit": {
            "ttl_max_s": admit::TTL_MAX_S,
            "ttl_min_s": admit::TTL_MIN_S,
            "live_keys_max": admit::LIVE_KEYS_MAX,
            "body_max_bytes": admit::BODY_MAX_BYTES,
        },
        "limits": {
            "frame_max_bytes": limits::FRAME_MAX_BYTES,
            "packet_max_bytes": limits::PACKET_MAX_BYTES,
            "unsent_max_bytes": limits::UNSENT_MAX_BYTES,
            "unsent_total_max_bytes": limits::UNSENT_TOTAL_MAX_BYTES,
            "keepalive_ms": limits::KEEPALIVE_MS,
        },
        "closes": closes_json(CLOSES),
        "worker_closes": closes_json(WORKER_CLOSES),
    })
}
