//! The contract of the iroh relay: the iroh relay protocol over WebSocket
//! on `iroh.relay.ajam.dev` and iroh-relay's own server on each middleware,
//! at the version [`VERSION`] of its `llms-full.txt`.

use serde_json::{Value, json};

use super::TokenUse;
use crate::token::Scope;

/// The version of the contract that these constants give.
pub const VERSION: &str = "2026-12-08-r6";

/// The WebSocket subprotocols, newest first; the relay takes the newest
/// that a client offers.
pub const SUBPROTOCOLS: [&str; 3] = ["iroh-relay-v3", "iroh-relay-v2", "iroh-relay-v1"];

/// The `service` of the relay's `/relays.json`.
pub const SERVICE: &str = "iroh-relay";
/// The `protocol` of the relay's `/relays.json`.
pub const PROTOCOL: &str = "iroh-relay";

/// The paths of a host.
pub mod path {
    /// The relay, as a WebSocket.
    pub const RELAY: &str = "/relay";
    /// The relays in order.
    pub const RELAYS: &str = "/relays.json";
    pub const HEALTH: &str = "/health";
    /// `POST`: a token of the scope `iroh`.
    pub const MINT: &str = "/v1/mint";
    pub const PING: &str = "/ping";
    pub const GENERATE_204: &str = "/generate_204";
    pub const LLMS: &str = "/llms.txt";
    pub const LLMS_FULL: &str = "/llms-full.txt";
}

/// The token of the relay and the forms that carry it.
pub const TOKEN: TokenUse =
    TokenUse { scope: Scope::Iroh, mint: path::MINT, forms: &["header Authorization: Bearer <t>", "query ?token=<t>"] };

/// The status of `/relay` with no live token of the scope.
pub const NO_TOKEN_STATUS: u16 = 401;
/// The status of `/relay` with no subprotocol that the relay takes.
pub const NO_SUBPROTOCOL_STATUS: u16 = 426;

/// The largest frame; a larger one closes the connection of the client.
pub const FRAME_MAX_BYTES: u64 = 64 * 1024;
/// The UDP port of QUIC address discovery on a middleware.
pub const QAD_PORT: u16 = 7842;
/// The length of the challenge of the handshake.
pub const CHALLENGE_BYTES: usize = 16;

/// The contract of the iroh relay as JSON.
pub fn json() -> Value {
    json!({
        "version": VERSION,
        "subprotocols": SUBPROTOCOLS,
        "paths": {
            "relay": path::RELAY,
            "relays": path::RELAYS,
            "health": path::HEALTH,
            "mint": path::MINT,
            "ping": path::PING,
            "generate_204": path::GENERATE_204,
            "llms": path::LLMS,
            "llms_full": path::LLMS_FULL,
        },
        "token": TOKEN.json(),
        "no_token_status": NO_TOKEN_STATUS,
        "no_subprotocol_status": NO_SUBPROTOCOL_STATUS,
        "frame_max_bytes": FRAME_MAX_BYTES,
        "qad_port": QAD_PORT,
        "challenge_bytes": CHALLENGE_BYTES,
    })
}
