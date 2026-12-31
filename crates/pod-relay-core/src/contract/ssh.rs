//! The contract of the ssh relay: the WebSocket to TCP relay of
//! `tcp.ssh.relay.ajam.dev` and of each of its middlewares, at the version
//! [`VERSION`] of its `llms-full.txt`.

use serde_json::{Value, json};

use super::{Close, TokenUse, closes_json};
use crate::token::Scope;

/// The version of the contract that these constants give.
pub const VERSION: &str = "2026-12-29-r1";

/// The WebSocket protocol: binary frames carry the TCP bytes; no subprotocol.
pub const PROTOCOL: &str = "rfc6455-binary-raw-tcp";

/// The paths of a host.
pub mod path {
    /// The forward road to any public target, as a WebSocket.
    pub const CONNECT: &str = "/connect/{host}/{port}";
    /// The forward road with the token in the path.
    pub const CONNECT_TOKEN: &str = "/t/{token}/connect/{host}/{port}";
    /// `POST`: a token of the scope `forward`.
    pub const MINT: &str = "/v1/mint";
    pub const HEALTH: &str = "/health";
    /// The pool, the middlewares and the limits.
    pub const RELAYS: &str = "/relays.json";
    pub const TRACE: &str = "/trace";
    pub const LLMS: &str = "/llms.txt";
    pub const LLMS_FULL: &str = "/llms-full.txt";
    /// The reverse road of a node (the control host only).
    pub const NODE: &str = "/v1/node/{name}";
    /// The reverse road of an operator (the control host only).
    pub const OPERATOR: &str = "/v1/connect/{name}";
    pub const STATUS: &str = "/v1/status/{name}";
    /// `POST`: stop an admitted node and its sessions.
    pub const STOP: &str = "/v1/stop/{name}";
    /// `POST`: renew a pair with the token of its node or of its stop.
    pub const RENEW: &str = "/v1/renew/{name}";
    /// `POST`: a pair of the reverse road made by an agent.
    pub const PAIR: &str = "/v1/pair";
}

/// The token of the forward road and the forms that carry it.
pub const TOKEN: TokenUse = TokenUse {
    scope: Scope::Forward,
    mint: path::MINT,
    forms: &["header X-Relay-Token", "query ?token=<t>", "path /t/<t>/connect/..."],
};

/// The header of a token.
pub const TOKEN_HEADER: &str = "X-Relay-Token";

/// The cap of bytes that is no cap: the largest whole number that JavaScript
/// holds exactly. A relay with no cap publishes it, and a client reads it, and
/// each larger number, as no cap.
pub const NO_BYTE_CAP: u64 = 9_007_199_254_740_991;

/// The bytes that a client counts on for one session, both directions
/// together, at a relay whose cap it does not know: 64 MiB. A relay that
/// publishes no cap can end a session there.
pub const UNPUBLISHED_SESSION_BYTES: u64 = 64 * 1024 * 1024;

/// The member of `limits` of `/relays.json` that gives the byte cap of a
/// session of the reverse road.
pub const REVERSE_BYTES: &str = "max_reverse_session_bytes";

/// The member of `limits` of `/relays.json` that gives the bytes that can
/// wait at the relay for one receiver of the reverse road. A receiver is one
/// socket: an operator's, or the node's, which carries each session of the
/// node. A relay that does not give it holds
/// [`reverse::BACKPRESSURE_BYTES`].
pub const REVERSE_QUEUE: &str = "reverse_queue_bytes";

/// The header of the `101` of the forward road that gives the byte cap of the
/// session, both ways together, as decimal digits. A relay can leave it out.
pub const SESSION_HEADER: &str = "X-Relay-Session-Bytes";

/// The limits of a session: the member `limits` of `/relays.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The dial of the target before the upgrade.
    pub connect_timeout_ms: u64,
    /// No payload in either direction for this time closes `1001 idle timeout`.
    pub idle_timeout_ms: u64,
    /// The time cap of a session (`1001 session time cap`).
    pub max_session_ms: u64,
    /// The byte cap of a forward session, both directions together;
    /// [`NO_BYTE_CAP`] or more is no cap.
    pub max_session_bytes: u64,
    /// The byte cap of a session of the reverse road, in the same form
    /// ([`REVERSE_BYTES`]).
    pub max_reverse_session_bytes: u64,
    /// The bytes that wait for one receiver of the reverse road at most
    /// ([`REVERSE_QUEUE`]).
    pub reverse_queue_bytes: u64,
    /// The largest frame of a client.
    pub max_frame_bytes: u64,
}

pub const LIMITS: Limits = Limits {
    connect_timeout_ms: 10_000,
    idle_timeout_ms: 180_000,
    max_session_ms: 43_200_000,
    max_session_bytes: NO_BYTE_CAP,
    max_reverse_session_bytes: NO_BYTE_CAP,
    reverse_queue_bytes: reverse::BACKPRESSURE_BYTES,
    max_frame_bytes: 256 * 1024,
};

impl Default for Limits {
    /// The limits of the contract.
    fn default() -> Limits {
        LIMITS
    }
}

impl Limits {
    /// These limits as a document gives them: a cap over [`NO_BYTE_CAP`] is
    /// that number, which a client in JavaScript reads exactly.
    pub fn published(self) -> Limits {
        Limits {
            max_session_bytes: self.max_session_bytes.min(NO_BYTE_CAP),
            max_reverse_session_bytes: self.max_reverse_session_bytes.min(NO_BYTE_CAP),
            ..self
        }
    }

    /// Each limit that the default relay publishes, with its name in
    /// `/relays.json`, in the order of the document. Those of the reverse
    /// road are beside them ([`Limits::reverse`]).
    pub fn named(&self) -> [(&'static str, u64); 5] {
        [
            ("connect_timeout_ms", self.connect_timeout_ms),
            ("idle_timeout_ms", self.idle_timeout_ms),
            ("max_session_ms", self.max_session_ms),
            ("max_session_bytes", self.max_session_bytes),
            ("max_frame_bytes", self.max_frame_bytes),
        ]
    }

    /// Each limit of the reverse road, with its name in `/relays.json`.
    pub fn reverse(&self) -> [(&'static str, u64); 2] {
        [(REVERSE_BYTES, self.max_reverse_session_bytes), (REVERSE_QUEUE, self.reverse_queue_bytes)]
    }

    /// Each limit, those of the reverse road too.
    pub fn json(&self) -> Value {
        let each = self.named().into_iter().chain(self.reverse());
        Value::Object(each.map(|(k, v)| (k.to_string(), json!(v))).collect())
    }
}

/// The options of a client on the forward road, by the query of
/// `/connect/HOST/PORT`. A host offers one as a member of `forward` of its
/// `/relays.json`, and ignores a query that it does not know.
pub mod options {
    /// The member of `/relays.json` that holds the offers.
    pub const MEMBER: &str = "forward";
    /// The value of a member that is offered.
    pub const FRAME: &str = "frame";

    /// One option.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Offer {
        /// The member of `forward` that offers it.
        pub member: &'static str,
        pub query: &'static str,
        /// The Worker offers it.
        pub worker: bool,
        /// `podrelay` offers it.
        pub middleware: bool,
    }

    /// The count of the bytes that the target took of an upload.
    pub const TAKEN: Offer = Offer { member: "taken", query: "taken=frame", worker: true, middleware: true };
    /// The end of the client's side in a frame. The Worker cannot offer it:
    /// a close of its write side closes the read side of the target too.
    pub const END: Offer = Offer { member: "end", query: "end=frame", worker: false, middleware: true };
    pub const ALL: [Offer; 2] = [TAKEN, END];
}

/// The flow control of the forward road at the Worker. A middleware holds no
/// queue for a session: each write waits for its reader.
pub mod flow {
    /// The relay stops the read of the target over this queue to the client.
    pub const PAUSE_BYTES: u64 = 4 * 1024 * 1024;
    /// The relay reads the target again under this queue.
    pub const RESUME_BYTES: u64 = 1024 * 1024;
    /// The largest write to the target.
    pub const TARGET_WRITE_MAX: u64 = 32 * 1024;
    /// A queue to the client over this closes `1013 client receive backlog`.
    pub const BACKLOG_MAX_BYTES: u64 = 8 * 1024 * 1024;
    /// A queue to the target over this closes `1013 target write backlog`.
    pub const TARGET_BACKLOG_MAX_BYTES: u64 = 4 * 1024 * 1024;
    /// A client that reads nothing for this time over [`PAUSE_BYTES`] is
    /// closed `1013 client receive stalled`.
    pub const STALL_MS: u64 = 60_000;
    /// After the Close of a client, the relay reads the target until it is
    /// silent this long.
    pub const HALF_CLOSE_IDLE_MS: u64 = 15_000;
    /// A client sends an empty frame this often to keep the session.
    pub const KEEPALIVE_MS: u64 = 25_000;
    /// The cap of `?precheck=<ms>`.
    pub const PRECHECK_MAX_MS: u64 = 400;
    /// The port that each road refuses.
    pub const DENIED_PORT: u16 = 25;
}

/// The caps of the reverse road.
pub mod reverse {
    /// The length of a session id: 32 lowercase hex characters.
    pub const SESSION_ID_LEN: usize = 32;
    /// The largest payload of a node frame.
    pub const NODE_PAYLOAD_MAX: usize = 64 * 1024;
    /// The largest node frame: the id and the payload.
    pub const NODE_FRAME_MAX: usize = SESSION_ID_LEN + NODE_PAYLOAD_MAX;
    /// The largest payload of an operator frame.
    pub const OPERATOR_PAYLOAD_MAX: usize = 64 * 1024;
    /// The member of a node's `hello` and of an operator's `ready` that gives
    /// the bytes that can wait at the relay for one receiver, as
    /// [`super::REVERSE_QUEUE`]. A relay can leave it out.
    pub const QUEUE_MEMBER: &str = "queueBytes";
    /// The member of the same two frames that gives the byte cap of one
    /// session, both ways together, as [`super::REVERSE_BYTES`].
    pub const SESSION_MEMBER: &str = "sessionBytes";
    /// The largest control frame of a node.
    pub const CONTROL_FRAME_MAX: usize = 4096;
    /// The relay cuts the reason of its own Close to this many characters
    /// and bytes.
    pub const CLOSE_REASON_MAX_CHARS: usize = 100;
    pub const CLOSE_REASON_MAX_BYTES: usize = 123;
    /// A node answers `open` with `ready` in this time.
    pub const OPEN_TIMEOUT_S: u64 = 15;
    /// The queue for a slow receiver over which the relay closes the slow
    /// operator `1011 relay backpressure`, at a relay that does not publish
    /// its own ([`super::REVERSE_QUEUE`]). A relay that publishes one holds as
    /// much at least.
    pub const BACKPRESSURE_BYTES: u64 = 1024 * 1024;
    /// The queue that the Worker publishes.
    pub const WORKER_QUEUE_BYTES: u64 = 8 * 1024 * 1024;
    /// A podrelay has a node but no free session at that node (Close 1011).
    pub const NODE_SESSION_CAP: &str = "node session cap";
    /// The life of a pair, from its make and from each renewal.
    pub const PAIR_LIFE_MS: u64 = crate::token::LIFE_MAX_MS;
    /// The query of a node's upgrade that asks the relay to close the older
    /// socket of the name and to take this one.
    pub const REPLACE: &str = "replace=1";
    /// A name takes one replacement in this time; the next one gets `429`
    /// with `Retry-After`.
    pub const REPLACE_EVERY_MS: u64 = 5_000;
    /// The header of a `409` to a node's upgrade: the age of the socket that
    /// holds the name, in whole seconds.
    pub const NODE_AGE_HEADER: &str = "X-Relay-Node-Age";
    /// The Close of a node's socket that a newer one replaced. The operators
    /// of the older node get `1011 node disconnected`.
    pub const REPLACED: super::Close = super::Close { code: 1001, reason: "node replaced", side: "node" };
    /// The Close of each socket of a pair that its owner stopped.
    pub const STOPPED: super::Close =
        super::Close { code: 1001, reason: "operator stopped reverse relay", side: "either" };
    /// The body of the `403` of each token that opens no pair.
    pub const FORBIDDEN: &str = "reverse: forbidden";
    /// The body of the `403` to the right node token of a pair that its owner
    /// stopped, until the end that the pair had: at the node's upgrade and at a
    /// renewal. Each other token gets [`FORBIDDEN`], so that nobody can ask
    /// which pairs there are or were.
    pub const PAIR_STOPPED: &str = "reverse: pair stopped";
    /// The Close of what a key had open in a net whose list no longer has it:
    /// its node, the legs to that node and its own legs. Its pairs end too.
    pub const NOT_A_MEMBER: super::Close =
        super::Close { code: 1008, reason: "not a member of the net", side: "either" };
}

/// Each Close of the forward road after `101`, in the order of the contract.
pub const FORWARD_CLOSES: &[Close] = &[
    Close { code: 1000, reason: "target closed", side: "client" },
    Close { code: 1000, reason: "client half-closed, target idle for 15s", side: "client" },
    Close { code: 1000, reason: "client closed before the target was dialed", side: "client" },
    Close { code: 1001, reason: "idle timeout", side: "client" },
    Close { code: 1001, reason: "session time cap", side: "client" },
    Close { code: 1003, reason: "unsupported frame type", side: "client" },
    Close { code: 1009, reason: "session byte cap", side: "client" },
    Close { code: 1009, reason: "frame larger than <n> bytes", side: "client" },
    Close { code: 1011, reason: "target closed before sending anything", side: "client" },
    Close { code: 1011, reason: "wrong target banner <ident>", side: "client" },
    Close { code: 1011, reason: "target sent no banner line", side: "client" },
    Close { code: 1011, reason: "connect failed: <error>", side: "client" },
    Close { code: 1011, reason: "write failed: <error>", side: "client" },
    Close { code: 1011, reason: "client send failed: <error>", side: "client" },
    Close { code: 1011, reason: "client error", side: "client" },
    Close { code: 1011, reason: "<read error>", side: "client" },
    Close { code: 1013, reason: "client receive stalled", side: "client" },
    Close { code: 1013, reason: "client receive backlog", side: "client" },
    Close { code: 1013, reason: "target write backlog", side: "client" },
];

/// Each Close of the reverse road, in the order of the contract. The row
/// `node-supplied` has two codes: a node's `close` arrives as `1000` and its
/// `reject` as `1011`, each with the node's own reason.
pub const REVERSE_CLOSES: &[Close] = &[
    reverse::STOPPED,
    Close { code: 1001, reason: "pair expired", side: "either" },
    Close { code: 1003, reason: "unknown session id", side: "node" },
    Close { code: 1003, reason: "invalid control JSON", side: "node" },
    Close { code: 1003, reason: "invalid session id", side: "node" },
    Close { code: 1003, reason: "unknown control type", side: "node" },
    Close { code: 1003, reason: "bad multiplex id", side: "node" },
    Close { code: 1003, reason: "data before ready", side: "node" },
    Close { code: 1003, reason: "binary frames required", side: "operator" },
    Close { code: 1008, reason: "unknown role", side: "either" },
    Close { code: 1008, reason: "wait for ready", side: "operator" },
    Close { code: 1009, reason: "control frame byte cap", side: "node" },
    Close { code: 1009, reason: "bad multiplex frame", side: "node" },
    Close { code: 1009, reason: "session byte cap", side: "operator" },
    Close { code: 1009, reason: "frame byte cap", side: "operator" },
    Close { code: 1011, reason: "relay backpressure", side: "either" },
    Close { code: 1011, reason: "node unavailable", side: "operator" },
    Close { code: 1011, reason: "node offline", side: "operator" },
    Close { code: 1011, reason: "node disconnected", side: "operator" },
    Close { code: 1011, reason: "socket error", side: "either" },
    Close { code: 1013, reason: "node open timeout", side: "operator" },
    Close { code: 1013, reason: "reverse message rate cap", side: "either" },
    Close { code: 1000, reason: "node-supplied", side: "operator" },
    Close { code: 1011, reason: "node-supplied", side: "operator" },
    Close { code: 1000, reason: "session ended", side: "either" },
    reverse::REPLACED,
    reverse::NOT_A_MEMBER,
];

/// Each option of the forward road, by its member, with the hosts that offer
/// it.
fn offers() -> Value {
    let mut out = serde_json::Map::new();
    for offer in options::ALL {
        let hosts = json!({"query": offer.query, "worker": offer.worker, "middleware": offer.middleware});
        out.insert(offer.member.to_string(), hosts);
    }
    Value::Object(out)
}

/// The contract of the ssh relay as JSON.
pub fn json() -> Value {
    json!({
        "version": VERSION,
        "protocol": PROTOCOL,
        "paths": {
            "connect": path::CONNECT,
            "connect_token": path::CONNECT_TOKEN,
            "mint": path::MINT,
            "health": path::HEALTH,
            "relays": path::RELAYS,
            "trace": path::TRACE,
            "llms": path::LLMS,
            "llms_full": path::LLMS_FULL,
            "node": path::NODE,
            "operator": path::OPERATOR,
            "status": path::STATUS,
            "stop": path::STOP,
            "renew": path::RENEW,
            "pair": path::PAIR,
        },
        "token": TOKEN.json(),
        "limits": LIMITS.json(),
        "unpublished_session_bytes": UNPUBLISHED_SESSION_BYTES,
        "session_header": SESSION_HEADER,
        "forward": offers(),
        "flow": {
            "pause_bytes": flow::PAUSE_BYTES,
            "resume_bytes": flow::RESUME_BYTES,
            "target_write_max_bytes": flow::TARGET_WRITE_MAX,
            "backlog_max_bytes": flow::BACKLOG_MAX_BYTES,
            "target_backlog_max_bytes": flow::TARGET_BACKLOG_MAX_BYTES,
            "stall_ms": flow::STALL_MS,
            "half_close_idle_ms": flow::HALF_CLOSE_IDLE_MS,
            "keepalive_ms": flow::KEEPALIVE_MS,
            "precheck_max_ms": flow::PRECHECK_MAX_MS,
            "denied_port": flow::DENIED_PORT,
        },
        "reverse": {
            "session_id_len": reverse::SESSION_ID_LEN,
            "node_payload_max_bytes": reverse::NODE_PAYLOAD_MAX,
            "node_frame_max_bytes": reverse::NODE_FRAME_MAX,
            "operator_payload_max_bytes": reverse::OPERATOR_PAYLOAD_MAX,
            "control_frame_max_bytes": reverse::CONTROL_FRAME_MAX,
            "queue_member": reverse::QUEUE_MEMBER,
            "session_member": reverse::SESSION_MEMBER,
            "close_reason_max_chars": reverse::CLOSE_REASON_MAX_CHARS,
            "close_reason_max_bytes": reverse::CLOSE_REASON_MAX_BYTES,
            "open_timeout_s": reverse::OPEN_TIMEOUT_S,
            "backpressure_bytes": reverse::BACKPRESSURE_BYTES,
            "worker_queue_bytes": reverse::WORKER_QUEUE_BYTES,
            "session_bytes_max": LIMITS.max_reverse_session_bytes,
            "pair_life_ms": reverse::PAIR_LIFE_MS,
            "replace_query": reverse::REPLACE,
            "replace_every_ms": reverse::REPLACE_EVERY_MS,
            "node_age_header": reverse::NODE_AGE_HEADER,
        },
        "closes": {"forward": closes_json(FORWARD_CLOSES), "reverse": closes_json(REVERSE_CLOSES)},
    })
}
